//! The engine protocol's intake commands (docs/plan/engine-protocol.md): `submit_task`,
//! `list_tasks`, `get_task`, `list_sources`, `read_source`, `search_sources` and
//! `approve_source_read`. They work at any time; a submission shares the one-stage-at-a-time slot
//! with `run_stage`.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::Result;
use futures_util::future::BoxFuture;
use nasaq_domain::Value;
use nasaq_domain::stage::StageOutcome;
use nasaq_intake::{Gate, GateAnswer, GateItem, IntakeError, SourcesCloud, SourcesSettings, Store, effective_cloud};
use serde_json::json;

use crate::project_api::Emit;

/// What the intake commands need from the engine.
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

/// Gate G0 for a front end: says what waits (`source_gate`) and leaves it waiting; the front end
/// answers later with `approve_source_read`.
pub struct ServeGate(pub Emit);

impl Gate for ServeGate {
    fn decide<'a>(&'a self, items: &'a [GateItem]) -> BoxFuture<'a, GateAnswer> {
        for i in items {
            (self.0)(json!({
                "type": "source_gate", "request": i.request, "source": i.source, "name": i.name,
                "pages": i.pages, "capability": i.capability, "model": i.model,
                "estimated_cost_usd": i.estimated_cost_usd, "reason": i.reason,
            }));
        }
        Box::pin(async { GateAnswer::Later })
    }
}

/// The stage input for a `submit_task`.
pub fn stage_input(root: &Path, cmd: &Value, id: &str) -> Value {
    let p = &cmd["preferences"];
    let mut prefs = json!({});
    for k in ["planning_mode", "clarification", "sources_cloud"] {
        if let Some(v) = p[k].as_str() {
            prefs[k] = json!(v);
        }
    }
    if p["budget"].is_object() {
        prefs["budget"] = p["budget"].clone();
    }
    let attachments: Vec<Value> = cmd["attachments"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|x| match x["path"].as_str() {
                    // A relative path is in the project.
                    Some(path) if !Path::new(path).is_absolute() => json!({ "path": root.join(path) }),
                    _ => x.clone(),
                })
                .collect()
        })
        .unwrap_or_default();
    json!({
        "id": id, "text": cmd["text"].as_str().unwrap_or(""), "attachments": attachments,
        "preferences": prefs, "submitter": super::submitter(), "project": super::project_id(root),
    })
}

fn submit(env: &Env, cmd: &Value) -> Result<Value> {
    let req = cmd["req"].clone();
    if env.running.swap(true, Ordering::SeqCst) {
        error(env.emit, &req, "busy", "a stage is already running");
        return Ok(Value::Null);
    }
    let store = Store::new(env.root);
    let id = match store.reserve_request_id() {
        Ok(id) => id,
        Err(e) => {
            env.running.store(false, Ordering::SeqCst);
            return Err(e.into());
        }
    };
    let log = match crate::store::events(env.root) {
        Ok(l) => Arc::new(std::sync::Mutex::new(l)),
        Err(e) => {
            env.running.store(false, Ordering::SeqCst);
            return Err(e);
        }
    };
    let pipeline = super::pipeline(env.root, env.http, Arc::new(ServeGate(env.emit)));
    let input = stage_input(env.root, cmd, &id);
    let (root, emit, running) = (env.root.to_path_buf(), env.emit, env.running.clone());
    tokio::spawn(async move {
        let run = nasaq_pipeline::new_run_id();
        let result = pipeline.run(run.clone(), "istilam", input, &root, log, move |u| emit(u.message())).await;
        match result {
            Ok((_, StageOutcome::Failed { error: e })) => {
                emit(tagged(json!({ "type": "error", "code": "failed", "message": e, "id": id }), &req))
            }
            Ok(_) => match Store::new(&root).task(&id) {
                Ok(task) => emit(tagged(json!({ "type": "task", "task": task }), &req)),
                Err(e) => error(emit, &req, "failed", e),
            },
            Err(e) => {
                emit(json!({ "type": "stage_finished", "run": run, "stage": "istilam", "outcome": "failed",
                             "artifacts": [], "error": e.to_string() }));
                error(emit, &req, "failed", e);
            }
        }
        running.store(false, Ordering::SeqCst);
    });
    Ok(Value::Null)
}

/// Why nothing may be sent to a model for source `id`, if so: the privacy setting in force is
/// `never` (a local-only project always is) and no model on this computer can read it.
fn refusal(root: &Path, http: &reqwest::Client, id: &str) -> Result<Option<String>> {
    use nasaq_intake::Reader as _;
    let store = Store::new(root);
    let rec = store.source(id)?;
    let settings = SourcesSettings::load(root);
    let latest = rec.requests.iter().rev().find_map(|r| store.load_request(r).ok());
    let (policy, why) =
        effective_cloud(latest.and_then(|r| r.preferences.sources_cloud), &settings, super::default_cloud(root));
    if policy != SourcesCloud::Never {
        return Ok(None);
    }
    let local = super::reader::CapReader::new(root, http).model_plan("vision").is_some_and(|p| p.local);
    Ok((!local).then(|| format!("{} can't be sent to a model: {why} (sources cloud: never)", rec.id)))
}

fn approve(env: &Env, cmd: &Value) -> Result<Value> {
    let req = cmd["req"].clone();
    let id = cmd["id"].as_str().unwrap_or("").to_string();
    if let Some(why) = refusal(env.root, env.http, &id)? {
        error(env.emit, &req, "not_allowed", why);
        return Ok(Value::Null);
    }
    let pages = cmd["pages"].as_str().map(str::to_string);
    let (root, emit, http) = (env.root.to_path_buf(), env.emit, env.http.clone());
    tokio::spawn(async move {
        match approve_now(&root, &http, &id, pages.as_deref()).await {
            Ok(rec) => {
                emit(json!({ "type": "source_updated", "source": rec.summary() }));
                emit(tagged(json!({ "type": "ok" }), &req));
            }
            Err(IntakeError::NotAllowed(m)) => error(emit, &req, "not_allowed", m),
            Err(e) => error(emit, &req, "failed", e),
        }
    });
    Ok(Value::Null)
}

/// Runs the model step for a source's unread pages (gate G0 answered yes).
pub async fn approve_now(
    root: &Path,
    http: &reqwest::Client,
    id: &str,
    pages: Option<&str>,
) -> std::result::Result<nasaq_intake::SourceRecord, IntakeError> {
    let reader = super::reader::CapReader::new(root, http);
    let log = crate::store::events(root).ok();
    let project = super::project_id(root);
    nasaq_intake::approve(&Store::new(root), &reader, id, pages, super::default_cloud(root), |ev| {
        if let Some(l) = &log {
            let ev = if project.is_empty() { ev } else { ev.project(project.clone()) };
            let _ = l.append(ev);
        }
    })
    .await
}

/// The intake commands; `None` when `cmd` isn't one of them. `Ok(Value::Null)`: already replied.
pub fn handle(env: &Env, cmd: &Value) -> Option<Result<Value>> {
    let store = Store::new(env.root);
    let id = cmd["id"].as_str().unwrap_or("");
    Some(match cmd["cmd"].as_str()? {
        "submit_task" => submit(env, cmd),
        "list_tasks" => store.task_items().map(|items| json!({ "type": "tasks", "items": items })).map_err(Into::into),
        "get_task" => store.task(id).map(|task| json!({ "type": "task", "task": task })).map_err(Into::into),
        "list_sources" => store
            .source_summaries(cmd["request"].as_str())
            .map(|items| json!({ "type": "sources", "items": items }))
            .map_err(Into::into),
        "read_source" => store
            .read(id, cmd["pages"].as_str(), cmd["max_chars"].as_u64().map(|m| m as usize))
            .map(|r| json!({ "type": "source_text", "id": r.id, "pages": r.pages, "text": r.text, "truncated": r.truncated }))
            .map_err(Into::into),
        "search_sources" => store
            .search(cmd["query"].as_str().unwrap_or(""), cmd["id"].as_str(), cmd["limit"].as_u64().unwrap_or(10) as usize)
            .map(|hits| {
                let items: Vec<Value> = hits
                    .iter()
                    .map(|h| json!({ "id": h.source, "page": h.page, "score": h.score, "snippet": h.snippet }))
                    .collect();
                json!({ "type": "source_hits", "items": items })
            })
            .map_err(Into::into),
        "approve_source_read" => approve(env, cmd),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn relative_attachment_paths_are_in_the_project_and_preferences_pass_through() {
        let root = PathBuf::from(".");
        let cmd = json!({ "text": "x", "attachments": [{ "path": "docs/a.md" }, { "name": "b.txt", "data": "aGk=" }],
                          "preferences": { "planning_mode": "lamha", "sources_cloud": "never", "other": 1 } });
        let v = stage_input(&root, &cmd, "REQ-0001");
        assert_eq!(v["id"], "REQ-0001");
        assert_eq!(PathBuf::from(v["attachments"][0]["path"].as_str().unwrap()), root.join("docs/a.md"));
        assert_eq!(v["attachments"][1]["name"], "b.txt");
        assert_eq!(v["preferences"], json!({ "planning_mode": "lamha", "sources_cloud": "never" }));
        assert_eq!(v["submitter"]["kind"], "human");
    }
}
