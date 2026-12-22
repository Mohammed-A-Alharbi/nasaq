//! Adoption of a repository NASAQ has never seen (pipeline.md §9.6, case C).
//!
//! [`discover`] reads the repository and proposes: what it found, a `NASAQ.md` draft, the first
//! plan (no bricks, one rolling-wave pillar per major area) and the environment it can see without
//! installing or running the project's code. The proposal lives in NASAQ's data folder
//! ([`AdoptStore`]), never in the repository: **nothing in the repository is created, changed or
//! deleted before approval**. Approval is gate G1 on the adoption's first plan revision (the
//! proposal is that revision, and `NASAQ.md` is its Asas); policy never approves it and an agent
//! can't approve one it started. [`approve`] writes the files, [`baseline`] commits what NASAQ
//! wrote. ADR 0023.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use nasaq_domain::NewEvent;
use nasaq_intake::discover::{self, Discovery, Pinned};
use nasaq_intake::{ChangeType, Classification, PlanningMode, Request, RequestStatus, Risk, Size, Submitter};
use nasaq_mimar::{Cause, CauseKind, Decision, GateEntry, Node, NodeType, Outcome, Plan, PlanStore, RevState};
use nasaq_muassis::{Cmd, Host};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::ExistingError;

/// Schema version of a proposal.
pub const ADOPT_SCHEMA: u32 = 1;

/// A runtime the project needs, and where its version came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeSeen {
    pub name: String,
    /// The version the project pins, else the one on this computer; `None` when neither.
    pub version: Option<String>,
    /// `project` (the repository's own files or environment), `system` (on PATH) or `missing`.
    pub source: String,
    pub evidence: String,
}

/// A tool on this computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolSeen {
    pub id: String,
    pub found: bool,
    pub version: Option<String>,
    pub source: String,
}

/// The environment adoption can see without installing anything.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct EnvironmentSeen {
    pub runtimes: Vec<RuntimeSeen>,
    pub tools: Vec<ToolSeen>,
}

/// A decision on a proposal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Decided {
    pub decision: String,
    pub by: String,
    pub comment: String,
    pub unix: u64,
}

/// An adoption proposal (`<data>/adopt/<project-key>/proposal.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Proposal {
    pub adopt: u32,
    pub key: String,
    pub root: String,
    /// `proposed`, `approved` or `cancelled`.
    pub status: String,
    pub tree_hash: String,
    pub files: u32,
    pub created_unix: u64,
    /// Who asked for it (`user:local`, `agent:<name>`).
    pub started_by: String,
    pub discovery: Discovery,
    pub environment: EnvironmentSeen,
    pub nasaq_md: String,
    /// The repository has a `NASAQ.md` already: it is kept, never replaced.
    pub nasaq_md_exists: bool,
    pub plan: Plan,
    pub validation: serde_json::Value,
    /// The files approval writes.
    pub writes: Vec<String>,
    pub decision: Option<Decided>,
}

/// Where proposals are kept before approval: NASAQ's data folder, outside the repository.
pub struct AdoptStore {
    dir: PathBuf,
}

impl AdoptStore {
    /// The store for the project with folder key `key` under the data folder `data`.
    pub fn new(data: &Path, key: &str) -> Self {
        Self { dir: data.join("adopt").join(key) }
    }

    fn path(&self) -> PathBuf {
        self.dir.join("proposal.json")
    }

    /// The proposal, if there is one.
    pub fn load(&self) -> Result<Option<Proposal>, ExistingError> {
        let p = self.path();
        match std::fs::read_to_string(&p) {
            Ok(t) => {
                serde_json::from_str(&t).map(Some).map_err(|e| ExistingError::Parse(format!("{}: {e}", p.display())))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(ExistingError::Io(format!("{}: {e}", p.display()))),
        }
    }

    /// Saves `p`, and its `NASAQ.md` draft beside it for reading.
    pub fn save(&self, p: &Proposal) -> Result<(), ExistingError> {
        let text = serde_json::to_string_pretty(p).map_err(|e| ExistingError::Parse(e.to_string()))?;
        nasaq_storage::write_atomic(&self.path(), text.as_bytes())?;
        nasaq_storage::write_atomic(&self.dir.join("NASAQ.md"), p.nasaq_md.as_bytes())?;
        Ok(())
    }

    /// Deletes the proposal.
    pub fn delete(&self) -> Result<(), ExistingError> {
        match std::fs::remove_dir_all(&self.dir) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(ExistingError::Io(format!("{}: {e}", self.dir.display()))),
        }
    }
}

/// Whether `root` is a NASAQ project already (adoption is for folders that aren't).
pub fn is_project(root: &Path) -> bool {
    root.join(".nasaq").join("project.toml").is_file() || PlanStore::new(root).live().ok().flatten().is_some()
}

/// The runtimes the languages need, with the project's pins first.
fn environment(d: &Discovery, detection: &nasaq_muassis::Detection) -> EnvironmentSeen {
    let mut runtimes: Vec<RuntimeSeen> = d
        .pinned
        .iter()
        .map(|p: &Pinned| RuntimeSeen {
            name: p.name.clone(),
            version: Some(p.version.clone()),
            source: "project".into(),
            evidence: p.evidence.clone(),
        })
        .collect();
    let needs: &[(&str, &[&str], &str)] = &[
        ("python", &["python"], "python"),
        ("node", &["javascript", "typescript", "vue", "svelte"], "node"),
        ("rust", &["rust"], "rustc"),
        ("go", &["go"], "go"),
        ("dart", &["dart"], "flutter"),
    ];
    for (name, langs, tool) in needs {
        if runtimes.iter().any(|r| r.name == *name) || !d.languages.iter().any(|l| langs.contains(&l.id.as_str())) {
            continue;
        }
        let found = detection.found(tool);
        runtimes.push(RuntimeSeen {
            name: name.to_string(),
            version: found.and_then(|t| t.version.clone()),
            source: if found.is_some() { "system".into() } else { "missing".into() },
            evidence: match found {
                Some(_) => format!("{tool} on PATH"),
                None => format!("{} files, no {tool} on PATH", langs.join("/")),
            },
        });
    }
    let tools = detection
        .tools
        .iter()
        .map(|t| ToolSeen {
            id: t.id.clone(),
            found: t.found,
            version: t.version.clone(),
            source: t.source.name().into(),
        })
        .collect();
    EnvironmentSeen { runtimes, tools }
}

/// The `NASAQ.md` draft: what was found, as rules a person can edit.
pub fn draft_nasaq_md(d: &Discovery, env: &EnvironmentSeen) -> String {
    let title = d.readme.as_ref().map(|r| r.title.clone()).unwrap_or_else(|| d.name.clone());
    let mut s = format!("# {title}\n\n");
    if let Some(r) = d.readme.as_ref().filter(|r| !r.summary.is_empty()) {
        s.push_str(&format!("{}\n\n", r.summary));
    }
    s.push_str(
        "Project rules for people and AI agents, drafted by NASAQ when it adopted this repository. Edit them.\n\n",
    );
    s.push_str("## Stack\n\n");
    let langs: Vec<String> = d.languages.iter().take(5).map(|l| format!("{} ({} files)", l.id, l.files)).collect();
    if !langs.is_empty() {
        s.push_str(&format!("- Languages: {}\n", langs.join(", ")));
    }
    if !d.build_systems.is_empty() {
        let b: Vec<String> = d.build_systems.iter().map(|b| format!("{} (`{}`)", b.id, b.file)).collect();
        s.push_str(&format!("- Build: {}\n", b.join(", ")));
    }
    if !d.package_managers.is_empty() {
        let p: Vec<String> = d.package_managers.iter().map(|p| format!("{} (`{}`)", p.id, p.file)).collect();
        s.push_str(&format!("- Packages: {}\n", p.join(", ")));
    }
    for r in &env.runtimes {
        if let Some(v) = &r.version {
            s.push_str(&format!("- {} {v} ({}: {})\n", r.name, r.source, r.evidence));
        }
    }
    s.push_str("\n## Layout\n\n");
    for a in &d.areas {
        s.push_str(&format!("- `{}`: {} ({})\n", a.path, a.title, a.languages.join(", ")));
    }
    for f in d.layout.iter().filter(|f| f.kind != "source") {
        s.push_str(&format!("- `{}/`: {}\n", f.path, f.kind));
    }
    s.push_str("\n## Checks before a change is done\n\n");
    if d.test_commands.is_empty() {
        s.push_str("- No test command was found; add one here.\n");
    }
    for t in &d.test_commands {
        s.push_str(&format!("- `{}` (from {})\n", t.command, t.from));
    }
    for c in &d.ci {
        if !c.jobs.is_empty() {
            s.push_str(&format!("- CI ({}): {}\n", c.file, c.jobs.join(", ")));
        }
    }
    if !d.instructions.is_empty() {
        s.push_str("\n## Other instruction files\n\n");
        for i in &d.instructions {
            s.push_str(&format!("- `{}` ({} lines): read it; these rules don't replace it.\n", i.file, i.lines));
        }
    }
    s.push_str("\n## Secrets\n\n- Secrets live in the OS keychain, never in files.\n");
    for e in &d.env_names {
        if !e.names.is_empty() {
            s.push_str(&format!(
                "- `{}` names: {}\n",
                e.file,
                e.names.iter().map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", ")
            ));
        }
    }
    s
}

/// The first plan: the project block from the README, one outcome and one rolling-wave pillar per
/// major area, no bricks (they come with the first requests).
pub fn first_plan(d: &Discovery, request: &str) -> Plan {
    let mut plan = Plan::empty(1, request, "lamha");
    plan.project.title = d.readme.as_ref().map(|r| r.title.clone()).unwrap_or_else(|| d.name.clone());
    plan.project.vision = d
        .readme
        .as_ref()
        .map(|r| r.summary.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("Keep {} working and grow it request by request.", d.name));
    let check = d.test_commands.first().map(|t| format!("`{}` passes", t.command)).unwrap_or("its checks pass".into());
    for (i, a) in d.areas.iter().enumerate() {
        let id = format!("O{}", i + 1);
        plan.project.outcomes.push(Outcome {
            id: id.clone(),
            text: format!("{} keeps working as it grows", a.title),
            metric: check.clone(),
        });
        let mut p = Node::new(&(i + 1).to_string(), NodeType::Pillar, &a.title);
        p.rolling_wave = true;
        p.deferred = "Code that exists already: its bricks come with the first request that changes it".into();
        p.outcomes = vec![id];
        p.description = format!(
            "The code under `{}` ({}). Planned in detail when a request needs it.",
            a.path,
            a.languages.join(", ")
        );
        plan.tree.push(p);
    }
    plan.meta.cause = Cause {
        kind: CauseKind::Edit,
        by: "engine:adopt".into(),
        summary: format!("Adopted {}: one rolling-wave pillar per area", d.name),
        proposal: None,
    };
    plan
}

/// Reads the repository at `root` and saves a proposal. Writes nothing in the repository.
pub async fn discover(
    root: &Path,
    store: &AdoptStore,
    key: &str,
    host: &dyn Host,
    by: &str,
    log: &(dyn Fn(NewEvent) + Sync),
) -> Result<Proposal, ExistingError> {
    if is_project(root) {
        return Err(ExistingError::Input(format!(
            "{} is a NASAQ project already; adoption is for repositories NASAQ hasn't seen",
            root.display()
        )));
    }
    let (tree_hash, files) = discover::tree_hash(root)?;
    let mut d = discover::discover(root)?;
    let git = crate::reconcile::git_state(root, host).await;
    d.git = discover::GitFacts {
        repo: git.repo,
        branch: git.branch,
        head: git.head,
        uncommitted_count: git.uncommitted_count,
    };
    let detection = nasaq_muassis::detect::detect(host).await;
    let env = environment(&d, &detection);
    let nasaq_md_exists = root.join("NASAQ.md").is_file();
    let nasaq_md = if nasaq_md_exists {
        std::fs::read_to_string(root.join("NASAQ.md")).unwrap_or_default()
    } else {
        draft_nasaq_md(&d, &env)
    };
    let plan = first_plan(&d, "REQ-0001");
    let report = nasaq_mimar::validate(&plan, Default::default());
    let mut writes = vec![".nasaq/project.toml".to_string(), ".nasaq/.gitignore".into()];
    if !nasaq_md_exists {
        writes.insert(0, "NASAQ.md".into());
    }
    writes.extend(
        [
            ".nasaq/adopt/discovery.yaml",
            ".nasaq/requests/REQ-0001/",
            ".nasaq/plans/",
            ".nasaq/env/env.toml",
            ".nasaq/local/codemap.json (not committed)",
        ]
        .map(String::from),
    );
    let p = Proposal {
        adopt: ADOPT_SCHEMA,
        key: key.to_string(),
        root: root.display().to_string(),
        status: "proposed".into(),
        tree_hash,
        files,
        created_unix: nasaq_mimar::store::now_unix(),
        started_by: by.to_string(),
        discovery: d,
        environment: env,
        nasaq_md,
        nasaq_md_exists,
        validation: json!({ "errors": report.errors, "warnings": report.warnings, "findings": report.findings }),
        plan,
        writes,
        decision: None,
    };
    store.save(&p)?;
    log(NewEvent::new("adopt.discovered").payload(json!({
        "files": p.files, "languages": p.discovery.languages.iter().map(|l| &l.id).collect::<Vec<_>>(),
        "areas": p.discovery.areas.iter().map(|a| &a.path).collect::<Vec<_>>(),
    })));
    Ok(p)
}

/// A decision on a proposal.
pub struct Decide<'a> {
    /// `approve`, `approve_with_edits` or `cancel`.
    pub decision: &'a str,
    /// The `NASAQ.md` text as the person edited it (`approve_with_edits`).
    pub nasaq_md: Option<&'a str>,
    pub comment: Option<&'a str>,
    pub by: &'a str,
}

/// What approval wrote.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Adopted {
    pub request: String,
    pub plan_rev: u32,
    pub written: Vec<String>,
}

/// What [`approve`] did.
#[derive(Debug, Clone, PartialEq)]
pub enum AdoptOutcome {
    Adopted(Adopted),
    Cancelled,
}

/// Decides the proposal. `approve` checks the repository is as discovery saw it, then registers
/// the folder through `register` (which writes `.nasaq/project.toml`), writes `NASAQ.md` when there
/// was none, the discovery, the adoption request, plan rev 1 with its G1 approval, `env.toml` and
/// the code map. `cancel` deletes the proposal.
pub fn approve(
    root: &Path,
    store: &AdoptStore,
    d: Decide<'_>,
    register: &dyn Fn(&Path) -> Result<(), String>,
    log: &dyn Fn(NewEvent),
) -> Result<AdoptOutcome, ExistingError> {
    let mut p = store
        .load()?
        .ok_or_else(|| ExistingError::Input("there is no adoption proposal: `nasaq adopt` first".into()))?;
    if p.status != "proposed" {
        return Err(ExistingError::Input(format!("the proposal is {} already", p.status)));
    }
    if d.by == nasaq_planner::gate::POLICY {
        return Err(ExistingError::NotAllowed("policy never approves an adoption: a person does".into()));
    }
    if d.by.starts_with("agent:") && d.by == p.started_by {
        return Err(ExistingError::NotAllowed(format!(
            "{} started this adoption; an agent can't approve its own",
            d.by
        )));
    }
    let comment = d.comment.map(str::trim).unwrap_or_default().to_string();
    let decided = Decided {
        decision: d.decision.into(),
        by: d.by.into(),
        comment: comment.clone(),
        unix: nasaq_mimar::store::now_unix(),
    };
    match d.decision {
        "cancel" => {
            store.delete()?;
            log(NewEvent::new("adopt.decided").payload(json!({ "decision": "cancel", "by": d.by })));
            return Ok(AdoptOutcome::Cancelled);
        }
        "approve" | "approve_with_edits" => {}
        other => {
            return Err(ExistingError::Input(format!(
                "decision must be approve, approve_with_edits or cancel, not `{other}`"
            )));
        }
    }
    if d.decision == "approve_with_edits" {
        let text = d.nasaq_md.map(str::trim).filter(|t| !t.is_empty()).ok_or_else(|| {
            ExistingError::Input("approve_with_edits needs `nasaq_md`: the draft as you edited it".into())
        })?;
        p.nasaq_md = format!("{text}\n");
    }
    let (now, _) = discover::tree_hash(root)?;
    if now != p.tree_hash {
        return Err(ExistingError::Conflict(
            "the repository changed since discovery; discover again (`nasaq adopt --refresh`)".into(),
        ));
    }

    // Approved: from here on NASAQ writes.
    let mut written = Vec::new();
    register(root).map_err(ExistingError::Input)?;
    written.extend([".nasaq/project.toml".to_string(), ".nasaq/.gitignore".to_string()]);
    if !root.join("NASAQ.md").exists() {
        nasaq_storage::write_atomic(&root.join("NASAQ.md"), p.nasaq_md.as_bytes())?;
        written.push("NASAQ.md".into());
    }
    let disc = format!(
        "# What NASAQ found when it adopted this repository (pipeline.md §9.6). Names only, never values.\n{}",
        serde_yaml::to_string(&p.discovery).map_err(|e| ExistingError::Parse(e.to_string()))?
    );
    nasaq_storage::write_atomic(&root.join(".nasaq").join("adopt").join("discovery.yaml"), disc.as_bytes())?;
    written.push(".nasaq/adopt/discovery.yaml".into());

    // The adoption request, classified by the rules.
    let intake = nasaq_intake::Store::new(root);
    let id = intake.reserve_request_id()?;
    let submitter = if d.by.starts_with("agent:") {
        Submitter { kind: nasaq_intake::SubmitterKind::Agent, id: d.by.into(), on_behalf_of: None }
    } else {
        Submitter { kind: nasaq_intake::SubmitterKind::Human, id: d.by.into(), on_behalf_of: None }
    };
    intake.save_request(&Request {
        request: 1,
        id: id.clone(),
        submitter,
        project: p.key.clone(),
        text: format!("Adopt {} with NASAQ", p.discovery.name),
        attachments: Vec::new(),
        sources: Vec::new(),
        preferences: nasaq_intake::Preferences { planning_mode: PlanningMode::Lamha, ..Default::default() },
        created_unix: nasaq_mimar::store::now_unix(),
        status: RequestStatus::Ready,
        error: None,
    })?;
    intake.save_classification(
        &id,
        &Classification::new(
            Size::S,
            Risk::Low,
            ChangeType::FoundationChange,
            PlanningMode::Lamha,
            vec![
                "size S: adoption adds no bricks".into(),
                "risk low: nothing in the repository changes but NASAQ's own files".into(),
                "type foundation_change: adoption writes the project rules (NASAQ.md) and the first plan".into(),
                "mode lamha: the plan is rolling-wave pillars only".into(),
            ],
        ),
    )?;
    written.push(format!(".nasaq/requests/{id}/"));

    // Plan rev 1 and its G1 approval: the person's decision on the proposal.
    let mut plan = p.plan.clone();
    plan.meta.request = id.clone();
    plan.meta.created_unix = 0;
    plan.meta.cause.by = d.by.into();
    let plans = PlanStore::new(root);
    let saved = plans.save_revision(plan, None)?;
    if saved.plan.meta.state != RevState::Valid {
        return Err(ExistingError::Input(format!(
            "the first plan has validator errors: {}",
            saved.report.error_lines().join("; ")
        )));
    }
    for ev in nasaq_planner::revision_events(None, &saved.plan) {
        log(ev);
    }
    let why = if comment.is_empty() { format!("Adopted {}", p.discovery.name) } else { comment.clone() };
    plans.record_gate(GateEntry {
        gate: "G1".into(),
        request: id.clone(),
        rev: saved.plan.meta.rev,
        decision: if d.decision == "approve" { Decision::Approve } else { Decision::ApproveWithEdits },
        by: d.by.into(),
        comment: why.clone(),
        unix: nasaq_mimar::store::now_unix(),
    })?;
    log(NewEvent::new("gate.decided").payload(json!({
        "gate": "G1", "request": id, "plan_rev": saved.plan.meta.rev, "decision": d.decision, "by": d.by,
        "comment": why, "adopt": true,
    })));
    written.push(".nasaq/plans/".into());

    // The environment as the project pins it; Al-Muassis plans from it.
    let runtimes: BTreeMap<String, String> = p
        .environment
        .runtimes
        .iter()
        .filter_map(|r| r.version.as_ref().map(|v| (r.name.clone(), major_minor(v))))
        .collect();
    let desired =
        nasaq_muassis::desired::Desired { schema: nasaq_muassis::desired::ENV_SCHEMA, runtimes, ..Default::default() };
    nasaq_muassis::desired::merge_with(root, &desired, true)?;
    written.push(".nasaq/env/env.toml".into());
    crate::codemap::write(root)?;

    p.status = "approved".into();
    p.decision = Some(decided);
    store.save(&p)?;
    log(NewEvent::new("adopt.decided").payload(json!({ "decision": d.decision, "by": d.by, "request": id })));
    log(NewEvent::new("adopt.applied").payload(json!({ "request": id, "written": written })));
    Ok(AdoptOutcome::Adopted(Adopted { request: id, plan_rev: saved.plan.meta.rev, written }))
}

/// `3.12.1` → `3.12`; `22` stays `22`. The environment asks for at least that.
fn major_minor(v: &str) -> String {
    v.split('.').take(2).collect::<Vec<_>>().join(".")
}

/// Commits the files NASAQ wrote (`NASAQ.md` when it wrote it, and `.nasaq/`, whose `local/` Git
/// ignores) as the baseline, without running the repository's hooks (NASAQ runs none of the
/// project's code while adopting). Never commits the repository's own changes. `Ok(None)`: not a
/// Git repository. `Err`: Git refused; the reason is in the string.
pub async fn baseline(root: &Path, host: &dyn Host, written: &[String]) -> Result<Option<String>, String> {
    let git = |args: &[&str]| {
        let mut all = vec!["-c", "core.fsmonitor=false", "-c", "core.hooksPath="];
        all.extend_from_slice(args);
        Cmd::new("git", &all).cwd(root).timeout(60)
    };
    let inside = host.run(&git(&["rev-parse", "--is-inside-work-tree"])).await?;
    if !inside.ok() {
        return Ok(None);
    }
    let mut paths: Vec<&str> = vec![".nasaq"];
    if written.iter().any(|w| w == "NASAQ.md") {
        paths.push("NASAQ.md");
    }
    let mut add = vec!["add", "--"];
    add.extend(&paths);
    let out = host.run(&git(&add)).await?;
    if !out.ok() {
        return Err(format!("git add: {}", out.tail(300)));
    }
    // The person's own identity when Git has one; NASAQ's otherwise (as the environment's baseline).
    let identity = host.run(&git(&["config", "user.email"])).await.is_ok_and(|o| o.ok());
    let mut commit = vec![];
    if !identity {
        commit.extend(["-c", "user.name=NASAQ", "-c", "user.email=nasaq@localhost"]);
    }
    commit.extend(["commit", "--no-verify", "-q", "-m", "chore(nasaq): adopt this repository with NASAQ", "--"]);
    commit.extend(&paths);
    let out = host.run(&git(&commit)).await?;
    if !out.ok() {
        return Err(format!("git commit: {}", out.tail(300)));
    }
    let head = host.run(&git(&["rev-parse", "HEAD"])).await?;
    Ok(Some(head.stdout.trim().to_string()).filter(|h| !h.is_empty()))
}
