//! Project commands for front ends that work at any time, even while a request runs: the rule
//! files, the canvas layout, the pipeline's stages and runs, and live events. Front ends never
//! read or write these files themselves (docs/plan/engine-protocol.md), so this module and its
//! tests are where that behaviour lives.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use nasaq_domain::Value;
use nasaq_pipeline::Pipeline;
use serde_json::json;
use tokio::task::AbortHandle;

use crate::store;

/// Rule files a front end may write in a project: the instruction files and the permission rules.
const WRITABLE: [&str; 4] = ["NASAQ.md", "AGENTS.md", "CLAUDE.md", ".nasaq/policy.toml"];
/// The user's default files for every project (beside `config.json`).
const DEFAULT_FILES: [(&str, &str); 2] = [("instructions", "NASAQ.md"), ("policy", "policy.toml")];

pub use crate::settings_api::Scope;

/// Starting content for `write_rule` with `create: true`.
pub fn starter(name: &str, scope: Scope) -> Option<&'static str> {
    Some(match (scope, name) {
        (Scope::Project, "NASAQ.md") => {
            "# Rules for NASAQ in this project\n\n\
             NASAQ reads this file at the start of every request in this folder, after your defaults for\n\
             every project. Where the two differ, this file wins. Keep it short and specific.\n\n\
             ## What this project is\n- \n\n\
             ## How to work here\n- Build: \n- Test: \n- Style: \n\n\
             ## Never\n- \n"
        }
        (Scope::Project, ".nasaq/policy.toml") => {
            "# Permission rules for this project. Built-in rules always apply first: secret files and\n\
             # destructive commands are denied, and read-only commands are allowed. Your default rules\n\
             # for every project apply too, unless `inherit = false`.\n\n\
             [defaults]\nmode = \"ask\"   # plan, ask, auto or bypass\n# inherit = false   # ignore your default rules here\n\n\
             # Run without asking.\n# [[allow]]\n# tool = \"shell.run\"\n# match = [\"npm test*\", \"npm run build*\"]\n\n\
             # Always ask first, even in auto mode.\n# [[ask]]\n# tool = \"shell.run\"\n# match = [\"git push*\"]\n\n\
             # Never allowed.\n# [[deny]]\n# tool = \"fs.write\"\n# match = [\"*.lock\"]\n"
        }
        (Scope::Default, "NASAQ.md") => {
            "# My rules for every project\n\n\
             NASAQ reads this before each project's own NASAQ.md, in every folder. Put here what is true\n\
             everywhere; a project's file wins where they differ.\n\n\
             ## How I like to work\n- Language: \n- Style: \n\n\
             ## Never\n- \n"
        }
        (Scope::Default, "policy.toml") => {
            "# My permission rules for every project. Built-in rules apply first; each project's\n\
             # .nasaq/policy.toml adds its own rules and may set its own mode.\n\n\
             [defaults]\nmode = \"ask\"   # plan, ask, auto or bypass\n\n\
             # Run without asking, in every project.\n# [[allow]]\n# tool = \"shell.run\"\n# match = [\"git status*\", \"git diff*\"]\n\n\
             # Always ask first.\n# [[ask]]\n# tool = \"shell.run\"\n# match = [\"git push*\"]\n\n\
             # Never allowed.\n# [[deny]]\n# tool = \"shell.run\"\n# match = [\"npm publish*\"]\n"
        }
        _ => return None,
    })
}

fn is_policy(name: &str) -> bool {
    name == ".nasaq/policy.toml" || name == "policy.toml"
}

/// The rule files: the user's defaults for every project (`scope: default`), then this project's
/// instructions, permission rules and project file (`scope: project`). A project file that doesn't
/// exist inherits the default.
pub fn rules(root: &Path) -> Vec<Value> {
    let mut items = Vec::new();
    for (kind, name) in DEFAULT_FILES {
        let Ok(path) = crate::config::defaults_file(name) else { continue };
        let chars = std::fs::read_to_string(&path).map(|t| t.chars().count()).ok();
        items.push(json!({
            "scope": "default", "kind": kind, "name": name, "path": path, "exists": chars.is_some(),
            "truncated": kind == "instructions" && chars.is_some_and(|c| c > nasaq_agent_runtime::MAX_PROJECT_CHARS),
            "starter": true,
        }));
    }
    for name in nasaq_agent_runtime::PROJECT_FILES {
        let path = root.join(name);
        let chars = std::fs::read_to_string(&path).map(|t| t.chars().count()).ok();
        items.push(json!({
            "scope": "project", "kind": "instructions", "name": name, "path": path, "exists": chars.is_some(),
            "truncated": chars.is_some_and(|c| c > nasaq_agent_runtime::MAX_PROJECT_CHARS),
            "starter": starter(name, Scope::Project).is_some(),
        }));
    }
    for (kind, name) in [("policy", ".nasaq/policy.toml"), ("project", ".nasaq/project.toml")] {
        let path = root.join(name);
        let mut item = json!({ "scope": "project", "kind": kind, "name": name, "path": path, "exists": path.is_file(),
                               "truncated": false, "starter": starter(name, Scope::Project).is_some() });
        if kind == "policy" {
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let inherit =
                toml::from_str::<toml::Table>(&text).ok().and_then(|t| t.get("defaults")?.get("inherit")?.as_bool())
                    != Some(false);
            item["inherit"] = json!(inherit);
        }
        items.push(item);
    }
    items
}

fn rule_path(root: &Path, name: &str, scope: Scope) -> Result<PathBuf> {
    match scope {
        Scope::Default => {
            if !DEFAULT_FILES.iter().any(|(_, n)| *n == name) {
                bail!("`{name}` isn't one of your default files (NASAQ.md or policy.toml)");
            }
            crate::config::defaults_file(name)
        }
        Scope::Project => {
            let known = nasaq_agent_runtime::PROJECT_FILES.contains(&name)
                || name.starts_with(".nasaq/") && name.ends_with(".toml");
            if !known || !rules(root).iter().any(|r| r["name"] == name && r["scope"] == "project") {
                bail!("`{name}` isn't one of this project's rule files");
            }
            Ok(root.join(name))
        }
    }
}

fn writable(name: &str, scope: Scope) -> bool {
    scope == Scope::Default || WRITABLE.contains(&name)
}

/// `rule`: a rule file's text (empty when it doesn't exist yet).
pub fn read_rule(root: &Path, name: &str, scope: Scope) -> Result<Value> {
    let path = rule_path(root, name, scope)?;
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e).with_context(|| format!("couldn't read {}", path.display())),
    };
    Ok(json!({ "type": "rule", "scope": scope_name(scope), "name": name, "path": path, "text": text,
               "read_only": !writable(name, scope) }))
}

fn scope_name(scope: Scope) -> &'static str {
    match scope {
        Scope::Default => "default",
        Scope::Project => "project",
    }
}

/// How `write_rule` gets the text: given, the starter, or a copy of the user's default file.
pub enum Source<'a> {
    Text(&'a str),
    Starter,
    FromDefault,
}

/// Writes a rule file atomically; permission rules are checked first. `Starter` and `FromDefault`
/// refuse to replace a file that exists.
pub fn write_rule(root: &Path, name: &str, scope: Scope, source: Source<'_>) -> Result<()> {
    let path = rule_path(root, name, scope)?;
    if !writable(name, scope) {
        bail!("`{name}` is managed by NASAQ and can't be edited here");
    }
    let copied;
    let text = match source {
        Source::Text(t) => t,
        Source::Starter | Source::FromDefault if path.exists() => bail!("{name} already exists"),
        Source::Starter => starter(name, scope).unwrap_or(""),
        Source::FromDefault => {
            let default = match (scope, name) {
                (Scope::Project, "NASAQ.md") => "NASAQ.md",
                (Scope::Project, ".nasaq/policy.toml") => "policy.toml",
                _ => bail!("only a project's NASAQ.md and .nasaq/policy.toml start from your defaults"),
            };
            copied = std::fs::read_to_string(crate::config::defaults_file(default)?)
                .map_err(|_| anyhow!("you have no default {default} yet"))?;
            &copied
        }
    };
    if is_policy(name) {
        nasaq_policy::Policy::from_toml(text, None).map_err(|e| anyhow!("{e}"))?;
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("couldn't create {}", dir.display()))?;
    }
    nasaq_storage::write_atomic(&path, text.as_bytes()).with_context(|| format!("couldn't write {}", path.display()))
}

/// Deletes a rule file: a project's file then inherits the default again.
pub fn delete_rule(root: &Path, name: &str, scope: Scope) -> Result<()> {
    let path = rule_path(root, name, scope)?;
    if !writable(name, scope) {
        bail!("`{name}` is managed by NASAQ and can't be removed here");
    }
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e).with_context(|| format!("couldn't remove {}", path.display())),
    }
}

fn layout_path(root: &Path) -> PathBuf {
    root.join(".nasaq").join("canvas").join("layout.json")
}

/// The canvas layout, or the default when there's none (or it's unreadable).
pub fn get_layout(root: &Path) -> Value {
    let default = json!({ "schema": 1, "nodes": {}, "viewport": { "x": 0.0, "y": 0.0, "zoom": 1.0 } });
    let Ok(text) = std::fs::read_to_string(layout_path(root)) else { return default };
    match serde_json::from_str::<Value>(&text) {
        Ok(v) if v["nodes"].is_object() => v,
        _ => default,
    }
}

/// Saves the canvas layout: `nodes` (id → `{x, y}`) and `viewport` (`{x, y, zoom}`).
pub fn save_layout(root: &Path, layout: &Value) -> Result<()> {
    let nodes = layout["nodes"].as_object().ok_or_else(|| anyhow!("`layout.nodes` must be an object"))?;
    for (id, n) in nodes {
        if !(n["x"].is_number() && n["y"].is_number()) {
            bail!("node `{id}` needs numbers `x` and `y`");
        }
    }
    let viewport = match &layout["viewport"] {
        Value::Null => json!({ "x": 0.0, "y": 0.0, "zoom": 1.0 }),
        v if v["x"].is_number() && v["y"].is_number() && v["zoom"].is_number() => v.clone(),
        _ => bail!("`layout.viewport` needs numbers `x`, `y` and `zoom`"),
    };
    let doc = json!({ "schema": 1, "nodes": nodes, "viewport": viewport });
    let path = layout_path(root);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("couldn't create {}", dir.display()))?;
    }
    let text = serde_json::to_string_pretty(&doc)? + "\n";
    nasaq_storage::write_atomic(&path, text.as_bytes()).with_context(|| format!("couldn't write {}", path.display()))
}

/// `stages`: the pipeline's stages in order.
pub fn stages(root: &Path, http: &reqwest::Client) -> Value {
    json!({ "type": "stages", "items": pipeline(root, http).list() })
}

/// The pipeline a front end runs: the built stages, gate G0 left to `approve_source_read`.
fn pipeline(root: &Path, http: &reqwest::Client) -> Pipeline {
    crate::intake::pipeline(root, http, Arc::new(nasaq_intake::Later))
}

/// How a front end receives messages.
pub type Emit = fn(Value);

/// Live state for one engine: the event subscription and the running stage, if any.
pub struct Live {
    root: PathBuf,
    emit: Emit,
    subscription: Mutex<Option<AbortHandle>>,
    stage_running: Arc<AtomicBool>,
    role_running: Arc<AtomicBool>,
    /// Execution: the brick being built and the builder's actions waiting for a person.
    exec: Arc<crate::exec::Slot>,
    http: reqwest::Client,
    /// The front end's interface sounds (`sound`).
    player: nasaq_platform::sound::Player,
}

impl Drop for Live {
    fn drop(&mut self) {
        self.unsubscribe();
    }
}

impl Live {
    /// Live state for the project in `root`, sending messages with `emit`.
    pub fn new(root: PathBuf, emit: Emit, http: reqwest::Client) -> Self {
        Self {
            root,
            emit,
            subscription: Mutex::new(None),
            stage_running: Arc::new(AtomicBool::new(false)),
            role_running: Arc::new(AtomicBool::new(false)),
            exec: Arc::new(crate::exec::Slot::default()),
            http,
            player: nasaq_platform::sound::Player::new(),
        }
    }

    /// Hosts again, in the background, the waves runs of this folder left with no live host.
    pub fn resume_runs(&self) {
        let (root, http, slot, emit) = (self.root.clone(), self.http.clone(), self.exec.clone(), self.emit);
        tokio::spawn(async move {
            crate::exec::waves::resume_attached(&root, &http, &slot, emit).await;
        });
    }

    fn reply(&self, req: &Value, mut v: Value) {
        if !req.is_null() {
            v["req"] = req.clone();
        }
        (self.emit)(v);
    }

    /// Starts role `role` on `input` in the background: replies `ok` first, then `role_*`
    /// messages follow. `model`: a binding for this run only.
    pub fn run_role(&self, role: &str, input: &str, model: Option<&str>, req: &Value) -> Result<()> {
        let def = nasaq_roles::get(role)?;
        if !def.available {
            bail!("role `{role}` can't run yet: its stage isn't built");
        }
        if input.trim().is_empty() {
            bail!("`run_role` needs `input` text");
        }
        if self.role_running.swap(true, Ordering::SeqCst) {
            self.reply(req, json!({ "type": "error", "code": "busy", "message": "a role is already running" }));
            return Ok(());
        }
        self.reply(req, json!({ "type": "ok" }));
        let (root, emit, running, http) = (self.root.clone(), self.emit, self.role_running.clone(), self.http.clone());
        let (role, input, model) = (role.to_string(), input.to_string(), model.map(String::from));
        tokio::spawn(async move {
            emit(json!({ "type": "role_started", "role": role }));
            let result = crate::roles::run(&http, &root, &role, &input, model.as_deref(), |u| {
                let mut m = serde_json::to_value(&u).unwrap_or(Value::Null);
                if let Some(t) = m["type"].as_str().map(|t| format!("role_{t}")) {
                    m["type"] = json!(t);
                    m["role"] = json!(role);
                    emit(m);
                }
            })
            .await;
            let msg = match result {
                Ok(out) => {
                    let r = &out.resolved;
                    let mut m = json!({ "type": "role_finished", "role": role, "provider": r.provider, "model": r.model,
                                        "source": r.source, "skipped": r.skipped, "cost_usd": out.cost_usd });
                    match out.run {
                        Ok(run) => {
                            m["outcome"] = json!("done");
                            m["output"] = run.output;
                            m["attempts"] = json!(run.attempts);
                            m["input_tokens"] = json!(run.usage.input_tokens);
                            m["output_tokens"] = json!(run.usage.output_tokens);
                        }
                        Err(e) => {
                            let u = e.usage();
                            m["outcome"] = json!("failed");
                            m["error"] = json!(e.to_string());
                            m["input_tokens"] = json!(u.input_tokens);
                            m["output_tokens"] = json!(u.output_tokens);
                        }
                    }
                    m
                }
                Err(e) => {
                    json!({ "type": "role_finished", "role": role, "outcome": "failed", "error": format!("{e:#}") })
                }
            };
            emit(msg);
            running.store(false, Ordering::SeqCst);
        });
        Ok(())
    }

    /// Sends an `event` message for each new event in the folder's log, from any process, until
    /// [`Live::unsubscribe`]. `after`: start after this `seq` (default: only new events).
    pub fn subscribe(&self, after: Option<u64>) -> Result<()> {
        let log = store::events(&self.root)?;
        let mut cursor = match after {
            Some(a) => a,
            None => log.latest_seq()?,
        };
        let emit = self.emit;
        let task = tokio::spawn(async move {
            loop {
                match log.since(cursor, 500) {
                    Ok(items) if !items.is_empty() => {
                        for e in items {
                            cursor = cursor.max(e.seq);
                            emit(json!({ "type": "event", "item": e }));
                        }
                        continue; // There may be more right away.
                    }
                    Ok(_) => {}
                    Err(e) => emit(json!({ "type": "error", "code": "warning", "message": format!("events: {e}") })),
                }
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
        });
        if let Ok(mut s) = self.subscription.lock()
            && let Some(old) = s.replace(task.abort_handle())
        {
            old.abort();
        }
        Ok(())
    }

    /// Stops sending `event` messages.
    pub fn unsubscribe(&self) {
        if let Ok(mut s) = self.subscription.lock()
            && let Some(old) = s.take()
        {
            old.abort();
        }
    }

    /// Starts stage `stage` in the background: replies `ok` with the run id (tagged `req`) first,
    /// then the `stage_*` messages follow.
    pub fn run_stage(&self, stage: &str, input: Value, req: &Value) -> Result<()> {
        // `init` reports its steps as `env_step` messages, as with `env_apply`.
        let emit = self.emit;
        let host = crate::exec::AppExec::serve(&self.http, Arc::new(emit), self.exec.clone());
        let pipeline = pipeline(&self.root, &self.http)
            .replace(Arc::new(crate::muassis::stage(&self.http, Some(Arc::new(self.emit)))))
            .replace(Arc::new(nasaq_banna::stage::Banna { host }));
        pipeline.runnable(stage)?;
        if self.stage_running.swap(true, Ordering::SeqCst) {
            let mut busy = json!({ "type": "error", "code": "busy", "message": "a stage is already running" });
            if !req.is_null() {
                busy["req"] = req.clone();
            }
            (self.emit)(busy);
            return Ok(());
        }
        let log = match store::events(&self.root) {
            Ok(l) => Arc::new(Mutex::new(l)),
            Err(e) => {
                self.stage_running.store(false, Ordering::SeqCst);
                return Err(e);
            }
        };
        let run = nasaq_pipeline::new_run_id();
        let mut ok = json!({ "type": "ok", "run": run });
        if !req.is_null() {
            ok["req"] = req.clone();
        }
        (self.emit)(ok);
        let (root, emit, running, stage, id) =
            (self.root.clone(), self.emit, self.stage_running.clone(), stage.to_string(), run.clone());
        tokio::spawn(async move {
            let result = pipeline.run(id.clone(), &stage, input, &root, log, move |u| emit(u.message())).await;
            if let Err(e) = result {
                emit(json!({ "type": "stage_finished", "run": id, "stage": stage, "outcome": "failed",
                             "artifacts": [], "error": e.to_string() }));
            }
            running.store(false, Ordering::SeqCst);
        });
        Ok(())
    }

    /// The project commands that work at any time; `None` when `cmd` isn't one of them.
    /// `Some(Ok(Value::Null))`: already replied.
    pub fn handle(&self, cmd: &Value) -> Option<Result<Value>> {
        let root = &self.root;
        let ok = || json!({ "type": "ok" });
        let env = crate::intake::api::Env { root, emit: self.emit, http: &self.http, running: &self.stage_running };
        if let Some(r) = crate::intake::api::handle(&env, cmd) {
            return Some(r);
        }
        let env = crate::plan::api::Env { root, emit: self.emit, http: &self.http, running: &self.stage_running };
        if let Some(r) = crate::plan::api::handle(&env, cmd) {
            return Some(r);
        }
        let env = crate::assign::api::Env { root, emit: self.emit, http: &self.http, running: &self.stage_running };
        if let Some(r) = crate::assign::api::handle(&env, cmd) {
            return Some(r);
        }
        let env = crate::muassis::api::Env { root, emit: self.emit, http: &self.http, running: &self.stage_running };
        if let Some(r) = crate::muassis::api::handle(&env, cmd) {
            return Some(r);
        }
        let env = crate::existing::api::Env { root, emit: self.emit, http: &self.http, running: &self.stage_running };
        if let Some(r) = crate::existing::api::handle(&env, cmd) {
            return Some(r);
        }
        let env = crate::exec::api::Env { root, emit: self.emit, http: &self.http, slot: &self.exec };
        if let Some(r) = crate::exec::api::handle(&env, cmd) {
            return Some(r);
        }
        Some(match cmd["cmd"].as_str()? {
            "list_rules" => Ok(json!({ "type": "rules", "items": rules(root) })),
            "read_rule" => Scope::parse(cmd["scope"].as_str())
                .and_then(|scope| read_rule(root, cmd["name"].as_str().unwrap_or(""), scope)),
            "write_rule" => Scope::parse(cmd["scope"].as_str()).and_then(|scope| {
                let source = match (cmd["text"].as_str(), cmd["create"].as_bool() == Some(true), cmd["from"].as_str()) {
                    (_, true, Some("default")) => Source::FromDefault,
                    (_, true, _) => Source::Starter,
                    (Some(t), false, _) => Source::Text(t),
                    (None, false, _) => bail!("`write_rule` needs `text` or `create: true`"),
                };
                write_rule(root, cmd["name"].as_str().unwrap_or(""), scope, source).map(|()| ok())
            }),
            "delete_rule" => Scope::parse(cmd["scope"].as_str())
                .and_then(|scope| delete_rule(root, cmd["name"].as_str().unwrap_or(""), scope))
                .map(|()| ok()),
            "get_settings" => crate::settings_api::get(root),
            "sound" => crate::settings_api::sound_cmd(&self.player, root, cmd["name"].as_str().unwrap_or("")),
            "set_setting" => Scope::parse(cmd["scope"].as_str())
                .and_then(|scope| {
                    crate::settings_api::set(root, cmd["key"].as_str().unwrap_or(""), scope, cmd["value"].as_str())
                })
                .map(|from| json!({ "type": "ok", "from": from })),
            "setup_status" => crate::setup::status(root, cmd["lang"].as_str().unwrap_or("en")).map(|s| {
                let mut v = json!({ "type": "setup_status" });
                v.as_object_mut().map(|o| s.as_object().map(|m| o.extend(m.clone())));
                v
            }),
            "list_capabilities" => crate::capabilities::list_capabilities(root, &reqwest::Client::new())
                .map(|items| json!({ "type": "capabilities", "items": items })),
            "list_connections" => crate::capabilities::list_connections(root)
                .map(|items| json!({ "type": "connections", "items": items })),
            "add_connection" => {
                let values: BTreeMap<String, String> = cmd["values"]
                    .as_object()
                    .map(|o| o.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect())
                    .unwrap_or_default();
                crate::capabilities::add_connection(root, cmd["id"].as_str().unwrap_or(""), &values).map(|()| ok())
            }
            "remove_connection" => {
                crate::capabilities::remove_connection(root, cmd["id"].as_str().unwrap_or("")).map(|()| ok())
            }
            "list_hiraf" => Ok(json!({ "type": "hiraf", "items": crate::hiraf::list(root) })),
            "inspect_hirfa" => crate::hiraf::inspect(
                cmd["source"].as_str().unwrap_or(""),
                root,
                (cmd["scope"] == "project").then_some(root.as_path()),
            )
            .map(|h| json!({ "type": "hirfa_preview", "hirfa": h })),
            "install_hirfa" => crate::hiraf::install_from(
                cmd["source"].as_str().unwrap_or(""),
                root,
                (cmd["scope"] == "project").then_some(root.as_path()),
                cmd["replace"].as_bool() == Some(true),
            )
            .map(|h| json!({ "type": "hirfa_installed", "hirfa": h })),
            "set_hirfa_enabled" => crate::hiraf::set_enabled(
                root,
                cmd["id"].as_str().unwrap_or(""),
                cmd["enabled"].as_bool().unwrap_or(true),
                cmd["scope"] == "project",
            )
            .map(|()| ok()),
            "remove_hirfa" => crate::hiraf::remove(
                root,
                cmd["id"].as_str().unwrap_or(""),
                cmd["version"].as_str(),
                cmd["scope"] == "project",
            )
            .map(|gone| json!({ "type": "ok", "removed": gone })),
            "pin_hirfa" => crate::hiraf::pin(root, cmd["id"].as_str().unwrap_or(""), cmd["version"].as_str())
                .map(|p| json!({ "type": "ok", "pin": p })),
            "unpin_hirfa" => crate::hiraf::unpin(root, cmd["id"].as_str().unwrap_or("")).map(|()| ok()),
            "prepare_hirfa_env" => {
                let (root, emit, req) = (root.clone(), self.emit, cmd["req"].clone());
                let ids: Vec<String> = cmd["id"].as_str().map(|s| vec![s.to_string()]).unwrap_or_default();
                tokio::task::spawn_blocking(move || {
                    let mut v = match crate::hiraf::prepare_envs(&root, &ids) {
                        Ok(items) => json!({ "type": "hirfa_env_prepared", "items": items }),
                        Err(e) => json!({ "type": "error", "code": "failed", "message": format!("{e:#}") }),
                    };
                    if !req.is_null() {
                        v["req"] = req;
                    }
                    emit(v);
                });
                Ok(Value::Null)
            }
            "verify_hiraf" => {
                crate::hiraf::verify(root).map(|items| json!({ "type": "hiraf_verified", "items": items }))
            }
            "import_mcp" => {
                crate::hiraf::import_mcp(root, cmd["text"].as_str().unwrap_or(""), cmd["scope"] == "project")
                    .map(|items| json!({ "type": "mcp_imported", "items": items }))
            }
            "test_connection" => {
                let (root, http, emit, id, req) = (
                    root.clone(),
                    self.http.clone(),
                    self.emit,
                    cmd["id"].as_str().unwrap_or("").to_string(),
                    cmd["req"].clone(),
                );
                tokio::spawn(async move {
                    let mut v = match crate::hiraf::test_connection(&root, &http, &id).await {
                        Ok(r) => json!({ "type": "connection_tested", "result": r }),
                        Err(e) => json!({ "type": "error", "code": "failed", "message": format!("{e:#}") }),
                    };
                    if !req.is_null() {
                        v["req"] = req;
                    }
                    emit(v);
                });
                Ok(Value::Null)
            }
            "remove_provider" => {
                crate::settings_api::remove_provider(cmd["name"].as_str().unwrap_or("")).map(|()| ok())
            }
            "list_dir" => crate::files_api::list_dir(root, cmd["path"].as_str().unwrap_or("")),
            "read_file" => {
                crate::files_api::read_file(root, cmd["path"].as_str().unwrap_or(""), cmd["max_bytes"].as_u64())
            }
            "open_path" => crate::files_api::open_path(
                root,
                cmd["path"].as_str().unwrap_or(""),
                cmd["reveal"].as_bool() == Some(true),
            )
            .map(|()| ok()),
            "check_policy" => nasaq_policy::Policy::from_toml(cmd["text"].as_str().unwrap_or(""), None)
                .map(|_| ok())
                .map_err(|e| anyhow!("{e}")),
            "get_layout" => Ok(json!({ "type": "layout", "layout": get_layout(root) })),
            "save_layout" => save_layout(root, &cmd["layout"]).map(|()| ok()),
            "list_stages" => Ok(stages(root, &self.http)),
            "run_stage" => self
                .run_stage(cmd["stage"].as_str().unwrap_or(""), cmd["input"].clone(), &cmd["req"])
                .map(|()| Value::Null),
            "subscribe_events" => self.subscribe(cmd["after"].as_u64()).map(|()| ok()),
            "list_roles" => crate::config::Config::load()
                .and_then(|cfg| crate::roles::list(&cfg, root))
                .map(|items| json!({ "type": "roles", "items": items })),
            "list_routes" => crate::config::Config::load()
                .and_then(|cfg| crate::roles::routes(&cfg, root))
                .map(|items| json!({ "type": "routes", "items": items })),
            "set_role" | "set_route" => {
                let scope =
                    if cmd["scope"] == "project" { crate::roles::Scope::Project } else { crate::roles::Scope::Global };
                let name = cmd[if cmd["cmd"] == "set_role" { "role" } else { "route" }].as_str().unwrap_or("");
                let what = if cmd["cmd"] == "set_role" {
                    crate::roles::Change::Role(name)
                } else {
                    crate::roles::Change::Route(name)
                };
                // `binding: null` (or missing) goes back to the default.
                crate::roles::change(root, scope, what, cmd["binding"].as_str())
                    .map(|before| json!({ "type": "ok", "from": before }))
            }
            "set_route_strategy" => {
                let scope =
                    if cmd["scope"] == "project" { crate::roles::Scope::Project } else { crate::roles::Scope::Global };
                crate::roles::set_strategy(root, scope, cmd["strategy"].as_str())
                    .map(|before| json!({ "type": "ok", "from": before }))
            }
            "run_role" => self
                .run_role(
                    cmd["role"].as_str().unwrap_or(""),
                    cmd["input"].as_str().unwrap_or(""),
                    cmd["model"].as_str(),
                    &cmd["req"],
                )
                .map(|()| Value::Null),
            "unsubscribe_events" => {
                self.unsubscribe();
                Ok(ok())
            }
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_list_instructions_policy_and_project_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("NASAQ.md"), "x".repeat(nasaq_agent_runtime::MAX_PROJECT_CHARS + 1)).unwrap();
        std::fs::create_dir(dir.path().join(".nasaq")).unwrap();
        std::fs::write(dir.path().join(".nasaq/policy.toml"), "[defaults]\nmode = \"ask\"\n").unwrap();
        let items = rules(dir.path());
        let items: Vec<_> = items.into_iter().filter(|r| r["scope"] == "project").collect();
        let names: Vec<_> = items.iter().map(|r| r["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["NASAQ.md", "AGENTS.md", "CLAUDE.md", ".nasaq/policy.toml", ".nasaq/project.toml"]);
        assert_eq!(items[0]["truncated"], true, "longer than the agent reads");
        assert_eq!(items[1]["exists"], false);
        assert_eq!(items[3]["exists"], true);
        assert_eq!(items[4]["exists"], false);
    }

    #[test]
    fn rules_are_created_from_starters_read_written_and_checked() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        assert_eq!(read_rule(root, "NASAQ.md", Scope::Project).unwrap()["text"], "");
        write_rule(root, "NASAQ.md", Scope::Project, Source::Starter).unwrap();
        assert!(
            read_rule(root, "NASAQ.md", Scope::Project).unwrap()["text"]
                .as_str()
                .unwrap()
                .starts_with("# Rules for NASAQ")
        );
        let again = write_rule(root, "NASAQ.md", Scope::Project, Source::Starter).unwrap_err();
        assert!(format!("{again}").contains("already exists"), "a starter never replaces a file");

        write_rule(root, ".nasaq/policy.toml", Scope::Project, Source::Starter).unwrap();
        nasaq_policy::Policy::load(root, None).expect("the starter is valid");
        let bad =
            write_rule(root, ".nasaq/policy.toml", Scope::Project, Source::Text("[defaults]\nmode = \"sometimes\"\n"))
                .unwrap_err();
        assert!(format!("{bad}").contains("sometimes"));
        assert!(
            read_rule(root, ".nasaq/policy.toml", Scope::Project).unwrap()["text"]
                .as_str()
                .unwrap()
                .contains("mode = \"ask\""),
            "a rejected write leaves the file as it was"
        );
        write_rule(root, "NASAQ.md", Scope::Project, Source::Text("Use tabs.\n")).unwrap();
        assert_eq!(read_rule(root, "NASAQ.md", Scope::Project).unwrap()["text"], "Use tabs.\n");
        delete_rule(root, "NASAQ.md", Scope::Project).unwrap();
        assert!(!root.join("NASAQ.md").exists(), "deleted: the project inherits the default again");
        delete_rule(root, "NASAQ.md", Scope::Project).expect("deleting twice is fine");
    }

    #[test]
    fn only_rule_files_can_be_read_or_written() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("secret.txt"), "x").unwrap();
        assert!(read_rule(root, "secret.txt", Scope::Project).is_err());
        assert!(read_rule(root, "../outside.md", Scope::Project).is_err());
        assert!(write_rule(root, "src/main.rs", Scope::Project, Source::Text("x")).is_err());
        assert!(
            write_rule(root, ".nasaq/project.toml", Scope::Project, Source::Text("x")).is_err(),
            "managed by NASAQ"
        );
        assert_eq!(read_rule(root, ".nasaq/project.toml", Scope::Project).unwrap()["read_only"], true);
        assert!(read_rule(root, "../outside.md", Scope::Default).is_err(), "only NASAQ.md and policy.toml");
        assert!(delete_rule(root, ".nasaq/project.toml", Scope::Project).is_err(), "managed by NASAQ");
    }

    #[test]
    fn layout_round_trips_and_bad_layouts_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        assert_eq!(get_layout(root)["viewport"]["zoom"], 1.0);
        let layout =
            json!({ "nodes": { "plan": { "x": 10, "y": -4.5 } }, "viewport": { "x": 1, "y": 2, "zoom": 0.75 } });
        save_layout(root, &layout).unwrap();
        let back = get_layout(root);
        assert_eq!(back["schema"], 1);
        assert_eq!(back["nodes"]["plan"]["y"], -4.5);
        assert_eq!(back["viewport"]["zoom"], 0.75);
        assert!(save_layout(root, &json!({ "nodes": [] })).is_err());
        assert!(save_layout(root, &json!({ "nodes": { "a": { "x": "1" } } })).is_err());
        std::fs::write(layout_path(root), "not json").unwrap();
        assert_eq!(get_layout(root)["nodes"], json!({}), "an unreadable layout falls back to the default");
    }
}
