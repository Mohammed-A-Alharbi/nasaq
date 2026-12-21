//! The engine protocol's existing-project commands (docs/plan/engine-protocol.md, "Existing
//! projects"): `reconcile`, `classify_task`, `get_impact`, `run_flow`, `adopt_discover`,
//! `get_adopt_proposal`, `decide_adopt`, `timeline`, `timeline_at`, `compare_revisions` and
//! `plan_facets`. They work at any time; `run_flow` and an approved `decide_adopt` take the
//! one-stage-at-a-time slot.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::Result;
use nasaq_domain::Value;
use nasaq_existing::ExistingError;
use nasaq_existing::adopt::{self, AdoptOutcome, Decide};
use nasaq_existing::history;
use serde_json::json;

use super::{AppRunner, Start};
use crate::project_api::Emit;

/// What the commands need from the engine.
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

fn code(e: &ExistingError) -> &'static str {
    match e {
        ExistingError::NotAllowed(_) => "not_allowed",
        ExistingError::Conflict(_) => "conflict",
        _ => "failed",
    }
}

fn by(cmd: &Value) -> String {
    cmd["by"].as_str().map(str::trim).filter(|b| !b.is_empty()).unwrap_or("user:local").to_string()
}

fn runner(env: &Env) -> AppRunner {
    let emit = env.emit;
    AppRunner::new(
        env.root,
        env.http,
        Arc::new(crate::intake::api::ServeGate(emit)),
        Some(Arc::new(emit)),
        Arc::new(move |u| emit(u.message())),
    )
}

/// Takes the slot, or replies `busy`.
fn take(env: &Env, req: &Value) -> bool {
    if env.running.swap(true, Ordering::SeqCst) {
        error(env.emit, req, "busy", "a stage is already running");
        return false;
    }
    true
}

/// `run_flow` → `ok` with `run`, the stages' messages, `flow_step` after each, then `flow`.
fn run_flow(env: &Env, cmd: &Value, req: &Value) -> Result<Value> {
    let start = match (cmd["request"].as_str(), cmd["text"].as_str()) {
        (Some(r), _) => Start::Request(r.to_string()),
        (None, Some(t)) if !t.trim().is_empty() => Start::Text(cmd.clone()),
        _ => {
            error(env.emit, req, "failed", "`run_flow` needs `request` or `text`");
            return Ok(Value::Null);
        }
    };
    if !take(env, req) {
        return Ok(Value::Null);
    }
    let opts = nasaq_existing::flow::Options {
        review: cmd["review"].as_bool().unwrap_or(false),
        diagnose: cmd["diagnose"].as_bool().unwrap_or(true),
    };
    let run = super::flow_id();
    (env.emit)(tagged(json!({ "type": "ok", "run": run }), req));
    let runner = runner(env);
    let (root, emit, running, req) = (env.root.to_path_buf(), env.emit, env.running.clone(), req.clone());
    tokio::spawn(async move {
        let r = super::run_flow(&root, &runner, &run, start, opts, &|request, s| {
            // The gate after the stage, as its own command would show it (the tree diff at G1,
            // the added cost at G2, the environment diff at G3).
            if s.outcome != "skipped" {
                let gate = match s.stage.as_str() {
                    "plan" => crate::plan::gate_message(&root, Some(request)).ok(),
                    "assign" => crate::assign::gate_message(&root).ok(),
                    "init" => crate::muassis::gate_value(&root).ok(),
                    _ => None,
                };
                if let Some(g) = gate {
                    emit(g);
                }
            }
            emit(json!({ "type": "flow_step", "run": run, "request": request, "step": s }));
        })
        .await;
        match r {
            Ok(f) => emit(tagged(json!({ "type": "flow", "flow": f }), &req)),
            Err(e) => error(emit, &req, "failed", format!("{e:#}")),
        }
        running.store(false, Ordering::SeqCst);
    });
    Ok(Value::Null)
}

/// `adopt_discover` → `ok`, then `adopt_proposal`.
fn discover(env: &Env, cmd: &Value, req: &Value) -> Result<Value> {
    if adopt::is_project(env.root) {
        error(env.emit, req, "failed", "this folder is a NASAQ project already; there is nothing to adopt");
        return Ok(Value::Null);
    }
    let store = super::adopt_store(env.root)?;
    if cmd["refresh"].as_bool() != Some(true)
        && let Some(p) = store.load()?.filter(|p| p.status == "proposed")
    {
        return Ok(json!({ "type": "adopt_proposal", "proposal": p }));
    }
    (env.emit)(tagged(json!({ "type": "ok" }), req));
    let (root, emit, http, req, who) = (env.root.to_path_buf(), env.emit, env.http.clone(), req.clone(), by(cmd));
    tokio::spawn(async move {
        let host = crate::muassis::AppHost::new(&http);
        let key = crate::store::project_key(&root);
        // The event log lives in NASAQ's data folder, never in the repository.
        let log = crate::plan::recorder(&root);
        match adopt::discover(&root, &store, &key, &host, &who, &log).await {
            Ok(p) => emit(tagged(json!({ "type": "adopt_proposal", "proposal": p }), &req)),
            Err(e) => error(emit, &req, code(&e), e),
        }
    });
    Ok(Value::Null)
}

/// `decide_adopt` → `ok`; after an approval, `adopted` once the environment and baseline are done.
fn decide(env: &Env, cmd: &Value, req: &Value) -> Result<Value> {
    let decision = cmd["decision"].as_str().unwrap_or("").to_string();
    let store = super::adopt_store(env.root)?;
    let approving = decision != "cancel";
    if approving && !take(env, req) {
        return Ok(Value::Null);
    }
    let log = crate::plan::recorder(env.root);
    let who = by(cmd);
    let d =
        Decide { decision: &decision, nasaq_md: cmd["nasaq_md"].as_str(), comment: cmd["comment"].as_str(), by: &who };
    let done = match adopt::approve(env.root, &store, d, &super::register, &log) {
        Ok(AdoptOutcome::Cancelled) => return Ok(json!({ "type": "ok", "decision": "cancel" })),
        Ok(AdoptOutcome::Adopted(a)) => a,
        Err(e) => {
            env.running.store(false, Ordering::SeqCst);
            error(env.emit, req, code(&e), e);
            return Ok(Value::Null);
        }
    };
    (env.emit)(tagged(json!({ "type": "ok", "decision": decision, "request": done.request }), req));
    let (root, emit, http, running, req) =
        (env.root.to_path_buf(), env.emit, env.http.clone(), env.running.clone(), req.clone());
    tokio::spawn(async move {
        let after = super::after_adoption(&root, &http, &done.written).await;
        let gate = nasaq_planner::gate::view(&root, &done.request).ok();
        emit(tagged(
            json!({ "type": "adopted", "request": done.request, "plan_rev": done.plan_rev, "written": done.written,
                    "gate": gate, "env": after["env"], "baseline": after["baseline"],
                    "baseline_error": after["baseline_error"] }),
            &req,
        ));
        running.store(false, Ordering::SeqCst);
    });
    Ok(Value::Null)
}

fn reply(env: &Env, req: &Value, r: std::result::Result<Value, ExistingError>) -> Result<Value> {
    match r {
        Ok(v) => Ok(v),
        Err(e) => {
            error(env.emit, req, code(&e), e);
            Ok(Value::Null)
        }
    }
}

fn spawn_value(
    env: &Env,
    req: &Value,
    f: impl FnOnce(std::path::PathBuf, reqwest::Client) -> futures_util::future::BoxFuture<'static, Result<Value>>
    + Send
    + 'static,
) -> Result<Value> {
    let (root, emit, http, req) = (env.root.to_path_buf(), env.emit, env.http.clone(), req.clone());
    tokio::spawn(async move {
        match f(root, http).await {
            Ok(v) => emit(tagged(v, &req)),
            Err(e) => error(emit, &req, "failed", format!("{e:#}")),
        }
    });
    Ok(Value::Null)
}

/// The existing-project commands; `None` when `cmd` isn't one of them. `Ok(Value::Null)`: already
/// replied.
pub fn handle(env: &Env, cmd: &Value) -> Option<Result<Value>> {
    let root = env.root;
    let req = &cmd["req"];
    Some(match cmd["cmd"].as_str()? {
        "reconcile" => {
            let codemap = cmd["codemap"].as_bool() == Some(true);
            spawn_value(env, req, move |root, http| {
                Box::pin(async move { super::reconcile_value(&root, &http, codemap).await })
            })
        }
        "classify_task" => {
            let text = cmd["text"].as_str().unwrap_or("").to_string();
            if text.trim().is_empty() {
                error(env.emit, req, "failed", "`classify_task` needs `text`");
                return Some(Ok(Value::Null));
            }
            spawn_value(env, req, move |root, http| {
                Box::pin(async move { super::classify_value(&root, &http, &text).await })
            })
        }
        "get_impact" => match cmd["request"].as_str() {
            Some(r) => super::impact_value(root, r),
            None => Err(anyhow::anyhow!("`get_impact` needs `request`")),
        },
        "run_flow" => run_flow(env, cmd, req),
        "adopt_discover" => discover(env, cmd, req),
        "get_adopt_proposal" => {
            super::adopt_store(root).and_then(|s| Ok(json!({ "type": "adopt_proposal", "proposal": s.load()? })))
        }
        "decide_adopt" => decide(env, cmd, req),
        "timeline" => {
            let f = history::Filter {
                kinds: cmd["kinds"]
                    .as_array()
                    .map(|a| a.iter().filter_map(|k| k.as_str().map(String::from)).collect())
                    .unwrap_or_default(),
                request: cmd["request"].as_str().map(nasaq_intake::store::normalize_request_id),
                since: cmd["since"].as_u64(),
                until: cmd["until"].as_u64(),
            };
            reply(
                env,
                req,
                history::timeline(root, &f)
                    .map(|t| json!({ "type": "timeline", "items": t.items, "first": t.first, "last": t.last })),
            )
        }
        "timeline_at" => match cmd["at"].as_u64() {
            Some(at) => reply(
                env,
                req,
                history::at(root, at).map(|mut v| {
                    v["type"] = json!("timeline_state");
                    v
                }),
            ),
            None => Err(anyhow::anyhow!("`timeline_at` needs `at` (unix seconds)")),
        },
        "compare_revisions" => {
            let (kind, from, to) = (cmd["kind"].as_str().unwrap_or("plan"), cmd["from"].as_u64(), cmd["to"].as_u64());
            let (Some(from), Some(to)) = (from, to) else {
                return Some(Err(anyhow::anyhow!("`compare_revisions` needs `from` and `to`")));
            };
            reply(
                env,
                req,
                history::compare(root, kind, from as u32, to as u32)
                    .map(|d| json!({ "type": "revision_compare", "kind": kind, "from": from, "to": to, "diff": d })),
            )
        }
        "plan_facets" => reply(
            env,
            req,
            history::facets(root, cmd["rev"].as_u64().map(|r| r as u32)).map(|mut v| {
                v["type"] = json!("plan_facets");
                v
            }),
        ),
        _ => return None,
    })
}
