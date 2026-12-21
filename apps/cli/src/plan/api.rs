//! The engine protocol's planning commands (docs/plan/engine-protocol.md, "Planning"). They work
//! at any time; a planner run or an AI proposal shares the one-stage-at-a-time slot with
//! `run_stage` and `submit_task`.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Result, anyhow};
use nasaq_domain::Value;
use nasaq_domain::stage::StageOutcome;
use nasaq_mimar::{Cause, CauseKind, Check, Decision, MimarError, Patch, PlanStore, ProposalStatus, RevState};
use nasaq_pipeline::StageUpdate;
use nasaq_planner::PlannerError;
use nasaq_planner::questions::{self, Skip};
use serde_json::json;

use crate::project_api::Emit;

/// What the planning commands need from the engine.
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

/// The protocol error code for a planner error.
fn code(e: &PlannerError) -> &'static str {
    match e {
        PlannerError::Mimar(MimarError::Conflict { .. }) => "conflict",
        PlannerError::NotAllowed(_) => "not_allowed",
        _ => "failed",
    }
}

/// Replies with `v`, or with the error and its code.
fn reply(env: &Env, req: &Value, r: std::result::Result<Value, PlannerError>) -> Result<Value> {
    match r {
        Ok(v) => Ok(v),
        Err(e) => {
            error(env.emit, req, code(&e), e);
            Ok(Value::Null)
        }
    }
}

/// Takes the stage slot, or says `busy`.
fn take_slot(env: &Env, req: &Value) -> bool {
    if env.running.swap(true, Ordering::SeqCst) {
        error(env.emit, req, "busy", "a stage is already running");
        return false;
    }
    true
}

/// Starts the planner on `input` (`request`, `mode?`, `clarification?`, `feedback?`): `ok` with
/// the run, the stage messages, then `plan_questions`, or `plan` + `plan_gate`, or `error`.
pub fn start_plan(env: &Env, input: Value, req: &Value) -> Result<Value> {
    let Some(request) = input["request"].as_str().map(nasaq_intake::store::normalize_request_id) else {
        return Err(anyhow!("`request` is required"));
    };
    if !take_slot(env, req) {
        return Ok(Value::Null);
    }
    let log = match crate::store::events(env.root) {
        Ok(l) => Arc::new(std::sync::Mutex::new(l)),
        Err(e) => {
            env.running.store(false, Ordering::SeqCst);
            return Err(e);
        }
    };
    let pipeline = crate::intake::pipeline(env.root, env.http, Arc::new(nasaq_intake::Later));
    let run = nasaq_pipeline::new_run_id();
    (env.emit)(tagged(json!({ "type": "ok", "run": run }), req));
    let (root, emit, running, req) = (env.root.to_path_buf(), env.emit, env.running.clone(), req.clone());
    tokio::spawn(async move {
        let (r2, req2, request2) = (root.clone(), req.clone(), request.clone());
        let on_update = move |u: &StageUpdate| {
            // The questions come before the stage says it needs input.
            if let StageUpdate::Finished { outcome: StageOutcome::NeedsInput { .. }, .. } = u
                && let Ok(Some(q)) = super::questions_message(&r2, &request2)
            {
                emit(tagged(q, &req2));
            }
            emit(u.message());
        };
        match pipeline.run(run.clone(), "plan", input, &root, log, on_update).await {
            Ok((_, StageOutcome::Done { .. })) => {
                let latest = PlanStore::new(&root).latest().ok().flatten().map(|p| p.meta.rev);
                match super::plan_message(&root, latest, None) {
                    Ok(m) => emit(tagged(m, &req)),
                    Err(e) => error(emit, &req, "failed", format!("{e:#}")),
                }
                match super::gate_message(&root, Some(&request)) {
                    Ok(m) => emit(tagged(m, &req)),
                    Err(e) => error(emit, &req, "failed", format!("{e:#}")),
                }
            }
            Ok((_, StageOutcome::Failed { error: e })) => error(emit, &req, "failed", e),
            Ok(_) => {}
            Err(e) => {
                emit(json!({ "type": "stage_finished", "run": run, "stage": "plan", "outcome": "failed",
                             "artifacts": [], "error": e.to_string() }));
                error(emit, &req, "failed", e);
            }
        }
        running.store(false, Ordering::SeqCst);
    });
    Ok(Value::Null)
}

fn plan_input(cmd: &Value) -> Value {
    let mut input = json!({ "request": cmd["request"] });
    for k in ["mode", "clarification", "feedback"] {
        if let Some(v) = cmd[k].as_str() {
            input[k] = json!(v);
        }
    }
    input
}

fn answer(env: &Env, cmd: &Value) -> Result<Value> {
    let req = &cmd["req"];
    let request = nasaq_intake::store::normalize_request_id(cmd["request"].as_str().unwrap_or(""));
    let answers: BTreeMap<String, String> = cmd["answers"]
        .as_object()
        .map(|o| o.iter().filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string()))).collect())
        .unwrap_or_default();
    let skip = match &cmd["skip"] {
        Value::Bool(true) => Skip::All,
        Value::Array(a) => Skip::These(a.iter().filter_map(|x| x.as_str().map(String::from)).collect()),
        _ => Skip::These(Vec::new()),
    };
    match questions::answer(env.root, &request, &answers, &skip) {
        Ok(q) => super::recorder(env.root)(nasaq_planner::answered_event(&q)),
        Err(e) => {
            error(env.emit, req, code(&e), e);
            return Ok(Value::Null);
        }
    }
    start_plan(env, json!({ "request": request }), req)
}

fn by(cmd: &Value) -> String {
    cmd["by"].as_str().map(str::trim).filter(|b| !b.is_empty()).unwrap_or("user:local").to_string()
}

fn patch_of(v: &Value) -> std::result::Result<Patch, PlannerError> {
    serde_json::from_value(v.clone()).map_err(|e| PlannerError::Input(format!("not a patch: {e}")))
}

/// Applies a patch from a person → `plan_edited`.
pub fn edit(root: &Path, patch: &Patch, by: &str) -> std::result::Result<Value, PlannerError> {
    let store = PlanStore::new(root);
    let live = store.live()?.ok_or(MimarError::NoPlan)?;
    let summary = if patch.summary.is_empty() { "Manual edit".to_string() } else { patch.summary.clone() };
    let cause = Cause { kind: CauseKind::Edit, by: by.to_string(), summary, proposal: None };
    let (saved, diff) = store.apply_patch(patch, cause, super::mode_of(root, &live).as_ref())?;
    let record = super::recorder(root);
    for ev in nasaq_planner::revision_events(Some(&live), &saved.plan) {
        record(ev);
    }
    let live_rev = store.live()?.map(|p| p.meta.rev);
    Ok(super::edited_message(&saved, live_rev, &diff))
}

fn validate_plan(root: &Path, cmd: &Value) -> std::result::Result<Value, PlannerError> {
    let store = PlanStore::new(root);
    if !cmd["plan"].is_null() {
        let history: Vec<_> = store.revisions()?.into_iter().filter(|p| p.meta.state == RevState::Valid).collect();
        let live = store.live()?;
        let mode = nasaq_mimar::modes::load(root).ok().and_then(|all| {
            cmd["plan"]["meta"]["mode"].as_str().and_then(|m| nasaq_mimar::modes::find(&all, m).cloned())
        });
        let (_, report) = nasaq_mimar::validate::validate_value(
            &cmd["plan"],
            Check { history: &history, previous: live.as_ref(), mode: mode.as_ref() },
        );
        return Ok(json!({ "type": "plan_validation", "rev": null, "validation": super::validation(&report) }));
    }
    let plan = match cmd["rev"].as_u64() {
        Some(r) => store.revision(r as u32)?,
        None => {
            super::pick(&store, None).map_err(|e| PlannerError::Input(format!("{e:#}")))?.ok_or(MimarError::NoPlan)?
        }
    };
    let report = store.report(&plan, super::mode_of(root, &plan).as_ref())?;
    Ok(json!({ "type": "plan_validation", "rev": plan.meta.rev, "validation": super::validation(&report) }))
}

fn propose(env: &Env, cmd: &Value) -> Result<Value> {
    let req = cmd["req"].clone();
    let instruction = cmd["instruction"].as_str().unwrap_or("").to_string();
    let nodes: Vec<String> = cmd["nodes"]
        .as_array()
        .map(|a| a.iter().filter_map(|n| n.as_str().map(String::from)).collect())
        .unwrap_or_default();
    if instruction.trim().is_empty() {
        return Err(anyhow!("`instruction` is required"));
    }
    if !take_slot(env, &req) {
        return Ok(Value::Null);
    }
    (env.emit)(tagged(json!({ "type": "ok" }), &req));
    let (root, emit, running, http) = (env.root.to_path_buf(), env.emit, env.running.clone(), env.http.clone());
    tokio::spawn(async move {
        let model = super::RoleModel::new(&http);
        let record = super::recorder(&root);
        match nasaq_planner::propose::propose(&root, &model, &instruction, &nodes, &record).await {
            Ok(p) => emit(tagged(json!({ "type": "plan_proposal", "proposal": p }), &req)),
            Err(e) => error(emit, &req, code(&e), e),
        }
        running.store(false, Ordering::SeqCst);
    });
    Ok(Value::Null)
}

fn proposals(root: &Path, status: Option<&str>) -> std::result::Result<Value, PlannerError> {
    let items: Vec<_> =
        PlanStore::new(root).proposals()?.into_iter().filter(|p| status.is_none_or(|s| p.status.name() == s)).collect();
    Ok(json!({ "type": "plan_proposals", "items": items }))
}

fn accept(root: &Path, id: &str, by: &str) -> std::result::Result<Value, PlannerError> {
    let record = super::recorder(root);
    let (saved, diff, _) = nasaq_planner::propose::accept(root, id, by, &record)?;
    let live_rev = PlanStore::new(root).live()?.map(|p| p.meta.rev);
    Ok(super::edited_message(&saved, live_rev, &diff))
}

fn decide(env: &Env, cmd: &Value) -> Result<Value> {
    let req = &cmd["req"];
    let Some(decision) = cmd["decision"].as_str().and_then(Decision::parse) else {
        return Err(anyhow!("`decision` must be approve, approve_with_edits, send_back or cancel"));
    };
    let patch = match &cmd["patch"] {
        Value::Null => None,
        v => match patch_of(v) {
            Ok(p) => Some(p),
            Err(e) => return reply(env, req, Err(e)),
        },
    };
    let by = by(cmd);
    let d = nasaq_planner::gate::Decide {
        decision,
        request: cmd["request"].as_str(),
        comment: cmd["comment"].as_str(),
        patch,
        by: &by,
    };
    let record = super::recorder(env.root);
    let view = match nasaq_planner::gate::decide(env.root, d, &record) {
        Ok(v) => v,
        Err(e) => return reply(env, req, Err(e)),
    };
    let request = view.request.clone();
    let mut msg = serde_json::to_value(&view)?;
    msg["type"] = json!("plan_gate");
    (env.emit)(tagged(msg, req));
    if decision == Decision::SendBack && cmd["replan"].as_bool() != Some(false) {
        let feedback = cmd["comment"].as_str().unwrap_or("");
        start_plan(env, json!({ "request": request, "feedback": feedback }), req)?;
    }
    Ok(Value::Null)
}

/// The planning commands; `None` when `cmd` isn't one of them. `Ok(Value::Null)`: already replied.
pub fn handle(env: &Env, cmd: &Value) -> Option<Result<Value>> {
    let root = env.root;
    let req = &cmd["req"];
    let rev = cmd["rev"].as_u64().map(|r| r as u32);
    Some(match cmd["cmd"].as_str()? {
        "plan_request" => start_plan(env, plan_input(cmd), req),
        "answer_plan_questions" => answer(env, cmd),
        "get_plan" => super::plan_message(root, rev, cmd["format"].as_str()),
        "validate_plan" => reply(env, req, validate_plan(root, cmd)),
        "list_plan_revisions" => super::revisions_message(root),
        "diff_plan" => match (cmd["from"].as_u64(), cmd["to"].as_u64()) {
            (Some(a), Some(b)) => super::diff_message(root, a as u32, b as u32),
            _ => Err(anyhow!("`from` and `to` are revision numbers")),
        },
        "edit_plan" => {
            let r = patch_of(&cmd["patch"]).and_then(|p| edit(root, &p, &by(cmd)));
            reply(env, req, r)
        }
        "propose_plan_edit" => propose(env, cmd),
        "list_plan_proposals" => reply(env, req, proposals(root, cmd["status"].as_str())),
        "accept_plan_proposal" => reply(env, req, accept(root, cmd["id"].as_str().unwrap_or(""), &by(cmd))),
        "reject_plan_proposal" => {
            let record = super::recorder(root);
            let r = nasaq_planner::propose::reject(
                root,
                cmd["id"].as_str().unwrap_or(""),
                cmd["comment"].as_str(),
                &by(cmd),
                &record,
            )
            .map(|p| json!({ "type": "ok", "id": p.id, "status": ProposalStatus::Rejected.name() }));
            reply(env, req, r)
        }
        "get_plan_gate" => super::gate_message(root, cmd["request"].as_str()),
        "decide_plan_gate" => decide(env, cmd),
        "list_planning_modes" => super::modes_message(root),
        _ => return None,
    })
}
