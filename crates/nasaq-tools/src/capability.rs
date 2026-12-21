//! Capability tools (pipeline.md §10.9, ADR 0014): one tool per capability a Hirfa declares. The
//! model fills in the capability's schema; this module picks the method (with the facts below),
//! runs it (a script with the JSON protocol in `hiraf/README.md`, a model through the [`Broker`],
//! an MCP tool, a skill's instructions, or a chain of these), falls through to the next method when
//! one can't do the job, and records what ran.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;
use std::time::Duration;

use base64::Engine as _;
use futures_util::future::BoxFuture;
use nasaq_domain::{Capability as Cap, Part, Subject, ToolSpec, Value};
use nasaq_platform::process::{self, GuardedChild, WriteGuard};
use nasaq_warsha::env;
use nasaq_warsha::{Capability, Catalog, Choice, CloudPolicy, ConnectionDef, Effect, Facts, Method, MethodKind, Run};
use serde_json::json;
use tokio::io::AsyncWriteExt;

use crate::{Tool, ToolContext, ToolOutput, truncate_middle};

/// Most attempts at one call: the chosen method and the ones it falls through to.
const MAX_METHODS: usize = 4;
const DEFAULT_TIMEOUT: u64 = 120;
const MAX_TEXT: usize = 30_000;

/// A model step for a capability (`kind = "model"`).
#[derive(Debug, Clone)]
pub struct ModelCall {
    /// The model capability: `text`, `vision`, `image`, `embed`.
    pub needs: String,
    /// The method's instructions plus the input.
    pub prompt: String,
    /// Pictures to look at (absolute paths inside the project).
    pub images: Vec<PathBuf>,
    /// Where to put generated files.
    pub out_dir: PathBuf,
}

/// What a model step produced.
#[derive(Debug, Clone, Default)]
pub struct ModelReply {
    pub text: String,
    /// Files written (absolute), e.g. a generated image.
    pub files: Vec<PathBuf>,
    /// `provider:model` that answered.
    pub model: String,
    pub cost_usd: Option<f64>,
}

/// The result of calling an MCP tool.
#[derive(Debug, Clone, Default)]
pub struct McpReply {
    pub text: String,
    pub images: Vec<(String, Vec<u8>)>,
    pub structured: Option<Value>,
    pub is_error: bool,
}

/// What capability tools need from the application: connections, models, settings, the log.
pub trait Broker: Send + Sync {
    /// The values of a connection that's set up (secrets included), or `None`.
    fn connection(&self, id: &str) -> Option<BTreeMap<String, String>>;
    /// Where a model with this capability runs, if one is reachable.
    fn model(&self, needs: &str) -> Option<Run>;
    /// The project's privacy setting.
    fn cloud(&self) -> CloudPolicy;
    /// A method pinned for this capability.
    fn pinned(&self, capability: &str) -> Option<String>;
    /// Runs a model step.
    fn run_model(&self, call: ModelCall) -> BoxFuture<'_, Result<ModelReply, String>>;
    /// Calls a tool on an MCP server.
    fn call_mcp<'a>(
        &'a self,
        def: &'a ConnectionDef,
        values: BTreeMap<String, String>,
        tool: &'a str,
        args: Value,
        timeout: Duration,
    ) -> BoxFuture<'a, Result<McpReply, String>>;
    /// Records an event (`capability.used`).
    fn record(&self, kind: &str, payload: Value);
}

/// Checks about this machine, done once per session.
#[derive(Default)]
pub(crate) struct FactCache {
    checks: Mutex<HashMap<String, bool>>,
    python: Mutex<Option<Option<String>>>,
}

impl FactCache {
    fn check(&self, key: &str, run: impl FnOnce() -> bool) -> bool {
        if let Some(v) = self.checks.lock().map(|m| m.get(key).copied()).ok().flatten() {
            return v;
        }
        let v = run();
        if let Ok(mut m) = self.checks.lock() {
            m.insert(key.to_string(), v);
        }
        v
    }

    /// The Python command that works here (`python3` or `python`).
    fn python(&self) -> Option<String> {
        if let Ok(mut p) = self.python.lock() {
            if let Some(found) = p.as_ref() {
                return found.clone();
            }
            let found = ["python3", "python"].into_iter().find(|c| succeeds(c, &["--version"])).map(str::to_string);
            *p = Some(found.clone());
            return found;
        }
        None
    }
}

fn succeeds(cmd: &str, args: &[&str]) -> bool {
    std::process::Command::new(cmd)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

struct ContextFacts<'a> {
    ctx: &'a ToolContext,
    broker: Option<&'a dyn Broker>,
    exclude: &'a [String],
    /// The Python this capability's scripts run with: its Hirfa's shared environment when that's
    /// ready, else the system one.
    python: Option<String>,
}

impl<'a> ContextFacts<'a> {
    fn new(cap: &Capability, ctx: &'a ToolContext, broker: Option<&'a dyn Broker>, exclude: &'a [String]) -> Self {
        Self { ctx, broker, exclude, python: python_for(cap, ctx) }
    }
}

/// The Python for `cap`'s scripts: its shared environment when ready, else the system Python.
fn python_for(cap: &Capability, ctx: &ToolContext) -> Option<String> {
    if !cap.requires.python_packages.is_empty()
        && let Some(py) = nasaq_warsha::env::find(env::Kind::Py, &cap.requires.python_packages).and_then(|e| e.python())
    {
        return Some(py.to_string_lossy().to_string());
    }
    ctx.facts.python()
}

/// `NODE_PATH` for `cap`'s scripts, when its Node packages are prepared.
fn node_path_for(cap: &Capability) -> Option<PathBuf> {
    if cap.requires.node_packages.is_empty() {
        return None;
    }
    nasaq_warsha::env::find(env::Kind::Node, &cap.requires.node_packages).map(|e| e.node_modules())
}

/// Builds `cap`'s shared environment the first time one of its methods needs a package the system
/// Python lacks. Returns a note for the answer, or `None` when nothing was needed.
async fn prepare_env(cap: &Capability, ctx: &ToolContext, broker: Option<&dyn Broker>) -> Option<String> {
    let pkgs = cap.requires.python_packages.clone();
    if pkgs.is_empty() || nasaq_warsha::env::find(env::Kind::Py, &pkgs).is_some() {
        return None;
    }
    let base = ctx.facts.python()?;
    let modules: Vec<String> = cap.methods.iter().flat_map(|m| m.imports.iter().cloned()).collect();
    let probe = ContextFacts { ctx, broker, exclude: &[], python: Some(base.clone()) };
    if modules.is_empty() || probe.imports(&modules) {
        return None; // The system Python already has everything.
    }
    let started = std::time::Instant::now();
    let built = tokio::task::spawn_blocking(move || nasaq_warsha::env::ensure(env::Kind::Py, &pkgs, Some(&base))).await;
    let secs = started.elapsed().as_secs();
    match built {
        Ok(Ok(e)) => {
            if let Some(b) = broker {
                b.record(
                    "hirfa.env.prepared",
                    json!({ "hirfa": cap.hirfa, "packages": e.marker.packages, "failed": e.marker.failed, "secs": secs }),
                );
            }
            let failed = if e.marker.failed.is_empty() {
                String::new()
            } else {
                format!(" ({} wouldn't install)", e.marker.failed.join(", "))
            };
            Some(format!("prepared {}'s Python packages once for every project in {secs}s{failed}", cap.hirfa))
        }
        Ok(Err(e)) => Some(format!("couldn't prepare {}'s packages: {e}", cap.hirfa)),
        Err(e) => Some(format!("couldn't prepare {}'s packages: {e}", cap.hirfa)),
    }
}

impl Facts for ContextFacts<'_> {
    fn runtime(&self, name: &str) -> bool {
        match name {
            "python" => self.python.is_some(),
            "node" => self.ctx.facts.check("node", || succeeds("node", &["--version"])),
            _ => false,
        }
    }
    fn imports(&self, modules: &[String]) -> bool {
        let Some(py) = self.python.clone() else { return false };
        let key = format!("import:{py}:{}", modules.join(","));
        self.ctx.facts.check(&key, || {
            let code = format!("import {}", modules.join(", "));
            succeeds(&py, &["-c", &code])
        })
    }
    fn connected(&self, id: &str) -> bool {
        self.broker.is_some_and(|b| b.connection(id).is_some())
    }
    fn model(&self, needs: &str) -> Option<Run> {
        self.broker.and_then(|b| b.model(needs))
    }
    fn cloud(&self) -> CloudPolicy {
        self.broker.map(|b| b.cloud()).unwrap_or(CloudPolicy::Never)
    }
    fn pinned(&self, capability: &str) -> Option<String> {
        self.broker.and_then(|b| b.pinned(capability))
    }
}

/// Like `nasaq_warsha::pick`, leaving out methods that already failed this call.
fn choose(cap: &Capability, facts: &ContextFacts<'_>) -> Result<Choice, Vec<(String, String)>> {
    if facts.exclude.is_empty() {
        return nasaq_warsha::pick(cap, facts);
    }
    let mut trimmed = cap.clone();
    trimmed.methods.retain(|m| !facts.exclude.contains(&m.id));
    nasaq_warsha::pick(&trimmed, facts)
}

/// One step's result, from a script's stdout or another method.
#[derive(Debug, Default, Clone)]
struct Step {
    ok: bool,
    text: String,
    files: Vec<String>,
    images: Vec<String>,
    data: Option<Value>,
    done: bool,
    error: String,
    /// The next method may do better (`retry: "next"`).
    next: bool,
    cost_usd: Option<f64>,
    model: Option<String>,
}

impl Step {
    fn fail(error: impl Into<String>, next: bool) -> Self {
        Self { ok: false, error: error.into(), next, ..Default::default() }
    }

    fn as_previous(&self) -> Value {
        json!({ "text": self.text, "files": self.files, "images": self.images, "data": self.data })
    }

    fn from_json(v: &Value) -> Self {
        let list = |k: &str| -> Vec<String> {
            v[k].as_array()
                .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
                .unwrap_or_default()
        };
        if v["ok"] == true {
            Self {
                ok: true,
                text: v["text"].as_str().unwrap_or("").to_string(),
                files: list("files"),
                images: list("images"),
                data: v.get("data").filter(|d| !d.is_null()).cloned(),
                done: v["done"] == true,
                ..Default::default()
            }
        } else {
            Self::fail(v["error"].as_str().unwrap_or("the method failed without saying why"), v["retry"] != "no")
        }
    }
}

/// A tool for one capability. It reads the catalog again on each call, so edited Hiraf are used.
pub struct CapabilityTool {
    id: String,
    name: String,
    summary: String,
    effect: Effect,
    input: Value,
}

impl CapabilityTool {
    /// The tool for `cap`.
    pub fn new(cap: &Capability) -> Self {
        Self {
            id: cap.id.clone(),
            name: cap.tool_name(),
            summary: cap.summary.clone(),
            effect: cap.effect,
            input: cap.input.clone(),
        }
    }

    fn lookup(&self, ctx: &ToolContext) -> Option<Capability> {
        Catalog::discover(ctx.root()).capability(&self.id).cloned()
    }

    fn choice(&self, ctx: &ToolContext) -> Option<(Capability, Choice)> {
        let cap = self.lookup(ctx)?;
        let facts = ContextFacts::new(&cap, ctx, ctx.broker.as_deref(), &[]);
        let choice = choose(&cap, &facts).ok()?;
        Some((cap, choice))
    }
}

impl Tool for CapabilityTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: self.name.clone(),
            description: format!(
                "{} NASAQ picks how to do it (a local script first, a service or a model when needed) \
                 and tells you what it used.",
                self.summary
            ),
            input_schema: self.input.clone(),
        }
    }

    fn capability(&self) -> Cap {
        match self.effect {
            Effect::Read => Cap::Read,
            Effect::Write => Cap::Write,
        }
    }

    fn subject(&self, args: &Value, ctx: &ToolContext) -> Subject {
        // A path in the input is what the call acts on, so file rules (secrets, deny lists) apply.
        if let Some(p) = args.get("path").and_then(Value::as_str) {
            return match ctx.resolve(p) {
                Ok(abs) => Subject::Path(ctx.display(&abs)),
                Err(_) => Subject::Path(p.to_string()),
            };
        }
        let how = match self.choice(ctx) {
            Some((_, c)) => format!("{} via {}", self.id, c.method),
            None => self.id.clone(),
        };
        Subject::Command(how)
    }

    fn must_ask(&self, _args: &Value, ctx: &ToolContext) -> Option<String> {
        let broker = ctx.broker.as_deref()?;
        if broker.cloud() != CloudPolicy::Ask {
            return None;
        }
        let (cap, choice) = self.choice(ctx)?;
        if !choice.uses_cloud() {
            return None;
        }
        let what: Vec<String> = choice
            .steps
            .iter()
            .zip(&choice.runs)
            .filter(|(_, r)| **r == Run::Cloud)
            .filter_map(|(s, _)| cap.method(s))
            .map(|m| match m.kind {
                MethodKind::Model => format!("a model ({})", m.needs.as_deref().unwrap_or("")),
                _ => m.connection.clone().unwrap_or_else(|| m.id.clone()),
            })
            .collect();
        Some(format!(
            "{} sends this request to {} (this project's privacy setting is \"ask\")",
            self.id,
            what.join(", ")
        ))
    }

    fn execute<'a>(&'a self, args: Value, ctx: &'a ToolContext) -> BoxFuture<'a, ToolOutput> {
        Box::pin(async move {
            let Some(cap) = self.lookup(ctx) else {
                return ToolOutput::err(format!("the capability `{}` isn't installed any more", self.id));
            };
            if let Err(errors) = validate(&cap.input, &args) {
                return ToolOutput::err(format!(
                    "The arguments don't match {}'s schema; fix them and call again:\n- {}",
                    self.name,
                    errors.join("\n- ")
                ));
            }
            run(&cap, args, ctx).await
        })
    }
}

fn validate(schema: &Value, args: &Value) -> Result<(), Vec<String>> {
    let Ok(v) = jsonschema::validator_for(schema) else { return Ok(()) };
    let errors: Vec<String> = v.iter_errors(args).map(|e| e.to_string()).take(8).collect();
    if errors.is_empty() { Ok(()) } else { Err(errors) }
}

/// Picks, runs, falls through, and records one call.
async fn run(cap: &Capability, input: Value, ctx: &ToolContext) -> ToolOutput {
    let broker = ctx.broker.as_deref();
    let mut failed: Vec<String> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    let out_dir = match nasaq_storage::local_dir(ctx.root(), &format!("out/{}", cap.id)) {
        Ok(d) => d,
        Err(e) => return ToolOutput::err(format!("couldn't create the output folder: {e}")),
    };
    if let Some(note) = prepare_env(cap, ctx, broker).await {
        notes.push(note);
    }
    for _ in 0..MAX_METHODS {
        let facts = ContextFacts::new(cap, ctx, broker, &failed);
        let choice = match choose(cap, &facts) {
            Ok(c) => c,
            Err(skipped) => {
                let mut why: Vec<String> = notes.clone();
                why.extend(skipped.iter().map(|(m, r)| format!("{m}: {r}")));
                record(broker, cap, None, false, &why, None);
                return ToolOutput::err(format!(
                    "{} can't run here:\n- {}\nTell the user what's missing (for example `nasaq connect add …`, \
                     installing a package, or connecting a model that can do it).",
                    cap.id,
                    why.join("\n- ")
                ));
            }
        };
        let result = run_choice(cap, &choice, &input, ctx, &out_dir).await;
        let cost = result.cost_usd;
        if result.ok {
            let mut skipped: Vec<String> = notes.clone();
            skipped.extend(choice.skipped.iter().map(|(m, r)| format!("{m}: {r}")));
            record(broker, cap, Some(&choice), true, &skipped, cost);
            return output(cap, &choice, result, &skipped, ctx);
        }
        notes.push(format!("{}: {}", choice.method, result.error));
        if !result.next {
            record(broker, cap, Some(&choice), false, &notes, cost);
            return ToolOutput::err(format!("{} via {} failed: {}", cap.id, choice.method, result.error));
        }
        failed.push(choice.method.clone());
    }
    record(broker, cap, None, false, &notes, None);
    ToolOutput::err(format!("{} failed with every method tried:\n- {}", cap.id, notes.join("\n- ")))
}

fn record(
    broker: Option<&dyn Broker>,
    cap: &Capability,
    choice: Option<&Choice>,
    ok: bool,
    skipped: &[String],
    cost: Option<f64>,
) {
    if let Some(b) = broker {
        b.record(
            "capability.used",
            json!({
                "capability": cap.id, "hirfa": cap.hirfa, "ok": ok,
                "method": choice.map(|c| c.method.clone()),
                "steps": choice.map(|c| c.steps.clone()),
                "runs": choice.map(|c| c.runs.iter().map(|r| r.name()).collect::<Vec<_>>()),
                "skipped": skipped, "cost_usd": cost,
            }),
        );
    }
}

/// Runs a choice: one method, or a chain's steps with each getting the previous result.
async fn run_choice(cap: &Capability, choice: &Choice, input: &Value, ctx: &ToolContext, out_dir: &Path) -> Step {
    let mut previous: Option<Step> = None;
    let mut texts: Vec<String> = Vec::new();
    let mut files: Vec<String> = Vec::new();
    let mut cost: Option<f64> = None;
    let mut models: Vec<String> = Vec::new();
    for (i, id) in choice.steps.iter().enumerate() {
        let Some(m) = cap.method(id) else { continue };
        let step = run_method(cap, m, input, previous.as_ref(), ctx, out_dir).await;
        if let Some(c) = step.cost_usd {
            cost = Some(cost.unwrap_or(0.0) + c);
        }
        if !step.ok {
            if i == 0 {
                return Step { cost_usd: cost, ..step };
            }
            // A later step failing keeps what the earlier ones made, and says so.
            texts.push(format!("[{id} didn't run: {}]", step.error));
            break;
        }
        if !step.text.is_empty() {
            texts.push(step.text.clone());
        }
        files.extend(step.files.iter().cloned());
        if let Some(m) = &step.model {
            models.push(m.clone());
        }
        let done = step.done;
        previous = Some(step);
        if done {
            break;
        }
    }
    let last = previous.unwrap_or_default();
    files.sort();
    files.dedup();
    Step {
        ok: true,
        text: texts.join("\n\n"),
        files,
        images: last.images,
        data: last.data,
        cost_usd: cost,
        model: (!models.is_empty()).then(|| models.join(", ")),
        ..Default::default()
    }
}

async fn run_method(
    cap: &Capability,
    m: &Method,
    input: &Value,
    previous: Option<&Step>,
    ctx: &ToolContext,
    out_dir: &Path,
) -> Step {
    let broker = ctx.broker.as_deref();
    let timeout = Duration::from_secs(m.timeout_secs.unwrap_or(DEFAULT_TIMEOUT).clamp(1, 1800));
    match m.kind {
        MethodKind::Tool | MethodKind::Service => {
            let connection = match (&m.connection, broker) {
                (Some(c), Some(b)) => match b.connection(c) {
                    Some(values) => Some(values),
                    None => return Step::fail(format!("connection `{c}` isn't set up"), true),
                },
                (Some(c), None) => return Step::fail(format!("connection `{c}` isn't available here"), true),
                (None, _) => None,
            };
            let stdin = json!({
                "input": input, "project": ctx.root(), "out_dir": out_dir,
                "previous": previous.map(Step::as_previous), "connection": connection, "skill_dir": cap.dir,
            });
            let secrets: Vec<String> =
                connection.map(|c| c.into_values().filter(|v| v.len() >= 6).collect()).unwrap_or_default();
            run_script(cap, m, &stdin, &secrets, ctx, timeout).await
        }
        MethodKind::Model => {
            let Some(b) = broker else { return Step::fail("no model is available here", true) };
            let mut images: Vec<PathBuf> =
                previous.map(|p| p.images.iter().filter_map(|i| ctx.resolve(i).ok()).collect()).unwrap_or_default();
            if images.is_empty()
                && m.needs.as_deref() == Some("vision")
                && let Some(p) = input.get("path").and_then(Value::as_str)
                && let Ok(abs) = ctx.resolve(p)
            {
                images.push(abs);
            }
            let mut prompt = m.prompt.clone().unwrap_or_default();
            prompt.push_str("\n\nInput (JSON):\n");
            prompt.push_str(&input.to_string());
            if let Some(p) = previous
                && !p.text.is_empty()
            {
                prompt.push_str("\n\nWhat the previous step found:\n");
                prompt.push_str(&truncate_middle(&p.text, 8000));
            }
            let call = ModelCall {
                needs: m.needs.clone().unwrap_or_default(),
                prompt,
                images,
                out_dir: out_dir.to_path_buf(),
            };
            match b.run_model(call).await {
                Ok(r) => Step {
                    ok: true,
                    text: r.text,
                    files: r.files.iter().map(|f| ctx.display(f)).collect(),
                    images: r.files.iter().filter(|f| is_picture(f)).map(|f| ctx.display(f)).collect(),
                    cost_usd: r.cost_usd,
                    model: Some(r.model),
                    ..Default::default()
                },
                Err(e) => Step::fail(e, true),
            }
        }
        MethodKind::Mcp => {
            let Some(b) = broker else { return Step::fail("MCP isn't available here", true) };
            let conn_id = m.connection.as_deref().unwrap_or("");
            let Some(values) = b.connection(conn_id) else {
                return Step::fail(format!("connection `{conn_id}` isn't set up"), true);
            };
            let cat = Catalog::discover(ctx.root());
            let Some(def) = cat.connection(conn_id) else {
                return Step::fail(format!("no Hirfa defines the connection `{conn_id}`"), true);
            };
            // `tool = "*"` (imported servers): the input names the tool and holds its arguments.
            let (tool, args) = match m.tool.as_deref() {
                Some("*") => match input["tool"].as_str().filter(|t| !t.is_empty()) {
                    Some(t) => {
                        (t.to_string(), input.get("arguments").cloned().unwrap_or_else(|| serde_json::json!({})))
                    }
                    None => return Step::fail("name the MCP tool to call in `tool`", false),
                },
                t => (t.unwrap_or("").to_string(), map_args(input, &m.map)),
            };
            match b.call_mcp(def, values, &tool, args, timeout).await {
                Ok(r) if !r.is_error => {
                    let mut images = Vec::new();
                    for (i, (media, bytes)) in r.images.iter().enumerate() {
                        let ext = if media.contains("jpeg") { "jpg" } else { "png" };
                        let path = out_dir.join(format!("mcp-{}-{i}.{ext}", std::process::id()));
                        if nasaq_storage::write_atomic(&path, bytes).is_ok() {
                            images.push(ctx.display(&path));
                        }
                    }
                    Step {
                        ok: true,
                        text: r.text,
                        images: images.clone(),
                        files: images,
                        data: r.structured,
                        ..Default::default()
                    }
                }
                Ok(r) => {
                    Step::fail(format!("the MCP tool reported an error: {}", truncate_middle(&r.text, 600)), false)
                }
                Err(e) => Step::fail(e, true),
            }
        }
        MethodKind::Instructions => {
            let dir = cap.dir.join(m.skill.as_deref().unwrap_or(Path::new("")));
            let cat = Catalog::discover(ctx.root());
            match cat.skills.iter().find(|s| s.dir == dir).map(|s| cat.load(&s.name)) {
                Some(Ok(text)) => Step {
                    ok: true,
                    text: format!(
                        "This capability is done by following a skill. Follow these instructions with your \
                         tools, using the input you gave:\n\n{text}"
                    ),
                    done: true,
                    ..Default::default()
                },
                _ => Step::fail("its SKILL.md couldn't be loaded", true),
            }
        }
        MethodKind::Chain => Step::fail("a chain can't run inside a chain", false),
    }
}

/// What one method of a capability produced, for callers that drive the methods themselves
/// (intake reads a document page by page and decides what may go to a model).
#[derive(Debug, Clone, Default)]
pub struct MethodResult {
    pub ok: bool,
    pub text: String,
    pub files: Vec<String>,
    pub images: Vec<String>,
    pub data: Option<Value>,
    pub error: String,
    /// The next method may do better.
    pub next: bool,
    pub cost_usd: Option<f64>,
    pub model: Option<String>,
}

impl From<Step> for MethodResult {
    fn from(s: Step) -> Self {
        Self {
            ok: s.ok,
            text: s.text,
            files: s.files,
            images: s.images,
            data: s.data,
            error: s.error,
            next: s.next,
            cost_usd: s.cost_usd,
            model: s.model,
        }
    }
}

/// Runs one method of `cap` by id, with `previous` as the earlier step's result and files written
/// to `out_dir` (inside the project; the capability's usual output folder when `None`). Nothing
/// is picked, installed or recorded: the caller decides (a model method goes through the
/// context's broker, so the caller's broker decides where it may run).
pub async fn run_one(
    cap: &Capability,
    method: &str,
    input: &Value,
    previous: Option<&MethodResult>,
    ctx: &ToolContext,
    out_dir: Option<&Path>,
) -> MethodResult {
    let Some(m) = cap.method(method) else {
        return Step::fail(format!("{} has no method `{method}`", cap.id), false).into();
    };
    let out_dir = match out_dir {
        Some(d) => d.to_path_buf(),
        None => match nasaq_storage::local_dir(ctx.root(), &format!("out/{}", cap.id)) {
            Ok(d) => d,
            Err(e) => return Step::fail(format!("couldn't create the output folder: {e}"), false).into(),
        },
    };
    let prev = previous.map(|p| Step {
        ok: p.ok,
        text: p.text.clone(),
        files: p.files.clone(),
        images: p.images.clone(),
        data: p.data.clone(),
        ..Default::default()
    });
    run_method(cap, m, input, prev.as_ref(), ctx, &out_dir).await.into()
}

/// The input with fields renamed per a method's `map`.
fn map_args(input: &Value, map: &BTreeMap<String, String>) -> Value {
    let Some(obj) = input.as_object() else { return input.clone() };
    Value::Object(obj.iter().map(|(k, v)| (map.get(k).cloned().unwrap_or_else(|| k.clone()), v.clone())).collect())
}

fn is_picture(p: &Path) -> bool {
    matches!(
        p.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref(),
        Some("png" | "jpg" | "jpeg" | "gif" | "webp")
    )
}

async fn read_pipe(pipe: Option<impl tokio::io::AsyncRead + Unpin>) -> Vec<u8> {
    let mut buf = Vec::new();
    if let Some(mut p) = pipe {
        let _ = tokio::io::AsyncReadExt::read_to_end(&mut p, &mut buf).await;
    }
    buf
}

/// Runs a `tool` or `service` script with the JSON protocol.
async fn run_script(
    cap: &Capability,
    m: &Method,
    stdin: &Value,
    secrets: &[String],
    ctx: &ToolContext,
    timeout: Duration,
) -> Step {
    let Some(entry) = &m.entry else { return Step::fail("no script", false) };
    let script = cap.dir.join(entry);
    let program = match script.extension().and_then(|e| e.to_str()) {
        Some("py") => match python_for(cap, ctx) {
            Some(p) => p,
            None => return Step::fail("Python isn't installed", true),
        },
        Some("js" | "mjs" | "cjs") => "node".to_string(),
        _ => return Step::fail("no runtime for this script", true),
    };
    let mut cmd = tokio::process::Command::new(&program);
    cmd.arg(&script)
        .current_dir(ctx.root())
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUTF8", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if let Some(nm) = node_path_for(cap) {
        cmd.env("NODE_PATH", nm);
    }
    let guard = ctx.write_guard().then(|| WriteGuard::for_project(ctx.root()));
    let GuardedChild { mut child, tree, .. } = match process::spawn(&mut cmd, guard.as_ref()) {
        Ok(g) => g,
        Err(e) => return Step::fail(format!("couldn't start {program}: {e}"), true),
    };
    let body = stdin.to_string();
    let (mut sin, mut sout, mut serr) = (child.stdin.take(), child.stdout.take(), child.stderr.take());
    let work = async {
        let write = async {
            if let Some(mut s) = sin.take() {
                let _ = s.write_all(body.as_bytes()).await;
                let _ = s.shutdown().await;
            }
        };
        let (_, out, err, status) = tokio::join!(write, read_pipe(sout.take()), read_pipe(serr.take()), async {
            let s = child.wait().await;
            tree.kill();
            s
        });
        (out, err, status)
    };
    let (out, err, status) = match tokio::time::timeout(timeout, work).await {
        Ok(r) => r,
        Err(_) => {
            tree.kill();
            return Step::fail(format!("timed out after {}s", timeout.as_secs()), true);
        }
    };
    let redact = |s: &str| -> String {
        let mut s = s.to_string();
        for secret in secrets {
            s = s.replace(secret.as_str(), "[secret]");
        }
        s
    };
    let stdout = redact(&String::from_utf8_lossy(&out));
    let stderr = redact(&String::from_utf8_lossy(&err));
    let parsed = stdout
        .trim()
        .lines()
        .rev()
        .find_map(|l| serde_json::from_str::<Value>(l.trim()).ok())
        .or_else(|| serde_json::from_str::<Value>(stdout.trim()).ok());
    match parsed {
        Some(v) if v.is_object() => {
            let mut step = Step::from_json(&v);
            step.text = redact(&step.text);
            step.error = redact(&step.error);
            step
        }
        _ => {
            let code = status.ok().and_then(|s| s.code());
            let tail: String = stderr.trim().chars().rev().take(800).collect::<Vec<_>>().into_iter().rev().collect();
            Step::fail(
                format!(
                    "the script gave no result (exit {code:?}){}",
                    if tail.is_empty() { String::new() } else { format!(": {tail}") }
                ),
                true,
            )
        }
    }
}

/// The tool result: what ran, the text, the files, pictures to look at.
fn output(cap: &Capability, choice: &Choice, step: Step, skipped: &[String], ctx: &ToolContext) -> ToolOutput {
    let runs: Vec<&str> = choice.runs.iter().map(|r| r.name()).collect();
    let mut head = format!("{} via {} ({})", cap.id, choice.steps.join(" → "), runs.join(", "));
    if let Some(m) = &step.model {
        head.push_str(&format!(", model {m}"));
    }
    if let Some(c) = step.cost_usd {
        head.push_str(&format!(", ${c:.4}"));
    }
    let mut body = head;
    if !step.files.is_empty() {
        body.push_str(&format!("\nFiles: {}", step.files.join(", ")));
    }
    if let Some(d) = &step.data {
        body.push_str(&format!("\nData: {}", truncate_middle(&d.to_string(), 4000)));
    }
    if !step.text.is_empty() {
        body.push_str("\n\n");
        body.push_str(&truncate_middle(&step.text, MAX_TEXT));
    }
    if !skipped.is_empty() {
        body.push_str(&format!("\n\n(Not used: {})", skipped.join("; ")));
    }
    let mut out = ToolOutput::ok(body);
    // Pictures the last step left for a model to look at go to the model (a reading capability).
    if cap.effect == Effect::Read {
        for rel in step.images.iter().take(4) {
            let Ok(abs) = ctx.resolve(rel) else { continue };
            let Ok(bytes) = std::fs::read(&abs) else { continue };
            if bytes.len() as u64 > crate::image::MAX_BYTES {
                continue;
            }
            if let Some(media) = crate::image::sniff(&bytes) {
                out.images.push(Part::Image {
                    media_type: media.into(),
                    data: base64::engine::general_purpose::STANDARD.encode(&bytes),
                });
            }
        }
    }
    out
}

/// What would run for `cap` here now, or why nothing can.
pub fn preview(cap: &Capability, ctx: &ToolContext) -> Result<Choice, Vec<(String, String)>> {
    choose(cap, &ContextFacts::new(cap, ctx, ctx.broker.as_deref(), &[]))
}

/// One tool per capability in the project's catalog, skipping names the built-in tools use.
pub fn tools_for(root: &Path, taken: &[String]) -> Vec<CapabilityTool> {
    Catalog::discover(root)
        .capabilities
        .iter()
        .filter(|c| !taken.contains(&c.tool_name()))
        .map(CapabilityTool::new)
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[derive(Default)]
    struct FakeBroker {
        cloud: Option<CloudPolicy>,
        image_model: bool,
        events: Mutex<Vec<Value>>,
    }

    impl Broker for FakeBroker {
        fn connection(&self, id: &str) -> Option<BTreeMap<String, String>> {
            (id == "svc").then(|| BTreeMap::from([("key".to_string(), "sk-very-secret-123".to_string())]))
        }
        fn model(&self, needs: &str) -> Option<Run> {
            (needs == "image" && self.image_model).then_some(Run::Cloud)
        }
        fn cloud(&self) -> CloudPolicy {
            self.cloud.unwrap_or(CloudPolicy::Allow)
        }
        fn pinned(&self, _: &str) -> Option<String> {
            None
        }
        fn run_model(&self, call: ModelCall) -> BoxFuture<'_, Result<ModelReply, String>> {
            Box::pin(async move {
                let path = call.out_dir.join("made.png");
                std::fs::write(&path, [0x89, b'P', b'N', b'G']).map_err(|e| e.to_string())?;
                Ok(ModelReply {
                    text: "drew it".into(),
                    files: vec![path],
                    model: "fake:img".into(),
                    cost_usd: Some(0.04),
                })
            })
        }
        fn call_mcp<'a>(
            &'a self,
            def: &'a ConnectionDef,
            _: BTreeMap<String, String>,
            tool: &'a str,
            args: Value,
            _: Duration,
        ) -> BoxFuture<'a, Result<McpReply, String>> {
            // Echoes what it was asked, so tests can check the tool and arguments.
            Box::pin(async move {
                Ok(McpReply {
                    text: format!("{} called {tool} with {args}", def.id),
                    images: Vec::new(),
                    structured: None,
                    is_error: false,
                })
            })
        }
        fn record(&self, kind: &str, payload: Value) {
            self.events.lock().unwrap().push(json!({ "kind": kind, "payload": payload }));
        }
    }

    const MANIFEST: &str = r#"[hirfa]
id = "kit"

[[provides.capability]]
id = "image.create"
summary = "Make an image."
input = "schema.json"
  [[provides.capability.method]]
  id = "draw"
  kind = "tool"
  entry = "draw.py"
  [[provides.capability.method]]
  id = "model"
  kind = "model"
  run = "cloud"
  needs = "image"
  cost = "tokens"

[[provides.capability]]
id = "web.search"
summary = "Search."
effect = "read"
  [[provides.capability.method]]
  id = "svc"
  kind = "service"
  run = "cloud"
  entry = "svc.py"
  connection = "svc"
"#;

    // Draws only `spec`; a bare prompt is for the next method. Writes into out_dir.
    const DRAW: &str = r#"import json, sys, os
req = json.load(sys.stdin)
inp = req["input"]
if "spec" not in inp:
    print(json.dumps({"ok": False, "error": "only a spec can be drawn locally", "retry": "next"}))
    sys.exit(0)
if inp["spec"] == "bad":
    print(json.dumps({"ok": False, "error": "spec is not valid", "retry": "no"}))
    sys.exit(0)
out = os.path.join(req["out_dir"], "circle.png")
open(out, "wb").write(b"\x89PNG")
print(json.dumps({"ok": True, "text": "a circle", "files": [os.path.relpath(out, req["project"]).replace("\\", "/")]}))
"#;

    // Echoes its key in text and stderr: both must come back redacted.
    const SVC: &str = r#"import json, sys
req = json.load(sys.stdin)
key = req["connection"]["key"]
print("using " + key, file=sys.stderr)
print(json.dumps({"ok": True, "text": "results for " + req["input"]["query"] + " with " + key}))
"#;

    fn project() -> (tempfile::TempDir, ToolContext, Arc<FakeBroker>) {
        let d = tempfile::tempdir().unwrap();
        let kit = d.path().join(".nasaq/hiraf/kit");
        std::fs::create_dir_all(&kit).unwrap();
        std::fs::write(kit.join("hirfa.toml"), MANIFEST).unwrap();
        std::fs::write(
            kit.join("schema.json"),
            r#"{"type":"object","properties":{"spec":{"type":"string"},"prompt":{"type":"string"}},"additionalProperties":false}"#,
        )
        .unwrap();
        std::fs::write(kit.join("draw.py"), DRAW).unwrap();
        std::fs::write(kit.join("svc.py"), SVC).unwrap();
        let broker = Arc::new(FakeBroker { image_model: true, ..Default::default() });
        let ctx = ToolContext::new(d.path()).unwrap().with_write_guard(false).with_broker(broker.clone());
        (d, ctx, broker)
    }

    fn python_here() -> bool {
        FactCache::default().python().is_some()
    }

    #[tokio::test]
    async fn a_local_script_runs_first_and_falls_through_to_a_model_when_it_cant() {
        if !python_here() {
            eprintln!("skipped: no Python on this machine");
            return;
        }
        let (d, ctx, broker) = project();
        let reg = crate::ToolRegistry::for_project(d.path());
        let tool = reg.get("image_create").expect("a tool per capability");

        let out = tool.execute(json!({ "spec": "circle" }), &ctx).await;
        assert!(!out.is_error, "{}", out.content);
        assert!(out.content.starts_with("image.create via draw (local)"), "{}", out.content);
        assert!(out.content.contains(".nasaq/local/out/image.create/circle.png"), "{}", out.content);

        let out = tool.execute(json!({ "prompt": "a cat" }), &ctx).await;
        assert!(!out.is_error, "{}", out.content);
        assert!(out.content.contains("via model (cloud), model fake:img, $0.0400"), "{}", out.content);
        assert!(
            out.content.contains("draw: only a spec can be drawn locally"),
            "says why draw wasn't used: {}",
            out.content
        );

        let out = tool.execute(json!({ "spec": "bad" }), &ctx).await;
        assert!(
            out.is_error && out.content.contains("spec is not valid"),
            "no fall-through for bad input: {}",
            out.content
        );
        let out = tool.execute(json!({ "colour": "red" }), &ctx).await;
        assert!(out.is_error && out.content.contains("schema"), "{}", out.content);

        let events = broker.events.lock().unwrap();
        assert_eq!(events.len(), 3, "the schema error never ran a method");
        assert_eq!(events[1]["payload"]["method"], "model");
        assert_eq!(events[1]["payload"]["cost_usd"], 0.04);
    }

    #[tokio::test]
    async fn secrets_never_come_back_and_cloud_calls_ask_first() {
        if !python_here() {
            eprintln!("skipped: no Python on this machine");
            return;
        }
        let (d, ctx, _) = project();
        let reg = crate::ToolRegistry::for_project(d.path());
        let search = reg.get("web_search").unwrap();
        assert_eq!(search.capability(), Cap::Read);
        let out = search.execute(json!({ "query": "rust" }), &ctx).await;
        assert!(!out.is_error, "{}", out.content);
        assert!(!out.content.contains("sk-very-secret-123"), "{}", out.content);
        assert!(out.content.contains("[secret]"), "{}", out.content);
        assert_eq!(search.must_ask(&json!({}), &ctx), None, "privacy allow");

        let broker = Arc::new(FakeBroker { cloud: Some(CloudPolicy::Ask), ..Default::default() });
        let ctx = ToolContext::new(d.path()).unwrap().with_broker(broker);
        let why = search.must_ask(&json!({ "query": "x" }), &ctx).expect("cloud + ask");
        assert!(why.contains("svc") && why.contains("\"ask\""), "{why}");

        let never = Arc::new(FakeBroker { cloud: Some(CloudPolicy::Never), ..Default::default() });
        let ctx = ToolContext::new(d.path()).unwrap().with_broker(never);
        let out = search.execute(json!({ "query": "x" }), &ctx).await;
        assert!(out.is_error && out.content.contains("cloud: never"), "{}", out.content);
    }

    #[tokio::test]
    async fn an_imported_mcp_server_takes_the_tool_name_from_the_input() {
        let d = tempfile::tempdir().unwrap();
        let imp = &nasaq_warsha::mcp_import::parse(r#"{"mcpServers": {"svc": {"command": "svc-mcp"}}}"#).unwrap()[0];
        let dir = d.path().join(".nasaq/hiraf").join(imp.hirfa_id());
        for (rel, text) in &imp.files {
            std::fs::create_dir_all(dir.join(rel).parent().unwrap()).unwrap();
            std::fs::write(dir.join(rel), text).unwrap();
        }
        let ctx = ToolContext::new(d.path()).unwrap().with_broker(Arc::new(FakeBroker::default()));
        let reg = crate::ToolRegistry::for_project(d.path());
        let tool = reg.get("mcp_svc").expect("one tool for the server");
        assert_eq!(tool.capability(), Cap::Write, "MCP tools can change things, so they're approved like writes");
        let out = tool.execute(json!({ "tool": "read_file", "arguments": { "path": "a.txt" } }), &ctx).await;
        assert!(!out.is_error, "{}", out.content);
        assert!(out.content.contains(r#"svc called read_file with {"path":"a.txt"}"#), "{}", out.content);
        let out = tool.execute(json!({ "arguments": {} }), &ctx).await;
        assert!(out.is_error, "the tool name is required: {}", out.content);
    }

    #[test]
    fn writing_capabilities_act_on_their_path_so_file_rules_apply() {
        let (d, ctx, _) = project();
        let reg = crate::ToolRegistry::for_project(d.path());
        let tool = reg.get("image_create").unwrap();
        assert_eq!(tool.capability(), Cap::Write);
        assert_eq!(tool.subject(&json!({ "path": ".env" }), &ctx), Subject::Path(".env".into()));
        assert!(reg.get("fs_read").is_some(), "built-in tools stay");
    }
}

#[cfg(test)]
mod map_tests {
    #[test]
    fn mcp_arguments_are_renamed_by_the_methods_map() {
        let map = std::collections::BTreeMap::from([("count".to_string(), "max_results".to_string())]);
        let out = super::map_args(&serde_json::json!({ "query": "rust", "count": 3 }), &map);
        assert_eq!(out, serde_json::json!({ "query": "rust", "max_results": 3 }));
    }
}
