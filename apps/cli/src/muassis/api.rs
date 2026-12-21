//! The engine protocol's environment commands (docs/plan/engine-protocol.md, "Environment"). They
//! work at any time; only `env_apply` and `retry_env_step` take the one-stage-at-a-time slot.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Result, anyhow};
use nasaq_domain::Value;
use nasaq_domain::stage::StageOutcome;
use nasaq_mimar::Decision;
use nasaq_muassis::gate::Decide;
use nasaq_muassis::{EnvError, EnvStore, Isolation};
use nasaq_pipeline::StageUpdate;
use serde_json::json;

use super::AppHost;
use crate::project_api::Emit;

/// What the environment commands need from the engine.
pub struct Env<'a> {
    pub root: &'a Path,
    pub emit: Emit,
    pub http: &'a reqwest::Client,
    pub running: &'a Arc<AtomicBool>,
}

fn tagged(mut v: Value, req: &Value) -> Value {
    if !req.is_null() {
        v["req"] = req.clone();
    }
    v
}

fn error(emit: Emit, req: &Value, code: &str, message: impl std::fmt::Display) {
    emit(tagged(json!({ "type": "error", "code": code, "message": message.to_string() }), req));
}

fn reply(env: &Env, req: &Value, r: std::result::Result<Value, EnvError>) -> Result<Value> {
    match r {
        Ok(v) => Ok(v),
        Err(e) => {
            error(env.emit, req, super::code(&e), e);
            Ok(Value::Null)
        }
    }
}

fn by(cmd: &Value) -> String {
    cmd["by"].as_str().map(str::trim).filter(|b| !b.is_empty()).unwrap_or("user:local").to_string()
}

/// `env_plan`: detects and plans in the background → `env_plan`, then `env_gate`.
fn plan(env: &Env, cmd: &Value, req: &Value) -> Result<Value> {
    let dry_run = cmd["dry_run"].as_bool() == Some(true);
    let (root, emit, http, req) = (env.root.to_path_buf(), env.emit, env.http.clone(), req.clone());
    tokio::spawn(async move {
        let host = AppHost::new(&http);
        let record = crate::plan::recorder(&root);
        match nasaq_muassis::apply::plan_now(&root, &host, dry_run, &record).await {
            Ok(p) => {
                let shown =
                    (!dry_run).then(|| EnvStore::new(&root).current().ok().flatten()).flatten().unwrap_or(p.plan);
                emit(tagged(super::plan_value(&root, Some(&shown), dry_run), &req));
                if !dry_run {
                    match super::gate_value(&root) {
                        Ok(g) => emit(tagged(g, &req)),
                        Err(e) => error(emit, &req, "failed", format!("{e:#}")),
                    }
                }
            }
            Err(e) => error(emit, &req, super::code(&e), e),
        }
    });
    Ok(Value::Null)
}

/// Runs the stage `init` → `ok` with the run, the stage and `env_step` messages, then
/// `env_applied` (and `readiness` when it is done).
pub fn start_apply(env: &Env, cmd: &Value, req: &Value) -> Result<Value> {
    if env.running.swap(true, Ordering::SeqCst) {
        error(env.emit, req, "busy", "a stage is already running");
        return Ok(Value::Null);
    }
    let log = match crate::store::events(env.root) {
        Ok(l) => Arc::new(std::sync::Mutex::new(l)),
        Err(e) => {
            env.running.store(false, Ordering::SeqCst);
            return Err(e);
        }
    };
    let input = json!({ "diagnose": cmd["diagnose"].as_bool().unwrap_or(true) });
    let emit = env.emit;
    let sink: nasaq_muassis::stage::Sink = Arc::new(emit);
    let pipeline = crate::intake::pipeline(env.root, env.http, Arc::new(nasaq_intake::Later))
        .replace(Arc::new(super::stage(env.http, Some(sink))));
    let run = nasaq_pipeline::new_run_id();
    (env.emit)(tagged(json!({ "type": "ok", "run": run }), req));
    let (root, running, req) = (env.root.to_path_buf(), env.running.clone(), req.clone());
    tokio::spawn(async move {
        let result =
            pipeline.run(run.clone(), "init", input, &root, log, move |u: &StageUpdate| emit(u.message())).await;
        let outcome = match result {
            Ok((_, o)) => o,
            Err(e) => {
                emit(json!({ "type": "stage_finished", "run": run, "stage": "init", "outcome": "failed",
                             "artifacts": [], "error": e.to_string() }));
                StageOutcome::Failed { error: e.to_string() }
            }
        };
        let store = EnvStore::new(&root);
        let plan = store.current().ok().flatten();
        let cancelled = plan
            .as_ref()
            .and_then(|p| nasaq_muassis::gate::status(&root, p).ok())
            .is_some_and(|(s, _)| s == nasaq_muassis::gate::Status::Cancelled);
        let stopped = matches!(&outcome, StageOutcome::NeedsInput { questions }
            if questions.first().is_some_and(|q| q.text.starts_with(nasaq_muassis::stage::STOPPED)));
        let name = if cancelled {
            "cancelled"
        } else if stopped {
            "stopped"
        } else {
            outcome.name()
        };
        let done = matches!(outcome, StageOutcome::Done { .. });
        let ready = done && store.report(None).ok().flatten().is_some_and(|r| r.ready);
        let mut applied = json!({
            "type": "env_applied", "run": run, "plan": plan.as_ref().map(|p| p.id), "outcome": name,
            "steps": plan.as_ref().map(|p| super::steps_value(&root, p)).unwrap_or(json!([])), "ready": ready,
        });
        if let StageOutcome::Failed { error: e } = &outcome {
            applied["error"] = json!(e);
        }
        emit(tagged(applied, &req));
        if done {
            match super::readiness_value(&root, None) {
                Ok(r) => emit(tagged(r, &req)),
                Err(e) => error(emit, &req, "failed", format!("{e:#}")),
            }
        }
        running.store(false, Ordering::SeqCst);
    });
    Ok(Value::Null)
}

fn decide(env: &Env, cmd: &Value, req: &Value) -> Result<Value> {
    let Some(decision) = cmd["decision"].as_str().and_then(Decision::parse) else {
        return Err(anyhow!("`decision` must be approve, approve_with_edits, send_back or cancel"));
    };
    let remove: Vec<String> = cmd["edits"]["remove"]
        .as_array()
        .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
        .unwrap_or_default();
    let by = by(cmd);
    let record = crate::plan::recorder(env.root);
    let d = Decide {
        decision,
        comment: cmd["comment"].as_str(),
        remove,
        by: &by,
        plan: cmd["plan"].as_u64().map(|p| p as u32),
    };
    let auto = nasaq_muassis::apply::auto_approve(env.root);
    if let Err(e) = nasaq_muassis::gate::decide(env.root, d, auto, &record) {
        return reply(env, req, Err(e));
    }
    super::gate_value(env.root)
}

fn set_isolation(env: &Env, cmd: &Value, req: &Value) -> Result<Value> {
    let tier =
        cmd["tier"].as_str().and_then(Isolation::parse).ok_or_else(|| anyhow!("`tier` must be host or container"))?;
    let record = crate::plan::recorder(env.root);
    let r = nasaq_muassis::isolation::set(env.root, tier, cmd["confirm"].as_bool() == Some(true), &by(cmd), &record)
        .map(|from| json!({ "type": "ok", "from": nasaq_muassis::isolation::name(from), "to": nasaq_muassis::isolation::name(tier) }));
    reply(env, req, r)
}

fn spawn_value<F>(env: &Env, req: &Value, f: F) -> Result<Value>
where
    F: FnOnce(std::path::PathBuf, reqwest::Client) -> futures_util::future::BoxFuture<'static, Result<Value>>
        + Send
        + 'static,
{
    let (root, emit, http, req) = (env.root.to_path_buf(), env.emit, env.http.clone(), req.clone());
    tokio::spawn(async move {
        match f(root, http).await {
            Ok(v) => emit(tagged(v, &req)),
            Err(e) => error(emit, &req, "failed", format!("{e:#}")),
        }
    });
    Ok(Value::Null)
}

/// The environment commands; `None` when `cmd` isn't one of them. `Ok(Value::Null)`: already replied.
pub fn handle(env: &Env, cmd: &Value) -> Option<Result<Value>> {
    let root = env.root;
    let req = &cmd["req"];
    let step = || cmd["step"].as_str().map(String::from).ok_or_else(|| anyhow!("`step` is required"));
    Some(match cmd["cmd"].as_str()? {
        "env_detect" => {
            spawn_value(env, req, |root, http| Box::pin(async move { super::detection_value(&root, &http).await }))
        }
        "env_plan" => plan(env, cmd, req),
        "get_env_plan" => {
            let store = EnvStore::new(root);
            let p = match cmd["id"].as_u64() {
                Some(id) => store.plan(id as u32).map(Some),
                None => store.current(),
            };
            reply(env, req, p.map(|p| super::plan_value(root, p.as_ref(), false)))
        }
        "get_env_gate" => super::gate_value(root),
        "decide_env_gate" => decide(env, cmd, req),
        "env_apply" => start_apply(env, cmd, req),
        "env_stop" => {
            let running = env.running.load(Ordering::SeqCst);
            let r = EnvStore::new(root).request_stop().map(|()| json!({ "type": "ok", "stopping": running }));
            reply(env, req, r)
        }
        "retry_env_step" => step().and_then(|s| match nasaq_muassis::apply::reset(root, &s) {
            Ok(_) => start_apply(env, cmd, req),
            Err(e) => reply(env, req, Err(e)),
        }),
        "skip_env_step" => step().and_then(|s| {
            let record = crate::plan::recorder(root);
            let r = nasaq_muassis::apply::skip(root, &s, cmd["reason"].as_str().unwrap_or(""), &by(cmd), &record)
                .map(|p| super::plan_value(root, Some(&p), false));
            reply(env, req, r)
        }),
        "get_readiness" => super::readiness_value(root, cmd["n"].as_u64().map(|n| n as u32)),
        "get_env" => super::files_value(root),
        "set_isolation" => set_isolation(env, cmd, req),
        "env_drift" => {
            spawn_value(env, req, |root, http| Box::pin(async move { super::drift_value(&root, &http).await }))
        }
        _ => return None,
    })
}
