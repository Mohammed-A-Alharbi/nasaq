//! The environment plan (pipeline.md §8.1 step 2, §9.5): the difference between the desired state
//! and what detection found, as steps in the order they run. Only the difference is planned; a
//! requirement already met is an `unchanged` line. Nothing is changed here.

use std::path::Path;

use crate::desired::Desired;
use crate::detect::runtime_tools;
use crate::guides;
use crate::model::*;
use crate::store::{EnvLocal, EnvLock};
use crate::version::satisfies;
use crate::{ConnectionState, HirfaState};

/// What the plan is computed from.
pub struct Inputs<'a> {
    pub root: &'a Path,
    pub detection: &'a Detection,
    pub desired: &'a Desired,
    pub isolation: IsolationChoice,
    pub lock: Option<&'a EnvLock>,
    pub local: &'a EnvLocal,
    pub hiraf: Vec<HirfaState>,
    pub connections: Vec<ConnectionState>,
    /// `[env] auto_approve` (default true): policy may approve a plan that needs nothing.
    pub auto_approve: bool,
    pub request: Option<String>,
    pub assign_rev: Option<u32>,
    pub plan_rev: Option<u32>,
}

/// The folders of `.nasaq/` (pipeline.md §12.2; plans live in `plans/`, ADR 0018).
pub const SCAFFOLD: &[&str] =
    &["requests", "sources", "plans", "asas", "env/container", "env/reports", "hiraf", "canvas", "local"];

fn step(id: &str, kind: Kind, change: Change, title: impl Into<String>, detail: impl Into<String>) -> Step {
    Step {
        id: id.into(),
        kind,
        change,
        title: title.into(),
        detail: detail.into(),
        needs_approval: false,
        risk: Risk::Low,
        can_auto: true,
        needs: Vec::new(),
        guide: None,
        target: Target::default(),
        requirement: String::new(),
        check: String::new(),
    }
}

/// Where the project's requirements come from, for the step's `requirement` line.
fn origin(inp: &Inputs<'_>) -> String {
    match inp.assign_rev {
        Some(rev) => format!("MIMAR+ rev {rev}, through .nasaq/env/env.toml"),
        None => ".nasaq/env/env.toml".into(),
    }
}

/// Fills each step's `requirement` and `check` from its kind and target.
fn explain(steps: &mut [Step], inp: &Inputs<'_>) {
    let from = origin(inp);
    for s in steps {
        let name = s.target.name.clone();
        let want = s.target.want.as_deref().map(|w| format!(" {w}")).unwrap_or_default();
        let (requirement, check) = match s.kind {
            Kind::Workspace => (
                "Every NASAQ project (pipeline.md §8.2)".to_string(),
                "The folder exists and a test file can be written and removed.".to_string(),
            ),
            Kind::Git => (
                "Every NASAQ project: git, with .nasaq/local/ kept out".into(),
                "`git rev-parse` finds the repository; .gitignore lists .nasaq/local/; .gitattributes exists.".into(),
            ),
            Kind::Scaffold => ("Every NASAQ project: the .nasaq/ folders".into(), "Each .nasaq/ folder exists.".into()),
            Kind::Isolation => (
                format!(
                    "Isolation tier {} ({})",
                    if inp.isolation.tier == Isolation::Container { "container" } else { "host" },
                    inp.isolation.reason
                ),
                "Host: nothing to start. Container: the definition is written and the engine answers `info`.".into(),
            ),
            Kind::Runtime => (
                format!("Runtime {name}{want} in {from}"),
                format!("`{name} --version` reports a version that satisfies{want}."),
            ),
            Kind::Tool => {
                (format!("System tool {name} in {from}"), format!("`{name}` is found on PATH and reports its version."))
            }
            Kind::Hirfa => (
                format!("Hirfa {name}{want} in {from}"),
                "Installed in the library and pinned in .nasaq/hiraf.lock with its hash.".into(),
            ),
            Kind::Connection => (
                format!("Connection {name} in {from}"),
                "The connection's own test succeeds with the key from the keychain.".into(),
            ),
            Kind::Mcp => (format!("MCP server {name} in {from}"), "The server starts once and lists its tools.".into()),
            Kind::Service => {
                (format!("Service {name} in {from}"), "The container is running and its port answers.".into())
            }
            Kind::Asas => {
                ("Every NASAQ project: NASAQ.md and the Asas placeholders".into(), "The seed files exist.".into())
            }
            Kind::Readiness => (
                "Every requirement above".into(),
                "Each requirement is checked again and has evidence in the readiness report.".into(),
            ),
            Kind::Lock => (
                "Every NASAQ project: env.lock and a baseline".into(),
                "env.lock is written and the baseline commit exists.".into(),
            ),
        };
        s.requirement = requirement;
        s.check = check;
    }
}

fn target(name: &str, want: Option<&str>, have: Option<&str>) -> Target {
    Target { name: name.into(), want: want.map(String::from), have: have.map(String::from) }
}

/// Whether `.gitignore` already keeps `.nasaq/local/` out.
pub fn ignores_local(text: &str) -> bool {
    text.lines()
        .map(str::trim)
        .any(|l| matches!(l, ".nasaq/local/" | ".nasaq/local" | "/.nasaq/local/" | "/.nasaq/local"))
}

/// Whether the repository at `root` has a commit: a branch ref (loose or packed), or `.git` is a
/// file (a linked worktree or a submodule, which always have one).
fn has_history(root: &Path) -> bool {
    let git = root.join(".git");
    if git.is_file() {
        return true;
    }
    fn any_file(dir: &Path) -> bool {
        std::fs::read_dir(dir).is_ok_and(|rd| {
            rd.filter_map(Result::ok).any(|e| e.path().is_file() || (e.path().is_dir() && any_file(&e.path())))
        })
    }
    any_file(&git.join("refs").join("heads"))
        || std::fs::read_to_string(git.join("packed-refs")).is_ok_and(|t| t.contains("refs/heads/"))
}

/// Whether `root` is someone else's repository: one with history and no NASAQ.md. Al-Muassis then
/// writes nothing outside `.nasaq/` (A51): no NASAQ.md, no `.gitattributes`, no `.gitignore` line
/// (`.nasaq/local/` ignores itself).
pub fn foreign(root: &Path) -> bool {
    has_history(root) && !root.join("NASAQ.md").exists()
}

/// What the git step would change in `root` (empty: nothing).
pub fn git_todo(root: &Path) -> Vec<&'static str> {
    let mut out = Vec::new();
    if !root.join(".git").exists() {
        out.push("git init (branch main)");
    }
    if foreign(root) {
        return out;
    }
    let ignore = std::fs::read_to_string(root.join(".gitignore")).unwrap_or_default();
    if !ignores_local(&ignore) {
        out.push(".gitignore: .nasaq/local/");
    }
    if !root.join(".gitattributes").exists() {
        out.push(".gitattributes (line endings)");
    }
    out
}

/// The `.nasaq/` folders that don't exist yet.
pub fn scaffold_missing(root: &Path) -> Vec<&'static str> {
    SCAFFOLD.iter().copied().filter(|d| !root.join(".nasaq").join(d).is_dir()).collect()
}

/// Asas seed files that don't exist yet (someone else's repository gets no NASAQ.md).
pub fn asas_missing(root: &Path) -> Vec<&'static str> {
    let foreign = foreign(root);
    [("NASAQ.md", root.join("NASAQ.md")), (".nasaq/asas/README.md", root.join(".nasaq").join("asas").join("README.md"))]
        .into_iter()
        .filter(|(n, _)| !(foreign && *n == "NASAQ.md"))
        .filter(|(_, p)| !p.exists())
        .map(|(n, _)| n)
        .collect()
}

/// `id@version` → (`id`, `version`).
pub fn split_hirfa(s: &str) -> (&str, Option<&str>) {
    match s.split_once('@') {
        Some((id, v)) if !v.is_empty() => (id, Some(v)),
        Some((id, _)) => (id, None),
        None => (s, None),
    }
}

/// The "guide" option's label when no container engine can be used.
fn engine_guide_label(d: &Detection) -> String {
    if d.containers.docker.detail == crate::detect::WINDOWS_CONTAINERS {
        "Switch Docker Desktop to Linux containers, then plan again".into()
    } else {
        "Install Docker Desktop or Podman, then plan again".into()
    }
}

/// Builds the plan (without its id: [`crate::store::EnvStore::save_plan`] numbers it).
pub fn build(inp: &Inputs<'_>) -> EnvPlan {
    let d = inp.detection;
    let mut steps = Vec::new();
    let mut unchanged = Vec::new();
    let mut blocked = Vec::new();
    let mut options = Vec::new();
    let mut warnings = Vec::new();
    let container = inp.isolation.tier == Isolation::Container;
    let engine = d.containers.preferred.clone();

    // 1 Workspace.
    steps.push(step(
        "workspace",
        Kind::Workspace,
        Change::Check,
        "Confirm the project folder",
        "Checks that the folder exists and NASAQ can write to it. All project data stays inside it.",
    ));

    // 2 Git.
    let git_found = d.found("git").is_some();
    let todo = git_todo(inp.root);
    if todo.is_empty() {
        unchanged.push("Git repository, .gitignore and .gitattributes".into());
    } else {
        let mut s = step(
            "git",
            Kind::Git,
            Change::Add,
            "Set up Git",
            format!(
                "{}. Existing files are only added to, never rewritten; no global Git settings change.",
                todo.join("; ")
            ),
        );
        if !git_found {
            s.can_auto = false;
            s.guide = guides::for_tool("git");
        }
        steps.push(s);
    }

    // 3 Scaffold.
    let missing = scaffold_missing(inp.root);
    if missing.is_empty() {
        unchanged.push(".nasaq/ folders".into());
    } else {
        steps.push(step(
            "scaffold",
            Kind::Scaffold,
            Change::Add,
            "Create the .nasaq/ folders",
            format!("Missing: {}.", missing.join(", ")),
        ));
    }

    // 4 Isolation.
    if container {
        let mut s = step(
            "isolation",
            Kind::Isolation,
            Change::Add,
            "Set up the container tier",
            "Writes .nasaq/env/container/devcontainer.json, creates the data and cache volumes, and creates and \
             starts the project's container with the folder bind-mounted at /workspace. Secrets are passed only \
             when a process starts.",
        );
        s.needs_approval = true;
        s.risk = Risk::Medium;
        s.needs = vec!["docker".into(), "network".into()];
        s.target = target("container", inp.desired.isolation.image.as_deref(), engine.as_deref());
        if engine.is_none() {
            s.can_auto = false;
            s.guide = Some(guides::container_engine());
            blocked.push(format!(
                "the {} tier needs Docker or Podman running ({}; {})",
                crate::isolation::name(Isolation::Container),
                d.containers.docker.detail,
                d.containers.podman.detail
            ));
            if d.os.family == "windows" && !d.containers.wsl.available {
                warnings.push(
                    "WSL 2 isn't on: Docker Desktop needs it (`wsl --install`, once, as an administrator)".into(),
                );
            }
            options.push(PlanOption {
                id: "guide".into(),
                label: engine_guide_label(d),
                guide: Some(guides::container_engine()),
                cmd: None,
            });
            options.push(PlanOption {
                id: "switch_to_host".into(),
                label: "Use the host tier for this project".into(),
                guide: None,
                cmd: Some(serde_json::json!({ "cmd": "set_isolation", "tier": "host", "confirm": true })),
            });
            options.push(PlanOption {
                id: "cancel".into(),
                label: "Cancel the environment setup".into(),
                guide: None,
                cmd: Some(serde_json::json!({ "cmd": "decide_env_gate", "decision": "cancel" })),
            });
        } else if inp.lock.is_some_and(|l| l.isolation == Isolation::Container) && inp.local.container.is_some() {
            s.change = Change::Check;
            s.needs_approval = false;
            s.needs = vec!["docker".into()];
            s.title = "Check the project's container".into();
            s.detail = "The container was set up before; it is started again if it stopped.".into();
        }
        steps.push(s);
    } else {
        let mut s = step(
            "isolation",
            Kind::Isolation,
            Change::Check,
            "Host tier with the OS sandbox",
            match d.sandbox.as_str() {
                "enforced" => "Commands run on this computer; writes outside the project are refused (Landlock).",
                "unavailable" => "Commands run on this computer; this kernel can't refuse writes outside the project.",
                _ => "Commands run on this computer, each in its own process tree that is stopped as a whole.",
            },
        );
        s.target = target("host", None, Some(&d.sandbox));
        steps.push(s);
    }

    // 5 Runtimes.
    for (name, want) in &inp.desired.runtimes {
        let (tool, _) = runtime_tools(name);
        let have = d.found(tool);
        let have_v = have.and_then(|t| t.version.clone());
        let id = format!("runtime:{name}");
        if container {
            let mut s = step(
                &id,
                Kind::Runtime,
                Change::Check,
                format!("Check {name} {want} in the container"),
                "The container image provides it; NASAQ checks its version inside the container.",
            );
            s.needs = vec!["docker".into()];
            s.target = target(name, Some(want), None);
            steps.push(s);
            continue;
        }
        if let (Some(t), Some(v)) = (have, &have_v)
            && satisfies(v, want)
        {
            unchanged.push(format!("{name} {v} ({}) meets {want}", t.source.name()));
            continue;
        }
        let drift = inp.lock.and_then(|l| l.runtimes.get(name.as_str())).is_some();
        let change = if drift { Change::Fix } else { Change::Add };
        let now = match &have_v {
            Some(v) => format!("{name} {v} is installed, but {want} is needed"),
            None => format!("{name} isn't installed"),
        };
        let mut s = step(&id, Kind::Runtime, change, format!("Install {name} {want}"), String::new());
        s.target = target(name, Some(want), have_v.as_deref());
        match name.as_str() {
            "python" if d.found("uv").is_some() => {
                s.title = format!("Install Python {want} with uv (managed, for this user)");
                s.detail = format!("{now}. `uv python install` puts it in uv's folder for this user; no admin rights.");
                s.needs_approval = true;
                s.needs = vec!["network".into()];
            }
            "node" => {
                s.title = format!("Install Node {want} (managed, for this user)");
                s.detail = format!(
                    "{now}. NASAQ downloads the official build from nodejs.org into its runtimes folder and checks its \
                     SHA-256; nothing needs admin rights and the system PATH isn't changed."
                );
                s.needs_approval = true;
                s.needs = vec!["network".into()];
            }
            other => {
                let key = if other == "python" { "uv" } else { other };
                s.title = format!("Install {name} {want} yourself");
                s.detail = format!("{now}. NASAQ doesn't install system toolchains; the command is below.");
                s.can_auto = false;
                s.guide = Some(guides::for_tool(key).unwrap_or_else(|| guides::unknown(other)));
            }
        }
        steps.push(s);
    }

    // 5b System tools (those the runtimes don't already cover).
    let covered: Vec<&str> = inp
        .desired
        .runtimes
        .keys()
        .flat_map(|r| {
            let (a, b) = runtime_tools(r);
            [Some(a), b]
        })
        .flatten()
        .chain(["git"])
        .collect();
    for tool in &inp.desired.tools.required {
        if covered.contains(&tool.as_str()) && !(tool == "git" && !git_found && todo.is_empty()) {
            continue;
        }
        if container {
            continue;
        }
        match d.found(tool) {
            Some(t) => {
                unchanged.push(format!("{tool} {} ({})", t.version.clone().unwrap_or_default(), t.source.name()))
            }
            None => {
                let mut s = step(
                    &format!("tool:{tool}"),
                    Kind::Tool,
                    Change::Add,
                    format!("Install {tool} yourself"),
                    format!("{tool} isn't on PATH. NASAQ doesn't install system tools; the command is below."),
                );
                s.can_auto = false;
                s.guide = Some(guides::for_tool(tool).unwrap_or_else(|| guides::unknown(tool)));
                s.target = target(tool, None, None);
                steps.push(s);
            }
        }
    }

    // 6 Hiraf.
    for spec in &inp.desired.hiraf.required {
        let (id, want) = split_hirfa(spec);
        let h = inp
            .hiraf
            .iter()
            .find(|h| h.id == id)
            .cloned()
            .unwrap_or(HirfaState { id: id.into(), ..Default::default() });
        let version_ok = |v: &str| want.is_none_or(|w| satisfies(v, w));
        let installed = h.installed.iter().find(|v| version_ok(v)).cloned();
        let pinned_ok = h.pinned.as_ref().is_some_and(|(v, _)| version_ok(v));
        let env_ok = h.packages.is_empty() || h.env_ready;
        if installed.is_some() && pinned_ok && env_ok {
            unchanged.push(format!("Hirfa {id} {} pinned", h.pinned.as_ref().map(|p| p.0.as_str()).unwrap_or("")));
            continue;
        }
        let mut todo = Vec::new();
        if installed.is_none() {
            todo.push("install it into Al-Warsha".to_string());
        }
        if !pinned_ok {
            todo.push("pin its version in .nasaq/hiraf.lock".into());
        }
        if !env_ok {
            todo.push(format!("prepare its packages ({}) from the shared cache", h.packages.join(", ")));
        }
        let mut s = step(
            &format!("hirfa:{id}"),
            Kind::Hirfa,
            Change::Add,
            format!("Hirfa {spec}"),
            format!("{}.", capitalise(&todo.join("; "))),
        );
        s.target = target(id, want, installed.as_deref());
        if installed.is_none() || !env_ok {
            s.needs_approval = true;
            if !env_ok {
                s.needs.push("network".into());
            }
        }
        if installed.is_none() && !h.bundled {
            s.can_auto = false;
            s.guide = Some(Guide {
                summary: format!("Install the Hirfa {id} from its source (a folder, .zip or Git URL)"),
                windows: format!("nasaq hirfa install <source of {id}>"),
                linux: format!("nasaq hirfa install <source of {id}>"),
                docs: String::new(),
                then: "retry_env_step".into(),
            });
        }
        steps.push(s);
    }

    // 7 Connections.
    let mut secrets = Vec::new();
    let mcp_ids: Vec<&String> = inp.desired.mcp.servers.iter().collect();
    for id in &inp.desired.connections.required {
        let c = inp
            .connections
            .iter()
            .find(|c| &c.id == id)
            .cloned()
            .unwrap_or(ConnectionState { id: id.clone(), ..Default::default() });
        let locked_ok = inp.lock.and_then(|l| l.connections.get(id.as_str())).is_some_and(|x| x.status == "ok");
        if c.set_up && locked_ok {
            unchanged.push(format!("connection {id} (tested before)"));
            continue;
        }
        let mut s =
            step(&format!("connection:{id}"), Kind::Connection, Change::Add, format!("Connect {id}"), String::new());
        s.target = target(id, None, None);
        s.needs_approval = true;
        if !c.known {
            s.can_auto = false;
            s.detail = format!("No installed Hirfa defines the connection `{id}`; install one that does.");
            s.guide = Some(Guide {
                summary: format!("Install a Hirfa that defines the connection `{id}`"),
                windows: "nasaq hirfa list".into(),
                linux: "nasaq hirfa list".into(),
                docs: String::new(),
                then: "env_plan".into(),
            });
        } else if !c.set_up {
            let fields: Vec<String> = c
                .fields
                .iter()
                .filter(|f| !f.set)
                .map(|f| if f.label.is_empty() { f.name.clone() } else { f.label.clone() })
                .collect();
            s.can_auto = false;
            s.detail = format!(
                "Needs {} from you; secrets go to the OS keychain, never into a file. Then NASAQ tests it.",
                if fields.is_empty() { "its settings".to_string() } else { fields.join(", ") }
            );
            if c.fields.iter().any(|f| f.secret && !f.set) {
                s.needs.push(format!("secret:{id}"));
                secrets.push(id.clone());
            }
            s.guide = Some(Guide {
                summary: format!("Connect {id}"),
                windows: format!("nasaq connect add {id}"),
                linux: format!("nasaq connect add {id}"),
                docs: String::new(),
                then: "retry_env_step".into(),
            });
        } else if c.mcp && mcp_ids.contains(&id) {
            s.needs_approval = false;
            s.detail = "Set up; the MCP step below starts and tests it.".into();
        } else {
            s.needs.push("network".into());
            s.detail = "Set up; NASAQ tests it now.".into();
        }
        steps.push(s);
    }

    // 8 MCP servers.
    for id in &inp.desired.mcp.servers {
        let c = inp.connections.iter().find(|c| &c.id == id);
        let locked_ok = inp.lock.and_then(|l| l.mcp.get(id.as_str())).is_some_and(|x| x.status == "ok");
        let enabled = crate::steps::mcp_enabled(inp.root).contains(id);
        if locked_ok && enabled && c.is_some_and(|c| c.set_up) {
            unchanged.push(format!("MCP server {id} (healthy before)"));
            continue;
        }
        let mut s = step(
            &format!("mcp:{id}"),
            Kind::Mcp,
            Change::Add,
            format!("Start the MCP server {id}"),
            "Enables it in .nasaq/mcp.toml, starts it once, lists its tools and records its health.",
        );
        s.needs_approval = true;
        s.needs.push("network".into());
        s.target = target(id, None, None);
        if !c.is_some_and(|c| c.set_up) {
            s.can_auto = false;
            s.detail = format!("Connect {id} first (its connection step), then NASAQ starts it.");
        }
        steps.push(s);
    }

    // 9 Services.
    for (name, svc) in &inp.desired.services {
        let locked = inp.lock.and_then(|l| l.services.get(name.as_str())).is_some_and(|x| x.status == "running");
        if locked {
            unchanged.push(format!("service {name} ({})", svc.image));
            continue;
        }
        let mut s = step(
            &format!("service:{name}"),
            Kind::Service,
            Change::Add,
            format!("Run {name} in a container"),
            format!("{} with ports {}; data in a named volume.", svc.image, svc.ports.join(", ")),
        );
        s.needs_approval = true;
        s.risk = Risk::Medium;
        s.needs = vec!["docker".into(), "network".into()];
        s.target = target(name, Some(&svc.image), None);
        if svc.image.is_empty() {
            s.can_auto = false;
            s.detail =
                format!("NASAQ doesn't know the service `{name}`: give it an image in [services.{name}] in env.toml.");
            blocked.push(format!("the service {name} has no image in .nasaq/env/env.toml"));
        } else if engine.is_none() {
            s.can_auto = false;
            s.guide = Some(guides::container_engine());
            blocked.push(format!("the service {name} needs Docker or Podman running"));
            if !options.iter().any(|o| o.id == "guide") {
                options.push(PlanOption {
                    id: "guide".into(),
                    label: engine_guide_label(d),
                    guide: Some(guides::container_engine()),
                    cmd: None,
                });
            }
            if !options.iter().any(|o| o.id == "remove") {
                options.push(PlanOption {
                    id: "remove".into(),
                    label: format!("Leave {name} out for now"),
                    guide: None,
                    cmd: Some(serde_json::json!({ "cmd": "decide_env_gate", "decision": "approve_with_edits",
                                                  "edits": { "remove": [format!("service:{name}")] } })),
                });
            }
        }
        steps.push(s);
    }

    // 10 Asas seed.
    let asas = asas_missing(inp.root);
    if asas.is_empty() {
        unchanged.push("NASAQ.md and the Asas placeholders".into());
    } else {
        steps.push(step(
            "asas",
            Kind::Asas,
            Change::Add,
            "Seed Asas",
            format!("Creates {} for Wave 0 to fill. Existing files are never changed.", asas.join(" and ")),
        ));
    }

    // 11 Readiness, 12 lock and baseline.
    steps.push(step(
        "readiness",
        Kind::Readiness,
        Change::Check,
        "Check readiness",
        "Checks every requirement again and writes the readiness report.",
    ));
    steps.push(step(
        "lock",
        Kind::Lock,
        Change::Check,
        "Write env.lock and the baseline",
        "Records versions, pins and health in .nasaq/env/env.lock, then makes a baseline commit in a new repository \
         (an existing history only has its current commit recorded).",
    ));

    fix_first(&mut steps);
    explain(&mut steps, inp);
    let summary = Summary {
        add: steps.iter().filter(|s| s.change == Change::Add).count() as u32,
        fix: steps.iter().filter(|s| s.change == Change::Fix).count() as u32,
        check: steps.iter().filter(|s| s.change == Change::Check).count() as u32,
        needs_approval: steps.iter().filter(|s| s.needs_approval).count() as u32,
        guided: steps.iter().filter(|s| !s.can_auto).count() as u32,
        secrets,
    };
    let needs_gate = summary.needs_approval > 0 || !blocked.is_empty() || !inp.auto_approve;
    let text = format!("{} to add, {} to fix, {} unchanged", summary.add, summary.fix, unchanged.len());
    EnvPlan {
        env_plan: PLAN_SCHEMA,
        id: 0,
        parent: None,
        request: inp.request.clone(),
        assign_rev: inp.assign_rev,
        plan_rev: inp.plan_rev,
        isolation: inp.isolation.clone(),
        steps,
        unchanged,
        blocked,
        options,
        needs_gate,
        summary,
        cause: Cause { kind: CauseKind::Plan, by: "role:muassis".into(), summary: text },
        warnings,
        created_unix: 0,
    }
}

/// Puts drift fixes before new requirements among the runtime-to-service steps (pipeline.md §9.5:
/// drift is fixed first), keeping the order otherwise; workspace, Git and isolation stay first.
fn fix_first(steps: &mut [Step]) {
    let reqs = |s: &Step| (Kind::Runtime..=Kind::Service).contains(&s.kind);
    let (Some(a), Some(b)) = (steps.iter().position(reqs), steps.iter().rposition(reqs)) else { return };
    steps[a..=b].sort_by_key(|s| s.change != Change::Fix);
}

/// The plan as diff lines: drift fixes, then what is new, then checks and what stays as it is.
pub fn diff_lines(p: &EnvPlan) -> Vec<DiffLine> {
    let kind = |s: &Step| match (s.change, s.kind) {
        (Change::Fix, _) => "fix",
        (Change::Check, _) => "check",
        (Change::Add, Kind::Runtime | Kind::Tool | Kind::Hirfa | Kind::Service) => "install",
        (Change::Add, Kind::Connection | Kind::Mcp) => "connect",
        (Change::Add, Kind::Readiness | Kind::Lock) => "check",
        (Change::Add, _) => "create",
    };
    let line = |s: &Step| {
        let mut text = s.title.clone();
        if s.needs.iter().any(|n| n.starts_with("secret:")) {
            text.push_str(" (needs a secret → keychain)");
        }
        DiffLine { sign: s.change.sign().to_string(), kind: kind(s).into(), step: Some(s.id.clone()), text }
    };
    let mut out: Vec<DiffLine> = p.steps.iter().filter(|s| s.change == Change::Fix).map(line).collect();
    out.extend(p.steps.iter().filter(|s| s.change == Change::Add).map(line));
    out.extend(p.steps.iter().filter(|s| s.change == Change::Check).map(line));
    out.extend(p.unchanged.iter().map(|u| DiffLine {
        sign: "=".into(),
        kind: "unchanged".into(),
        step: None,
        text: u.clone(),
    }));
    out
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// The plan as text, one line per step and per unchanged item (pipeline.md §9.5).
pub fn render(p: &EnvPlan) -> String {
    let mut out = format!(
        "Environment plan {} · {} tier ({})\n",
        p.id,
        crate::isolation::name(p.isolation.tier),
        p.isolation.reason
    );
    for s in &p.steps {
        let mut flags = Vec::new();
        if s.needs_approval {
            flags.push("needs approval".to_string());
        }
        if !s.can_auto {
            flags.push("you do it".to_string());
        }
        flags.extend(s.needs.iter().cloned());
        let flags = if flags.is_empty() { String::new() } else { format!("  [{}]", flags.join(", ")) };
        out.push_str(&format!("  {} {:<22} {}{flags}\n", s.change.sign(), s.id, s.title));
    }
    for u in &p.unchanged {
        out.push_str(&format!("  = {u}\n"));
    }
    for b in &p.blocked {
        out.push_str(&format!("  ! blocked: {b}\n"));
    }
    for w in &p.warnings {
        out.push_str(&format!("  ! {w}\n"));
    }
    out
}
