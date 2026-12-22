//! The engine protocol's execution commands (docs/plan/engine-protocol.md, "Execution"):
//! `run_start`, `get_run`, `run_status`, `list_runs`, `run_stop`, `get_brick_run`,
//! `decide_brick_gate`, `send_back_brick`, `retry_brick`, `skip_brick`, `approve_build_step`,
//! `get_evidence` and `list_review_queue`; M10's `get_delivery`, `decide_delivery`,
//! `get_run_report`, `get_review` and `list_reviews`. Reads work at any time; what builds takes
//! the execution slot (one brick at a time per engine).

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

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
    Exec::new(env.root, AppExec::serve(env.http, Arc::new(emit), env.slot.clone())).with_notices()
}

/// Takes the execution slot, or replies `busy`.
fn take(env: &Env, req: &Value) -> bool {
    if env.slot.running.swap(true, Ordering::SeqCst) {
        error(env.emit, req, "busy", "a brick is already being built in this engine");
        return false;
    }
    true
}

/// Messages saying a run now waits or has ended, held back until the slot is free.
type Held = Arc<std::sync::Mutex<Vec<Value>>>;

/// The engine's execution for `root`, holding back the message that a run waits or ended, so a
/// front end that starts the next brick on that message never finds the slot still taken.
fn slot_exec(env: &Env) -> (Exec, Held) {
    let (emit, held) = (env.emit, Held::default());
    let keep = held.clone();
    let sink = move |m: Value| {
        let settles = m["type"] == "run" && matches!(m["change"].as_str(), Some("waiting" | "finished" | "stopped"));
        match keep.lock() {
            Ok(mut k) if settles => k.push(m),
            _ => emit(m),
        }
    };
    (Exec::new(env.root, AppExec::serve(env.http, Arc::new(sink), env.slot.clone())), held)
}

/// Frees the slot, then sends the held messages.
fn release(running: &AtomicBool, held: &Held, emit: Emit) {
    running.store(false, Ordering::SeqCst);
    let msgs = held.lock().map(|mut h| std::mem::take(&mut *h)).unwrap_or_default();
    for m in msgs {
        emit(m);
    }
}

/// Advances run `id` in the background, holding the slot (already taken) until it waits or ends.
fn advance(env: &Env, id: String) {
    let ((exec, held), emit, running) = (slot_exec(env), env.emit, env.slot.running.clone());
    tokio::spawn(async move {
        if let Err(e) = exec.advance(&id).await {
            error(emit, &Value::Null, e.code(), format!("{id}: {e}"));
        }
        release(&running, &held, emit);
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
    let (exec, held) = slot_exec(env);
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
        release(&running, &held, emit);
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
        error(env.emit, req, "failed", "`gate` is approve_before, review or approve_after");
        return Ok(Value::Null);
    };
    let minutes = cmd["minutes"].as_u64().map(|m| m.clamp(1, 600) as u32);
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
            minutes,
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

fn pick_run(exec: &Exec, id: Option<&str>) -> Result<nasaq_banna::Run, ExecError> {
    match id {
        Some(id) => exec.store().load(id),
        None => exec.store().latest()?.ok_or_else(|| ExecError::NoRun("(none)".into())),
    }
}

/// `decide_delivery`: `hold` at once; `pr` and `merge` in the background, as `delivery` messages.
fn deliver(env: &Env, cmd: &Value, req: &Value) -> Result<Value> {
    let Some(decision) = str_of(cmd, "decision").map(String::from) else {
        error(env.emit, req, "failed", "`decide_delivery` needs `decision` (pr, merge or hold)");
        return Ok(Value::Null);
    };
    let exec = exec(env);
    let run = match pick_run(&exec, str_of(cmd, "run")) {
        Ok(r) => r.id,
        Err(e) => {
            exec_error(env.emit, req, &e);
            return Ok(Value::Null);
        }
    };
    let d = nasaq_banna::deliver::Decision {
        run: Some(run.clone()),
        decision,
        by: by(cmd),
        title: str_of(cmd, "title").map(String::from),
        draft: cmd["draft"].as_bool(),
        comment: cmd["comment"].as_str().unwrap_or("").to_string(),
    };
    let (emit, req) = (env.emit, req.clone());
    tokio::spawn(async move {
        // Checked first so the reply comes before the delivery's messages.
        let check = exec.store().load(&run).map_err(|e| e.to_string());
        let early = match &check {
            Ok(r) => match &r.delivery {
                None => Some(ExecError::Conflict(format!(
                    "{} is {}: only a run that ended done is delivered",
                    r.id,
                    r.status.name()
                ))),
                Some(_) if !nasaq_banna::by_person(&d.by) => {
                    Some(ExecError::NotAllowed(format!("only a person decides G4 (`user:<name>`), not `{}`", d.by)))
                }
                Some(x) if !matches!(x.status.as_str(), "awaiting" | "held" | "conflict" | "failed") => {
                    Some(ExecError::Conflict(format!("{}'s delivery is {}", r.id, x.status)))
                }
                Some(x) if d.decision != "hold" && !x.options.iter().any(|o| o.available && o.method == d.decision) => {
                    Some(ExecError::Failed(match x.options.iter().find(|o| o.method == d.decision) {
                        Some(o) => format!("`{}` isn't available: {}", d.decision, o.reason),
                        None => format!("unknown decision `{}` (pr, merge, hold)", d.decision),
                    }))
                }
                Some(_) => None,
            },
            Err(e) => Some(ExecError::Failed(e.clone())),
        };
        if let Some(e) = early {
            exec_error(emit, &req, &e);
            return;
        }
        emit(tagged(json!({ "type": "ok", "run": run }), &req));
        if let Err(e) = nasaq_banna::deliver::decide(&exec, &d).await {
            error(emit, &Value::Null, e.code(), format!("{run}: {e}"));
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
        "list_review_queue" => {
            let exec = exec(env);
            Ok(json!({ "type": "review_queue", "items": exec.review_queue(), "capacity": exec.capacity() }))
        }
        "get_delivery" => match pick_run(&exec(env), str_of(cmd, "run")) {
            Ok(r) => Ok(json!({ "type": "delivery", "run": r.id, "delivery": r.delivery })),
            Err(e) => {
                exec_error(env.emit, req, &e);
                Ok(Value::Null)
            }
        },
        "decide_delivery" => deliver(env, cmd, req),
        "get_run_report" => match pick_run(&exec(env), str_of(cmd, "run")) {
            Ok(r) => Ok(json!({
                "type": "run_report", "run": r.id, "metrics": nasaq_banna::report::load(env.root, &r.id),
                "markdown": nasaq_banna::report::markdown_of(env.root, &r.id), "path": nasaq_banna::report::report_rel(&r.id),
            })),
            Err(e) => {
                exec_error(env.emit, req, &e);
                Ok(Value::Null)
            }
        },
        "get_review" => match str_of(cmd, "brick") {
            None => Err(anyhow::anyhow!("`get_review` needs `brick`")),
            Some(b) => match exec(env).review_view(b, str_of(cmd, "run")) {
                Ok(mut v) => {
                    v["type"] = json!("review");
                    Ok(v)
                }
                Err(e) => {
                    exec_error(env.emit, req, &e);
                    Ok(Value::Null)
                }
            },
        },
        "list_reviews" => {
            let exec = exec(env);
            let day = str_of(cmd, "day");
            let limit = cmd["limit"].as_u64().unwrap_or(200) as usize;
            let mut items = nasaq_banna::reviews::load(env.root).items;
            items.retain(|r| day.is_none_or(|d| nasaq_banna::reviews::day(r.decided_unix) == d));
            items.reverse();
            items.truncate(limit);
            Ok(json!({ "type": "reviews", "items": items, "capacity": exec.capacity() }))
        }
        _ => return None,
    })
}

#[cfg(test)]
mod slot_tests {
    use super::*;

    static RUNNING: AtomicBool = AtomicBool::new(true);
    static FREE_WHEN_SENT: AtomicBool = AtomicBool::new(false);

    fn emit(_: Value) {
        FREE_WHEN_SENT.store(!RUNNING.load(Ordering::SeqCst), Ordering::SeqCst);
    }

    /// A front end that starts the next brick on "the run waits" must find the slot free.
    #[test]
    fn the_slot_is_free_before_the_run_says_it_waits() {
        let held = Held::default();
        held.lock().unwrap().push(json!({ "type": "run", "change": "waiting" }));
        release(&RUNNING, &held, emit);
        assert!(FREE_WHEN_SENT.load(Ordering::SeqCst));
        assert!(held.lock().unwrap().is_empty());
    }
}
