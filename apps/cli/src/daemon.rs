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

use std::path::PathBuf;
use std::process::Stdio;

use anyhow::{Context, Result, bail};
use nasaq_platform::ipc::{self, Endpoint};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

/// The socket for `name` (default: the user's nasaqd endpoint).
pub fn endpoint(name: Option<&str>) -> Result<Endpoint> {
    Ok(match name {
        Some(n) => Endpoint::named(n)?,
        None => Endpoint::daemon()?,
    })
}

/// Serves connections until stopped. `engine_args` are passed to each folder's engine.
pub async fn run(name: Option<&str>, engine_args: Vec<String>) -> Result<()> {
    let ep = endpoint(name)?;
    let listener = ipc::listen(&ep).await.with_context(|| format!("can't listen on {}", ep.path().display()))?;
    eprintln!("nasaq engine service listening on {}", ep.path().display());
    loop {
        let conn = match listener.accept().await {
            Ok(c) => c,
            Err(e) => {
                eprintln!("connection failed: {e}");
                continue;
            }
        };
        let args = engine_args.clone();
        tokio::spawn(async move {
            if let Err(e) = connection(conn, args).await {
                eprintln!("connection ended: {e:#}");
            }
        });
    }
}

async fn connection(conn: ipc::Connection, engine_args: Vec<String>) -> Result<()> {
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
