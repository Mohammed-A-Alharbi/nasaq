//! G4 Delivery (execution.md §5, §14; ADR 0026). A run that ends `done` opens G4 with its options:
//! a pull request first when the project has a GitHub remote and `gh` is signed in, else a local
//! merge. A person decides (or `[delivery] auto = true` does, for low-risk runs that passed every
//! check and a different-model review). Delivery then, in order: brings the run branch up to date
//! with the target (a merge into the run branch, never a rewrite of the target), runs the project
//! checks on it, commits the run's records on it, merges it into the target or pushes it and opens
//! a pull request whose body is the run report, and prunes the run's worktrees and brick branches.
//! NASAQ never force-pushes, merges a pull request or changes branch protection.

use std::path::{Path, PathBuf};

use nasaq_domain::NewEvent;
use nasaq_mimar::Risk;
use nasaq_muassis::{Cmd, System};
use nasaq_mudaqqiq::{CheckResult, Severity, command};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::engine::{Exec, by_person};
use crate::git::Git;
use crate::run::{BrickState, Run, RunStatus, now};
use crate::{ExecError, report, settings, worktrees_dir};

/// Who decides an auto-delivery.
pub const AUTO_BY: &str = "policy:auto-delivery";

/// The `[delivery]` settings in `.nasaq/project.toml`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DeliverySettings {
    /// Deliver low-risk runs that passed everything without a person (off by default, §14).
    pub auto: bool,
    /// The method for auto-delivery (`pr` or `merge`; default the recommended option).
    pub method: Option<String>,
    /// The remote to push to (default `origin`, else the only remote).
    pub remote: Option<String>,
    /// Open pull requests as drafts.
    pub draft: bool,
}

/// The `[delivery]` settings of the project at `root`.
pub fn delivery_settings(root: &Path) -> DeliverySettings {
    let table: toml::Table = std::fs::read_to_string(root.join(".nasaq").join("project.toml"))
        .ok()
        .and_then(|t| toml::from_str(&t).ok())
        .unwrap_or_default();
    let d = table.get("delivery");
    let get = |k: &str| d.and_then(|t| t.get(k));
    DeliverySettings {
        auto: get("auto").and_then(|v| v.as_bool()).unwrap_or(false),
        method: get("method").and_then(|v| v.as_str()).filter(|m| matches!(*m, "pr" | "merge")).map(String::from),
        remote: get("remote").and_then(|v| v.as_str()).map(String::from).filter(|r| !r.trim().is_empty()),
        draft: get("draft").and_then(|v| v.as_bool()).unwrap_or(false),
    }
}

/// A way to deliver.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct DeliveryOption {
    /// `pr` or `merge`.
    pub method: String,
    pub available: bool,
    pub recommended: bool,
    pub reason: String,
}

/// Where the project is hosted.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Hosting {
    pub remote: String,
    pub url: String,
    pub github: bool,
    /// `signed_in`, `signed_out`, `missing`, or `unchecked` (not a GitHub remote).
    pub gh: String,
}

/// Whether auto-delivery applies.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct AutoInfo {
    pub enabled: bool,
    pub eligible: bool,
    #[serde(default)]
    pub reasons: Vec<String>,
}

/// One step of a delivery.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Step {
    /// `sync`, `checks`, `records`, `merge`, `push`, `pr`, `outputs`, `prune`.
    pub step: String,
    pub ok: bool,
    #[serde(default)]
    pub note: String,
    pub unix: u64,
}

/// Bringing the run branch up to date with the target.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SyncInfo {
    pub moved: bool,
    pub target_head: String,
    #[serde(default)]
    pub merge: Option<String>,
    #[serde(default)]
    pub conflicts: Vec<String>,
}

/// The pushed branch.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Push {
    pub remote: String,
    pub branch: String,
}

/// The pull request opened.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PullRequest {
    pub number: Option<u64>,
    pub url: String,
    pub title: String,
    pub draft: bool,
}

/// A branch delivery kept.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Kept {
    pub branch: String,
    pub reason: String,
}

/// What pruning removed.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Pruned {
    pub worktrees: u32,
    #[serde(default)]
    pub branches: Vec<String>,
    #[serde(default)]
    pub kept: Vec<Kept>,
}

/// G4 of a run (engine-protocol.md, "G4 Delivery").
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Delivery {
    /// `awaiting`, `held`, `delivering`, `delivered`, `conflict` or `failed`.
    pub status: String,
    pub target: String,
    pub branch: String,
    #[serde(default)]
    pub options: Vec<DeliveryOption>,
    #[serde(default)]
    pub hosting: Option<Hosting>,
    #[serde(default)]
    pub auto: AutoInfo,
    #[serde(default)]
    pub method: Option<String>,
    #[serde(default)]
    pub by: Option<String>,
    /// Decided by auto-delivery (`by` is `policy:auto-delivery`), not a person.
    #[serde(default)]
    pub automatic: bool,
    #[serde(default)]
    pub decided_unix: Option<u64>,
    #[serde(default)]
    pub comment: String,
    #[serde(default)]
    pub steps: Vec<Step>,
    #[serde(default)]
    pub sync: Option<SyncInfo>,
    #[serde(default)]
    pub checks: Vec<CheckResult>,
    #[serde(default)]
    pub records: Option<String>,
    #[serde(default)]
    pub merge: Option<String>,
    #[serde(default)]
    pub push: Option<Push>,
    #[serde(default)]
    pub pr: Option<PullRequest>,
    #[serde(default)]
    pub pruned: Option<Pruned>,
    #[serde(default)]
    pub error: Option<String>,
}

/// A person's G4 decision.
#[derive(Debug, Clone, Default)]
pub struct Decision {
    pub run: Option<String>,
    /// `pr`, `merge` or `hold`.
    pub decision: String,
    pub by: String,
    pub title: Option<String>,
    pub draft: Option<bool>,
    pub comment: String,
}

/// The `gh` program: `NASAQ_GH` when set (another `gh`, a test's), else `gh` on `PATH`.
fn gh_program() -> String {
    std::env::var("NASAQ_GH").ok().filter(|v| !v.trim().is_empty()).unwrap_or_else(|| "gh".into())
}

async fn gh(root: &Path, args: &[&str], secs: u64) -> Result<nasaq_muassis::CmdOut, String> {
    let cmd = Cmd::new(&gh_program(), args).cwd(root).timeout(secs);
    System.run(&cmd).await
}

/// Where the project at `root` is hosted: the remote delivery would push to, its URL, whether it
/// is on GitHub and whether `gh` is signed in there. `None` without a remote.
pub async fn hosting(root: &Path, prefer: Option<&str>) -> Option<Hosting> {
    let git = Git::new(root);
    let remotes = git.remotes().await;
    let remote = match prefer {
        Some(p) => remotes.iter().find(|r| *r == p).cloned()?,
        None => remotes
            .iter()
            .find(|r| *r == "origin")
            .cloned()
            .or_else(|| (remotes.len() == 1).then(|| remotes[0].clone()))?,
    };
    let url = git.remote_url(&remote).await.unwrap_or_default();
    let github = url.to_ascii_lowercase().contains("github.com");
    let gh = if !github {
        "unchecked".to_string()
    } else {
        match self::gh(root, &["auth", "status", "--hostname", "github.com"], 30).await {
            Ok(o) if o.ok() => "signed_in".into(),
            Ok(_) => "signed_out".into(),
            Err(_) => "missing".into(),
        }
    };
    Some(Hosting { remote, url: redact_url(&url), github, gh })
}

/// A remote URL without any credentials in it (`https://user:token@host/…`).
fn redact_url(url: &str) -> String {
    match (url.find("://"), url.find('@')) {
        (Some(s), Some(at)) if at > s && !url[s + 3..at].contains('/') => {
            format!("{}{}", &url[..s + 3], &url[at + 1..])
        }
        _ => url.to_string(),
    }
}

/// G4's options (execution.md §14): a pull request first when the remote is on GitHub and `gh` is
/// signed in, a local merge second; otherwise a local merge only.
pub fn options(h: Option<&Hosting>, target: &str, branch: &str) -> Vec<DeliveryOption> {
    let merge_reason = format!("merge {branch} into {target} in this folder");
    let pr = match h {
        None => Err("the project has no remote".to_string()),
        Some(h) if !h.github => Err(format!("{} isn't on GitHub", h.remote)),
        Some(h) if h.gh == "missing" => Err("gh isn't installed".to_string()),
        Some(h) if h.gh != "signed_in" => Err("gh isn't signed in (run `gh auth login` yourself)".to_string()),
        Some(h) => Ok(format!("{} is on GitHub and gh is signed in", h.remote)),
    };
    match pr {
        Ok(why) => vec![
            DeliveryOption { method: "pr".into(), available: true, recommended: true, reason: why },
            DeliveryOption { method: "merge".into(), available: true, recommended: false, reason: merge_reason },
        ],
        Err(why) => vec![
            DeliveryOption { method: "merge".into(), available: true, recommended: true, reason: merge_reason },
            DeliveryOption { method: "pr".into(), available: false, recommended: false, reason: why },
        ],
    }
}

/// Whether `run` may be delivered without a person: auto-delivery on, and every done brick low
/// risk, through every layer-1 check and reviewed on a different model.
pub fn auto_info(root: &Path, run: &Run, s: &DeliverySettings) -> AutoInfo {
    let mut reasons = Vec::new();
    if !s.auto {
        reasons.push("[delivery] auto is off".to_string());
    }
    let plan = nasaq_mimar::PlanStore::new(root).live().ok().flatten();
    for b in run.bricks.iter().filter(|b| b.state == BrickState::Done) {
        let risk = b
            .contract
            .as_ref()
            .and_then(|c| c.risk)
            .or_else(|| plan.as_ref().and_then(|p| p.find(&b.brick)).and_then(|n| n.risk));
        if risk != Some(Risk::Low) {
            reasons.push(format!("{} is {} risk", b.brick, risk.map_or("unknown", |r| r.name())));
        }
        let ev = nasaq_mudaqqiq::evidence::load(root, &b.brick).filter(|e| e.run == run.id);
        match ev {
            None => reasons.push(format!("{} has no evidence from this run", b.brick)),
            Some(e) => {
                if e.outcome != "passed" || e.checks.iter().any(|c| !c.ok && c.severity == Severity::Error) {
                    reasons.push(format!("{} didn't pass every check", b.brick));
                }
                match &e.review {
                    Some(r) if r.skipped.is_none() && r.passed() && !r.same_model => {}
                    Some(r) if r.same_model => reasons.push(format!("{} was reviewed on its builder's model", b.brick)),
                    _ => reasons.push(format!("{} has no passing review", b.brick)),
                }
            }
        }
    }
    let eligible = reasons.iter().all(|r| r == "[delivery] auto is off");
    AutoInfo { enabled: s.auto, eligible: eligible && s.auto, reasons }
}

fn emit(exec: &Exec, run: &Run, change: &str, step: Option<&Step>) {
    let mut m = json!({ "type": "delivery", "run": run.id, "delivery": run.delivery, "change": change });
    if let Some(s) = step {
        m["step"] = json!(s);
    }
    exec.host().emit(m);
}

fn log(exec: &Exec, run: &Run, kind: &str, payload: Value) {
    let mut p = payload;
    p["run"] = json!(run.id);
    exec.host().log(exec.root(), NewEvent::new(kind).request(run.snapshot.request.clone()).payload(p));
}

/// Opens G4 for run `id` if it ended `done` and has no delivery yet; delivers it at once when
/// auto-delivery applies. The caller holds the run.
pub async fn open(exec: &Exec, id: &str) -> Result<Option<Run>, ExecError> {
    let store = exec.store();
    let mut r = store.load(id)?;
    if r.status != RunStatus::Done || r.delivery.is_some() || !r.bricks.iter().any(|b| b.state == BrickState::Done) {
        return Ok(None);
    }
    let root = exec.root();
    let s = delivery_settings(root);
    let h = hosting(root, s.remote.as_deref()).await;
    let opts = options(h.as_ref(), &r.snapshot.target, &r.snapshot.branch);
    let auto = auto_info(root, &r, &s);
    r.delivery = Some(Delivery {
        status: "awaiting".into(),
        target: r.snapshot.target.clone(),
        branch: r.snapshot.branch.clone(),
        options: opts.clone(),
        hosting: h,
        auto: auto.clone(),
        ..Delivery::default()
    });
    store.save(&mut r)?;
    store.journal(&r.id, "delivery", "start", None, json!({ "status": "awaiting", "auto": auto.eligible }));
    let _ = report::write(root, &r);
    emit(exec, &r, "opened", None);
    log(
        exec,
        &r,
        "gate.opened",
        json!({ "gate": "G4", "options": opts.iter().filter(|o| o.available).map(|o| &o.method).collect::<Vec<_>>() }),
    );
    if auto.eligible {
        let method = s
            .method
            .clone()
            .filter(|m| opts.iter().any(|o| o.available && o.method == *m))
            .or_else(|| opts.iter().find(|o| o.recommended).map(|o| o.method.clone()))
            .unwrap_or_else(|| "merge".into());
        let d = Decision { run: Some(r.id.clone()), decision: method, by: AUTO_BY.into(), ..Decision::default() };
        return deliver(exec, &r.id, &d).await.map(Some);
    }
    Ok(Some(r))
}

/// A person decides G4 for a run (the newest by default): `hold`, or deliver by `pr` or `merge`.
pub async fn decide(exec: &Exec, d: &Decision) -> Result<Run, ExecError> {
    if !by_person(&d.by) {
        return Err(ExecError::NotAllowed(format!("only a person decides G4 (`user:<name>`), not `{}`", d.by)));
    }
    let store = exec.store();
    let r = match &d.run {
        Some(id) => store.load(id)?,
        None => store.latest()?.ok_or_else(|| ExecError::NoRun("(none)".into()))?,
    };
    let Some(del) = &r.delivery else {
        return Err(ExecError::Conflict(format!(
            "{} is {}: only a run that ended done is delivered{}",
            r.id,
            r.status.name(),
            if matches!(r.status, RunStatus::Blocked | RunStatus::Stopped) {
                " (retry or skip its bricks first)"
            } else {
                ""
            }
        )));
    };
    if !matches!(del.status.as_str(), "awaiting" | "held" | "conflict" | "failed") {
        return Err(ExecError::Conflict(format!("{}'s delivery is {}", r.id, del.status)));
    }
    let _lock = store.lock(&r.id)?;
    match d.decision.as_str() {
        "hold" => {
            let mut r = r;
            if let Some(x) = r.delivery.as_mut() {
                x.status = "held".into();
                x.by = Some(d.by.clone());
                x.decided_unix = Some(now());
                x.comment = d.comment.clone();
            }
            store.save(&mut r)?;
            emit(exec, &r, "held", None);
            log(
                exec,
                &r,
                "gate.decided",
                json!({ "gate": "G4", "decision": "hold", "by": d.by, "comment": d.comment }),
            );
            Ok(r)
        }
        "pr" | "merge" => {
            if !del.options.iter().any(|o| o.available && o.method == d.decision) {
                let why =
                    del.options.iter().find(|o| o.method == d.decision).map(|o| o.reason.clone()).unwrap_or_default();
                return Err(ExecError::Failed(format!("`{}` isn't available: {why}", d.decision)));
            }
            deliver(exec, &r.id, d).await
        }
        other => Err(ExecError::Failed(format!("unknown decision `{other}` (pr, merge, hold)"))),
    }
}

/// The files of run `r`'s records: (path in the repository, where its live copy is now). The run's
/// own folder (`run.yaml`, `report.md`, `metrics.yaml`, `reviews.yaml`) and its bricks' evidence;
/// the project-wide files in `.nasaq/local/` are this computer's and never committed.
fn record_files(root: &Path, r: &Run) -> Vec<(String, PathBuf)> {
    fn walk(dir: &Path, rel: &str, out: &mut Vec<(String, PathBuf)>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let (p, sub) = (e.path(), format!("{rel}/{name}"));
            if p.is_dir() {
                walk(&p, &sub, out);
            } else if p.is_file() {
                out.push((sub, p));
            }
        }
    }
    let mut out = Vec::new();
    for f in ["run.yaml", "report.md", "metrics.yaml", "reviews.yaml"] {
        let rel = format!(".nasaq/runs/{}/{f}", r.id);
        let src = nasaq_storage::record(root, &rel);
        if src.is_file() {
            out.push((rel, src));
        }
    }
    for b in &r.bricks {
        let rel = format!(".nasaq/evidence/{}", b.brick);
        walk(&nasaq_storage::record(root, &rel), &rel, &mut out);
    }
    out
}

/// Once `files` are committed on the run branch, their live copies move to `.nasaq/local/live/`
/// and the project folder keeps only what Git has: an untracked copy is removed, a tracked one goes
/// back to `HEAD`. So nothing in the folder collides with the records when the merge or the pull
/// request comes in, and later writes never show as changes (ADR 0026).
async fn archive(root: &Path, git: &Git, files: &[(String, PathBuf)]) -> Result<(), String> {
    nasaq_storage::local_dir(root, "live").map_err(|e| e.to_string())?;
    for (rel, src) in files {
        let live = nasaq_storage::live_record(root, rel);
        if *src != live {
            if let Some(parent) = live.parent() {
                std::fs::create_dir_all(parent).map_err(|e| format!("{rel}: {e}"))?;
            }
            std::fs::copy(src, &live).map_err(|e| format!("{rel}: {e}"))?;
        }
    }
    for (rel, _) in files {
        let here = root.join(rel);
        if !here.is_file() {
            continue;
        }
        if git.show_bytes("HEAD", rel).await.is_some() {
            git.run(&["checkout", "-q", "HEAD", "--", rel]).await.map_err(|e| e.to_string())?;
        } else {
            if git.tracked(rel).await {
                git.run(&["rm", "-q", "--cached", "--", rel]).await.map_err(|e| e.to_string())?;
            }
            std::fs::remove_file(&here).map_err(|e| format!("{rel}: {e}"))?;
        }
    }
    // Evidence folders left empty go; a run's own folder stays (it holds its id).
    for (rel, _) in files.iter().filter(|(rel, _)| rel.starts_with(".nasaq/evidence/")) {
        let mut dir = root.join(rel);
        while dir.pop() && dir != root.join(".nasaq").join("evidence") && std::fs::remove_dir(&dir).is_ok() {}
    }
    Ok(())
}

/// Delivers run `id` by `d.decision` (`pr` or `merge`). The caller holds the run. Failures end the
/// delivery `conflict` or `failed` with why (returned `Ok`), so a person can decide again.
pub async fn deliver(exec: &Exec, id: &str, d: &Decision) -> Result<Run, ExecError> {
    let store = exec.store();
    let root = exec.root().to_path_buf();
    let mut r = store.load(id)?;
    let method = d.decision.clone();
    let settings = delivery_settings(&root);
    {
        let x = r.delivery.get_or_insert_with(Default::default);
        x.status = "delivering".into();
        x.method = Some(method.clone());
        x.by = Some(d.by.clone());
        x.automatic = d.by == AUTO_BY;
        x.decided_unix = Some(now());
        x.comment = d.comment.clone();
        x.steps.clear();
        x.error = None;
        x.sync = None;
        x.checks.clear();
    }
    store.save(&mut r)?;
    store.journal_keyed(
        &r.id,
        "delivery",
        "start",
        None,
        Some(&format!("delivery:{id}")),
        json!({ "method": method, "by": d.by }),
    )?;
    emit(exec, &r, "decided", None);
    log(exec, &r, "gate.decided", json!({ "gate": "G4", "decision": method, "by": d.by, "comment": d.comment }));
    log(exec, &r, "delivery.started", json!({ "method": method, "by": d.by }));
    match steps(exec, &mut r, d, &settings).await {
        Ok(()) => {}
        Err((status, why)) => {
            if let Some(x) = r.delivery.as_mut() {
                x.status = status.into();
                x.error = Some(nasaq_mudaqqiq::secrets::redact(&why));
            }
            store.save(&mut r)?;
            store.journal_keyed(
                &r.id,
                "delivery",
                "end",
                None,
                Some(&format!("delivery:{id}")),
                json!({ "ok": false, "status": status, "error": why }),
            )?;
            emit(exec, &r, status, None);
            log(exec, &r, "delivery.finished", json!({ "method": method, "status": status }));
            return Ok(r);
        }
    }
    if let Some(x) = r.delivery.as_mut() {
        x.status = "delivered".into();
    }
    store.save(&mut r)?;
    let _ = report::write(&root, &r);
    store.journal_keyed(
        &r.id,
        "delivery",
        "end",
        None,
        Some(&format!("delivery:{id}")),
        json!({ "ok": true, "status": "delivered" }),
    )?;
    emit(exec, &r, "delivered", None);
    exec.host().emit(json!({ "type": "run", "run": r.view(), "change": "updated" }));
    let x = r.delivery.clone().unwrap_or_default();
    log(
        exec,
        &r,
        "delivery.finished",
        json!({ "method": method, "status": "delivered", "merge": x.merge, "pr": x.pr }),
    );
    Ok(r)
}

/// Says a step starts (`change: "step_started"`); nothing is saved.
fn begin(exec: &Exec, r: &Run, name: &str) {
    let s = Step { step: name.into(), ok: true, note: String::new(), unix: now() };
    emit(exec, r, "step_started", Some(&s));
}

/// Records a finished step: saved and sent.
fn step(exec: &Exec, r: &mut Run, name: &str, ok: bool, note: String) -> Result<(), (&'static str, String)> {
    let s = Step { step: name.into(), ok, note, unix: now() };
    if let Some(x) = r.delivery.as_mut() {
        x.steps.push(s.clone());
    }
    exec.store().save(r).map_err(|e| ("failed", e.to_string()))?;
    exec.store().journal(&r.id, "delivery", "end", None, json!({ "ok": ok, "step": name }));
    emit(exec, r, "step", Some(&s));
    log(exec, r, "delivery.step", json!({ "step": name, "ok": ok }));
    Ok(())
}

type StepErr = (&'static str, String);

fn failed(e: impl std::fmt::Display) -> StepErr {
    ("failed", e.to_string())
}

async fn steps(exec: &Exec, r: &mut Run, d: &Decision, settings: &DeliverySettings) -> Result<(), StepErr> {
    let root = exec.root().to_path_buf();
    let git = Git::new(&root);
    let method = d.decision.as_str();
    let target = r.snapshot.target.clone();
    let branch = r.snapshot.branch.clone();
    let remote = r.delivery.as_ref().and_then(|x| x.hosting.as_ref()).map(|h| h.remote.clone());

    // 1. Sync: the target as it is now (the remote's for a pull request), merged into the run
    // branch if it moved. The target itself is never rewritten.
    begin(exec, r, "sync");
    let target_ref = if method == "pr" {
        let remote = remote.clone().ok_or_else(|| failed("the project has no remote"))?;
        git.fetch(&remote, &target).await.map_err(|e| failed(format!("{e} (does {remote} have {target}?)")))?
    } else {
        target.clone()
    };
    let target_head = git.rev(&target_ref).await.map_err(failed)?;
    let run_head = git.rev(&branch).await.map_err(failed)?;
    let moved = !git.is_ancestor(&target_head, &run_head).await;
    let mut sync = SyncInfo { moved, target_head: target_head.clone(), ..SyncInfo::default() };
    let note = if moved {
        let files = git.conflicts(&run_head, &target_head).await.map_err(failed)?;
        if !files.is_empty() {
            sync.conflicts = files.clone();
            if let Some(x) = r.delivery.as_mut() {
                x.sync = Some(sync);
            }
            step(exec, r, "sync", false, format!("{target} moved and conflicts with the run in {}", files.join(", ")))?;
            return Err((
                "conflict",
                format!(
                    "{target} moved since the run started and conflicts with {branch} in {}: merge {target} into {branch} \
                     and resolve them, then decide again",
                    files.join(", ")
                ),
            ));
        }
        let msg = format!("nasaq: bring {} up to date with {target}\n\nNasaq-Run: {}", r.id, r.id);
        let m = git.merge_into(&branch, &target_ref, &msg).await.map_err(failed)?;
        sync.merge = Some(m);
        format!("{target} moved since the run started: merged into {branch}")
    } else {
        format!("{target} hasn't moved")
    };
    if let Some(x) = r.delivery.as_mut() {
        x.sync = Some(sync);
    }
    step(exec, r, "sync", true, note)?;

    // 2. The project checks on the up-to-date run branch, in a clean checkout.
    begin(exec, r, "checks");
    let s = settings::load(&root);
    let specs = command::project(&s.checks, &[]);
    let note = if specs.is_empty() {
        "no project checks are configured ([verify] checks)".to_string()
    } else {
        let dir = worktrees_dir(&root).map_err(failed)?.join(format!("{}-deliver", r.id));
        let head = git.rev(&branch).await.map_err(failed)?;
        git.worktree_detached(&dir, &head).await.map_err(failed)?;
        // On the container tier the checks run in the project's container too (ADR 0028).
        let place = crate::tier::place(&root, exec.host().as_ref(), &r.id, "deliver", 0, &dir).await;
        if let Some(why) = &place.blocked {
            git.worktree_remove(&dir).await;
            step(exec, r, "checks", false, why.clone())?;
            return Err(failed(why.clone()));
        }
        let mut results = Vec::new();
        for spec in &specs {
            results.push(command::run_in(spec, &dir, s.timeout_secs, place.sandbox.as_ref()).await);
        }
        git.worktree_remove(&dir).await;
        let bad: Vec<String> =
            results.iter().filter(|c| !c.ok && c.severity == Severity::Error).map(|c| c.id.clone()).collect();
        if let Some(x) = r.delivery.as_mut() {
            x.checks = results.clone();
        }
        if !bad.is_empty() {
            step(exec, r, "checks", false, format!("failed: {}", bad.join(", ")))?;
            return Err(failed(format!("the project checks failed on {branch}: {}", bad.join(", "))));
        }
        format!("{} project check{} passed", results.len(), if results.len() == 1 { "" } else { "s" })
    };
    step(exec, r, "checks", true, note)?;

    // 3. The run's records, committed on the run branch so they travel with the work.
    begin(exec, r, "records");
    let _ = report::write(&root, r);
    let files = record_files(&root, r);
    let paths: Vec<String> = files.iter().map(|(rel, _)| rel.clone()).collect();
    let dir = worktrees_dir(&root).map_err(failed)?.join(format!("{}-records", r.id));
    git.worktree_add(&dir, &branch, &branch).await.map_err(failed)?;
    let copied: Result<(), String> = files.iter().try_for_each(|(rel, src)| {
        let dst = dir.join(rel);
        dst.parent().map_or(Ok(()), std::fs::create_dir_all).map_err(|e| format!("{rel}: {e}"))?;
        std::fs::copy(src, &dst).map(|_| ()).map_err(|e| format!("{rel}: {e}"))
    });
    let commit = match copied {
        Ok(()) => Git::new(&dir)
            .commit_paths(&format!("nasaq: records of {}\n\nNasaq-Run: {}", r.id, r.id), &paths)
            .await
            .map_err(|e| e.to_string()),
        Err(e) => Err(e),
    };
    git.worktree_remove(&dir).await;
    let commit = commit.map_err(failed)?;
    archive(&root, &git, &files).await.map_err(failed)?;
    if let Some(x) = r.delivery.as_mut() {
        x.records = commit.clone();
    }
    let note = match &commit {
        Some(c) => format!("{} nasaq: records of {}", c.get(..10).unwrap_or(c), r.id),
        None => "the records were on the run branch already".to_string(),
    };
    step(exec, r, "records", true, note)?;

    let title = d.title.clone().filter(|t| !t.trim().is_empty()).unwrap_or_else(|| default_title(&root, r));
    if method == "merge" {
        // 4. The run branch into the target, with a merge commit.
        begin(exec, r, "merge");
        let msg = format!(
            "{title}\n\nNasaq-Run: {}\nNasaq-Report: {}\nApproved-By: {}",
            r.id,
            report::report_rel(&r.id),
            d.by
        );
        let merge = if git.branch().await.as_deref() == Some(target.as_str()) {
            git.merge_here(&branch, &msg).await.map_err(failed)?
        } else if git.checked_out().await.contains(&target) {
            return Err(failed(format!(
                "{target} is checked out in another worktree: merge {branch} there, or check {target} out here"
            )));
        } else {
            git.merge_into(&target, &branch, &msg).await.map_err(failed)?
        };
        if let Some(x) = r.delivery.as_mut() {
            x.merge = Some(merge.clone());
        }
        step(exec, r, "merge", true, format!("{} merged {branch} into {target}", merge.get(..10).unwrap_or(&merge)))?;
    } else {
        // 4. Push the run branch (never forced) and open a pull request with the report.
        begin(exec, r, "push");
        let remote = remote.ok_or_else(|| failed("the project has no remote"))?;
        git.push(&remote, &branch).await.map_err(failed)?;
        if let Some(x) = r.delivery.as_mut() {
            x.push = Some(Push { remote: remote.clone(), branch: branch.clone() });
        }
        step(exec, r, "push", true, format!("pushed {branch} to {remote}"))?;
        begin(exec, r, "pr");
        let draft = d.draft.unwrap_or(settings.draft);
        let body = report::report_path(&root, &r.id).to_string_lossy().to_string();
        let mut args = vec![
            "pr",
            "create",
            "--base",
            target.as_str(),
            "--head",
            branch.as_str(),
            "--title",
            title.as_str(),
            "--body-file",
            body.as_str(),
        ];
        if draft {
            args.push("--draft");
        }
        let out = gh(&root, &args, 120).await.map_err(failed)?;
        if !out.ok() {
            let why = out.tail(600);
            step(exec, r, "pr", false, why.clone())?;
            return Err(failed(format!("gh pr create: {why}")));
        }
        let url =
            out.stdout.lines().rev().map(str::trim).find(|l| l.starts_with("http")).unwrap_or_default().to_string();
        let number = url.rsplit('/').next().and_then(|n| n.parse::<u64>().ok());
        if let Some(x) = r.delivery.as_mut() {
            x.pr = Some(PullRequest { number, url: url.clone(), title: title.clone(), draft });
        }
        step(exec, r, "pr", true, url)?;
    }

    // 5. The bricks' outputs (ADR 0029): files their commands made that Git ignores, such as a
    // virtual environment or a pipeline's state, which no merge carries. They go into the project,
    // the latest brick's first, never over a file the project has.
    if let Ok(dir) = worktrees_dir(&root) {
        let stashes: Vec<std::path::PathBuf> = r
            .bricks
            .iter()
            .rev()
            .filter(|b| b.state == crate::BrickState::Done)
            .map(|b| crate::outputs::stash_of(&dir.join(format!("{}-{}", r.id, b.brick))))
            .filter(|p| p.is_dir())
            .collect();
        if !stashes.is_empty() {
            begin(exec, r, "outputs");
            let mut moved: Vec<String> = Vec::new();
            for s in &stashes {
                moved.extend(crate::outputs::put(s, &root));
            }
            moved.sort();
            let note = if moved.is_empty() {
                "the bricks' outputs were in the project already".to_string()
            } else {
                let shown: Vec<&str> = moved.iter().take(10).map(String::as_str).collect();
                format!(
                    "{} output{} the bricks' commands made, moved into the project: {}{}",
                    moved.len(),
                    if moved.len() == 1 { "" } else { "s" },
                    shown.join(", "),
                    if moved.len() > shown.len() { ", …" } else { "" }
                )
            };
            step(exec, r, "outputs", true, note)?;
        }
    }

    // 6. Prune the run's worktrees and the brick branches that are in the run branch.
    begin(exec, r, "prune");
    let pruned = prune(&root, r, method == "merge").await;
    let note = format!(
        "{} worktree{}, {} branch{}{}",
        pruned.worktrees,
        if pruned.worktrees == 1 { "" } else { "s" },
        pruned.branches.len(),
        if pruned.branches.len() == 1 { "" } else { "es" },
        if pruned.kept.is_empty() { String::new() } else { format!(", {} kept", pruned.kept.len()) }
    );
    if let Some(x) = r.delivery.as_mut() {
        x.pruned = Some(pruned.clone());
    }
    log(exec, r, "delivery.pruned", json!({ "worktrees": pruned.worktrees, "branches": pruned.branches }));
    step(exec, r, "prune", true, note)?;
    Ok(())
}

/// The pull request's or merge commit's title: `nasaq: <plan title> (RUN-0003)`.
fn default_title(root: &Path, r: &Run) -> String {
    let title = nasaq_mimar::PlanStore::new(root).live().ok().flatten().map(|p| p.project.title).unwrap_or_default();
    if title.trim().is_empty() {
        format!("nasaq: deliver {}", r.id)
    } else {
        format!("nasaq: {} ({})", title.trim(), r.id)
    }
}

/// Removes run `r`'s worktrees and deletes its brick branches whose head is in the run branch;
/// with `run_branch_too`, the run branch as well (it is in the target now).
async fn prune(root: &Path, r: &Run, run_branch_too: bool) -> Pruned {
    let git = Git::new(root);
    let mut p = Pruned::default();
    if let Ok(dir) = worktrees_dir(root) {
        let prefix = format!("{}-", r.id);
        let left: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
            .map(|rd| {
                rd.flatten()
                    .filter(|e| e.file_name().to_string_lossy().starts_with(&prefix))
                    .map(|e| e.path())
                    .collect()
            })
            .unwrap_or_default();
        for w in left {
            git.worktree_remove(&w).await;
            p.worktrees += 1;
        }
    }
    let run_head = git.rev(&r.snapshot.branch).await.ok();
    for b in &r.bricks {
        if !git.branch_exists(&b.branch).await {
            continue;
        }
        let head = git.rev(&b.branch).await.ok();
        let merged = match (&head, &run_head) {
            (Some(h), Some(t)) => git.is_ancestor(h, t).await,
            _ => false,
        };
        if merged {
            if git.delete_branch(&b.branch).await.is_ok() {
                p.branches.push(b.branch.clone());
            }
        } else {
            p.kept.push(Kept {
                branch: b.branch.clone(),
                reason: format!("not in the run branch (the brick is {})", b.state.name()),
            });
        }
    }
    if run_branch_too && git.delete_branch(&r.snapshot.branch).await.is_ok() {
        p.branches.push(r.snapshot.branch.clone());
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_put_a_pull_request_first_only_with_github_and_gh() {
        let h = |github: bool, gh: &str| Hosting { remote: "origin".into(), url: "u".into(), github, gh: gh.into() };
        let o = options(Some(&h(true, "signed_in")), "main", "nasaq/run-0001");
        assert_eq!((o[0].method.as_str(), o[0].recommended, o[1].method.as_str()), ("pr", true, "merge"));
        for (hosting, why) in [
            (None, "no remote"),
            (Some(h(false, "unchecked")), "isn't on GitHub"),
            (Some(h(true, "signed_out")), "isn't signed in"),
            (Some(h(true, "missing")), "isn't installed"),
        ] {
            let o = options(hosting.as_ref(), "main", "nasaq/run-0001");
            assert_eq!((o[0].method.as_str(), o[0].recommended), ("merge", true));
            assert!(!o[1].available && o[1].reason.contains(why), "{o:?}");
        }
    }

    #[test]
    fn settings_and_urls() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(delivery_settings(d.path()), DeliverySettings::default());
        std::fs::create_dir_all(d.path().join(".nasaq")).unwrap();
        std::fs::write(
            d.path().join(".nasaq/project.toml"),
            "[delivery]\nauto = true\nmethod = \"merge\"\nremote = \"up\"\ndraft = true\n",
        )
        .unwrap();
        let s = delivery_settings(d.path());
        assert!(s.auto && s.draft);
        assert_eq!((s.method.as_deref(), s.remote.as_deref()), (Some("merge"), Some("up")));
        assert_eq!(redact_url("https://me:tok@github.com/o/r.git"), "https://github.com/o/r.git");
        assert_eq!(redact_url("git@github.com:o/r.git"), "git@github.com:o/r.git");
    }
}
