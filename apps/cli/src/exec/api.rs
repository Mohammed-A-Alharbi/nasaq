//! The engine protocol's execution commands (docs/plan/engine-protocol.md, "Execution"):
//! `run_start`, `get_run`, `run_status`, `list_runs`, `run_stop`, `get_brick_run`,
//! `decide_brick_gate`, `send_back_brick`, `retry_brick`, `skip_brick`, `approve_build_step`,
//! `get_evidence` and `list_review_queue`. Reads work at any time; what builds takes the
//! execution slot (one brick at a time per engine).

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use anyhow::Result;
use nasaq_agent_runtime::Approval;
use nasaq_banna::run::GateKind;
use nasaq_banna::{Decide, Exec, ExecError, StartOptions};
use nasaq_domain::Value;
use serde_json::json;

use super::{AppExec, Slot};
use crate::project_api::Emit;

/// What the commands need from the engine.
pub struct Env<'a> {
    pub root: &'a Path,
    pub emit: Emit,
    pub http: &'a reqwest::Client,
    pub slot: &'a Arc<Slot>,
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

fn exec_error(emit: Emit, req: &Value, e: &ExecError) {
    error(emit, req, e.code(), e);
}

fn by(cmd: &Value) -> String {
    cmd["by"].as_str().map(str::trim).filter(|b| !b.is_empty()).unwrap_or("user:local").to_string()
}

fn str_of<'a>(cmd: &'a Value, key: &str) -> Option<&'a str> {
    cmd[key].as_str().map(str::trim).filter(|s| !s.is_empty())
}

/// The engine's execution for `root`.
pub fn exec(env: &Env) -> Exec {
    let emit = env.emit;
    Exec::new(env.root, AppExec::serve(env.http, Arc::new(emit), env.slot.clone()))
}

/// Takes the execution slot, or replies `busy`.
fn take(env: &Env, req: &Value) -> bool {
    if env.slot.running.swap(true, Ordering::SeqCst) {
        error(env.emit, req, "busy", "a brick is already being built in this engine");
        return false;
    }
    true
}

/// Advances run `id` in the background, holding the slot (already taken) until it waits or ends.
fn advance(env: &Env, id: String) {
    let (exec, emit, running) = (exec(env), env.emit, env.slot.running.clone());
    tokio::spawn(async move {
        if let Err(e) = exec.advance(&id).await {
            error(emit, &Value::Null, e.code(), format!("{id}: {e}"));
        }
        running.store(false, Ordering::SeqCst);
    });
}

/// Advances run `id` when the slot is free; a busy slot leaves it to the brick running now.
fn go_on(env: &Env, id: String) {
    if !env.slot.running.swap(true, Ordering::SeqCst) {
        advance(env, id);
    }
}

fn run_value(exec: &Exec, id: Option<&str>) -> Result<Value> {
    let run = match id {
        Some(id) => Some(exec.store().load(id)?),
        None => exec.store().latest()?,
    };
    Ok(json!({ "type": "run", "run": run.map(|r| r.view()) }))
}

/// `run_start`.
fn start(env: &Env, cmd: &Value, req: &Value) -> Result<Value> {
    let brick = str_of(cmd, "brick")
        .map(String::from)
        .or_else(|| cmd["bricks"].as_array().filter(|b| b.len() == 1).and_then(|b| b[0].as_str()).map(String::from));
    let Some(brick) = brick else {
        if cmd["bricks"].as_array().is_some_and(|b| b.len() > 1) {
            error(env.emit, req, "failed", "M8 runs one brick at a time: give one brick");
        } else {
            error(env.emit, req, "failed", "`run_start` needs `brick`");
        }
        return Ok(Value::Null);
    };
    let exec = exec(env);
    if cmd["dry_run"].as_bool() == Some(true) {
        let (emit, req) = (env.emit, req.clone());
        tokio::spawn(async move {
            match exec.preflight(&brick).await {
                Ok(p) => {
                    let mut m = p.message();
                    m["type"] = json!("run_preflight");
                    emit(tagged(m, &req));
                }
                Err(e) => exec_error(emit, &req, &e),
            }
        });
        return Ok(Value::Null);
    }
    if !take(env, req) {
        return Ok(Value::Null);
    }
    let (emit, req, running, who) = (env.emit, req.clone(), env.slot.running.clone(), by(cmd));
    tokio::spawn(async move {
        match exec.start(&StartOptions { brick, by: who }).await {
            Ok(id) => {
                emit(tagged(json!({ "type": "ok", "run": id }), &req));
                exec.announce(&id);
                if let Err(e) = exec.advance(&id).await {
                    error(emit, &Value::Null, e.code(), format!("{id}: {e}"));
                }
            }
            Err(e) => exec_error(emit, &req, &e),
        }
        running.store(false, Ordering::SeqCst);
    });
    Ok(Value::Null)
}

/// `decide_brick_gate`.
fn decide(env: &Env, cmd: &Value, req: &Value) -> Result<Value> {
    let (Some(brick), Some(gate), Some(decision)) =
        (str_of(cmd, "brick"), str_of(cmd, "gate"), str_of(cmd, "decision"))
    else {
        error(env.emit, req, "failed", "`decide_brick_gate` needs `brick`, `gate` and `decision`");
        return Ok(Value::Null);
    };
    let Some(gate) = GateKind::parse(gate) else {
        error(env.emit, req, "failed", "`gate` is approve_before or review");
        return Ok(Value::Null);
    };
    let (exec, emit, req, cont) = (exec(env), env.emit, req.clone(), cmd["continue"].as_bool() != Some(false));
    let (brick, decision, comment, who, run) = (
        brick.to_string(),
        decision.to_string(),
        cmd["comment"].as_str().unwrap_or("").to_string(),
        by(cmd),
        str_of(cmd, "run").map(String::from),
    );
    let (slot_root, slot_http, slot) = (env.root.to_path_buf(), env.http.clone(), env.slot.clone());
    tokio::spawn(async move {
        let d = Decide {
            brick: &brick,
            gate,
            decision: &decision,
            comment: &comment,
            by: &who,
            run: run.as_deref(),
            req: if req.is_null() { None } else { req.as_str() },
        };
        match exec.decide_gate(&d).await {
            Ok((r, more)) if more && cont => {
                let env = Env { root: &slot_root, emit, http: &slot_http, slot: &slot };
                go_on(&env, r.id);
            }
            Ok(_) => {}
            Err(e) => exec_error(emit, &req, &e),
        }
    });
    Ok(Value::Null)
}

/// `send_back_brick`, `retry_brick` and `skip_brick`.
fn person(env: &Env, kind: &str, cmd: &Value, req: &Value) -> Result<Value> {
    let Some(brick) = str_of(cmd, "brick").map(String::from) else {
        error(env.emit, req, "failed", format!("`{kind}` needs `brick`"));
        return Ok(Value::Null);
    };
    let note = cmd["note"].as_str().or(cmd["reason"].as_str()).unwrap_or("").to_string();
    let run = str_of(cmd, "run").map(String::from);
    let cont = cmd["continue"].as_bool() != Some(false);
    let (exec, emit, req, who) = (exec(env), env.emit, req.clone(), by(cmd));
    let (root, http, slot) = (env.root.to_path_buf(), env.http.clone(), env.slot.clone());
    let kind = kind.to_string();
    tokio::spawn(async move {
        let r = match kind.as_str() {
            "send_back_brick" => exec.send_back(&brick, &note, &who, run.as_deref()).await,
            "retry_brick" => {
                exec.retry(&brick, Some(note.as_str()).filter(|n| !n.trim().is_empty()), run.as_deref()).await
            }
            _ => exec.skip(&brick, &note, run.as_deref()).await,
        };
        match r {
            Ok(r) => {
                emit(tagged(json!({ "type": "ok", "run": r.id }), &req));
                if kind != "skip_brick" && cont {
                    let env = Env { root: &root, emit, http: &http, slot: &slot };
                    go_on(&env, r.id);
                }
            }
            Err(e) => exec_error(emit, &req, &e),
        }
    });
    Ok(Value::Null)
}

/// The execution commands; `None` when `cmd` isn't one. `Some(Ok(Value::Null))`: already replied.
pub fn handle(env: &Env, cmd: &Value) -> Option<Result<Value>> {
    if let Some(r) = super::waves::handle(env, cmd) {
        return Some(r);
    }
    let req = cmd.get("req").cloned().unwrap_or(Value::Null);
    let req = &req;
    Some(match cmd["cmd"].as_str()? {
        "run_start" => start(env, cmd, req),
        "get_run" | "run_status" => run_value(&exec(env), str_of(cmd, "run")),
        "list_runs" => {
            let items: Vec<Value> = exec(env)
                .store()
                .all()
                .iter()
                .map(|r| {
                    json!({ "id": r.id, "mode": r.mode, "status": r.status.name(), "bricks": r.bricks.iter().map(|b| &b.brick).collect::<Vec<_>>(),
                            "cost_usd": r.cost_usd, "started_unix": r.started_unix, "finished_unix": r.finished_unix })
                })
                .collect();
            Ok(json!({ "type": "runs", "items": items }))
        }
        "run_stop" => {
            let exec = exec(env);
            match exec.stop(str_of(cmd, "run")) {
                Ok((r, running)) => {
                    // A waiting run has nothing advancing it: it stops now.
                    if !running
                        && !env.slot.running.load(Ordering::SeqCst)
                        && r.status.name() == "waiting"
                        && let Err(e) = exec.stop_waiting(&r.id)
                    {
                        exec_error(env.emit, req, &e);
                        return Some(Ok(Value::Null));
                    }
                    Ok(json!({ "type": "ok", "run": r.id, "stopping": running }))
                }
                Err(e) => {
                    exec_error(env.emit, req, &e);
                    Ok(Value::Null)
                }
            }
        }
        "get_brick_run" => match str_of(cmd, "brick") {
            None => Err(anyhow::anyhow!("`get_brick_run` needs `brick`")),
            Some(b) => match exec(env).brick_view(b, str_of(cmd, "run")) {
                Ok(mut v) => {
                    v["type"] = json!("brick_run");
                    Ok(v)
                }
                Err(e) => {
                    exec_error(env.emit, req, &e);
                    Ok(Value::Null)
                }
            },
        },
        "decide_brick_gate" => decide(env, cmd, req),
        k @ ("send_back_brick" | "retry_brick" | "skip_brick") => {
            if k == "send_back_brick" && str_of(cmd, "note").is_none() {
                return Some(Err(anyhow::anyhow!("`send_back_brick` needs `note`")));
            }
            if k == "skip_brick" && str_of(cmd, "reason").is_none() {
                return Some(Err(anyhow::anyhow!("`skip_brick` needs `reason`")));
            }
            person(env, k, cmd, req)
        }
        "approve_build_step" => {
            let (Some(run), Some(brick), Some(id)) = (str_of(cmd, "run"), str_of(cmd, "brick"), str_of(cmd, "id"))
            else {
                return Some(Err(anyhow::anyhow!("`approve_build_step` needs `run`, `brick` and `id`")));
            };
            let a = match cmd["decision"].as_str() {
                Some("once") => Approval::Once,
                Some("always") => Approval::Always,
                Some("deny") => Approval::Deny { feedback: cmd["feedback"].as_str().map(String::from) },
                _ => return Some(Err(anyhow::anyhow!("`decision` is once, always or deny"))),
            };
            if env.slot.answer(run, brick, id, a) {
                Ok(json!({ "type": "ok" }))
            } else {
                error(env.emit, req, "conflict", format!("no build step {id} of {brick} waits for an answer"));
                Ok(Value::Null)
            }
        }
        "get_evidence" => match str_of(cmd, "brick") {
            None => Err(anyhow::anyhow!("`get_evidence` needs `brick`")),
            Some(b) => {
                let mut v = exec(env).evidence_view(b, cmd["diff"].as_bool() == Some(true));
                v["type"] = json!("evidence");
                Ok(v)
            }
        },
        "list_review_queue" => Ok(json!({ "type": "review_queue", "items": exec(env).review_queue() })),
        _ => return None,
    })
}
