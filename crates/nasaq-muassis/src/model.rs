//! The environment's data: detection, the environment plan and its steps, the apply journal,
//! the readiness report (all JSON as the engine protocol sends them, docs/plan/engine-protocol.md
//! "Environment"). Every persisted type carries a schema version.

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use nasaq_assign::Isolation;

/// Schema of `detection.json`.
pub const DETECTION_SCHEMA: u32 = 1;
/// Schema of `plans/plan-NNNN.yaml`.
pub const PLAN_SCHEMA: u32 = 1;
/// Schema of `journal-NNNN.json`.
pub const JOURNAL_SCHEMA: u32 = 1;
/// Schema of `readiness-NNNN.json`.
pub const READINESS_SCHEMA: u32 = 1;

/// The OS.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct OsInfo {
    /// `windows`, `linux` or `macos`.
    pub family: String,
    pub version: String,
    pub arch: String,
}

/// WSL (Windows only).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Wsl {
    pub applicable: bool,
    pub available: bool,
    pub version: Option<u8>,
    #[serde(default)]
    pub distros: Vec<String>,
}

/// Where a tool comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    System,
    /// Installed by NASAQ for this user.
    Managed,
    #[default]
    Missing,
}

impl Source {
    /// The source's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Managed => "managed",
            Self::Missing => "missing",
        }
    }
}

/// One detected tool.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ToolInfo {
    pub id: String,
    pub found: bool,
    pub version: Option<String>,
    pub source: Source,
    pub path: Option<String>,
    /// The version line as the tool printed it.
    pub raw: Option<String>,
}

/// A container engine.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Engine {
    pub found: bool,
    pub version: Option<String>,
    /// Its server answers (Docker Desktop started, Podman's machine up).
    pub running: bool,
    pub detail: String,
}

/// Docker, Podman and WSL.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Containers {
    pub docker: Engine,
    pub podman: Engine,
    pub wsl: Wsl,
    /// `docker` or `podman`: the one NASAQ uses (running first, Docker before Podman).
    pub preferred: Option<String>,
}

/// What is on this computer.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Detection {
    pub detection: u32,
    pub os: OsInfo,
    pub tools: Vec<ToolInfo>,
    pub containers: Containers,
    /// `enforced`, `unavailable` or `not_on_this_os`.
    pub sandbox: String,
    pub detected_unix: u64,
}

impl Detection {
    /// The tool `id`, if it was looked for.
    pub fn tool(&self, id: &str) -> Option<&ToolInfo> {
        self.tools.iter().find(|t| t.id == id)
    }

    /// The tool `id` when it was found.
    pub fn found(&self, id: &str) -> Option<&ToolInfo> {
        self.tool(id).filter(|t| t.found)
    }
}

/// What a step does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Workspace,
    Git,
    Scaffold,
    Isolation,
    Runtime,
    Tool,
    Hirfa,
    Connection,
    Mcp,
    Service,
    Asas,
    Readiness,
    Lock,
}

impl Kind {
    /// The kind's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Workspace => "workspace",
            Self::Git => "git",
            Self::Scaffold => "scaffold",
            Self::Isolation => "isolation",
            Self::Runtime => "runtime",
            Self::Tool => "tool",
            Self::Hirfa => "hirfa",
            Self::Connection => "connection",
            Self::Mcp => "mcp",
            Self::Service => "service",
            Self::Asas => "asas",
            Self::Readiness => "readiness",
            Self::Lock => "lock",
        }
    }
}

/// `+`, `~` or `=` in an environment diff (pipeline.md §9.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Change {
    Add,
    /// Drift from `env.lock`.
    Fix,
    /// Always run; changes nothing it doesn't own.
    Check,
}

impl Change {
    /// `+`, `~` or `=`.
    pub fn sign(self) -> char {
        match self {
            Self::Add => '+',
            Self::Fix => '~',
            Self::Check => '=',
        }
    }
}

/// One line of an environment diff (pipeline.md §9.5), for G3 and the front ends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffLine {
    /// `~` (fix drift), `+` (new) or `=` (checked or unchanged).
    pub sign: String,
    /// `fix`, `install`, `connect`, `create`, `check` or `unchanged`.
    pub kind: String,
    /// The step's id; `None` for an unchanged item.
    pub step: Option<String>,
    pub text: String,
}

/// How much a step could go wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Risk {
    #[default]
    Low,
    Medium,
    High,
}

/// What a person does for a step NASAQ can't do itself.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Guide {
    pub summary: String,
    pub windows: String,
    pub linux: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub docs: String,
    /// What to do afterwards: `retry_env_step` or `env_plan`.
    pub then: String,
}

/// What a step is about.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Target {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub want: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub have: Option<String>,
}

/// One step of an environment plan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub id: String,
    pub kind: Kind,
    pub change: Change,
    pub title: String,
    pub detail: String,
    pub needs_approval: bool,
    pub risk: Risk,
    /// False: a person must act (a system tool, a secret).
    pub can_auto: bool,
    /// `network`, `docker`, `secret:<connection>`.
    #[serde(default)]
    pub needs: Vec<String>,
    #[serde(default)]
    pub guide: Option<Guide>,
    pub target: Target,
    /// Why the step is in the plan: the requirement it serves and where that came from.
    #[serde(default)]
    pub requirement: String,
    /// How the step proves it worked.
    #[serde(default)]
    pub check: String,
}

/// Where the isolation tier comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TierSource {
    #[default]
    Default,
    Project,
    /// MIMAR+ raised it.
    Plan,
    /// `set_isolation`.
    User,
}

/// The isolation tier in force.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct IsolationChoice {
    pub tier: Isolation,
    pub source: TierSource,
    pub reason: String,
}

/// Something to do instead of a blocked plan.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PlanOption {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guide: Option<Guide>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cmd: Option<Value>,
}

/// Counts for the gate.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Summary {
    pub add: u32,
    pub fix: u32,
    pub check: u32,
    pub needs_approval: u32,
    pub guided: u32,
    /// Connections that need a secret.
    #[serde(default)]
    pub secrets: Vec<String>,
}

/// What made a plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CauseKind {
    #[default]
    Plan,
    GateEdit,
    Isolation,
}

/// Who made a plan and why.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Cause {
    pub kind: CauseKind,
    pub by: String,
    pub summary: String,
}

/// An environment plan (`.nasaq/env/plans/plan-NNNN.yaml`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct EnvPlan {
    pub env_plan: u32,
    pub id: u32,
    pub parent: Option<u32>,
    pub request: Option<String>,
    pub assign_rev: Option<u32>,
    pub plan_rev: Option<u32>,
    pub isolation: IsolationChoice,
    pub steps: Vec<Step>,
    #[serde(default)]
    pub unchanged: Vec<String>,
    #[serde(default)]
    pub blocked: Vec<String>,
    #[serde(default)]
    pub options: Vec<PlanOption>,
    pub needs_gate: bool,
    pub summary: Summary,
    pub cause: Cause,
    #[serde(default)]
    pub warnings: Vec<String>,
    pub created_unix: u64,
}

impl EnvPlan {
    /// The step `id`.
    pub fn step(&self, id: &str) -> Option<&Step> {
        self.steps.iter().find(|s| s.id == id)
    }

    /// Whether `other` plans the same work (ids, dates and causes aside).
    pub fn same_work(&self, other: &EnvPlan) -> bool {
        self.steps == other.steps
            && self.isolation == other.isolation
            && self.blocked == other.blocked
            && self.request == other.request
            && self.assign_rev == other.assign_rev
    }
}

/// Where a step stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepState {
    #[default]
    Pending,
    Running,
    Done,
    Failed,
    NeedsInput,
    Skipped,
}

impl StepState {
    /// The state's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Running => "running",
            Self::Done => "done",
            Self::Failed => "failed",
            Self::NeedsInput => "needs_input",
            Self::Skipped => "skipped",
        }
    }

    /// Done or skipped: nothing more to do.
    pub fn finished(self) -> bool {
        matches!(self, Self::Done | Self::Skipped)
    }
}

/// What a person must do for a step.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Ask {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guide: Option<Guide>,
    /// A protocol command that does it (`add_connection`…).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cmd: Option<Value>,
}

/// A command for one OS.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct OsCommand {
    pub os: String,
    pub command: String,
}

/// The `muassis` role's view of a failed step. Shown, never run.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Diagnosis {
    pub cause: String,
    pub fix: String,
    #[serde(default)]
    pub commands: Vec<OsCommand>,
    pub retry: bool,
    pub confidence: String,
    pub model: String,
    pub cost_usd: Option<f64>,
}

/// One step in the journal.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct StepRecord {
    pub id: String,
    pub state: StepState,
    pub attempts: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_tail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<Ask>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagnosis: Option<Diagnosis>,
    /// Why it was skipped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// Facts the lock records (versions, tool counts, test times).
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub data: Value,
    pub updated_unix: u64,
}

/// The apply journal of one plan (`.nasaq/local/env/journal-NNNN.json`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Journal {
    pub journal: u32,
    pub plan: u32,
    pub steps: Vec<StepRecord>,
}

impl Journal {
    /// A fresh journal for `plan`: every step pending.
    pub fn new(plan: &EnvPlan) -> Self {
        Self {
            journal: JOURNAL_SCHEMA,
            plan: plan.id,
            steps: plan.steps.iter().map(|s| StepRecord { id: s.id.clone(), ..StepRecord::default() }).collect(),
        }
    }

    /// The record of step `id`.
    pub fn get(&self, id: &str) -> Option<&StepRecord> {
        self.steps.iter().find(|r| r.id == id)
    }

    /// The record of step `id`, added when missing.
    pub fn entry(&mut self, id: &str) -> &mut StepRecord {
        if let Some(i) = self.steps.iter().position(|r| r.id == id) {
            return &mut self.steps[i];
        }
        self.steps.push(StepRecord { id: id.into(), ..StepRecord::default() });
        let n = self.steps.len() - 1;
        &mut self.steps[n]
    }

    /// Whether every step of `plan` is done or skipped.
    pub fn complete(&self, plan: &EnvPlan) -> bool {
        plan.steps.iter().all(|s| self.get(&s.id).is_some_and(|r| r.state.finished()))
    }
}

/// A requirement's state in the readiness report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemStatus {
    Ok,
    Missing,
    Failed,
    /// Its step was skipped by a person.
    Waived,
}

impl ItemStatus {
    /// The status's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Missing => "missing",
            Self::Failed => "failed",
            Self::Waived => "waived",
        }
    }
}

/// One requirement in the readiness report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadinessItem {
    pub requirement: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub want: Option<String>,
    pub status: ItemStatus,
    pub evidence: String,
}

/// The readiness report (`.nasaq/env/reports/readiness-NNNN.json`, and `.md`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Readiness {
    pub readiness: u32,
    pub n: u32,
    pub plan: u32,
    pub request: Option<String>,
    pub ready: bool,
    pub items: Vec<ReadinessItem>,
    pub path: String,
    pub created_unix: u64,
}
