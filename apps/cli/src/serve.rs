//! `nasaq serve --stdio`: the engine for front ends such as the desktop app, speaking JSON Lines on
//! stdin/stdout (docs/plan/engine-protocol.md). Same sessions, tools, policy, conversations and
//! events as the terminal app; only the screen is somewhere else.

use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use anyhow::{Context, Result, anyhow, bail};
use futures_util::future::BoxFuture;
use nasaq_agent_runtime::{AgentEvent, AgentIo, Approval, ApprovalRequest, StopReason};
use nasaq_domain::{Message, Part, Role, Subject, Value};
use nasaq_policy::Mode;
use nasaq_providers::{Registry, pick_default_model};
use serde_json::json;
use tokio::sync::{mpsc, oneshot};

use crate::chat::{ChatOpts, Session, build_system, open_for, open_with, run_turn, wanted_transcript};
use crate::config::Config;
use crate::{provider, store, transcript};

/// Protocol version announced in `ready`.
pub const PROTOCOL: u32 = 1;
const MAX_OUTPUT_CHARS: usize = 4000;

/// Write one message to stdout as a line.
fn emit(v: Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{v}");
    let _ = out.flush();
}

/// An `error` message. `code`: `busy`, `bad_json`, `unknown_command`, `warning` (saving or recording
/// failed; the engine carries on), `startup`, or `failed` (the command didn't work).
fn emit_error(req: &Value, code: &str, message: impl std::fmt::Display) {
    emit(with_req(json!({ "type": "error", "code": code, "message": message.to_string() }), req));
}

fn with_req(mut v: Value, req: &Value) -> Value {
    if !req.is_null() {
        v["req"] = req.clone();
    }
    v
}

fn subject_text(s: &Subject) -> String {
    match s {
        Subject::None => String::new(),
        Subject::Path(p) => p.clone(),
        Subject::Command(c) => c.clone(),
    }
}

fn shorten(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max).collect();
    out.push_str("\n…");
    out
}

type Pending = Arc<Mutex<HashMap<String, oneshot::Sender<Approval>>>>;

/// Sends agent events to the front end and waits for its approvals.
struct ServeIo {
    pending: Pending,
    next_id: Arc<AtomicU64>,
    stop: Option<StopReason>,
}

impl AgentIo for ServeIo {
    fn event(&mut self, ev: &AgentEvent) {
        match ev {
            AgentEvent::TextDelta { text } => emit(json!({ "type": "text", "text": text })),
            AgentEvent::ToolStart { id, name, subject } => {
                emit(json!({ "type": "tool_start", "id": id, "tool": name, "subject": subject_text(subject) }))
            }
            AgentEvent::ToolEnd { id, name, is_error, output } => emit(json!({
                "type": "tool_end", "id": id, "tool": name, "ok": !is_error,
                "output": shorten(output, MAX_OUTPUT_CHARS),
            })),
            AgentEvent::Todos { todos } => emit(json!({ "type": "todos", "todos": todos })),
            AgentEvent::Retry { attempt, wait_secs, error } => {
                emit(json!({ "type": "retry", "attempt": attempt, "wait_secs": wait_secs, "error": error }))
            }
            AgentEvent::Finished { reason } => self.stop = Some(*reason),
            AgentEvent::Usage { .. } => {}
        }
    }

    fn approve<'a>(&'a mut self, req: &'a ApprovalRequest) -> BoxFuture<'a, Approval> {
        Box::pin(async move {
            let id = format!("a{}", self.next_id.fetch_add(1, Ordering::Relaxed) + 1);
            let (tx, rx) = oneshot::channel();
            if let Ok(mut p) = self.pending.lock() {
                p.insert(id.clone(), tx);
            }
            emit(json!({
                "type": "approval", "id": id, "tool": req.tool,
                "subject": subject_text(&req.subject), "reason": req.reason,
            }));
            rx.await.unwrap_or(Approval::Deny { feedback: None })
        })
    }
}

fn decision(cmd: &Value) -> Result<Approval> {
    Ok(match cmd["decision"].as_str().unwrap_or("") {
        "once" => Approval::Once,
        "always" => Approval::Always,
        "deny" => Approval::Deny {
            feedback: cmd["feedback"].as_str().map(str::trim).filter(|f| !f.is_empty()).map(str::to_string),
        },
        other => bail!("`decision` must be once, always or deny (got `{other}`)"),
    })
}

/// Answer an approval; true when one was waiting.
fn resolve(pending: &Pending, cmd: &Value) -> Result<()> {
    let id = cmd["id"].as_str().context("`approve` needs `id`")?;
    let answer = decision(cmd)?;
    let tx =
        pending.lock().ok().and_then(|mut p| p.remove(id)).with_context(|| format!("no approval `{id}` is waiting"))?;
    let _ = tx.send(answer);
    Ok(())
}

/// The conversation as the front end shows it: text per message, tool steps on the assistant's.
fn history(messages: &[Message]) -> Vec<Value> {
    let mut ok: HashMap<&str, bool> = HashMap::new();
    for m in messages {
        for p in &m.parts {
            if let Part::ToolResult { call_id, is_error, .. } = p {
                ok.insert(call_id, !is_error);
            }
        }
    }
    let mut out = Vec::new();
    for m in messages {
        let text = m.text();
        let tools: Vec<Value> = m
            .parts
            .iter()
            .filter_map(|p| match p {
                Part::ToolCall { id, name, arguments } => {
                    let subject = ["path", "command", "pattern", "name"]
                        .iter()
                        .find_map(|k| arguments.get(*k).and_then(Value::as_str))
                        .unwrap_or("");
                    Some(json!({ "tool": name, "subject": subject, "ok": ok.get(id.as_str()).copied().unwrap_or(false) }))
                }
                _ => None,
            })
            .collect();
        let role = match m.role {
            Role::User => "user",
            Role::Assistant => "assistant",
            Role::System => continue,
        };
        if text.is_empty() && tools.is_empty() {
            continue; // tool results only
        }
        out.push(json!({ "role": role, "text": text, "tools": tools }));
    }
    out
}

struct Engine<'a> {
    http: &'a reqwest::Client,
    opts: &'a ChatOpts,
    s: Option<Session>,
    /// The mode to use when a session opens (before a provider is connected).
    mode: Mode,
    queue: VecDeque<String>,
    pending: Pending,
    next_id: Arc<AtomicU64>,
}

enum Flow {
    Go,
    Exit,
}

impl Engine<'_> {
    fn state(&self, busy: bool) -> Value {
        match &self.s {
            Some(s) => json!({
                "type": "state", "provider": s.provider_name, "model": s.agent.cfg.model,
                "mode": s.agent.mode().name(), "conversation": s.transcript.id, "busy": busy,
                "connected": true,
            }),
            None => json!({
                "type": "state", "provider": Value::Null, "model": Value::Null,
                "mode": self.mode.name(), "conversation": Value::Null, "busy": busy,
                "connected": false,
            }),
        }
    }

    fn ready(&self) -> Value {
        let cwd = std::env::current_dir().unwrap_or_default();
        let mut v = self.state(false);
        v["type"] = "ready".into();
        v["protocol"] = PROTOCOL.into();
        v["version"] = env!("CARGO_PKG_VERSION").into();
        v["cwd"] = cwd.to_string_lossy().into();
        v["project"] = store::project_key(&cwd).into();
        v["modes"] = json!(["plan", "ask", "auto", "bypass"]);
        v["connected"] = self.s.is_some().into();
        if let Some(o) = v.as_object_mut() {
            o.remove("busy");
        }
        v
    }

    /// Switch provider and/or model, keeping the conversation.
    fn reopen(&mut self, provider: &str, model: Option<String>) -> Result<()> {
        let saved = self.s.as_mut().map(|s| {
            s.transcript.messages = s.agent.messages.clone();
            s.transcript.usage = s.agent.usage;
            s.transcript.clone()
        });
        let mode = self.s.as_ref().map(|s| s.agent.mode()).unwrap_or(self.mode);
        let mut s = open_with(self.http, self.opts, Some(provider), model, Some(mode))?;
        if let Some(t) = saved {
            s.attach(t);
        }
        self.s = Some(s);
        Ok(())
    }

    async fn add_provider(&mut self, cmd: &Value) -> Result<()> {
        let key = cmd["key"].as_str().map(str::trim).filter(|k| !k.is_empty()).context("`add_provider` needs `key`")?;
        let manifest = match cmd["provider"].as_str() {
            Some(id) => Registry::builtin().get(id)?,
            None => match Registry::builtin().detect(key).as_slice() {
                [one] => *one,
                [] => bail!("couldn't recognise that key; send `provider` with its id"),
                many => bail!(
                    "that key fits several providers ({}); send `provider` with one of them",
                    many.iter().map(|m| m.id.as_str()).collect::<Vec<_>>().join(", ")
                ),
            },
        };
        let (_, models) = provider::check(self.http, manifest, None, Some(key.to_string())).await?;
        let model = cmd["model"]
            .as_str()
            .map(str::to_string)
            .or_else(|| pick_default_model(manifest, &models))
            .or_else(|| models.first().cloned())
            .context("the key works, but the provider listed no models; send `model`")?;
        let mut cfg = Config::load()?;
        provider::save(&mut cfg, manifest, &manifest.id, None, Some(key), Some(model.clone()))?;
        cfg.default_provider = Some(manifest.id.clone());
        cfg.save()?;
        self.reopen(&manifest.id.clone(), Some(model))
    }

    async fn list_models(&self, cmd: &Value) -> Result<Value> {
        let cfg = Config::load()?;
        let wanted = cmd["provider"].as_str().or(self.s.as_ref().map(|s| s.provider_name.as_str()));
        let p = cfg.resolve(wanted)?;
        let conn = provider::connect(p)?;
        let mut items = conn.discover_models(self.http).await?;
        items.sort();
        Ok(json!({ "type": "models", "provider": p.name, "items": items }))
    }

    fn list_providers(&self) -> Result<Value> {
        let cfg = Config::load()?;
        let default = cfg.default_provider.clone().or_else(|| cfg.providers.first().map(|p| p.name.clone()));
        let items: Vec<Value> = cfg
            .providers
            .iter()
            .map(|p| {
                json!({
                    "name": p.name, "kind": p.manifest_id, "default_model": p.default_model,
                    "is_default": default.as_deref() == Some(p.name.as_str()),
                })
            })
            .collect();
        Ok(json!({ "type": "providers", "items": items }))
    }

    /// Commands that only read, so they work while a request runs. `None`: not one of them.
    fn read_only(cmd: &Value) -> Option<Result<Value>> {
        let cwd = || std::env::current_dir().map_err(anyhow::Error::from);
        Some(match cmd["cmd"].as_str()? {
            "list_conversations" => cwd().and_then(|d| transcript::list(&d)).map(|list| {
                let items: Vec<Value> = list
                    .iter()
                    .map(|c| json!({ "id": c.id, "title": c.title, "updated_unix": c.updated_unix, "requests": c.requests }))
                    .collect();
                json!({ "type": "conversations", "items": items })
            }),
            "list_rules" => cwd().map(|d| json!({ "type": "rules", "items": rules(&d) })),
            "check_policy" => nasaq_policy::Policy::from_toml(cmd["text"].as_str().unwrap_or(""), None)
                .map(|_| json!({ "type": "ok" }))
                .map_err(|e| anyhow!("{e}")),
            "list_skills" => cwd().map(|d| {
                let cat = nasaq_warsha::Catalog::discover(&d);
                let items: Vec<Value> = cat
                    .skills
                    .iter()
                    .map(|s| json!({ "name": s.name, "hirfa": s.hirfa, "description": s.description, "source": s.source.name() }))
                    .collect();
                json!({ "type": "skills", "items": items })
            }),
            "events" => cwd().and_then(|d| store::events(&d)).and_then(|log| {
                let after = cmd["after"].as_u64().unwrap_or(0);
                let limit = cmd["limit"].as_u64().unwrap_or(200).clamp(1, 2000) as usize;
                Ok(json!({ "type": "events", "items": log.since(after, limit)? }))
            }),
            _ => return None,
        })
    }

    /// Handle one command while idle.
    async fn handle(&mut self, cmd: Value) -> Flow {
        let req = cmd.get("req").cloned().unwrap_or(Value::Null);
        if let Some(reply) = Self::read_only(&cmd) {
            match reply {
                Ok(v) => emit(with_req(v, &req)),
                Err(e) => emit_error(&req, "failed", format!("{e:#}")),
            }
            return Flow::Go;
        }
        let result: Result<Option<Value>> = match cmd["cmd"].as_str().unwrap_or("") {
            "send" if self.s.is_none() => Err(anyhow!("connect a model first: send `add_provider` with an API key")),
            "send" => request_text(&cmd).map(|t| {
                self.queue.push_back(t);
                None
            }),
            "stop" => Ok(Some(json!({ "type": "ok" }))),
            "approve" => resolve(&self.pending, &cmd).map(|()| Some(json!({ "type": "ok" }))),
            "set_mode" => match cmd["mode"].as_str().and_then(Mode::parse) {
                None => Err(anyhow!("`mode` must be plan, ask, auto or bypass")),
                Some(m) => {
                    self.mode = m;
                    if let Some(s) = self.s.as_mut() {
                        s.agent.set_mode(m);
                        if let Ok(root) = std::env::current_dir() {
                            s.agent.cfg.system = build_system(&root, m, self.opts);
                        }
                    }
                    Ok(Some(self.state(false)))
                }
            },
            "set_model" => match (cmd["model"].as_str(), cmd["provider"].as_str()) {
                (None, _) => Err(anyhow!("`set_model` needs `model`")),
                (Some(model), provider) => {
                    let current = self.s.as_ref().map(|s| s.provider_name.clone());
                    let switched = match (provider, current) {
                        (Some(p), Some(cur)) if p == cur => {
                            if let Some(s) = self.s.as_mut() {
                                s.agent.cfg.model = model.to_string();
                                s.transcript.model = model.to_string();
                            }
                            Ok(())
                        }
                        (None, Some(_)) => {
                            if let Some(s) = self.s.as_mut() {
                                s.agent.cfg.model = model.to_string();
                                s.transcript.model = model.to_string();
                            }
                            Ok(())
                        }
                        (Some(p), _) => self.reopen(p, Some(model.to_string())),
                        (None, None) => Err(anyhow!("connect a model first: send `add_provider`")),
                    };
                    switched.map(|()| Some(self.state(false)))
                }
            },
            "new_conversation" => match self.s.as_mut() {
                Some(s) => {
                    if let Some(w) = s.persist() {
                        emit_error(&Value::Null, "warning", w);
                    }
                    s.start_fresh();
                    Ok(Some(self.state(false)))
                }
                None => Err(anyhow!("connect a model first")),
            },
            "resume" => match (cmd["id"].as_str(), self.s.as_mut()) {
                (None, _) => Err(anyhow!("`resume` needs `id`")),
                (_, None) => Err(anyhow!("connect a model first")),
                (Some(id), Some(s)) => std::env::current_dir()
                    .map_err(anyhow::Error::from)
                    .and_then(|d| transcript::load(&d, id))
                    .map(|t| {
                        if let Some(w) = s.persist() {
                            emit_error(&Value::Null, "warning", w);
                        }
                        let messages = history(&t.messages);
                        let id = t.id.clone();
                        s.attach(t);
                        emit(json!({ "type": "history", "conversation": id, "messages": messages }));
                    })
                    .map(|()| Some(self.state(false))),
            },
            "list_providers" => self.list_providers().map(Some),
            "list_models" => self.list_models(&cmd).await.map(Some),
            "add_provider" => self.add_provider(&cmd).await.map(|()| Some(self.state(false))),
            "shutdown" => return Flow::Exit,
            "" => Err(anyhow!("missing `cmd`")),
            _ => Err(anyhow!("unknown command")),
        };
        match result {
            Ok(Some(v)) => emit(with_req(v, &req)),
            Ok(None) => {}
            Err(e) => {
                let message = format!("{e:#}");
                let code = if message == "unknown command" { "unknown_command" } else { "failed" };
                emit_error(&req, code, message)
            }
        }
        Flow::Go
    }
}

/// Run one request, answering approvals and `stop` while it works.
async fn request(eng: &mut Engine<'_>, text: String, rx: &mut mpsc::UnboundedReceiver<Value>) -> Flow {
    let Some(s) = eng.s.as_mut() else { return Flow::Go };
    let started = Instant::now();
    let before = s.agent.usage;
    emit(json!({ "type": "request_started", "conversation": s.transcript.id, "text": text }));
    emit(json!({ "type": "state", "provider": s.provider_name, "model": s.agent.cfg.model,
        "mode": s.agent.mode().name(), "conversation": s.transcript.id, "busy": true, "connected": true }));
    let mut io = ServeIo { pending: eng.pending.clone(), next_id: eng.next_id.clone(), stop: None };
    let mut flow = Flow::Go;
    let result = {
        let turn = run_turn(s, &text, &mut io);
        tokio::pin!(turn);
        loop {
            tokio::select! {
                r = &mut turn => break Some(r),
                cmd = rx.recv() => {
                    let Some(cmd) = cmd else { flow = Flow::Exit; break None };
                    let req = cmd.get("req").cloned().unwrap_or(Value::Null);
                    if let Some(reply) = Engine::read_only(&cmd) {
                        match reply {
                            Ok(v) => emit(with_req(v, &req)),
                            Err(e) => emit_error(&req, "failed", format!("{e:#}")),
                        }
                        continue;
                    }
                    match cmd["cmd"].as_str().unwrap_or("") {
                        "stop" => {
                            emit(with_req(json!({ "type": "ok" }), &req));
                            break None;
                        }
                        "shutdown" => { flow = Flow::Exit; break None }
                        "approve" => match resolve(&eng.pending, &cmd) {
                            Ok(()) => emit(with_req(json!({ "type": "ok" }), &req)),
                            Err(e) => emit_error(&req, "failed", format!("{e:#}")),
                        },
                        "send" => match request_text(&cmd) {
                            Ok(t) => eng.queue.push_back(t),
                            Err(e) => emit_error(&req, "failed", format!("{e:#}")),
                        },
                        _ => emit_error(&req, "busy", "busy: wait for the request to finish, or send `stop`"),
                    }
                }
            }
        }
    };
    if let Ok(mut p) = eng.pending.lock() {
        p.clear(); // A dropped request's approvals can't be answered any more.
    }
    let ms = started.elapsed().as_millis() as u64;
    let after = s.agent.usage;
    let mut done = json!({
        "type": "request_finished",
        "input_tokens": after.input_tokens.saturating_sub(before.input_tokens),
        "output_tokens": after.output_tokens.saturating_sub(before.output_tokens),
        "ms": ms,
    });
    match result {
        Some(Ok(())) => {
            done["outcome"] =
                io.stop.map(|r| serde_json::to_value(r).unwrap_or_default()).unwrap_or("completed".into());
        }
        Some(Err(e)) => {
            done["outcome"] = "failed".into();
            done["error"] = format!("{e:#}").into();
        }
        None => {
            s.agent.recover_interrupted();
            s.record("request.finished", json!({ "outcome": "stopped", "ms": ms }));
            done["outcome"] = "stopped".into();
        }
    }
    emit(done);
    emit(json!({ "type": "usage", "input_tokens": after.input_tokens, "output_tokens": after.output_tokens }));
    if let Some(w) = s.persist() {
        emit_error(&Value::Null, "warning", w);
    }
    emit(eng.state(false));
    flow
}

/// The text of a `send`: its `text` plus an `<attachments>` block for its files, copied into the
/// project when they're elsewhere. A request with only attachments is fine.
fn request_text(cmd: &Value) -> Result<String> {
    let root = std::env::current_dir()?;
    let files = crate::attach::from_json(&root, &cmd["attachments"])?;
    let text = cmd["text"].as_str().map(str::trim).unwrap_or("");
    if text.is_empty() && files.is_empty() {
        bail!("`send` needs `text` or `attachments`");
    }
    let text = if text.is_empty() { "See the attached files." } else { text };
    Ok(format!("{text}{}", crate::attach::note(&files)))
}

/// The project's rule files: instructions the agent reads, the permission rules, and the project file.
fn rules(root: &std::path::Path) -> Vec<Value> {
    let mut items = Vec::new();
    for name in nasaq_agent_runtime::PROJECT_FILES {
        let path = root.join(name);
        let chars = std::fs::read_to_string(&path).map(|t| t.chars().count()).ok();
        items.push(json!({
            "kind": "instructions", "name": name, "path": path, "exists": chars.is_some(),
            "truncated": chars.is_some_and(|c| c > nasaq_agent_runtime::MAX_PROJECT_CHARS),
        }));
    }
    for (kind, name) in [("policy", ".nasaq/policy.toml"), ("project", ".nasaq/project.toml")] {
        let path = root.join(name);
        items.push(json!({ "kind": kind, "name": name, "path": path, "exists": path.is_file(), "truncated": false }));
    }
    items
}

/// Serve the protocol until stdin closes or `shutdown` arrives.
pub async fn run(http: &reqwest::Client, opts: ChatOpts) -> Result<()> {
    let cwd = std::env::current_dir()?;
    if let Ok(reg) = store::registry()
        && let Ok(Some(p)) = reg.find(&cwd)
    {
        let _ = reg.touch(&p.id);
    }
    let mut startup_error = None;
    let s = match wanted_transcript(&opts).and_then(|t| open_for(http, &opts, t, None)) {
        Ok(s) => Some(s),
        Err(e) => {
            let has_provider = Config::load().map(|c| !c.providers.is_empty()).unwrap_or(false);
            if has_provider {
                startup_error = Some(format!("{e:#}"));
            }
            None
        }
    };
    let mode = s.as_ref().map(|s| s.agent.mode()).unwrap_or(Mode::Ask);
    let mut eng = Engine {
        http,
        opts: &opts,
        s,
        mode,
        queue: VecDeque::new(),
        pending: Arc::new(Mutex::new(HashMap::new())),
        next_id: Arc::new(AtomicU64::new(0)),
    };
    emit(eng.ready());
    // Read commands only after `ready`, so every message (bad lines included) follows it; lines
    // sent earlier wait in the pipe.
    let (tx, mut rx) = mpsc::unbounded_channel::<Value>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if line.trim().is_empty() {
                continue;
            }
            match serde_json::from_str::<Value>(&line) {
                Ok(v) if v.is_object() => {
                    if tx.send(v).is_err() {
                        break;
                    }
                }
                Ok(_) => emit_error(&Value::Null, "bad_json", "each line must be a JSON object"),
                Err(e) => emit_error(&Value::Null, "bad_json", format!("not JSON: {e}")),
            }
        }
    });
    if let Some(e) = startup_error {
        emit_error(&Value::Null, "startup", e);
    }
    loop {
        if eng.s.is_some()
            && let Some(text) = eng.queue.pop_front()
        {
            if let Flow::Exit = request(&mut eng, text, &mut rx).await {
                break;
            }
            continue;
        }
        let Some(cmd) = rx.recv().await else { break };
        if let Flow::Exit = eng.handle(cmd).await {
            break;
        }
    }
    if let Some(s) = eng.s.as_mut() {
        let _ = s.persist();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_merges_tool_steps_into_the_answer() {
        let messages = vec![
            Message::user("read a.txt"),
            Message {
                role: Role::Assistant,
                parts: vec![
                    Part::Text { text: "Reading.".into() },
                    Part::ToolCall { id: "c1".into(), name: "fs_read".into(), arguments: json!({ "path": "a.txt" }) },
                ],
            },
            Message {
                role: Role::User,
                parts: vec![Part::ToolResult { call_id: "c1".into(), content: "hi".into(), is_error: false }],
            },
            Message::assistant("It says hi."),
        ];
        let h = history(&messages);
        assert_eq!(h.len(), 3, "the tool-results message is folded in: {h:?}");
        assert_eq!(h[1]["tools"][0], json!({ "tool": "fs_read", "subject": "a.txt", "ok": true }));
        assert_eq!(h[2]["text"], "It says hi.");
    }

    #[test]
    fn approvals_resolve_by_id() {
        let pending: Pending = Arc::new(Mutex::new(HashMap::new()));
        let (tx, mut rx) = oneshot::channel();
        pending.lock().expect("lock").insert("a1".into(), tx);
        assert!(resolve(&pending, &json!({ "id": "a2", "decision": "once" })).is_err());
        assert!(resolve(&pending, &json!({ "id": "a1", "decision": "maybe" })).is_err());
        resolve(&pending, &json!({ "id": "a1", "decision": "deny", "feedback": " use tabs " })).expect("resolve");
        assert_eq!(rx.try_recv().expect("answer"), Approval::Deny { feedback: Some("use tabs".into()) });
    }

    #[test]
    fn rules_list_instructions_policy_and_project_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("NASAQ.md"), "x".repeat(nasaq_agent_runtime::MAX_PROJECT_CHARS + 1)).unwrap();
        std::fs::create_dir(dir.path().join(".nasaq")).unwrap();
        std::fs::write(dir.path().join(".nasaq/policy.toml"), "[defaults]\nmode = \"ask\"\n").unwrap();
        let items = rules(dir.path());
        let names: Vec<_> = items.iter().map(|r| r["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["NASAQ.md", "AGENTS.md", "CLAUDE.md", ".nasaq/policy.toml", ".nasaq/project.toml"]);
        assert_eq!(items[0]["exists"], true);
        assert_eq!(items[0]["truncated"], true, "longer than the agent reads");
        assert_eq!(items[1]["exists"], false);
        assert_eq!(items[3]["kind"], "policy");
        assert_eq!(items[3]["exists"], true);
        assert_eq!(items[4]["exists"], false);
    }
}
