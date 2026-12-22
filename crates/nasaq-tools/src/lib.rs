//! Capability registry and the built-in tools (plan §13.2).
//!
//! Every path a tool touches is resolved inside the workspace root; paths
//! that escape it (via `..`, absolute paths or symlinks) are refused.

pub mod capability;
mod fs;
mod image;
pub mod sandbox;
pub mod scope;
mod search;
pub mod secrets;
mod shell;
mod skill;
mod source;
mod todo;

use std::collections::{BTreeMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

use futures_util::future::BoxFuture;
use nasaq_domain::{Capability, Subject, ToolSpec, Value};
use serde::{Deserialize, Serialize};

pub use capability::{Broker, CapabilityTool, McpReply, MethodResult, ModelCall, ModelReply, run_one};
pub use scope::{PROTECTED, TouchSet, protected};
pub use shell::{container_shell, shell_name};
pub use skill::skills_prompt;
pub use todo::{Todo, TodoStatus, render as render_todos};

/// What a tool hands back to the model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolOutput {
    pub content: String,
    pub is_error: bool,
    /// Pictures for the model to look at (`Part::Image`), sent after the tool results.
    pub images: Vec<nasaq_domain::Part>,
}

impl ToolOutput {
    pub fn ok(content: impl Into<String>) -> Self {
        Self { content: content.into(), is_error: false, images: Vec::new() }
    }
    pub fn err(content: impl Into<String>) -> Self {
        Self { content: content.into(), is_error: true, images: Vec::new() }
    }
}

/// Shared state for one agent session.
pub struct ToolContext {
    root: PathBuf,
    /// Files the agent has read (or written) this session; writes to existing
    /// files require a prior read.
    seen: Mutex<HashSet<PathBuf>>,
    pub todos: Mutex<Vec<Todo>>,
    /// Run shell commands below the write guard (Linux; `nasaq_platform::process`).
    write_guard: bool,
    /// The note that the write guard is unavailable was shown this session.
    guard_note_shown: AtomicBool,
    /// Connections, models and settings for capability tools; `None` runs only local scripts.
    pub(crate) broker: Option<std::sync::Arc<dyn Broker>>,
    /// Runtime and package checks, once per session.
    pub(crate) facts: capability::FactCache,
    /// A brick's touch set: the file tools write only inside it, and never [`PROTECTED`] paths.
    write_scope: Option<TouchSet>,
    /// The project whose sources `source_read` and `source_search` read, when the workspace is a
    /// worktree of it (sources stay in the project's `.nasaq/local/`).
    sources_root: Option<PathBuf>,
    /// The secret values in the workspace's own secret files, read on first use.
    known: std::sync::OnceLock<secrets::Known>,
    /// Commands run without the secret-looking variables of NASAQ's own environment.
    pub(crate) clean_env: bool,
    /// Command patterns of a person's allow rules that name `git push`; a plain push they match
    /// passes the command guard (`nasaq_policy::guard::command_must_ask_allowing`).
    pub(crate) push_rules: Vec<String>,
    /// The container tier (ADR 0028): `shell_run` runs its commands here instead of on the host.
    sandbox: Option<sandbox::Sandbox>,
}

impl ToolContext {
    pub fn new(root: impl AsRef<Path>) -> std::io::Result<Self> {
        Ok(Self {
            root: dunce::canonicalize(root)?,
            seen: Mutex::new(HashSet::new()),
            todos: Mutex::new(Vec::new()),
            write_guard: !nasaq_platform::process::write_guard_disabled_by_env(),
            guard_note_shown: AtomicBool::new(false),
            broker: None,
            facts: capability::FactCache::default(),
            write_scope: None,
            sources_root: None,
            known: std::sync::OnceLock::new(),
            clean_env: false,
            push_rules: Vec::new(),
            sandbox: None,
        })
    }

    /// Run commands without the secret-looking variables of NASAQ's own environment (a builder:
    /// its secrets come only from the connections its brick names).
    pub fn with_clean_env(mut self) -> Self {
        self.clean_env = true;
        self
    }

    /// Run `shell_run` commands in `sandbox` (the container tier) instead of on the host.
    pub fn with_sandbox(mut self, sandbox: sandbox::Sandbox) -> Self {
        self.sandbox = Some(sandbox);
        self
    }

    /// The container commands run in, when the brick runs on the container tier.
    pub fn sandbox(&self) -> Option<&sandbox::Sandbox> {
        self.sandbox.as_ref()
    }

    /// Let a plain `git push` that one of `patterns` matches pass the command guard
    /// (`nasaq_policy::Policy::push_allow_patterns`).
    pub fn set_push_rules(&mut self, patterns: Vec<String>) {
        self.push_rules = patterns;
    }

    /// `text` with secrets hidden: the known patterns, secret environment values, and the values
    /// in the workspace's own secret files; and whether anything was hidden. Every tool's output
    /// passes through this before the model sees it.
    pub fn redact(&self, text: &str) -> (String, bool) {
        let known = self.known.get_or_init(|| secrets::Known::scan(&self.root));
        secrets::redact_with(text, &known.values)
    }

    /// Why a file tool's write (`args.path`) must ask a person whatever the mode: NASAQ's own
    /// records and permission files when no brick scope refuses them, and approval records.
    pub fn write_must_ask(&self, args: &Value) -> Option<String> {
        let raw = args.get("path").and_then(Value::as_str)?;
        let rel = self.display(&self.resolve(raw).ok()?);
        nasaq_policy::guard::path_must_ask(&rel, self.write_scope.is_none() && protected(&rel))
    }

    /// Limit the file tools' writes to `touches` (a brick's touch set) and keep them off
    /// [`PROTECTED`] paths, whatever the permission mode.
    pub fn with_write_scope(mut self, touches: TouchSet) -> Self {
        self.write_scope = Some(touches);
        self
    }

    /// Read sources from the project at `root` instead of the workspace.
    pub fn with_sources_root(mut self, root: &Path) -> Self {
        self.sources_root = Some(root.to_path_buf());
        self
    }

    /// The folder whose `.nasaq/` holds the sources.
    pub fn sources_root(&self) -> &Path {
        self.sources_root.as_deref().unwrap_or(&self.root)
    }

    /// Whether the file tools may write `path` (resolved inside the workspace): `Err` says why
    /// not. Without a write scope everything in the workspace may be written.
    pub fn check_write(&self, path: &Path) -> Result<(), String> {
        let Some(scope) = &self.write_scope else { return Ok(()) };
        let rel = self.display(path);
        if protected(&rel) {
            return Err(format!(
                "Refused: `{rel}` is NASAQ's or Git's own record; a builder never writes it. Don't retry."
            ));
        }
        if !scope.matches(&rel) {
            return Err(format!(
                "Refused: `{rel}` is outside the brick's touch set ({}). Only those paths may change; \
                 if the brick truly needs this file, say so in your report instead of writing it.",
                scope.patterns().join(", ")
            ));
        }
        Ok(())
    }

    /// Give capability tools the application's connections, models and settings.
    pub fn with_broker(mut self, broker: std::sync::Arc<dyn Broker>) -> Self {
        self.broker = Some(broker);
        self
    }

    /// Turn the command write guard off when `on` is false (`--no-command-guard`). It is on
    /// unless `NASAQ_COMMAND_GUARD=off`.
    pub fn with_write_guard(mut self, on: bool) -> Self {
        self.write_guard &= on;
        self
    }

    /// Whether shell commands run below the write guard.
    pub fn write_guard(&self) -> bool {
        self.write_guard
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Resolve a model-supplied path inside the workspace.
    pub fn resolve(&self, raw: &str) -> Result<PathBuf, String> {
        let raw = raw.trim();
        if raw.is_empty() {
            return Err("path is empty".into());
        }
        let joined = if Path::new(raw).is_absolute() { PathBuf::from(raw) } else { self.root.join(raw) };
        let lexical = normalize(&joined);
        // Follow symlinks on the longest existing prefix.
        let mut existing = lexical.as_path();
        let mut tail = Vec::new();
        while !existing.exists() {
            match (existing.parent(), existing.file_name()) {
                (Some(parent), Some(name)) => {
                    tail.push(name.to_owned());
                    existing = parent;
                }
                _ => break,
            }
        }
        let mut real = dunce::canonicalize(existing).unwrap_or_else(|_| existing.to_path_buf());
        for name in tail.into_iter().rev() {
            real.push(name);
        }
        if !real.starts_with(&self.root) {
            return Err(format!("`{raw}` is outside the workspace ({})", self.root.display()));
        }
        Ok(real)
    }

    /// Workspace-relative display path with forward slashes.
    pub fn display(&self, path: &Path) -> String {
        let rel = path.strip_prefix(&self.root).unwrap_or(path);
        let s = rel.to_string_lossy().replace('\\', "/");
        if s.is_empty() { ".".into() } else { s }
    }

    fn mark_seen(&self, path: &Path) {
        self.seen.lock().unwrap().insert(path.to_path_buf());
    }

    fn was_seen(&self, path: &Path) -> bool {
        self.seen.lock().unwrap().contains(path)
    }
}

fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

pub trait Tool: Send + Sync {
    fn spec(&self) -> ToolSpec;
    fn capability(&self) -> Capability;
    /// The resource this call acts on, workspace-relative where possible.
    fn subject(&self, args: &Value, ctx: &ToolContext) -> Subject;
    fn execute<'a>(&'a self, args: Value, ctx: &'a ToolContext) -> BoxFuture<'a, ToolOutput>;
    /// A reason the user must approve this call whatever the mode says (except bypass), e.g. data
    /// leaving the machine when the project's privacy setting is "ask".
    fn must_ask(&self, _args: &Value, _ctx: &ToolContext) -> Option<String> {
        None
    }
}

/// Read a string argument.
pub(crate) fn arg_str<'a>(args: &'a Value, key: &str) -> Result<&'a str, ToolOutput> {
    match args.get(key) {
        Some(Value::String(s)) => Ok(s),
        Some(_) => Err(ToolOutput::err(format!("`{key}` must be a string"))),
        None if args.is_string() => Err(ToolOutput::err("arguments were not valid JSON")),
        None => Err(ToolOutput::err(format!("missing required argument `{key}`"))),
    }
}

pub(crate) fn path_subject(args: &Value, ctx: &ToolContext, key: &str) -> Subject {
    match args.get(key).and_then(Value::as_str) {
        Some(p) => match ctx.resolve(p) {
            Ok(abs) => Subject::Path(ctx.display(&abs)),
            Err(_) => Subject::Path(p.to_string()),
        },
        None => Subject::None,
    }
}

/// Shorten long output, keeping the head and tail.
pub fn truncate_middle(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        return s.to_string();
    }
    let head: String = s.chars().take(max_chars * 2 / 3).collect();
    let tail: String = s.chars().skip(count - max_chars / 3).collect();
    format!("{head}\n\n… [{} characters omitted] …\n\n{tail}", count - max_chars)
}

/// The tools available to an agent, by wire name.
pub struct ToolRegistry {
    tools: BTreeMap<String, Box<dyn Tool>>,
}

impl ToolRegistry {
    pub fn builtin() -> Self {
        let list: Vec<Box<dyn Tool>> = vec![
            Box::new(fs::Read),
            Box::new(fs::Write),
            Box::new(fs::Edit),
            Box::new(image::View),
            Box::new(search::Glob),
            Box::new(search::Grep),
            Box::new(shell::Run::default()),
            Box::new(skill::Read),
            Box::new(source::Read),
            Box::new(source::Search),
            Box::new(todo::TodoWrite),
        ];
        Self { tools: list.into_iter().map(|t| (t.spec().name, t)).collect() }
    }

    /// The built-in tools plus one tool per capability the project's Hiraf declare.
    pub fn for_project(root: &Path) -> Self {
        let mut reg = Self::builtin();
        let taken: Vec<String> = reg.tools.keys().cloned().collect();
        for t in capability::tools_for(root, &taken) {
            reg.tools.insert(t.spec().name, Box::new(t));
        }
        reg
    }

    /// Adds `tool`, replacing a tool of the same name.
    pub fn insert(&mut self, tool: Box<dyn Tool>) {
        self.tools.insert(tool.spec().name, tool);
    }

    pub fn get(&self, name: &str) -> Option<&dyn Tool> {
        self.tools.get(name).map(|t| t.as_ref())
    }

    /// Specs to send to the model, optionally only read-only tools.
    pub fn specs(&self, read_only: bool) -> Vec<ToolSpec> {
        self.tools.values().filter(|t| !read_only || t.capability() == Capability::Read).map(|t| t.spec()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_confines_to_root() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("src")).unwrap();
        let ctx = ToolContext::new(dir.path()).unwrap();
        assert!(ctx.resolve("src/new.rs").is_ok());
        assert!(ctx.resolve("src/../new.rs").is_ok());
        assert!(ctx.resolve("../escape.txt").is_err());
        assert!(ctx.resolve("src/../../escape.txt").is_err());
        let outside = dir.path().parent().unwrap().join("outside.txt");
        assert!(ctx.resolve(&outside.to_string_lossy()).is_err());
        assert_eq!(ctx.display(&ctx.resolve("src/a.rs").unwrap()), "src/a.rs");
    }

    #[test]
    fn tool_names_are_wire_safe() {
        let re = regex::Regex::new("^[a-zA-Z0-9_-]{1,64}$").unwrap();
        for s in ToolRegistry::builtin().specs(false) {
            assert!(re.is_match(&s.name), "{}", s.name);
            assert_eq!(s.input_schema["type"], "object");
        }
    }

    #[test]
    fn truncates_middle() {
        let s = "a".repeat(100) + &"b".repeat(100);
        let t = truncate_middle(&s, 30);
        assert!(t.starts_with("aaaa") && t.ends_with("bbbb") && t.contains("omitted"));
    }
}
