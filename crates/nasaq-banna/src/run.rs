//! Run state and its storage (execution.md §6, ADR 0024):
//!
//! ```text
//! .nasaq/runs/RUN-0001/run.yaml            the run: snapshot, status, every brick's state (committed)
//! .nasaq/runs/bricks.yaml                  each brick's execution status, read by the plan (nasaq-mimar)
//! .nasaq/local/runs/RUN-0001/journal.jsonl every activity before and after (not committed)
//! .nasaq/local/runs/RUN-0001/stop          asks the run to stop, from any process
//! .nasaq/local/runs/RUN-0001/lock          the process advancing the run (its pid)
//! ```
//!
//! Files are written atomically; a run id is taken by creating its folder.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use nasaq_mimar::Status;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::ExecError;

/// Schema version of `run.yaml`.
pub const RUN_SCHEMA: u32 = 1;

/// Where a run stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    #[default]
    Running,
    /// A gate waits for a person.
    Waiting,
    Stopped,
    Done,
    Blocked,
    Failed,
}

impl RunStatus {
    /// The status's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Waiting => "waiting",
            Self::Stopped => "stopped",
            Self::Done => "done",
            Self::Blocked => "blocked",
            Self::Failed => "failed",
        }
    }
}

/// Where a brick stands in a run (execution.md §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrickState {
    #[default]
    Ready,
    Dispatched,
    Building,
    Verifying,
    InReview,
    Done,
    Rework,
    Blocked,
    Skipped,
}

impl BrickState {
    /// The state's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Dispatched => "dispatched",
            Self::Building => "building",
            Self::Verifying => "verifying",
            Self::InReview => "in_review",
            Self::Done => "done",
            Self::Rework => "rework",
            Self::Blocked => "blocked",
            Self::Skipped => "skipped",
        }
    }

    /// The plan's status for this state (`None`: the plan's own status shows).
    pub fn plan_status(self) -> Option<Status> {
        Some(match self {
            Self::Ready | Self::Skipped => return None,
            Self::Dispatched => Status::Dispatched,
            Self::Building => Status::Building,
            Self::Verifying => Status::Verifying,
            Self::InReview => Status::InReview,
            Self::Done => Status::Done,
            Self::Rework => Status::Rework,
            Self::Blocked => Status::Blocked,
        })
    }

    /// The brick won't move again in this run without a person.
    pub fn terminal(self) -> bool {
        matches!(self, Self::Done | Self::Blocked | Self::Skipped)
    }
}

/// What the run was started from.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Snapshot {
    pub request: String,
    pub plan_rev: u32,
    pub assign_rev: u32,
    pub env_plan: Option<u32>,
    /// `sha256:` of `env.lock`, or `None` without one.
    pub env_lock: Option<String>,
    /// The branch the run started from.
    pub target: String,
    /// Its commit at the start.
    pub base: String,
    /// The run branch.
    pub branch: String,
}

/// The builder of a brick.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Builder {
    pub model: String,
    pub route: Option<String>,
    pub autonomy: u8,
    /// The permission mode: `ask` or `auto`.
    pub mode: String,
}

/// The reviewer of a brick.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Verifier {
    pub model: Option<String>,
    pub same_model: bool,
    pub reason: Option<String>,
}

/// A B-gate (mimar.md §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GateKind {
    ApproveBefore,
    Review,
}

impl GateKind {
    /// The gate's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::ApproveBefore => "approve_before",
            Self::Review => "review",
        }
    }

    /// From `approve_before` or `review`.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "approve_before" => Some(Self::ApproveBefore),
            "review" => Some(Self::Review),
            _ => None,
        }
    }
}

/// Where a B-gate stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GateStatus {
    /// Not reached yet.
    #[default]
    Pending,
    Awaiting,
    Approved,
    SentBack,
    Cancelled,
}

/// Why a brick has a gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GateSource {
    /// The brick's `human_gate`.
    Plan,
    /// Its risk's minimum gate.
    Risk,
    /// The review ran on the builder's own model.
    SameModel,
}

/// A decision on a B-gate.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GateDecision {
    /// `approve`, `send_back` or `cancel`.
    pub decision: String,
    pub by: String,
    #[serde(default)]
    pub comment: String,
    pub unix: u64,
}

/// A B-gate of a brick.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gate {
    pub gate: GateKind,
    pub status: GateStatus,
    pub source: GateSource,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub decisions: Vec<GateDecision>,
}

/// A brick's limits per attempt.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Limits {
    pub turns: u32,
    pub cost_usd: f64,
    pub minutes: u32,
}

/// What a brick used, over all its attempts in this run.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Used {
    pub turns: u32,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub builder_usd: f64,
    pub verifier_usd: f64,
    pub cost_usd: f64,
    pub secs: u64,
    /// A call had no known price.
    #[serde(default)]
    pub unpriced: bool,
}

/// One transition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistoryItem {
    pub state: BrickState,
    pub attempt: u32,
    pub unix: u64,
    #[serde(default)]
    pub note: String,
}

/// A brick in a run (engine-protocol.md, "A brick run").
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct BrickRun {
    pub brick: String,
    pub title: String,
    pub state: BrickState,
    pub attempt: u32,
    pub max_attempts: u32,
    pub branch: String,
    pub base: Option<String>,
    pub head: Option<String>,
    pub merge: Option<String>,
    pub builder: Builder,
    pub verifier: Verifier,
    #[serde(default)]
    pub gates: Vec<Gate>,
    pub limits: Limits,
    pub used: Used,
    /// The last attempt: `handed_over`, `max_turns`, `cost_cap`, `time_limit`, `repeated_failure`,
    /// `self_check_failed`, `no_changes`, `stopped` or `failed`.
    pub outcome: Option<String>,
    /// Why it is in rework or blocked.
    pub reason: Option<String>,
    /// Input to the next attempt: findings, a reviewer's reasons or a person's note.
    #[serde(default)]
    pub rework_input: Option<String>,
    /// The attempt was blocked by a finding a person must look at (touch set, secret).
    #[serde(default)]
    pub violation: bool,
    #[serde(default)]
    pub history: Vec<HistoryItem>,
    pub evidence: String,
}

impl BrickRun {
    /// The gate of `kind`, if the brick has one.
    pub fn gate(&self, kind: GateKind) -> Option<&Gate> {
        self.gates.iter().find(|g| g.gate == kind)
    }

    /// The gate of `kind`, to change.
    pub fn gate_mut(&mut self, kind: GateKind) -> Option<&mut Gate> {
        self.gates.iter_mut().find(|g| g.gate == kind)
    }

    /// The gate waiting for a person, if any.
    pub fn awaiting(&self) -> Option<&Gate> {
        self.gates.iter().find(|g| g.status == GateStatus::Awaiting)
    }
}

/// `run.yaml` (engine-protocol.md, "The run").
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Run {
    /// Schema version, [`RUN_SCHEMA`].
    pub run_state: u32,
    pub id: String,
    /// `single` (M8).
    pub mode: String,
    pub status: RunStatus,
    pub snapshot: Snapshot,
    pub bricks: Vec<BrickRun>,
    pub cost_usd: f64,
    pub cap_usd: Option<f64>,
    #[serde(default)]
    pub unpriced: bool,
    #[serde(default)]
    pub warnings: Vec<String>,
    pub by: String,
    pub started_unix: u64,
    pub updated_unix: u64,
    pub finished_unix: Option<u64>,
    pub error: Option<String>,
}

impl Run {
    /// Brick `code`.
    pub fn brick(&self, code: &str) -> Option<&BrickRun> {
        self.bricks.iter().find(|b| b.brick == code)
    }

    /// Brick `code`, to change.
    pub fn brick_mut(&mut self, code: &str) -> Option<&mut BrickRun> {
        self.bricks.iter_mut().find(|b| b.brick == code)
    }

    /// The gates waiting for a person now.
    pub fn waiting(&self) -> Vec<Value> {
        self.bricks
            .iter()
            .filter_map(|b| b.awaiting().map(|g| json!({ "brick": b.brick, "gate": g.gate.name() })))
            .collect()
    }

    /// The run as the protocol sends it: `run.yaml` with `waiting`.
    pub fn view(&self) -> Value {
        let mut v = serde_json::to_value(self).unwrap_or(Value::Null);
        v["waiting"] = json!(self.waiting());
        v
    }

    /// Adds up the bricks' cost.
    pub fn total_cost(&mut self) {
        self.cost_usd = self.bricks.iter().map(|b| b.used.cost_usd).sum();
        self.unpriced = self.bricks.iter().any(|b| b.used.unpriced);
    }
}

/// Unix seconds now.
pub fn now() -> u64 {
    nasaq_mimar::store::now_unix()
}

/// The run files of one project.
#[derive(Debug, Clone)]
pub struct RunStore {
    root: PathBuf,
}

impl RunStore {
    /// The store of the project at `root`.
    pub fn new(root: &Path) -> Self {
        Self { root: root.to_path_buf() }
    }

    /// The project folder.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// `.nasaq/runs/`.
    pub fn dir(&self) -> PathBuf {
        self.root.join(".nasaq").join("runs")
    }

    /// `run.yaml` of run `id`.
    pub fn path(&self, id: &str) -> PathBuf {
        self.dir().join(id).join("run.yaml")
    }

    /// `.nasaq/local/runs/<id>/` (created on first use).
    pub fn local(&self, id: &str) -> Result<PathBuf, ExecError> {
        nasaq_storage::local_dir(&self.root, &format!("runs/{id}")).map_err(|e| ExecError::io(&self.root, e))
    }

    /// Run ids on disk, oldest first.
    pub fn ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = std::fs::read_dir(self.dir())
            .map(|rd| {
                rd.filter_map(Result::ok)
                    .map(|e| e.file_name().to_string_lossy().to_string())
                    .filter(|n| n.starts_with("RUN-") && n[4..].chars().all(|c| c.is_ascii_digit()))
                    .collect()
            })
            .unwrap_or_default();
        ids.sort();
        ids
    }

    /// Run `id`.
    pub fn load(&self, id: &str) -> Result<Run, ExecError> {
        let p = self.path(id);
        let text = std::fs::read_to_string(&p).map_err(|_| ExecError::NoRun(id.to_string()))?;
        serde_yaml::from_str(&text).map_err(|e| ExecError::Parse { path: p, message: e.to_string() })
    }

    /// The newest run, if any.
    pub fn latest(&self) -> Result<Option<Run>, ExecError> {
        match self.ids().last() {
            Some(id) => self.load(id).map(Some),
            None => Ok(None),
        }
    }

    /// Every run, newest first.
    pub fn all(&self) -> Vec<Run> {
        self.ids().iter().rev().filter_map(|id| self.load(id).ok()).collect()
    }

    /// The newest run that has brick `code`.
    pub fn with_brick(&self, code: &str) -> Option<Run> {
        self.all().into_iter().find(|r| r.brick(code).is_some())
    }

    /// A new run id (`RUN-0001`…), taken by creating its folder.
    pub fn next_id(&self) -> Result<String, ExecError> {
        std::fs::create_dir_all(self.dir()).map_err(|e| ExecError::io(&self.dir(), e))?;
        for _ in 0..50 {
            let n = self.ids().iter().filter_map(|i| i[4..].parse::<u32>().ok()).max().unwrap_or(0) + 1;
            let id = format!("RUN-{n:04}");
            match std::fs::create_dir(self.dir().join(&id)) {
                Ok(()) => return Ok(id),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(ExecError::io(&self.dir(), e)),
            }
        }
        Err(ExecError::Busy("another NASAQ is starting a run; try again".into()))
    }

    /// Saves `run` (atomically) and each brick's status for the plan.
    pub fn save(&self, run: &mut Run) -> Result<(), ExecError> {
        run.run_state = RUN_SCHEMA;
        run.updated_unix = now();
        run.total_cost();
        let text = serde_yaml::to_string(run)
            .map_err(|e| ExecError::Parse { path: self.path(&run.id), message: e.to_string() })?;
        nasaq_storage::write_atomic(&self.path(&run.id), text.as_bytes())?;
        for b in &run.bricks {
            let state = b.state.plan_status().map(|status| nasaq_mimar::exec::BrickState {
                status,
                run: run.id.clone(),
                attempt: b.attempt,
                updated_unix: run.updated_unix,
            });
            // A brick another, newer run holds isn't changed by this one.
            let current = nasaq_mimar::exec::load(&self.root)?;
            if let Some(other) = current.bricks.get(&b.brick)
                && other.run > run.id
            {
                continue;
            }
            nasaq_mimar::exec::set(&self.root, &b.brick, state)?;
        }
        Ok(())
    }

    /// Appends an activity to the run's journal (`phase`: `start` or `end`).
    pub fn journal(&self, id: &str, activity: &str, phase: &str, brick: Option<&str>, detail: Value) {
        let Ok(dir) = self.local(id) else { return };
        let line = json!({ "unix": now(), "activity": activity, "phase": phase, "brick": brick, "detail": detail });
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("journal.jsonl")) {
            let _ = writeln!(f, "{line}");
        }
    }

    /// Asks run `id` to stop (any process advancing it stops after its current step).
    pub fn request_stop(&self, id: &str) -> Result<(), ExecError> {
        let p = self.local(id)?.join("stop");
        nasaq_storage::write_atomic(&p, now().to_string().as_bytes()).map_err(ExecError::from)
    }

    /// Whether a stop was asked for.
    pub fn stop_requested(&self, id: &str) -> bool {
        self.local(id).is_ok_and(|d| d.join("stop").is_file())
    }

    /// Clears a stop request.
    pub fn clear_stop(&self, id: &str) {
        if let Ok(d) = self.local(id) {
            let _ = std::fs::remove_file(d.join("stop"));
        }
    }

    /// Takes the run for this process; `Err(Busy)` when another live process has it.
    pub fn lock(&self, id: &str) -> Result<RunLock, ExecError> {
        let p = self.local(id)?.join("lock");
        let me = std::process::id();
        if let Some(pid) = std::fs::read_to_string(&p).ok().and_then(|t| t.trim().parse::<u32>().ok())
            && pid != me
            && nasaq_platform::process::is_running(pid)
        {
            return Err(ExecError::Busy(format!("run {id} is being advanced by another NASAQ (process {pid})")));
        }
        nasaq_storage::write_atomic(&p, me.to_string().as_bytes())?;
        Ok(RunLock { path: p })
    }
}

/// This process holds a run until it is dropped.
#[derive(Debug)]
pub struct RunLock {
    path: PathBuf,
}

impl Drop for RunLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_take_ids_save_and_mirror_brick_statuses() {
        let dir = tempfile::tempdir().unwrap();
        let store = RunStore::new(dir.path());
        let a = store.next_id().unwrap();
        let b = store.next_id().unwrap();
        assert_eq!((a.as_str(), b.as_str()), ("RUN-0001", "RUN-0002"));
        let mut run = Run {
            id: a.clone(),
            mode: "single".into(),
            bricks: vec![BrickRun {
                brick: "1.1.1.1".into(),
                state: BrickState::Building,
                attempt: 1,
                ..Default::default()
            }],
            ..Default::default()
        };
        run.bricks[0].used.cost_usd = 0.25;
        store.save(&mut run).unwrap();
        let back = store.load(&a).unwrap();
        assert_eq!((back.run_state, back.cost_usd), (RUN_SCHEMA, 0.25));
        let states = nasaq_mimar::exec::load(dir.path()).unwrap();
        assert_eq!(states.bricks["1.1.1.1"].status, Status::Building);
        run.bricks[0].state = BrickState::Skipped;
        store.save(&mut run).unwrap();
        assert!(nasaq_mimar::exec::load(dir.path()).unwrap().bricks.is_empty(), "skipped shows the plan's own status");
        assert_eq!(store.with_brick("1.1.1.1").unwrap().id, a);
    }

    #[test]
    fn a_stop_request_and_the_lock() {
        let dir = tempfile::tempdir().unwrap();
        let store = RunStore::new(dir.path());
        assert!(!store.stop_requested("RUN-0001"));
        store.request_stop("RUN-0001").unwrap();
        assert!(store.stop_requested("RUN-0001"));
        store.clear_stop("RUN-0001");
        assert!(!store.stop_requested("RUN-0001"));
        let l = store.lock("RUN-0001").unwrap();
        assert!(store.lock("RUN-0001").is_ok(), "the same process may take it again");
        drop(l);
        store.journal("RUN-0001", "dispatch", "start", Some("1.1.1.1"), json!({}));
        let j = std::fs::read_to_string(store.local("RUN-0001").unwrap().join("journal.jsonl")).unwrap();
        assert!(j.contains("\"activity\":\"dispatch\""));
    }
}
