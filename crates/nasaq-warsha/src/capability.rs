//! Capabilities and methods (pipeline.md §10.9, ADR 0014): what a Hirfa can do, the ways it can do
//! it, and the picker that chooses a way from facts about this machine and project. The model never
//! chooses: code does, and says why it skipped the others.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

/// How a method runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MethodKind {
    /// A script with a typed input (`entry`).
    Tool,
    /// A script that calls an HTTP API with a connection's values.
    Service,
    /// A tool on an MCP server, through a connection.
    Mcp,
    /// A model capability (`needs`), resolved to a model the user can reach.
    Model,
    /// A `SKILL.md` the model follows with the general tools.
    Instructions,
    /// Other methods of the capability, in order.
    Chain,
}

impl MethodKind {
    /// The name used in `hirfa.toml`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Tool => "tool",
            Self::Service => "service",
            Self::Mcp => "mcp",
            Self::Model => "model",
            Self::Instructions => "instructions",
            Self::Chain => "chain",
        }
    }
}

/// Where a method's work happens: on this machine, on a server the user runs, or in the cloud.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Run {
    Local,
    #[serde(rename = "self")]
    SelfHosted,
    Cloud,
}

impl Run {
    /// The name used in `hirfa.toml`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::SelfHosted => "self",
            Self::Cloud => "cloud",
        }
    }
}

/// What a method costs, for ordering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cost {
    #[default]
    Free,
    Tokens,
    PerCall,
}

/// Whether a capability only reads (documents, pages, search) or makes files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effect {
    Read,
    #[default]
    Write,
}

/// One way to do a capability's job.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Method {
    pub id: String,
    pub kind: MethodKind,
    #[serde(default = "default_run")]
    pub run: Run,
    /// `tool`, `service`: the script, relative to the Hirfa.
    pub entry: Option<PathBuf>,
    /// `tool`, `service`: Python modules the script imports.
    #[serde(default)]
    pub imports: Vec<String>,
    /// `service`, `mcp`: the connection it uses.
    pub connection: Option<String>,
    /// `mcp`: the tool to call.
    pub tool: Option<String>,
    /// `mcp`: input fields renamed for the tool (`count = "max_results"`); others pass as they are.
    #[serde(default)]
    pub map: BTreeMap<String, String>,
    /// `model`: the model capability (`text`, `vision`, `image`, `embed`).
    pub needs: Option<String>,
    /// `model`: extra instructions for the model call.
    pub prompt: Option<String>,
    /// `instructions`: the skill folder, relative to the Hirfa.
    pub skill: Option<PathBuf>,
    /// `chain`: method ids in order.
    #[serde(default)]
    pub steps: Vec<String>,
    /// Only used inside a chain.
    #[serde(default)]
    pub chain_only: bool,
    #[serde(default)]
    pub good_for: Vec<String>,
    #[serde(default)]
    pub cost: Cost,
    pub timeout_secs: Option<u64>,
}

fn default_run() -> Run {
    Run::Local
}

/// A job the agent can ask for, with its methods.
#[derive(Debug, Clone)]
pub struct Capability {
    pub id: String,
    pub summary: String,
    pub effect: Effect,
    /// The JSON Schema for the arguments.
    pub input: serde_json::Value,
    pub methods: Vec<Method>,
    /// The Hirfa that provides it, and its folder.
    pub hirfa: String,
    pub dir: PathBuf,
    /// The Hirfa's `[requires]`: its packages go in a shared environment ([`crate::env`]).
    pub requires: crate::Requires,
}

impl Capability {
    /// The tool name the model sees: the id with `.` → `_`.
    pub fn tool_name(&self) -> String {
        self.id.replace(['.', '-'], "_")
    }

    /// The method with this id.
    pub fn method(&self, id: &str) -> Option<&Method> {
        self.methods.iter().find(|m| m.id == id)
    }
}

/// A field a connection needs (`key`, `url`…).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Field {
    pub name: String,
    #[serde(default)]
    pub secret: bool,
    #[serde(default)]
    pub label: String,
    pub default: Option<String>,
}

/// How to reach an MCP server: a URL with headers, or a command. Values may use `${field}`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McpDef {
    pub url: Option<String>,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    pub command: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

/// A service a Hirfa's methods connect to (Wasla); the values live in the keychain and config.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectionDef {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub docs: String,
    #[serde(default)]
    pub fields: Vec<Field>,
    pub mcp: Option<McpDef>,
    #[serde(skip)]
    pub hirfa: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CapabilitySpec {
    pub id: String,
    pub summary: String,
    #[serde(default)]
    pub effect: Effect,
    pub input: Option<PathBuf>,
    #[serde(default, rename = "method")]
    pub methods: Vec<Method>,
}

fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 60
        && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '-'))
        && !s.starts_with('.')
        && !s.ends_with('.')
}

/// Checks a capability from `hirfa.toml` and reads its schema.
pub(crate) fn build(spec: CapabilitySpec, hirfa: &str, dir: &Path) -> Result<Capability, String> {
    if !valid_id(&spec.id) {
        return Err(format!("capability id `{}` must be lowercase letters, digits, '.' and '-'", spec.id));
    }
    let input = match &spec.input {
        Some(rel) => {
            let path = dir.join(rel);
            let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            serde_json::from_str::<serde_json::Value>(&text).map_err(|e| format!("{}: {e}", path.display()))?
        }
        None => serde_json::json!({ "type": "object", "properties": {} }),
    };
    if input["type"] != "object" {
        return Err(format!("capability `{}`: the input schema must be `type: object`", spec.id));
    }
    if spec.methods.is_empty() {
        return Err(format!("capability `{}` has no methods", spec.id));
    }
    for m in &spec.methods {
        let need = |ok: bool, what: &str| {
            if ok { Ok(()) } else { Err(format!("capability `{}`, method `{}`: needs {what}", spec.id, m.id)) }
        };
        if spec.methods.iter().filter(|o| o.id == m.id).count() > 1 {
            return Err(format!("capability `{}`: method id `{}` is used twice", spec.id, m.id));
        }
        match m.kind {
            MethodKind::Tool => need(m.entry.is_some(), "`entry`")?,
            MethodKind::Service => need(m.entry.is_some() && m.connection.is_some(), "`entry` and `connection`")?,
            MethodKind::Mcp => need(m.connection.is_some() && m.tool.is_some(), "`connection` and `tool`")?,
            MethodKind::Model => need(m.needs.is_some(), "`needs`")?,
            MethodKind::Instructions => need(m.skill.is_some(), "`skill`")?,
            MethodKind::Chain => {
                need(!m.steps.is_empty(), "`steps`")?;
                for s in &m.steps {
                    match spec.methods.iter().find(|o| &o.id == s) {
                        Some(o) if o.kind != MethodKind::Chain => {}
                        Some(_) => return Err(format!("capability `{}`: a chain can't contain a chain", spec.id)),
                        None => return Err(format!("capability `{}`: chain step `{s}` isn't a method", spec.id)),
                    }
                }
            }
        }
        if let Some(entry) = &m.entry
            && !dir.join(entry).is_file()
        {
            return Err(format!("capability `{}`, method `{}`: {} is missing", spec.id, m.id, entry.display()));
        }
    }
    Ok(Capability {
        id: spec.id,
        summary: spec.summary,
        effect: spec.effect,
        input,
        methods: spec.methods,
        hirfa: hirfa.to_string(),
        dir: dir.to_path_buf(),
        requires: crate::Requires::default(),
    })
}

/// What the project allows to leave the machine (`sources.cloud`, pipeline.md §5.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CloudPolicy {
    /// Cloud methods are never used.
    Never,
    /// Cloud methods need the user's approval each time (or "always" for the session).
    #[default]
    Ask,
    /// Cloud methods run like local ones.
    Allow,
}

impl CloudPolicy {
    /// From `never`, `ask` or `allow`.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "never" => Some(Self::Never),
            "ask" => Some(Self::Ask),
            "allow" => Some(Self::Allow),
            _ => None,
        }
    }

    /// The setting's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Never => "never",
            Self::Ask => "ask",
            Self::Allow => "allow",
        }
    }
}

/// What the picker needs to know about this machine and project.
pub trait Facts {
    /// A script runtime (`python`, `node`) is installed.
    fn runtime(&self, name: &str) -> bool;
    /// These Python modules import.
    fn imports(&self, modules: &[String]) -> bool;
    /// The connection is set up.
    fn connected(&self, id: &str) -> bool;
    /// Where a model with this capability runs, if the user can reach one: `Local` for a model on
    /// this machine (Ollama, LM Studio), `Cloud` otherwise.
    fn model(&self, needs: &str) -> Option<Run>;
    /// The project's privacy setting.
    fn cloud(&self) -> CloudPolicy;
    /// A method the user pinned for this capability.
    fn pinned(&self, capability: &str) -> Option<String>;
}

/// The method chosen for a call: for a chain, the steps that can run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// The method picked (a chain's id for a chain).
    pub method: String,
    /// The methods that will run, in order (one, or a chain's usable steps).
    pub steps: Vec<String>,
    /// Where each step runs.
    pub runs: Vec<Run>,
    /// Methods passed over, with the reason.
    pub skipped: Vec<(String, String)>,
}

impl Choice {
    /// Some step sends data off this machine to a cloud service.
    pub fn uses_cloud(&self) -> bool {
        self.runs.contains(&Run::Cloud)
    }
}

/// Why a method can't run here, or where it runs.
fn usable(cap: &Capability, m: &Method, facts: &dyn Facts) -> Result<Run, String> {
    let runtime = |entry: &Option<PathBuf>| -> Result<(), String> {
        let ext = entry.as_ref().and_then(|e| e.extension()).and_then(|e| e.to_str()).unwrap_or("");
        let rt = match ext {
            "py" => "python",
            "js" | "mjs" | "cjs" => "node",
            other => return Err(format!("no runtime for `.{other}` scripts")),
        };
        if !facts.runtime(rt) {
            return Err(format!("{rt} isn't installed"));
        }
        if rt == "python" && !m.imports.is_empty() && !facts.imports(&m.imports) {
            return Err(format!("Python modules missing: {}", m.imports.join(", ")));
        }
        Ok(())
    };
    let run = match m.kind {
        MethodKind::Tool => {
            runtime(&m.entry)?;
            m.run
        }
        MethodKind::Service => {
            runtime(&m.entry)?;
            let c = m.connection.as_deref().unwrap_or("");
            if !facts.connected(c) {
                return Err(format!("connection `{c}` isn't set up (`nasaq connect add {c}`)"));
            }
            m.run
        }
        MethodKind::Mcp => {
            let c = m.connection.as_deref().unwrap_or("");
            if !facts.connected(c) {
                return Err(format!("connection `{c}` isn't set up (`nasaq connect add {c}`)"));
            }
            m.run
        }
        MethodKind::Model => {
            let needs = m.needs.as_deref().unwrap_or("");
            facts.model(needs).ok_or_else(|| format!("no connected model can do `{needs}`"))?
        }
        MethodKind::Instructions => {
            if !cap.dir.join(m.skill.as_deref().unwrap_or(Path::new(""))).join("SKILL.md").is_file() {
                return Err("its SKILL.md is missing".into());
            }
            Run::Local
        }
        MethodKind::Chain => return Err("a chain is checked step by step".into()),
    };
    if run == Run::Cloud && facts.cloud() == CloudPolicy::Never {
        return Err("this project keeps data on this machine (cloud: never)".into());
    }
    Ok(run)
}

/// Picks how to do `cap` here: the pinned method if it can run, else local before self-hosted
/// before cloud, free before paid, then the Hirfa's order. Every method passed over is listed with
/// the reason.
pub fn pick(cap: &Capability, facts: &dyn Facts) -> Result<Choice, Vec<(String, String)>> {
    let mut skipped = Vec::new();
    // (rank, steps, runs) for each candidate.
    let mut candidates: Vec<(usize, &Method, Vec<String>, Vec<Run>)> = Vec::new();
    for (order, m) in cap.methods.iter().enumerate() {
        if m.chain_only {
            continue;
        }
        if m.kind == MethodKind::Chain {
            let mut steps = Vec::new();
            let mut runs = Vec::new();
            let mut why = Vec::new();
            for s in &m.steps {
                let Some(step) = cap.method(s) else { continue };
                match usable(cap, step, facts) {
                    Ok(run) => {
                        steps.push(s.clone());
                        runs.push(run);
                    }
                    Err(e) => why.push(format!("step `{s}`: {e}")),
                }
            }
            for w in &why {
                skipped.push((m.id.clone(), w.clone()));
            }
            // A chain is usable when its first step can run; later steps only add to it.
            if !steps.is_empty() && steps.first() == m.steps.first() {
                candidates.push((order, m, steps, runs));
            } else {
                skipped.push((m.id.clone(), "its first step can't run".into()));
            }
            continue;
        }
        match usable(cap, m, facts) {
            Ok(run) => candidates.push((order, m, vec![m.id.clone()], vec![run])),
            Err(e) => skipped.push((m.id.clone(), e)),
        }
    }
    let pinned = facts.pinned(&cap.id);
    candidates.sort_by_key(|(order, m, _, runs)| {
        let is_pinned = pinned.as_deref() == Some(m.id.as_str());
        (!is_pinned, runs.first().copied().unwrap_or(Run::Cloud), m.cost, *order)
    });
    if let Some(p) = &pinned
        && !candidates.iter().any(|(_, m, _, _)| &m.id == p)
    {
        skipped.push((p.clone(), "pinned, but it can't run here".into()));
    }
    let Some((_, m, steps, runs)) = candidates.into_iter().next() else { return Err(skipped) };
    Ok(Choice { method: m.id.clone(), steps, runs, skipped })
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, HashMap};

    use super::*;

    #[derive(Default)]
    struct F {
        runtimes: BTreeSet<&'static str>,
        missing_imports: BTreeSet<String>,
        connected: BTreeSet<&'static str>,
        models: HashMap<&'static str, Run>,
        cloud: CloudPolicy,
        pin: Option<String>,
    }

    impl Facts for F {
        fn runtime(&self, name: &str) -> bool {
            self.runtimes.contains(name)
        }
        fn imports(&self, modules: &[String]) -> bool {
            modules.iter().all(|m| !self.missing_imports.contains(m))
        }
        fn connected(&self, id: &str) -> bool {
            self.connected.contains(id)
        }
        fn model(&self, needs: &str) -> Option<Run> {
            self.models.get(needs).copied()
        }
        fn cloud(&self) -> CloudPolicy {
            self.cloud
        }
        fn pinned(&self, _: &str) -> Option<String> {
            self.pin.clone()
        }
    }

    fn hirfa(toml: &str) -> (tempfile::TempDir, crate::Catalog) {
        let d = tempfile::tempdir().unwrap();
        let h = d.path().join("kit");
        std::fs::create_dir_all(h.join("tools")).unwrap();
        for f in ["draw.py", "text.py", "brave.py"] {
            std::fs::write(h.join("tools").join(f), "print('{}')\n").unwrap();
        }
        std::fs::write(h.join("hirfa.toml"), format!("[hirfa]\nid = \"kit\"\n\n{toml}")).unwrap();
        let cat = crate::Catalog::from_roots(&[(d.path().to_path_buf(), crate::Source::Library)]);
        assert!(cat.problems.is_empty(), "{:?}", cat.problems);
        (d, cat)
    }

    const IMAGE: &str = r#"
[[provides.capability]]
id = "image.create"
summary = "Make an image."
  [[provides.capability.method]]
  id = "model"
  kind = "model"
  run = "cloud"
  needs = "image"
  cost = "tokens"
  [[provides.capability.method]]
  id = "draw"
  kind = "tool"
  entry = "tools/draw.py"
  imports = ["PIL"]
"#;

    #[test]
    fn local_scripts_win_over_models_and_say_why_when_they_cant_run() {
        let (_d, cat) = hirfa(IMAGE);
        let cap = cat.capability("image_create").expect("by tool name");
        assert_eq!(cap.tool_name(), "image_create");
        let mut f = F { runtimes: ["python"].into(), ..Default::default() };
        f.models.insert("image", Run::Cloud);
        let c = pick(cap, &f).unwrap();
        assert_eq!((c.method.as_str(), c.uses_cloud()), ("draw", false), "local before cloud, though listed second");

        f.missing_imports.insert("PIL".into());
        let c = pick(cap, &f).unwrap();
        assert_eq!(c.method, "model");
        assert!(c.skipped.iter().any(|(m, why)| m == "draw" && why.contains("PIL")), "{:?}", c.skipped);
        assert!(c.uses_cloud());

        f.cloud = CloudPolicy::Never;
        let why = pick(cap, &f).unwrap_err();
        assert!(why.iter().any(|(m, w)| m == "model" && w.contains("cloud: never")), "{why:?}");

        f.cloud = CloudPolicy::Allow;
        f.models.insert("image", Run::Local);
        f.missing_imports.clear();
        f.pin = Some("model".into());
        assert_eq!(pick(cap, &f).unwrap().method, "model", "a pin wins when it can run");
        f.pin = Some("nope".into());
        let c = pick(cap, &f).unwrap();
        assert_eq!(c.method, "draw");
        assert!(c.skipped.iter().any(|(m, _)| m == "nope"));
    }

    #[test]
    fn chains_keep_the_steps_that_can_run() {
        let (_d, cat) = hirfa(
            r#"
[[provides.capability]]
id = "document.read"
summary = "Read a document."
effect = "read"
  [[provides.capability.method]]
  id = "read"
  kind = "chain"
  steps = ["text", "vision"]
  [[provides.capability.method]]
  id = "text"
  kind = "tool"
  entry = "tools/text.py"
  chain_only = true
  [[provides.capability.method]]
  id = "vision"
  kind = "model"
  needs = "vision"
  run = "cloud"
  chain_only = true
"#,
        );
        let cap = cat.capability("document.read").unwrap();
        assert_eq!(cap.effect, Effect::Read);
        let mut f = F { runtimes: ["python"].into(), ..Default::default() };
        let c = pick(cap, &f).unwrap();
        assert_eq!((c.method.as_str(), c.steps.clone()), ("read", vec!["text".to_string()]));
        f.models.insert("vision", Run::Cloud);
        let c = pick(cap, &f).unwrap();
        assert_eq!(c.steps, ["text", "vision"]);
        assert!(c.uses_cloud());
        f.runtimes.clear();
        assert!(pick(cap, &f).is_err(), "the first step must run");
    }

    #[test]
    fn services_need_their_connection_and_bad_manifests_are_reported() {
        let (_d, cat) = hirfa(
            r#"
[[provides.capability]]
id = "web.search"
summary = "Search."
effect = "read"
  [[provides.capability.method]]
  id = "brave"
  kind = "service"
  run = "cloud"
  entry = "tools/brave.py"
  connection = "brave-search"

[[connections]]
id = "brave-search"
name = "Brave Search API"
fields = [{ name = "key", secret = true }]
"#,
        );
        let cap = cat.capability("web.search").unwrap();
        let mut f = F { runtimes: ["python"].into(), cloud: CloudPolicy::Allow, ..Default::default() };
        let why = pick(cap, &f).unwrap_err();
        assert!(why[0].1.contains("nasaq connect add brave-search"), "{why:?}");
        f.connected.insert("brave-search");
        assert_eq!(pick(cap, &f).unwrap().method, "brave");
        assert!(cat.connection("brave-search").unwrap().fields[0].secret);

        let d = tempfile::tempdir().unwrap();
        let h = d.path().join("bad");
        std::fs::create_dir_all(&h).unwrap();
        std::fs::write(
            h.join("hirfa.toml"),
            "[hirfa]\nid = \"bad\"\n[[provides.capability]]\nid = \"x\"\nsummary = \"x\"\n[[provides.capability.method]]\nid = \"t\"\nkind = \"tool\"\nentry = \"missing.py\"\n",
        )
        .unwrap();
        let cat = crate::Catalog::from_roots(&[(d.path().to_path_buf(), crate::Source::Library)]);
        assert!(cat.capabilities.is_empty());
        assert!(cat.problems[0].to_string().contains("missing.py"), "{}", cat.problems[0]);
    }
}
