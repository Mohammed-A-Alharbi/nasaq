//! Run state and its storage (execution.md §6, ADR 0024):
//!
//! ```text
//! .nasaq/runs/RUN-0001/run.yaml            the run: snapshot, status, every brick's state (committed)
//! .nasaq/local/bricks.yaml                 each brick's execution status, read by the plan (nasaq-mimar)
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

/// Schema version of a journal record.
pub const JOURNAL_SCHEMA: u32 = 1;

/// Where a run stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    #[default]
    Running,
    /// A gate waits for a person.
    Waiting,
    /// Waves runs: no new brick starts (a person, the budget, provider outages).
    Paused,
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
            Self::Paused => "paused",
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
    /// Waves runs: verified (and approved), waiting for or being merged by the coordinator.
    Integrating,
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
            Self::Integrating => "integrating",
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
            Self::Integrating => Status::Verifying,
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
    /// After the merge into the run branch, before the brick is done (M10).
    ApproveAfter,
}

impl GateKind {
    /// The gate's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::ApproveBefore => "approve_before",
            Self::Review => "review",
            Self::ApproveAfter => "approve_after",
        }
    }

    /// From `approve_before`, `review` or `approve_after`.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "approve_before" => Some(Self::ApproveBefore),
            "review" => Some(Self::Review),
            "approve_after" => Some(Self::ApproveAfter),
            _ => None,
        }
    }

    /// A person looks at what was built (`review`, `approve_after`), so it takes review minutes.
    pub fn reviews_work(self) -> bool {
        matches!(self, Self::Review | Self::ApproveAfter)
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
    /// The builder contested an acceptance check: a person judges the contest.
    Contested,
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
    /// The review minutes recorded for it (`.nasaq/runs/reviews.yaml`).
    #[serde(default)]
    pub minutes: Option<u32>,
}

/// A B-gate of a brick.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gate {
    pub gate: GateKind,
    pub status: GateStatus,
    pub source: GateSource,
    #[serde(default)]
    pub reason: Option<String>,
    /// When it began to wait for a person (last opened).
    #[serde(default)]
    pub opened_unix: Option<u64>,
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
    /// The builder's prompt-cache use, from the calls whose provider reported it (`None`: none
    /// did, unknown rather than zero).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache: Option<nasaq_domain::CacheUse>,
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

    // Waves runs (M9, ADR 0025); empty in a single run.
    /// The MIMAR+ wave it belongs to.
    #[serde(default)]
    pub wave: Option<String>,
    /// The parallel lane it builds in, while in flight.
    #[serde(default)]
    pub lane: Option<u32>,
    #[serde(default)]
    pub kind: BrickKindRun,
    /// For an integration brick: the brick it integrates and the conflicting files.
    #[serde(default)]
    pub integrates: Option<Integrates>,
    /// Its merge into the run branch.
    #[serde(default)]
    pub integration: Option<Integration>,
    /// The next attempt rebases the brick onto the run branch and resolves.
    #[serde(default)]
    pub rebase: Option<Rebase>,
    /// The contract of a brick that isn't in the plan (an integration brick), or the merged
    /// contract of a single-agent unit.
    #[serde(default)]
    pub contract: Option<nasaq_mimar::Node>,
    /// The plan bricks a single-agent unit builds in one attempt (execution.md §8): its state is
    /// theirs. Empty for a brick that is only itself.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub covers: Vec<String>,
    /// Every builder model used, in order.
    #[serde(default)]
    pub models_tried: Vec<String>,
    #[serde(default)]
    pub failures: Vec<Failure>,
    #[serde(default)]
    pub escalated: Option<Escalated>,
    #[serde(default)]
    pub sent_back: Option<SentBack>,
    /// Verification passed for the current head.
    #[serde(default)]
    pub verified: bool,

    // Reflection (M10, ADR 0026).
    /// The route of its first attempt.
    #[serde(default)]
    pub start_route: Option<String>,
    /// Attempts that came back for their quality: a failed check or review, a limit, no changes, a
    /// person's send-back (not a model outage, the budget or a conflict).
    #[serde(default)]
    pub reworks: u32,
    /// Routes such an attempt ran on.
    #[serde(default)]
    pub failed_on: Vec<String>,
    /// Attempts whose diff went outside the touch set.
    #[serde(default)]
    pub touch_violations: u32,
    /// Sent back by a person after it was merged (at `approve_after`): a defect found after done.
    #[serde(default)]
    pub escaped: bool,
    /// Where the current attempt runs: host or container tier, egress, secrets (M11, ADR 0028).
    #[serde(default)]
    pub isolation: Option<crate::tier::IsolationRun>,
}

/// Whether a brick comes from the plan or was added by the coordinator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrickKindRun {
    #[default]
    Plan,
    /// Added by the coordinator to integrate a brick that conflicts.
    Integration,
}

/// What an integration brick integrates.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Integrates {
    pub brick: String,
    pub files: Vec<String>,
}

/// Where a brick's merge stands.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Integration {
    /// `queued`, `merging`, `merged` or `conflict`.
    pub status: String,
    #[serde(default)]
    pub files: Vec<String>,
    /// Merge conflicts so far.
    #[serde(default)]
    pub conflicts: u32,
    /// The integration brick that took over, if any.
    #[serde(default)]
    pub by: Option<String>,
    pub unix: u64,
}

/// A rebase the next attempt starts with: the brick's changes from `from_base` to `from_head`,
/// applied three-way on `onto`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Rebase {
    pub from_base: String,
    pub from_head: String,
    pub onto: String,
    #[serde(default)]
    pub files: Vec<String>,
}

/// A failed attempt and what the coordinator did about it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Failure {
    pub attempt: u32,
    /// `transient`, `provider`, `verification`, `limit`, `interrupted`, `budget`, `conflict`.
    pub kind: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub error: String,
    /// `retry`, `fallback`, `escalate`, `blocked`, `send_back`, `again` (`None` until decided).
    #[serde(default)]
    pub action: Option<String>,
    pub unix: u64,
}

/// A brick moved one route up.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Escalated {
    pub from_route: Option<String>,
    pub to_route: String,
    pub model: String,
    pub after_failures: u32,
}

/// A brick sent back to the planner.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SentBack {
    pub proposal: Option<String>,
    pub unix: u64,
}

/// A MIMAR+ wave in a run.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct WaveRun {
    pub id: String,
    pub kind: String,
    pub bricks: Vec<String>,
    /// `pending`, `active` or `done`.
    pub status: String,
}

/// A parallel builder slot.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Lane {
    pub lane: u32,
    pub brick: Option<String>,
    pub since_unix: Option<u64>,
}

/// A raise of the run's cap.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CapRaise {
    pub from: Option<f64>,
    pub to: f64,
    pub by: String,
    pub unix: u64,
}

/// The run's spend against its cap (waves runs).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunBudget {
    pub cap_usd: Option<f64>,
    pub spent_usd: f64,
    /// Calls of attempts still running, not yet in `spent_usd`.
    pub live_usd: f64,
    pub ratio: Option<f64>,
    pub pause_at: f64,
    pub stop_at: f64,
    /// `ok`, `paused` (80 % reached) or `exhausted` (100 % reached).
    pub state: String,
    /// The 80 % pause was resumed: it doesn't pause again.
    #[serde(default)]
    pub acknowledged: bool,
    #[serde(default)]
    pub cheap_only: bool,
    /// The bricks `cheap_only` lets go on.
    #[serde(default)]
    pub cheap_bricks: Vec<String>,
    #[serde(default)]
    pub raised: Vec<CapRaise>,
}

impl Default for RunBudget {
    fn default() -> Self {
        Self {
            cap_usd: None,
            spent_usd: 0.0,
            live_usd: 0.0,
            ratio: None,
            pause_at: 0.8,
            stop_at: 1.0,
            state: "ok".into(),
            acknowledged: false,
            cheap_only: false,
            cheap_bricks: Vec::new(),
            raised: Vec::new(),
        }
    }
}

/// Review capacity for the day (execution.md §14: `[review] minutes_per_day`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ReviewCapacity {
    pub minutes_per_day: u32,
    pub reviewed_today_min: u32,
    pub waiting_min: u32,
    /// Bricks not dispatched yet because their review wouldn't fit today.
    #[serde(default)]
    pub held: Vec<String>,
}

/// The coordinator model's use in the run.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CoordinatorUse {
    pub route: Option<String>,
    pub model: Option<String>,
    pub calls: u32,
    pub cost_usd: f64,
    /// Why there is a coordinator model or not (as in the preflight).
    #[serde(default)]
    pub reason: String,
}

/// The planner's model calls in the run: send-backs (A30).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PlannerUse {
    pub calls: u32,
    pub cost_usd: f64,
    /// A call had no known price.
    #[serde(default)]
    pub unpriced: bool,
}

/// The process hosting a waves run.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct HostInfo {
    /// `service`, `engine` or `terminal`.
    pub kind: String,
    pub pid: u32,
    pub since_unix: u64,
    #[serde(default)]
    pub alive: bool,
}

/// Integration across the run.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct IntegrationInfo {
    pub merging: Option<String>,
    #[serde(default)]
    pub queue: Vec<String>,
    pub merged: u32,
    pub conflicts: u32,
}

/// A brick left out of a waves run.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Excluded {
    pub brick: String,
    pub reason: String,
}

/// A brick of the run sent back to the planner.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RunSendBack {
    pub brick: String,
    pub proposal: Option<String>,
    pub unix: u64,
}

/// The journal's size and how often the run was recovered from it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct JournalInfo {
    pub records: u64,
    pub recoveries: u32,
}

/// Why no new brick starts in a waves run.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Pause {
    /// `person`, `budget_80`, `budget_100` or `provider`.
    pub reason: String,
    pub by: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub options: Vec<String>,
    pub unix: u64,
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

    /// Whether a person reviews what it built (a `review` or `approve_after` gate).
    pub fn reviewed_by_person(&self) -> bool {
        self.gates.iter().any(|g| g.gate.reviews_work())
    }

    /// An attempt came back for its quality: counted, with the route it ran on.
    pub fn quality_failed(&mut self) {
        self.reworks += 1;
        if let Some(r) = self.builder.route.clone()
            && !self.failed_on.contains(&r)
        {
            self.failed_on.push(r);
        }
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

    // Waves runs (M9, ADR 0025); empty in a single run.
    #[serde(default)]
    pub pause: Option<Pause>,
    #[serde(default)]
    pub max_parallel: u32,
    #[serde(default)]
    pub waves: Vec<WaveRun>,
    #[serde(default)]
    pub lanes: Vec<Lane>,
    #[serde(default)]
    pub budget: Option<RunBudget>,
    #[serde(default)]
    pub review: Option<ReviewCapacity>,
    #[serde(default)]
    pub coordinator: CoordinatorUse,
    #[serde(default)]
    pub host: Option<HostInfo>,
    #[serde(default)]
    pub integration: IntegrationInfo,
    #[serde(default)]
    pub excluded: Vec<Excluded>,
    #[serde(default)]
    pub send_backs: Vec<RunSendBack>,
    #[serde(default)]
    pub journal: JournalInfo,

    // Delivery and Reflection (M10, ADR 0026).
    #[serde(default)]
    pub planner: PlannerUse,
    /// G4: `None` until the run ends `done`.
    #[serde(default)]
    pub delivery: Option<crate::deliver::Delivery>,
    /// Cost per done brick and cache use, recomputed on every save (ADR 0027).
    #[serde(default)]
    pub costs: crate::costs::RunCosts,
    /// A waves run's days: whether it waits for the next UTC day's review time (M11, ADR 0028).
    #[serde(default)]
    pub cycle: Option<Cycle>,
}

/// A waves run's work across UTC days (engine-protocol.md, "Runs across days").
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Cycle {
    /// `active`, or `next_day`: nothing can start before the next UTC day's review time.
    pub state: String,
    /// The UTC day the run last worked on, `YYYY-MM-DD`.
    pub day: String,
    /// UTC days on which the run worked.
    pub days: u32,
    /// `next_day`: when the next UTC day starts.
    #[serde(default)]
    pub resume_unix: Option<u64>,
    /// `next_day`: the bricks waiting for review time.
    #[serde(default)]
    pub held: Vec<String>,
    pub since_unix: u64,
}

impl Run {
    /// A waves run (M9).
    pub fn waves_mode(&self) -> bool {
        self.mode == "waves"
    }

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
        v["wait"] = json!(self.wait());
        v
    }

    /// What a `waiting` run waits for: `next_day` (review time today is used) or `person` (a gate);
    /// `None` when it isn't waiting.
    pub fn wait(&self) -> Option<&'static str> {
        if self.status != RunStatus::Waiting {
            return None;
        }
        if self.cycle.as_ref().is_some_and(|c| c.state == "next_day") { Some("next_day") } else { Some("person") }
    }

    /// Adds up the bricks' cost, the coordinator's and the planner's.
    pub fn total_cost(&mut self) {
        self.cost_usd = self.bricks.iter().map(|b| b.used.cost_usd).sum::<f64>()
            + self.coordinator.cost_usd
            + self.planner.cost_usd;
        self.unpriced = self.bricks.iter().any(|b| b.used.unpriced) || self.planner.unpriced;
        self.costs = crate::costs::RunCosts::of(self);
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

    /// `run.yaml` of run `id` (its live copy once a delivery committed it, ADR 0026).
    pub fn path(&self, id: &str) -> PathBuf {
        nasaq_storage::record(&self.root, &format!(".nasaq/runs/{id}/run.yaml"))
    }

    /// `.nasaq/local/runs/<id>/` (created on first use).
    pub fn local(&self, id: &str) -> Result<PathBuf, ExecError> {
        nasaq_storage::local_dir(&self.root, &format!("runs/{id}")).map_err(|e| ExecError::io(&self.root, e))
    }

    /// Run ids on disk, oldest first.
    pub fn ids(&self) -> Vec<String> {
        let names = |dir: PathBuf| -> Vec<String> {
            std::fs::read_dir(dir)
                .map(|rd| {
                    rd.filter_map(Result::ok)
                        .map(|e| e.file_name().to_string_lossy().to_string())
                        .filter(|n| n.starts_with("RUN-") && n[4..].chars().all(|c| c.is_ascii_digit()))
                        .collect()
                })
                .unwrap_or_default()
        };
        // A delivered run's live copy may be the only one until its records are pulled.
        let mut ids = names(self.dir());
        ids.extend(names(nasaq_storage::live_record(&self.root, ".nasaq/runs")));
        ids.sort();
        ids.dedup();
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
        // Integration bricks aren't in the plan.
        let current = nasaq_mimar::exec::load(&self.root)?;
        let plan_bricks = run.bricks.iter().filter(|b| b.kind == BrickKindRun::Plan);
        // A single-agent unit's state is each brick's it covers.
        let codes = plan_bricks.flat_map(|b| {
            let own = std::iter::once(b.brick.as_str());
            own.chain(b.covers.iter().map(String::as_str).filter(move |c| *c != b.brick)).map(move |c| (c, b))
        });
        for (code, b) in codes {
            let state = b.state.plan_status().map(|status| nasaq_mimar::exec::BrickState {
                status,
                run: run.id.clone(),
                attempt: b.attempt,
                updated_unix: run.updated_unix,
            });
            let old = current.bricks.get(code);
            // A brick another, newer run holds isn't changed by this one.
            if old.is_some_and(|o| o.run > run.id) {
                continue;
            }
            // Unchanged: not written again.
            let same = match (old, &state) {
                (Some(o), Some(s)) => o.status == s.status && o.run == s.run && o.attempt == s.attempt,
                (None, None) => true,
                _ => false,
            };
            if !same {
                nasaq_mimar::exec::set(&self.root, code, state)?;
            }
        }
        Ok(())
    }

    /// Appends an activity to the run's journal (`phase`: `start` or `end`), flushed to disk.
    pub fn journal(&self, id: &str, activity: &str, phase: &str, brick: Option<&str>, detail: Value) {
        let _ = self.journal_keyed(id, activity, phase, brick, None, detail);
    }

    /// `journal.jsonl` of run `id`.
    pub fn journal_path(&self, id: &str) -> Result<PathBuf, ExecError> {
        Ok(self.local(id)?.join("journal.jsonl"))
    }

    /// Appends a journal record (schema [`JOURNAL_SCHEMA`]) in one write and flushes it to disk
    /// (`fsync`) before returning, so a record that returned survives a crash. `key` names a step
    /// that must happen once.
    pub fn journal_keyed(
        &self,
        id: &str,
        activity: &str,
        phase: &str,
        brick: Option<&str>,
        key: Option<&str>,
        detail: Value,
    ) -> Result<(), ExecError> {
        let path = self.journal_path(id)?;
        let line = json!({ "journal": JOURNAL_SCHEMA, "unix": now(), "activity": activity, "phase": phase,
                           "brick": brick, "key": key, "detail": detail });
        let mut f =
            std::fs::OpenOptions::new().create(true).append(true).open(&path).map_err(|e| ExecError::io(&path, e))?;
        f.write_all(format!("{line}\n").as_bytes()).map_err(|e| ExecError::io(&path, e))?;
        f.sync_data().map_err(|e| ExecError::io(&path, e))
    }

    /// The journal of run `id`, oldest first; a line cut off by a crash (not JSON) is left out.
    pub fn read_journal(&self, id: &str) -> Vec<Value> {
        let Ok(path) = self.journal_path(id) else { return Vec::new() };
        std::fs::read_to_string(path)
            .map(|t| t.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).collect())
            .unwrap_or_default()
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
        // A single-agent unit's state is every brick's it covers.
        run.bricks[0].covers = vec!["1.1.1.1".into(), "1.1.1.2".into()];
        run.bricks[0].state = BrickState::Done;
        store.save(&mut run).unwrap();
        let states = nasaq_mimar::exec::load(dir.path()).unwrap();
        assert_eq!((states.bricks["1.1.1.1"].status, states.bricks["1.1.1.2"].status), (Status::Done, Status::Done));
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
