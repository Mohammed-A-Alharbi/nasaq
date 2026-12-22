//! `nasaq serve --socket`: the per-user engine service (nasaqd's first form). It listens on a local
//! socket only the user can reach (a named pipe on Windows, a Unix socket on Linux) and gives each
//! connection its own engine for the folder the connection names. Every engine speaks the protocol in
//! docs/plan/engine-protocol.md, and all of them record into the folders' event logs, so a front end
//! subscribed to events sees work started anywhere.
//!
//! A connection's first line picks what it wants:
//! - `{"cmd":"open","dir":"<folder>"}`: from then on the connection is an engine for that folder,
//!   exactly as if `nasaq serve --stdio -C <folder>` had been started;
//! - `{"cmd":"ping"}`: the reply is `{"type":"pong",…}` and the connection closes.
//! - `{"cmd":"host_run","dir":"<folder>","run":"RUN-0002"}`: the service hosts that waves run (ADR
//!   0025), replies `ok` with the host, and the connection closes; the run goes on in the service.
//!
//! At start, and then once a minute, the service hosts again the waves runs of its registered
//! projects left with no host, and those whose next UTC day has begun (runs across days, ADR 0028).

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use nasaq_banna::RunStore;
use nasaq_munassiq::live;
use nasaq_platform::ipc::{self, Endpoint};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use crate::exec::Slot;
use crate::exec::waves;

/// The socket for `name` (default: `NASAQ_SOCKET` if set, else the user's nasaqd endpoint).
pub fn endpoint(name: Option<&str>) -> Result<Endpoint> {
    let env = std::env::var("NASAQ_SOCKET").ok().filter(|s| !s.trim().is_empty());
    Ok(match name.map(String::from).or(env) {
        Some(n) => Endpoint::named(&n)?,
        None => Endpoint::daemon()?,
    })
}

/// Serves connections until stopped. `engine_args` are passed to each folder's engine.
/// Waves runs (ADR 0025) can be hosted here (`host_run`), so closing a front end never stops one;
/// on start, the service hosts again those of every registered project left with no live host.
pub async fn run(http: &reqwest::Client, name: Option<&str>, engine_args: Vec<String>) -> Result<()> {
    let ep = endpoint(name)?;
    let listener = ipc::listen(&ep).await.with_context(|| format!("can't listen on {}", ep.path().display()))?;
    eprintln!("nasaq engine service listening on {}", ep.path().display());
    let slot = Arc::new(Slot::default());
    resume_projects(http, &slot, true).await;
    let (h, s) = (http.clone(), slot.clone());
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(cycle_tick()).await;
            resume_projects(&h, &s, false).await;
        }
    });
    loop {
        let conn = match listener.accept().await {
            Ok(c) => c,
            Err(e) => {
                eprintln!("connection failed: {e}");
                continue;
            }
        };
        let args = engine_args.clone();
        let (http, slot) = (http.clone(), slot.clone());
        tokio::spawn(async move {
            if let Err(e) = connection(conn, args, &http, &slot).await {
                eprintln!("connection ended: {e:#}");
            }
        });
    }
}

/// How often the service looks for runs to host again: a minute (`NASAQ_CYCLE_TICK_MS` for tests).
fn cycle_tick() -> std::time::Duration {
    let ms = std::env::var("NASAQ_CYCLE_TICK_MS").ok().and_then(|v| v.parse::<u64>().ok()).unwrap_or(60_000);
    std::time::Duration::from_millis(ms.clamp(100, 3_600_000))
}

/// Hosts the waves runs of every registered project that should have a host and have none: at
/// start every orphan, then (`at_start` false) only runs whose day began or whose host died.
async fn resume_projects(http: &reqwest::Client, slot: &Arc<Slot>, at_start: bool) {
    let Ok(projects) = crate::store::registry().and_then(|r| r.list().map_err(anyhow::Error::from)) else {
        return;
    };
    for p in projects {
        let root = PathBuf::from(&p.path);
        if root.is_dir() {
            let ids = if at_start {
                waves::resume_orphans(&root, http, slot, "service", quiet).await
            } else {
                waves::resume_due(&root, http, slot, "service", quiet).await
            };
            for id in ids {
                eprintln!("hosting {id} of {} again", root.display());
            }
        }
    }
}

async fn connection(
    conn: ipc::Connection,
    engine_args: Vec<String>,
    http: &reqwest::Client,
    slot: &Arc<Slot>,
) -> Result<()> {
    let (read, mut write) = tokio::io::split(conn);
    let mut read = BufReader::new(read);
    let mut first = String::new();
    read.read_line(&mut first).await?;
    let reply = |v: Value| format!("{v}\n");
    let hello: Value = match serde_json::from_str(first.trim()) {
        Ok(v) => v,
        Err(e) => {
            let msg = json!({ "type": "error", "code": "bad_json", "message": format!("not JSON: {e}") });
            write.write_all(reply(msg).as_bytes()).await?;
            return Ok(());
        }
    };
    match hello["cmd"].as_str() {
        Some("ping") => {
            let pong = json!({ "type": "pong", "protocol": crate::serve::PROTOCOL,
                               "version": env!("CARGO_PKG_VERSION"), "pid": std::process::id() });
            write.write_all(reply(pong).as_bytes()).await?;
            Ok(())
        }
        Some("host_run") => {
            let dir = PathBuf::from(hello["dir"].as_str().unwrap_or(""));
            let id = hello["run"].as_str().unwrap_or("").to_string();
            let msg = host_run(&dir, &id, http, slot).await;
            write.write_all(reply(msg).as_bytes()).await?;
            Ok(())
        }
        Some("open") => {
            let dir = PathBuf::from(hello["dir"].as_str().unwrap_or(""));
            if !dir.is_dir() {
                let msg = json!({ "type": "error", "code": "startup",
                                  "message": format!("`dir` must be an existing folder, not {:?}", dir) });
                write.write_all(reply(msg).as_bytes()).await?;
                return Ok(());
            }
            relay(read, write, &dir, &engine_args).await
        }
        _ => {
            let msg = json!({ "type": "error", "code": "unknown_command",
                              "message": "the first line must be {\"cmd\":\"open\",\"dir\":…} or {\"cmd\":\"ping\"}" });
            write.write_all(reply(msg).as_bytes()).await?;
            Ok(())
        }
    }
}

/// Runs an engine for `dir` and copies bytes both ways until either side closes.
async fn relay<R, W>(mut read: R, mut write: W, dir: &std::path::Path, engine_args: &[String]) -> Result<()>
where
    R: tokio::io::AsyncRead + Unpin,
    W: tokio::io::AsyncWrite + Unpin,
{
    let exe = std::env::current_exe().context("can't find the nasaq program")?;
    let mut cmd = tokio::process::Command::new(exe);
    cmd.args(["serve", "--stdio", "-C"])
        .arg(dir)
        .args(engine_args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let mut child = cmd.spawn().context("can't start the engine")?;
    let (Some(mut stdin), Some(mut stdout)) = (child.stdin.take(), child.stdout.take()) else {
        bail!("the engine has no pipes");
    };
    let to_engine = async {
        let _ = tokio::io::copy(&mut read, &mut stdin).await;
        // The front end closed: closing stdin ends the engine the same way.
        drop(stdin);
    };
    let to_client = async {
        let _ = tokio::io::copy(&mut stdout, &mut write).await;
        let _ = write.shutdown().await;
    };
    tokio::select! {
        _ = async { tokio::join!(to_engine, to_client) } => {}
        _ = child.wait() => {}
    }
    let _ = child.kill().await;
    Ok(())
}

/// `nasaq serve --socket --status`: whether the service is running.
pub async fn status(name: Option<&str>) -> Result<Value> {
    let ep = endpoint(name)?;
    let conn = match ipc::connect(&ep).await {
        Ok(c) => c,
        Err(_) => return Ok(json!({ "running": false, "socket": ep.path() })),
    };
    let (read, mut write) = tokio::io::split(conn);
    write.write_all(b"{\"cmd\":\"ping\"}\n").await?;
    let mut line = String::new();
    BufReader::new(read).read_line(&mut line).await?;
    let pong: Value = serde_json::from_str(line.trim()).context("the service answered with something else")?;
    Ok(json!({ "running": true, "socket": ep.path(), "version": pong["version"], "pid": pong["pid"] }))
}

/// Live messages of runs the service hosts go to their live logs only.
fn quiet(_: Value) {}

/// `host_run`: the service hosts waves run `id` of `dir` in its own process.
async fn host_run(dir: &Path, id: &str, http: &reqwest::Client, slot: &Arc<Slot>) -> Value {
    let store = RunStore::new(dir);
    match store.load(id) {
        Ok(r) if r.waves_mode() => {}
        Ok(_) => return json!({ "type": "error", "code": "failed", "message": format!("{id} is a single run") }),
        Err(e) => return json!({ "type": "error", "code": "failed", "message": e.to_string() }),
    }
    if let Some(h) = live::live_host(&store, id) {
        return json!({ "type": "error", "code": "busy", "message": format!("{id} is hosted by {} {}", h.kind, h.pid) });
    }
    waves::host_here(dir, http, slot, id, "service", quiet);
    for _ in 0..60 {
        if let Some(h) = live::live_host(&store, id) {
            return json!({ "type": "ok", "host": h.info() });
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    json!({ "type": "error", "code": "failed", "message": format!("{id} couldn't be hosted") })
}
