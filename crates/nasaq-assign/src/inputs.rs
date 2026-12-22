//! What the assigner reads besides the plan (pipeline.md §7.1): the model pool, the Hiraf catalog,
//! the project's budget and policy settings, and facts about the project's files. The application
//! builds the pool and the catalog (it knows the keys and the installed Hiraf); settings and facts
//! are read from the project folder here.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use nasaq_mimar::Plan;
use serde::{Deserialize, Serialize};

use crate::model::{CapSource, Isolation};

/// USD per million tokens.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Price {
    pub input: f64,
    pub output: f64,
    /// Prompt-cache reads; billed as `input` when `None`.
    #[serde(default)]
    pub cached_input: Option<f64>,
}

/// A model bricks may be given: reachable with the user's keys and allowed by `[pool]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PoolModel {
    /// `provider:model`.
    pub id: String,
    /// Runs on this computer.
    pub local: bool,
    /// `text`, `vision`, `tools`, `embed`, `image`.
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub context_tokens: Option<u64>,
    /// `None`: unknown, never guessed.
    #[serde(default)]
    pub price: Option<Price>,
}

impl PoolModel {
    /// Whether the model is known to accept images.
    pub fn has(&self, cap: &str) -> bool {
        self.capabilities.iter().any(|c| c == cap)
    }
}

/// The models Al-Muwazzi may choose from, and what the routes mean.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Pool {
    pub models: Vec<PoolModel>,
    /// Route name → `provider:model` (`[routes]`, narrowest layer first).
    #[serde(default)]
    pub routes: BTreeMap<String, String>,
    /// The connected default model, the last thing a brick falls back to.
    #[serde(default)]
    pub default_model: Option<String>,
}

impl Pool {
    /// The pool's entry for `id`.
    pub fn get(&self, id: &str) -> Option<&PoolModel> {
        self.models.iter().find(|m| m.id == id)
    }
}

/// One way a capability can run.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct MethodInfo {
    /// `tool`, `instructions`, `service`, `mcp`, `model`, `chain`.
    pub kind: String,
    #[serde(default)]
    pub connection: Option<String>,
}

/// A capability a Hirfa provides.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CapabilityInfo {
    pub id: String,
    #[serde(default)]
    pub summary: String,
    /// The tool name the agent sees (`image_create`).
    pub tool: String,
    #[serde(default)]
    pub methods: Vec<MethodInfo>,
}

impl CapabilityInfo {
    /// The connection the capability can't run without: `None` when a method needs none.
    pub fn required_connection(&self) -> Option<&str> {
        if self.methods.iter().any(|m| m.connection.is_none()) {
            return None;
        }
        self.methods.iter().find_map(|m| m.connection.as_deref())
    }
}

/// A connection a Hirfa defines.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ConnectionInfo {
    pub id: String,
    /// An MCP server.
    #[serde(default)]
    pub mcp: bool,
}

/// One installed, enabled Hirfa.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct HirfaInfo {
    pub id: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Skill names.
    #[serde(default)]
    pub skills: Vec<String>,
    #[serde(default)]
    pub capabilities: Vec<CapabilityInfo>,
    #[serde(default)]
    pub connections: Vec<ConnectionInfo>,
    /// `[requires] runtimes`.
    #[serde(default)]
    pub runtimes: BTreeMap<String, String>,
    /// `[requires] tools`.
    #[serde(default)]
    pub tools: Vec<String>,
}

impl HirfaInfo {
    /// `id@version` (just `id` without a version).
    pub fn label(&self) -> String {
        if self.version.is_empty() { self.id.clone() } else { format!("{}@{}", self.id, self.version) }
    }
}

/// The Hiraf a project can use, and which connections are set up.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Catalog {
    pub hiraf: Vec<HirfaInfo>,
    /// Connection ids set up for this project.
    #[serde(default)]
    pub connected: BTreeSet<String>,
}

impl Catalog {
    /// The Hirfa and capability with this id.
    pub fn capability(&self, id: &str) -> Option<(&HirfaInfo, &CapabilityInfo)> {
        self.hiraf.iter().find_map(|h| h.capabilities.iter().find(|c| c.id == id).map(|c| (h, c)))
    }

    /// The Hirfa with this id.
    pub fn hirfa(&self, id: &str) -> Option<&HirfaInfo> {
        self.hiraf.iter().find(|h| h.id == id)
    }

    /// The Hirfa with a skill of this name.
    pub fn skill(&self, name: &str) -> Option<&HirfaInfo> {
        self.hiraf.iter().find(|h| h.skills.iter().any(|s| s == name))
    }

    /// The Hirfa defining connection `id`, and the connection.
    pub fn connection(&self, id: &str) -> Option<(&HirfaInfo, &ConnectionInfo)> {
        self.hiraf.iter().find_map(|h| h.connections.iter().find(|c| c.id == id).map(|c| (h, c)))
    }
}

/// The project's assignment settings (`.nasaq/project.toml`), with the request's cap on top.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub cap: Option<f64>,
    pub cap_source: CapSource,
    pub per_brick_cap_usd: Option<f64>,
    pub max_parallel_agents: u32,
    pub review_min_per_wave: Option<u32>,
    pub local_only: bool,
    pub isolation: Isolation,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            cap: None,
            cap_source: CapSource::None,
            per_brick_cap_usd: None,
            max_parallel_agents: 4,
            review_min_per_wave: None,
            local_only: false,
            isolation: Isolation::Host,
        }
    }
}

impl Settings {
    /// Reads `.nasaq/project.toml` in `root` (defaults for what's missing); `request_cap` is the
    /// request's own cap, which wins over the project's.
    pub fn load(root: &Path, request_cap: Option<f64>) -> Self {
        Self::load_with_default(root, request_cap, None)
    }

    /// [`Settings::load`], with the user's cap for every project as the last choice.
    pub fn load_with_default(root: &Path, request_cap: Option<f64>, default_cap: Option<f64>) -> Self {
        #[derive(Deserialize, Default)]
        struct Budget {
            ai_cost_usd_cap: Option<f64>,
            per_brick_cap_usd: Option<f64>,
        }
        #[derive(Deserialize, Default)]
        struct Assign {
            max_parallel_agents: Option<u32>,
            review_min_per_wave: Option<u32>,
        }
        #[derive(Deserialize, Default)]
        struct File {
            #[serde(default)]
            local_only: bool,
            isolation: Option<String>,
            #[serde(default)]
            budget: Budget,
            #[serde(default)]
            assign: Assign,
        }
        let f: File = std::fs::read_to_string(root.join(".nasaq").join("project.toml"))
            .ok()
            .and_then(|t| toml::from_str(&t).ok())
            .unwrap_or_default();
        let d = Self::default();
        let positive = |x: Option<f64>| x.filter(|v| v.is_finite() && *v >= 0.0);
        let (cap, cap_source) = match (positive(request_cap), positive(f.budget.ai_cost_usd_cap), positive(default_cap))
        {
            (Some(r), _, _) => (Some(r), CapSource::Request),
            (None, Some(p), _) => (Some(p), CapSource::Project),
            (None, None, Some(d)) => (Some(d), CapSource::Default),
            _ => (None, CapSource::None),
        };
        Self {
            cap,
            cap_source,
            per_brick_cap_usd: positive(f.budget.per_brick_cap_usd),
            max_parallel_agents: f.assign.max_parallel_agents.filter(|n| *n > 0).unwrap_or(d.max_parallel_agents),
            review_min_per_wave: f.assign.review_min_per_wave.filter(|n| *n > 0),
            local_only: f.local_only,
            isolation: f.isolation.as_deref().and_then(Isolation::parse).unwrap_or(d.isolation),
        }
    }
}

/// What the project's files say about its toolchains (for `requirements`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Facts {
    /// Runtime → version (`rust` → `1.92`, `node` → `22`, or `stable`, `lts`).
    pub runtimes: BTreeMap<String, String>,
    /// Package managers and build tools the files point at (`cargo`, `npm`, `pnpm`…).
    pub tools: BTreeSet<String>,
    /// Past runs' results (`.nasaq/runs/history.yaml`), for routing by past results.
    pub history: crate::history::History,
}

impl Facts {
    /// Reads the build files at the top of `root`, and its past runs' results.
    pub fn scan(root: &Path) -> Self {
        let read = |f: &str| std::fs::read_to_string(root.join(f)).ok();
        let has = |f: &str| root.join(f).is_file();
        let mut out = Self::default();
        let first_line = |t: String| t.lines().next().unwrap_or("").trim().trim_start_matches('v').to_string();
        if has("Cargo.toml") {
            let channel = read("rust-toolchain.toml")
                .and_then(|t| toml::from_str::<toml::Table>(&t).ok())
                .and_then(|t| t.get("toolchain")?.get("channel")?.as_str().map(String::from))
                .or_else(|| read("rust-toolchain").map(first_line));
            out.runtimes.insert("rust".into(), channel.unwrap_or_else(|| "stable".into()));
            out.tools.insert("cargo".into());
        }
        if has("package.json") {
            let engines = read("package.json")
                .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
                .and_then(|v| v["engines"]["node"].as_str().map(String::from));
            let pinned = read(".nvmrc").or_else(|| read(".node-version")).map(first_line).filter(|v| !v.is_empty());
            out.runtimes.insert("node".into(), pinned.or(engines).unwrap_or_else(|| "lts".into()));
            let pm = if has("pnpm-lock.yaml") {
                "pnpm"
            } else if has("yarn.lock") {
                "yarn"
            } else {
                "npm"
            };
            out.tools.insert(pm.into());
        }
        if has("pyproject.toml") || has("requirements.txt") || has("setup.py") {
            let v = read(".python-version").map(first_line).filter(|v| !v.is_empty());
            out.runtimes.insert("python".into(), v.unwrap_or_else(|| "3".into()));
        }
        if has("pubspec.yaml") {
            out.runtimes.insert("flutter".into(), "stable".into());
        }
        if let Some(gomod) = read("go.mod") {
            let v = gomod.lines().find_map(|l| l.trim().strip_prefix("go ").map(|v| v.trim().to_string()));
            out.runtimes.insert("go".into(), v.unwrap_or_else(|| "stable".into()));
        }
        out.history = crate::history::load(root);
        out
    }
}

/// Everything one assignment run reads.
#[derive(Debug, Clone)]
pub struct Inputs<'a> {
    pub plan: &'a Plan,
    pub pool: &'a Pool,
    pub catalog: &'a Catalog,
    pub settings: &'a Settings,
    pub facts: &'a Facts,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_read_the_project_and_the_request_cap_wins() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(Settings::load(d.path(), None), Settings::default());
        std::fs::create_dir_all(d.path().join(".nasaq")).unwrap();
        std::fs::write(
            d.path().join(".nasaq/project.toml"),
            "local_only = true\nisolation = \"container\"\n[budget]\nai_cost_usd_cap = 20\nper_brick_cap_usd = 3\n\
             [assign]\nmax_parallel_agents = 2\nreview_min_per_wave = 90\n",
        )
        .unwrap();
        let s = Settings::load(d.path(), None);
        assert_eq!((s.cap, s.cap_source, s.per_brick_cap_usd), (Some(20.0), CapSource::Project, Some(3.0)));
        assert_eq!((s.max_parallel_agents, s.review_min_per_wave), (2, Some(90)));
        assert!(s.local_only);
        assert_eq!(s.isolation, Isolation::Container);
        let r = Settings::load(d.path(), Some(5.0));
        let with_default = Settings::load_with_default(d.path(), None, Some(7.0));
        let empty = tempfile::tempdir().unwrap();
        let only_default = Settings::load_with_default(empty.path(), None, Some(7.0));
        assert_eq!((only_default.cap, only_default.cap_source), (Some(7.0), CapSource::Default));
        assert_eq!((with_default.cap, with_default.cap_source), (Some(20.0), CapSource::Project), "the project wins");
        assert_eq!((r.cap, r.cap_source), (Some(5.0), CapSource::Request));
    }

    #[test]
    fn facts_come_from_the_build_files() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("Cargo.toml"), "[package]\n").unwrap();
        std::fs::write(d.path().join("rust-toolchain.toml"), "[toolchain]\nchannel = \"1.92\"\n").unwrap();
        std::fs::write(d.path().join("package.json"), r#"{"engines":{"node":">=20"}}"#).unwrap();
        std::fs::write(d.path().join("pnpm-lock.yaml"), "").unwrap();
        std::fs::write(d.path().join("go.mod"), "module x\n\ngo 1.23\n").unwrap();
        let f = Facts::scan(d.path());
        assert_eq!(f.runtimes["rust"], "1.92");
        assert_eq!(f.runtimes["node"], ">=20");
        assert_eq!(f.runtimes["go"], "1.23");
        assert!(f.tools.contains("cargo") && f.tools.contains("pnpm"));
        std::fs::write(d.path().join(".nvmrc"), "v22\n").unwrap();
        assert_eq!(Facts::scan(d.path()).runtimes["node"], "22");
    }

    #[test]
    fn a_capability_needs_a_connection_only_when_every_method_does() {
        let mut c = CapabilityInfo {
            id: "web.search".into(),
            tool: "web_search".into(),
            methods: vec![MethodInfo { kind: "service".into(), connection: Some("brave".into()) }],
            ..Default::default()
        };
        assert_eq!(c.required_connection(), Some("brave"));
        c.methods.push(MethodInfo { kind: "tool".into(), connection: None });
        assert_eq!(c.required_connection(), None);
    }
}
