//! The project-state snapshot (pipeline.md §5.2 step 5, §9.1 "reconcile"): Git, the plan, bricks
//! in flight, the assignment, the environment and its drift, as intake saw them when a request came
//! in. Intake only stores it (`.nasaq/requests/REQ-NNNN/state.yaml`) and reads its outline and
//! readiness; working it out needs the later stages' files, so the application plugs a
//! [`Snapshot`] in (the reconcile of `nasaq-existing`).

use std::path::Path;

use futures_util::future::BoxFuture;
use serde::{Deserialize, Serialize};

/// Schema version of `state.yaml`.
pub const STATE_SCHEMA: u32 = 1;

fn one() -> u32 {
    STATE_SCHEMA
}

/// What kind of folder it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProjectKind {
    /// It has a plan.
    Existing,
    /// A `.nasaq/` shell without a plan.
    New,
    /// No `.nasaq/`: a repository NASAQ has never seen.
    #[default]
    Unknown,
}

impl ProjectKind {
    /// The kind's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Existing => "existing",
            Self::New => "new",
            Self::Unknown => "unknown",
        }
    }
}

/// A file Git reports as changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Changed {
    pub path: String,
    /// `modified`, `added`, `deleted`, `renamed`, `untracked` or `conflicted`.
    pub status: String,
}

/// The Git state.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct GitState {
    pub repo: bool,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub head: Option<String>,
    #[serde(default)]
    pub detached: bool,
    #[serde(default)]
    pub upstream: Option<String>,
    #[serde(default)]
    pub ahead: u32,
    #[serde(default)]
    pub behind: u32,
    #[serde(default)]
    pub uncommitted: Vec<Changed>,
    #[serde(default)]
    pub uncommitted_count: u32,
    #[serde(default)]
    pub truncated: bool,
}

/// The plan's state.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PlanState {
    pub live_rev: Option<u32>,
    pub latest_rev: Option<u32>,
    /// The newest revision when it is a draft (validator errors).
    #[serde(default)]
    pub draft_rev: Option<u32>,
    pub request: Option<String>,
    /// G1 for the live plan's request: `none`, `awaiting`, `approved`, `sent_back`, `cancelled`.
    pub gate: String,
    pub bricks: u32,
    #[serde(default)]
    pub by_status: std::collections::BTreeMap<String, u32>,
}

/// A brick in flight (dispatched, building, verifying, in review).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InFlight {
    pub code: String,
    pub title: String,
    pub status: String,
    #[serde(default)]
    pub touches: Vec<String>,
    #[serde(default)]
    pub depends_on: Vec<String>,
}

/// A stale assignment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StaleBrick {
    pub brick: String,
    pub reasons: Vec<String>,
}

/// The assignment's state.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct AssignState {
    pub rev: u32,
    pub plan_rev: u32,
    pub gate: String,
    #[serde(default)]
    pub stale: Vec<StaleBrick>,
    #[serde(default)]
    pub removed: Vec<String>,
}

/// One difference between `env.lock` and this computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriftItem {
    pub what: String,
    pub kind: String,
    pub lock: String,
    pub now: String,
}

/// The environment's state.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct EnvState {
    pub plan: Option<u32>,
    pub gate: String,
    pub locked: bool,
    pub readiness: Option<u32>,
    /// The last readiness report says ready.
    pub ready: bool,
    #[serde(default)]
    pub drift: Vec<DriftItem>,
}

/// A pillar, feature or story of the live plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutlineNode {
    pub code: String,
    #[serde(rename = "type")]
    pub node_type: String,
    pub title: String,
    pub status: String,
}

/// Something about the project that deserves a look.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Issue {
    /// `drift`, `uncommitted`, `behind`, `in_flight`, `stale`, `plan_draft`, `gate_waiting`,
    /// `not_ready` or `no_git`.
    pub kind: String,
    pub message: String,
}

/// `.nasaq/requests/REQ-NNNN/state.yaml`, and the `reconcile` message's `state`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ProjectState {
    #[serde(default = "one")]
    pub state: u32,
    pub project: ProjectKind,
    pub git: GitState,
    pub plan: Option<PlanState>,
    #[serde(default)]
    pub in_flight: Vec<InFlight>,
    pub assignment: Option<AssignState>,
    pub env: Option<EnvState>,
    #[serde(default)]
    pub outline: Vec<OutlineNode>,
    #[serde(default)]
    pub issues: Vec<Issue>,
    /// Existing, with a ready environment and no drift.
    pub ready: bool,
    pub checked_unix: u64,
}

/// Works out a project's state (the application's reconcile).
pub trait Snapshot: Send + Sync {
    /// The state of the project at `root`; read-only.
    fn snapshot<'a>(&'a self, root: &'a Path) -> BoxFuture<'a, Result<ProjectState, String>>;
}
