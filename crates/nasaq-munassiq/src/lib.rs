//! Al-Munassiq, the coordinator (execution.md §3.1, §12 M9; ADR 0025).
//!
//! A **waves run** builds many bricks: [`start`] checks the start rules for every brick and opens
//! the run (`mode: waves`); [`coordinator::host_run`] then advances it in one host process: it
//! queues the bricks in wave order ([`queue`]), dispatches up to `max_parallel` builders at once
//! (never two bricks with overlapping touch sets, and only as many reviews as fit the day),
//! merges verified bricks into the run branch one at a time, rebases a conflicting brick or adds
//! an integration brick ([`policy`]), moves failing bricks to fallback models, escalates and sends
//! blocked bricks back to the planner, meters the budget per model call ([`budget`]), and journals
//! every step durably so a restart continues where it stopped ([`journal`]). Live messages go to
//! the run's live log and commands come in through its inbox ([`live`]), so any engine can attach
//! to a run hosted elsewhere. A model is consulted only for judgement calls, on plans above S.
//!
//! A run goes on across UTC days ([`cycle`]): when only review time it doesn't have today holds
//! its bricks it waits for the next day, and the engine service hosts it again then; whatever
//! needs a person becomes a `run_notice` in its live log and an OS notification (M11, ADR 0028).
//!
//! Each brick's pulse (worktree, builder, verification, B-gates) is Al-Banna's and Al-Mudaqqiq's
//! (`nasaq-banna`), run on the shared run ([`nasaq_banna::Shared`]).

pub mod budget;
pub mod coordinator;
pub mod cycle;
pub mod journal;
pub mod live;
pub mod policy;
pub mod queue;
pub mod settings;
pub mod single;
pub mod start;

use std::path::Path;

use futures_util::future::BoxFuture;
use nasaq_banna::{ExecError, ExecHost, ReviewAnswer};

pub use coordinator::{HostOptions, host_run};
pub use start::{WavesOptions, WavesPreflight};

/// Why a coordinator step failed. [`MunassiqError::code`] is the protocol's error code.
#[derive(Debug, thiserror::Error)]
pub enum MunassiqError {
    #[error(transparent)]
    Exec(#[from] ExecError),
    #[error("{path}: {source}")]
    Io { path: std::path::PathBuf, source: std::io::Error },
    #[error(transparent)]
    Storage(#[from] nasaq_storage::StorageError),
    #[error(transparent)]
    Mimar(#[from] nasaq_mimar::MimarError),
}

impl MunassiqError {
    /// An I/O error on `path`.
    pub fn io(path: &Path, source: std::io::Error) -> Self {
        Self::Io { path: path.to_path_buf(), source }
    }

    /// The protocol's error code: `failed`, `busy`, `not_allowed` or `conflict`.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Exec(e) => e.code(),
            _ => "failed",
        }
    }
}

/// A plan revision the planner proposed for a run's send-back (A30: metered against the run).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Planned {
    /// The proposal's id (`P-0004`).
    pub id: String,
    /// The planner model used.
    pub model: String,
    /// What its calls cost; `None` when the price isn't known.
    pub cost_usd: Option<f64>,
}

/// What the application gives the coordinator, besides what it gives each brick's pulse.
pub trait CoordHost: ExecHost {
    /// Runs the `munassiq` role (a judgement call) on `binding` with `input`.
    fn judge<'a>(
        &'a self,
        root: &'a Path,
        binding: &'a str,
        input: String,
    ) -> BoxFuture<'a, Result<ReviewAnswer, String>>;

    /// Asks the planner for a plan revision that does `instruction` on `nodes`, saved as an open
    /// proposal a person accepts or rejects; returns its id (`P-0004`) and what it cost.
    fn propose_plan<'a>(
        &'a self,
        root: &'a Path,
        instruction: String,
        nodes: Vec<String>,
    ) -> BoxFuture<'a, Result<Planned, String>>;

    /// The model route `route` resolves to now (`provider:model`), if any.
    fn route_model(&self, root: &Path, route: &str) -> Option<String>;

    /// Answers a builder's approval waiting in this host; `false` when none has this id.
    fn answer(&self, run: &str, brick: &str, id: &str, approval: nasaq_banna::Approval) -> bool;
}
