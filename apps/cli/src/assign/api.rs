//! The engine protocol's assignment commands (docs/plan/engine-protocol.md, "Assignment"). They
//! work at any time; only an assigner run (`assign_plan` without `dry_run`) takes the
//! one-stage-at-a-time slot.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Result, anyhow};
use nasaq_assign::edit::{self, Decide, GateEdits};
use nasaq_assign::{AssignError, CauseKind};
use nasaq_domain::Value;
use nasaq_domain::stage::StageOutcome;
use nasaq_mimar::Decision;
use nasaq_pipeline::StageUpdate;
use serde_json::json;

use super::AppEnv;
use crate::project_api::Emit;

/// What the assignment commands need from the engine.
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

/// The protocol error code for an assigner error.
pub fn code(e: &AssignError) -> &'static str {
    match e {
        AssignError::Conflict { .. } => "conflict",
        AssignError::NotAllowed(_) => "not_allowed",
        _ => "failed",
    }
}

/// Replies with `v`, or with the error and its code.
fn reply(env: &Env, req: &Value, r: std::result::Result<Value, AssignError>) -> Result<Value> {
    match r {
        Ok(v) => Ok(v),
        Err(e) => {
            error(env.emit, req, code(&e), e);
            Ok(Value::Null)
        }
    }
}

fn by(cmd: &Value) -> String {
    cmd["by"].as_str().map(str::trim).filter(|b| !b.is_empty()).unwrap_or("user:local").to_string()
}

fn base_rev(cmd: &Value) -> Option<u32> {
    cmd["base_rev"].as_u64().map(|r| r as u32)
}

/// Sends the planner back to work on the plan's request with `feedback`.
fn replan(env: &Env, feedback: &str, req: &Value) -> Result<Value> {
    let request = nasaq_mimar::PlanStore::new(env.root)
        .live()?
        .map(|p| p.meta.request)
        .ok_or_else(|| anyhow!("no live plan to send back"))?;
    let penv = crate::plan::api::Env { root: env.root, emit: env.emit, http: env.http, running: env.running };
    crate::plan::api::start_plan(&penv, json!({ "request": request, "feedback": feedback }), req)
}

/// Starts the assigner: `ok` with the run, the stage messages, then `assignment` + `assign_gate`
/// (and, after a send-back with `replan`, the planner's messages).
pub fn start_assign(env: &Env, cmd: &Value, req: &Value) -> Result<Value> {
    if cmd["dry_run"].as_bool() == Some(true) {
        return match nasaq_assign::stage::dry_run(env.root, &AppEnv) {
            Ok(plus) => super::assignment_value(env.root, Some(plus), true, None),
            Err(e) => reply(env, req, Err(e)),
        };
    }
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
    let input = json!({ "review": cmd["review"].as_bool().unwrap_or(true) });
    let replan_after = cmd["replan"].as_bool() != Some(false);
    let pipeline = crate::intake::pipeline(env.root, env.http, Arc::new(nasaq_intake::Later));
    let run = nasaq_pipeline::new_run_id();
    (env.emit)(tagged(json!({ "type": "ok", "run": run }), req));
    let (root, emit, running, http, req) =
        (env.root.to_path_buf(), env.emit, env.running.clone(), env.http.clone(), req.clone());
    tokio::spawn(async move {
        let result =
            pipeline.run(run.clone(), "assign", input, &root, log, move |u: &StageUpdate| emit(u.message())).await;
        let outcome = match result {
            Ok((_, o)) => Some(o),
            Err(e) => {
                emit(json!({ "type": "stage_finished", "run": run, "stage": "assign", "outcome": "failed",
                             "artifacts": [], "error": e.to_string() }));
                error(emit, &req, "failed", e);
                None
            }
        };
        match &outcome {
            Some(StageOutcome::Failed { error: e }) => error(emit, &req, "failed", e),
            Some(_) => {
                for m in [super::assignment_message(&root, None, None), super::gate_message(&root)] {
                    match m {
                        Ok(m) => emit(tagged(m, &req)),
                        Err(e) => error(emit, &req, "failed", format!("{e:#}")),
                    }
                }
            }
            None => {}
        }
        running.store(false, Ordering::SeqCst);
        if let Some(StageOutcome::SendBack { reason, .. }) = outcome
            && replan_after
        {
            let env = Env { root: &root, emit, http: &http, running: &running };
            if let Err(e) = replan(&env, &reason, &req) {
                error(emit, &req, "failed", format!("{e:#}"));
            }
        }
    });
    Ok(Value::Null)
}

/// Runs an edit (with the review of the bricks it assigns when `review`) → `assign_edited`.
fn run_edit(env: &Env, e: edit::Edit, review: bool, req: &Value) -> Result<Value> {
    let record = crate::plan::recorder(env.root);
    if !review {
        let r = edit::apply(env.root, &AppEnv, &e, &record).map(|x| super::edited_message(&x));
        return reply(env, req, r);
    }
    let (root, emit, http, req) = (env.root.to_path_buf(), env.emit, env.http.clone(), req.clone());
    tokio::spawn(async move {
        let reviewer = super::reviewer(&http);
        let record = crate::plan::recorder(&root);
        match nasaq_assign::stage::apply_reviewed(&root, &AppEnv, Some(reviewer.as_ref()), &e, &record).await {
            Ok(x) => emit(tagged(super::edited_message(&x), &req)),
            Err(err) => error(emit, &req, code(&err), err),
        }
    });
    Ok(Value::Null)
}

fn brick(cmd: &Value) -> Result<String> {
    cmd["brick"].as_str().map(String::from).ok_or_else(|| anyhow!("`brick` is required"))
}

fn option(env: &Env, cmd: &Value, req: &Value) -> Result<Value> {
    let id = cmd["option"].as_str().ok_or_else(|| anyhow!("`option` is required (O1, O2…)"))?;
    let current = match nasaq_assign::AssignStore::new(env.root).current() {
        Ok(Some(c)) => c,
        Ok(None) => return reply(env, req, Err(AssignError::NothingAssigned)),
        Err(e) => return reply(env, req, Err(e)),
    };
    match edit::option_edit(&current, id, CauseKind::Option, &by(cmd), base_rev(cmd)) {
        Ok(e) => run_edit(env, e, false, req),
        Err(e) => reply(env, req, Err(e)),
    }
}

fn pins_of(v: &Value) -> BTreeMap<String, Option<String>> {
    v.as_object()
        .map(|o| o.iter().map(|(k, v)| (k.clone(), v.as_str().map(String::from))).collect())
        .unwrap_or_default()
}

fn decide(env: &Env, cmd: &Value) -> Result<Value> {
    let req = &cmd["req"];
    let Some(decision) = cmd["decision"].as_str().and_then(Decision::parse) else {
        return Err(anyhow!("`decision` must be approve, approve_with_edits, send_back or cancel"));
    };
    let edits = match &cmd["edits"] {
        Value::Null => None,
        v => Some(GateEdits { option: v["option"].as_str().map(String::from), pins: pins_of(&v["pins"]) }),
    };
    let by = by(cmd);
    let record = crate::plan::recorder(env.root);
    let d = Decide { decision, comment: cmd["comment"].as_str(), edits, by: &by };
    if let Err(e) = edit::decide(env.root, &AppEnv, d, &record) {
        return reply(env, req, Err(e));
    }
    (env.emit)(tagged(super::gate_message(env.root)?, req));
    if decision == Decision::SendBack && cmd["replan"].as_bool() != Some(false) {
        replan(env, cmd["comment"].as_str().unwrap_or(""), req)?;
    }
    Ok(Value::Null)
}

/// The assignment commands; `None` when `cmd` isn't one of them. `Ok(Value::Null)`: already replied.
pub fn handle(env: &Env, cmd: &Value) -> Option<Result<Value>> {
    let root = env.root;
    let req = &cmd["req"];
    let rev = cmd["rev"].as_u64().map(|r| r as u32);
    Some(match cmd["cmd"].as_str()? {
        "assign_plan" => start_assign(env, cmd, req),
        "get_assignment" => match cmd["brick"].as_str() {
            Some(b) => super::brick_message(root, rev, b),
            None => super::assignment_message(root, rev, cmd["format"].as_str()),
        },
        "list_assign_revisions" => super::revisions_message(root),
        "diff_assignment" => match (cmd["from"].as_u64(), cmd["to"].as_u64()) {
            (Some(a), Some(b)) => super::diff_message(root, a as u32, b as u32),
            _ => Err(anyhow!("`from` and `to` are assignment revision numbers")),
        },
        "pin_assign_model" => brick(cmd).and_then(|b| {
            let binding = cmd["binding"].as_str().ok_or_else(|| anyhow!("`binding` is required"))?;
            run_edit(env, edit::pin_edit(&b, Some(binding), &by(cmd), base_rev(cmd)), false, req)
        }),
        "unpin_assign_model" => {
            brick(cmd).and_then(|b| run_edit(env, edit::pin_edit(&b, None, &by(cmd), base_rev(cmd)), false, req))
        }
        "reassign_brick" => brick(cmd).and_then(|b| {
            let review = cmd["review"].as_bool().unwrap_or(false);
            run_edit(env, edit::reassign_edit(&b, &by(cmd), base_rev(cmd)), review, req)
        }),
        "choose_assign_option" => option(env, cmd, req),
        "list_assign_stale" => reply(env, req, edit::stale_list(root, &AppEnv).map(|l| super::stale_value(&l))),
        "get_assign_gate" => super::gate_message(root),
        "decide_assign_gate" => decide(env, cmd),
        _ => return None,
    })
}
