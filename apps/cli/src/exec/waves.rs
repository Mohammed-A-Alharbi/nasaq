//! Waves runs in the engine (engine-protocol.md, "Waves and the coordinator"; ADR 0025): starting
//! one, handing it to a host (the engine service when it runs, else this engine), attaching to its
//! live log, and queueing commands in its inbox. Al-Munassiq (`nasaq-munassiq`) does the rest.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use nasaq_banna::run::RunStatus;
use nasaq_banna::{Exec, Run, RunStore, by_person};
use nasaq_domain::Value;
use nasaq_munassiq::live::{self, Tail};
use nasaq_munassiq::{HostOptions, WavesOptions, host_run, start};
use serde_json::json;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use super::api::Env;
use super::{AppExec, Slot};
use crate::project_api::Emit;

fn tagged(mut v: Value, req: &Value) -> Value {
    if !req.is_null() {
        v["req"] = req.clone();
    }
    v
}

fn error(emit: Emit, req: &Value, code: &str, message: impl std::fmt::Display) {
    emit(tagged(json!({ "type": "error", "code": code, "message": message.to_string() }), req));
}

fn str_of<'a>(cmd: &'a Value, key: &str) -> Option<&'a str> {
    cmd[key].as_str().map(str::trim).filter(|s| !s.is_empty())
}

fn by(cmd: &Value) -> String {
    str_of(cmd, "by").unwrap_or("user:local").to_string()
}

/// Whether `run_start` asks for a waves run: `plan: true`, or two bricks or more.
pub fn waves_start(cmd: &Value) -> bool {
    cmd["plan"].as_bool() == Some(true) || cmd["bricks"].as_array().is_some_and(|b| b.len() > 1)
}

/// The application's host for the coordinator: its live messages go to the run's live log.
pub fn coord_host(http: &reqwest::Client, slot: Arc<Slot>) -> Arc<AppExec> {
    AppExec::serve(http, Arc::new(|_| {}), slot)
}

/// Run `id`, or the newest waves run whose status passes `ok`.
fn pick(store: &RunStore, id: Option<&str>, ok: impl Fn(&Run) -> bool) -> Result<Run, nasaq_banna::ExecError> {
    match id {
        Some(id) => store.load(id),
        None => store
            .all()
            .into_iter()
            .find(|r| r.waves_mode() && ok(r))
            .ok_or_else(|| nasaq_banna::ExecError::NoRun("(no waves run)".into())),
    }
}

fn unfinished(r: &Run) -> bool {
    matches!(r.status, RunStatus::Running | RunStatus::Waiting | RunStatus::Paused)
}

/// Asks the engine service to host run `id` (`host_run`); its host, or `None` when no service
/// answers.
pub async fn service_host(root: &Path, id: &str) -> Option<Value> {
    let ep = crate::daemon::endpoint(None).ok()?;
    let conn = tokio::time::timeout(Duration::from_millis(800), nasaq_platform::ipc::connect(&ep)).await.ok()?.ok()?;
    let (read, mut write) = tokio::io::split(conn);
    let line = json!({ "cmd": "host_run", "dir": root, "run": id }).to_string() + "\n";
    write.write_all(line.as_bytes()).await.ok()?;
    let mut reply = String::new();
    tokio::time::timeout(Duration::from_secs(10), BufReader::new(read).read_line(&mut reply)).await.ok()?.ok()?;
    let v: Value = serde_json::from_str(reply.trim()).ok()?;
    match v["type"].as_str() {
        Some("ok") => Some(v["host"].clone()),
        // Another live process hosts it already.
        _ if v["code"] == "busy" => live::live_host(&RunStore::new(root), id).map(|h| json!(h.info())),
        _ => None,
    }
}

/// Makes sure run `id` has a live host: the one it has, the engine service, or this process
/// (`kind`). Returns the host.
pub async fn ensure_host(
    root: &Path,
    http: &reqwest::Client,
    slot: &Arc<Slot>,
    id: &str,
    kind: &str,
    emit: Emit,
) -> Value {
    let store = RunStore::new(root);
    if let Some(h) = live::live_host(&store, id) {
        return json!(h.info());
    }
    if let Some(h) = service_host(root, id).await {
        return h;
    }
    host_here(root, http, slot, id, kind, emit);
    for _ in 0..40 {
        if let Some(h) = live::live_host(&store, id) {
            return json!(h.info());
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Value::Null
}

/// Hosts run `id` in this process, in the background.
pub fn host_here(root: &Path, http: &reqwest::Client, slot: &Arc<Slot>, id: &str, kind: &str, emit: Emit) {
    let host = coord_host(http, slot.clone());
    let (root, id, kind) = (root.to_path_buf(), id.to_string(), kind.to_string());
    tokio::spawn(async move {
        if let Err(e) = host_run(&root, host, &id, &HostOptions { kind }).await
            && e.code() != "busy"
        {
            error(emit, &Value::Null, e.code(), format!("{id}: {e}"));
        }
    });
}

/// Waves runs of `root` with no live host that should have one: left `running` or `paused` (after a
/// crash, a kill or a reboot), or waiting for a UTC day that has begun (ADR 0028).
pub fn orphans(root: &Path) -> Vec<String> {
    nasaq_munassiq::cycle::due(&RunStore::new(root), nasaq_banna::run::now())
}

/// Hosts again the [`orphans`] of `root`; returns their ids.
pub async fn resume_orphans(
    root: &Path,
    http: &reqwest::Client,
    slot: &Arc<Slot>,
    kind: &str,
    emit: Emit,
) -> Vec<String> {
    let ids = orphans(root);
    host_all(root, http, slot, &ids, kind, emit).await;
    ids
}

/// The service's minute check: hosts the runs whose next UTC day began or whose host died
/// ([`nasaq_munassiq::cycle::due_now`]).
pub async fn resume_due(root: &Path, http: &reqwest::Client, slot: &Arc<Slot>, kind: &str, emit: Emit) -> Vec<String> {
    let ids = nasaq_munassiq::cycle::due_now(&RunStore::new(root), nasaq_banna::run::now());
    host_all(root, http, slot, &ids, kind, emit).await;
    ids
}

async fn host_all(root: &Path, http: &reqwest::Client, slot: &Arc<Slot>, ids: &[String], kind: &str, emit: Emit) {
    for id in ids {
        ensure_host(root, http, slot, id, kind, emit).await;
    }
}

/// An engine's start: attaches to each orphan, then hosts it again (the service, else here), so
/// the engine sees `run_recovered`.
pub async fn resume_attached(root: &Path, http: &reqwest::Client, slot: &Arc<Slot>, emit: Emit) {
    for id in orphans(root) {
        let env = Env { root, emit, http, slot };
        let _ = attach(&env, &id, None, &Value::Null);
        ensure_host(root, http, slot, &id, "engine", emit).await;
    }
}

/// Sends run `id`'s live messages to this engine from `after` (`None`: only new ones), after a
/// `run_attached` reply.
pub fn attach(env: &Env, id: &str, after: Option<u64>, req: &Value) -> Result<(), nasaq_munassiq::MunassiqError> {
    let store = RunStore::new(env.root);
    let r = store.load(id)?;
    let (mut tail, replay) = Tail::open(&store, id, after)?;
    let host = live::live_host(&store, id).map(|h| json!(h.info())).unwrap_or(Value::Null);
    (env.emit)(tagged(
        json!({ "type": "run_attached", "run": r.view(), "host": host, "live_seq": tail.seq, "replayed": replay.len() }),
        req,
    ));
    for m in replay {
        (env.emit)(m);
    }
    let emit = env.emit;
    let task = tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_millis(120)).await;
            for m in tail.poll() {
                emit(m);
            }
        }
    });
    if let Ok(mut a) = env.slot.attached.lock()
        && let Some(old) = a.insert(id.to_string(), task.abort_handle())
    {
        old.abort();
    }
    Ok(())
}

/// Stops sending run `id`'s live messages (`None`: every run's).
pub fn detach(slot: &Slot, id: Option<&str>) {
    if let Ok(mut a) = slot.attached.lock() {
        match id {
            Some(id) => {
                if let Some(h) = a.remove(id) {
                    h.abort();
                }
            }
            None => {
                for (_, h) in a.drain() {
                    h.abort();
                }
            }
        }
    }
}

fn attached(slot: &Slot, id: &str) -> bool {
    slot.attached.lock().is_ok_and(|a| a.contains_key(id))
}

/// `run_start` for a waves run.
fn start_run(env: &Env, cmd: &Value, req: &Value) -> Result<Value> {
    let opts = WavesOptions {
        plan: cmd["plan"].as_bool() == Some(true),
        bricks: cmd["bricks"]
            .as_array()
            .map(|a| a.iter().filter_map(|b| b.as_str().map(String::from)).collect())
            .unwrap_or_default(),
        max_parallel: cmd["max_parallel"].as_u64().map(|n| n.clamp(1, 16) as u32),
        by: by(cmd),
    };
    let exec = Exec::new(env.root, coord_host(env.http, env.slot.clone()));
    let (emit, req, root, http, slot) =
        (env.emit, req.clone(), env.root.to_path_buf(), env.http.clone(), env.slot.clone());
    let dry = cmd["dry_run"].as_bool() == Some(true);
    tokio::spawn(async move {
        if dry {
            match start::preflight(&exec, &opts).await {
                Ok(p) => {
                    let mut m = p.message();
                    m["type"] = json!("run_preflight");
                    emit(tagged(m, &req));
                }
                Err(e) => error(emit, &req, e.code(), e),
            }
            return;
        }
        match start::start(&exec, &opts).await {
            Ok(id) => {
                let host = ensure_host(&root, &http, &slot, &id, "engine", emit).await;
                emit(tagged(json!({ "type": "ok", "run": id, "mode": "waves", "host": host }), &req));
                let env = Env { root: &root, emit, http: &http, slot: &slot };
                if let Err(e) = attach(&env, &id, Some(0), &req) {
                    error(emit, &Value::Null, e.code(), e);
                }
            }
            Err(e) => error(emit, &req, e.code(), e),
        }
    });
    Ok(Value::Null)
}

/// Queues `cmd` for waves run `id`'s host and makes sure it has one; replies `ok` with
/// `queued: true`.
fn queue(env: &Env, id: String, cmd: &Value, req: &Value, attach_after: bool) -> Result<Value> {
    let store = RunStore::new(env.root);
    if let Err(e) = live::post(&store, &id, cmd) {
        error(env.emit, req, e.code(), e);
        return Ok(Value::Null);
    }
    let (emit, req, root, http, slot) =
        (env.emit, req.clone(), env.root.to_path_buf(), env.http.clone(), env.slot.clone());
    tokio::spawn(async move {
        let host = ensure_host(&root, &http, &slot, &id, "engine", emit).await;
        emit(tagged(json!({ "type": "ok", "run": id, "queued": true, "host": host }), &req));
        if attach_after && !attached(&slot, &id) {
            let env = Env { root: &root, emit, http: &http, slot: &slot };
            let _ = attach(&env, &id, None, &Value::Null);
        }
    });
    Ok(Value::Null)
}

/// `get_run_graph`: the run branch and each brick's branch, for a Git graph.
async fn graph(root: &Path, r: &Run) -> Value {
    let git = nasaq_banna::git::Git::new(root);
    let base = r.snapshot.base.clone();
    let head = git.rev(&r.snapshot.branch).await.unwrap_or_default();
    let mut bricks = Vec::new();
    for b in &r.bricks {
        let bhead = git.rev(&b.branch).await.ok();
        let bbase = b.base.clone().unwrap_or_else(|| base.clone());
        let commits = match &bhead {
            Some(h) => git.log(&bbase, h).await,
            None => Vec::new(),
        };
        bricks
            .push(json!({ "brick": b.brick, "branch": b.branch, "base": bbase, "head": bhead, "state": b.state.name(),
                            "merge": b.merge, "commits": commits }));
    }
    let merges: Vec<Value> = git
        .merges(&base, &r.snapshot.branch)
        .await
        .into_iter()
        .map(|(sha, parents, unix, brick)| json!({ "sha": sha, "brick": brick, "parents": parents, "unix": unix }))
        .collect();
    json!({ "type": "run_graph", "run": r.id, "branch": r.snapshot.branch, "base": base, "head": head, "bricks": bricks, "merges": merges })
}

/// The waves commands; `None` when `cmd` isn't one (or is for a single run).
pub fn handle(env: &Env, cmd: &Value) -> Option<Result<Value>> {
    let req = cmd.get("req").cloned().unwrap_or(Value::Null);
    let req = &req;
    let store = RunStore::new(env.root);
    let run_arg = str_of(cmd, "run");
    let fail = |e: nasaq_banna::ExecError| {
        error(env.emit, req, e.code(), &e);
        Some(Ok(Value::Null))
    };
    match cmd["cmd"].as_str()? {
        "run_start" if waves_start(cmd) => Some(start_run(env, cmd, req)),
        "run_pause" => match pick(&store, run_arg, unfinished) {
            Ok(r) if r.waves_mode() => Some(queue(env, r.id, cmd, req, false)),
            Ok(r) => {
                fail(nasaq_banna::ExecError::Conflict(format!("{} is a single run: stop it with `run_stop`", r.id)))
            }
            Err(e) => fail(e),
        },
        "run_resume" => match pick(&store, run_arg, |r| unfinished(r) || r.status == RunStatus::Stopped) {
            Ok(r) if r.waves_mode() => Some(queue(env, r.id, cmd, req, true)),
            Ok(r) => fail(nasaq_banna::ExecError::Conflict(format!("{} is a single run: it can't be resumed", r.id))),
            Err(e) => fail(e),
        },
        "run_stop" => match run_arg.map(|id| store.load(id)).unwrap_or_else(|| {
            store.latest().and_then(|r| r.ok_or_else(|| nasaq_banna::ExecError::NoRun("(none)".into())))
        }) {
            Ok(r) if r.waves_mode() => Some(queue(env, r.id, cmd, req, false)),
            _ => None,
        },
        "decide_run_budget" => {
            if !by_person(&by(cmd)) {
                return fail(nasaq_banna::ExecError::NotAllowed(format!(
                    "only a person decides the budget (`user:<name>`), not `{}`",
                    by(cmd)
                )));
            }
            match str_of(cmd, "option") {
                Some("raise_cap" | "cheap_only" | "stop") => {}
                _ => return fail(nasaq_banna::ExecError::Failed("`option` is raise_cap, cheap_only or stop".into())),
            }
            match pick(&store, run_arg, unfinished) {
                Ok(r) if r.waves_mode() => Some(queue(env, r.id, cmd, req, false)),
                Ok(r) => fail(nasaq_banna::ExecError::Conflict(format!(
                    "{} is a single run: it has no run budget to decide",
                    r.id
                ))),
                Err(e) => fail(e),
            }
        }
        "attach_run" => {
            let r = match pick(&store, run_arg, unfinished).or_else(|_| pick(&store, run_arg, |_| true)) {
                Ok(r) => r,
                Err(e) => return fail(e),
            };
            if let Err(e) = attach(env, &r.id, cmd["after"].as_u64(), req) {
                error(env.emit, req, e.code(), e);
            }
            Some(Ok(Value::Null))
        }
        "detach_run" => {
            detach(env.slot, run_arg);
            Some(Ok(json!({ "type": "ok" })))
        }
        "get_run_journal" => {
            let r = match pick(&store, run_arg, |_| true) {
                Ok(r) => r,
                Err(e) => return fail(e),
            };
            let all = store.read_journal(&r.id);
            let after = cmd["after"].as_u64().unwrap_or(0) as usize;
            let limit = cmd["limit"].as_u64().unwrap_or(200).clamp(1, 2000) as usize;
            let items = nasaq_munassiq::journal::page(&all, after, limit);
            Some(Ok(json!({ "type": "run_journal", "run": r.id, "items": items, "total": all.len() })))
        }
        "get_run_graph" => {
            let r = match run_arg.map(|id| store.load(id)).unwrap_or_else(|| {
                store.latest().and_then(|r| r.ok_or_else(|| nasaq_banna::ExecError::NoRun("(none)".into())))
            }) {
                Ok(r) => r,
                Err(e) => return fail(e),
            };
            let (emit, req, root) = (env.emit, req.clone(), env.root.to_path_buf());
            tokio::spawn(async move { emit(tagged(graph(&root, &r).await, &req)) });
            Some(Ok(Value::Null))
        }
        k @ ("decide_brick_gate" | "send_back_brick" | "retry_brick" | "skip_brick" | "approve_build_step") => {
            let brick = str_of(cmd, "brick")?;
            let r = match run_arg {
                Some(id) => store.load(id).ok()?,
                None => store.with_brick(brick)?,
            };
            if !r.waves_mode() {
                return None;
            }
            if k == "decide_brick_gate" && !by_person(&by(cmd)) {
                return fail(nasaq_banna::ExecError::NotAllowed(format!(
                    "only a person decides a B-gate (`user:<name>`), not `{}`",
                    by(cmd)
                )));
            }
            if k == "send_back_brick" && str_of(cmd, "note").is_none() {
                return Some(Err(anyhow::anyhow!("`send_back_brick` needs `note`")));
            }
            if k == "skip_brick" && str_of(cmd, "reason").is_none() {
                return Some(Err(anyhow::anyhow!("`skip_brick` needs `reason`")));
            }
            Some(queue(env, r.id, cmd, req, false))
        }
        _ => None,
    }
}
