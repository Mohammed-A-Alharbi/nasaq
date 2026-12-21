//! Existing projects (pipeline.md §9): everything that composes intake, planning, assignment and
//! initialization for a project that already exists, or a repository NASAQ has never seen.
//!
//! - [`reconcile`]: the project as it is now, read-only (Git, plan, bricks in flight, assignment,
//!   environment and drift). Intake takes it at the start of every request ([`reconcile::Reconciler`]).
//! - [`flow`]: one request through plan, assign and init as far as the gates let it; the hotfix fast
//!   lane is this flow with policy approving G1 and G2.
//! - [`adopt`]: discovery, the proposal kept outside the repository, approval at G1, the baseline.
//! - [`history`]: the timeline, what was current at a moment, revision compare and facets.
//! - [`codemap`]: the project's files, for impact analysis.
//!
//! Each stage keeps its own rules (the gates' policies live in their crates); this crate only reads
//! their files and runs them in order. Storage and rules: ADR 0023.

pub mod adopt;
pub mod codemap;
pub mod flow;
pub mod history;
pub mod reconcile;

/// Why an existing-project operation failed.
#[derive(Debug, thiserror::Error)]
pub enum ExistingError {
    #[error(transparent)]
    Storage(#[from] nasaq_storage::StorageError),
    #[error(transparent)]
    Mimar(#[from] nasaq_mimar::MimarError),
    #[error(transparent)]
    Intake(#[from] nasaq_intake::IntakeError),
    #[error(transparent)]
    Assign(#[from] nasaq_assign::AssignError),
    #[error(transparent)]
    Env(#[from] nasaq_muassis::EnvError),
    #[error(transparent)]
    Planner(#[from] nasaq_planner::PlannerError),
    #[error(transparent)]
    Discover(#[from] nasaq_intake::discover::DiscoverError),
    #[error("{0}")]
    Io(String),
    #[error("{0}")]
    Parse(String),
    #[error("{0}")]
    Input(String),
    #[error("{0}")]
    NotAllowed(String),
    #[error("{0}")]
    Conflict(String),
}

#[cfg(test)]
mod tests;
