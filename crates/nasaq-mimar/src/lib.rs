//! MIMAR plans (docs/plan/mimar.md): the plan file's types ([`model`]), the validator with the
//! rule ids of §9 ([`validate`]), the readable and terminal renderings ([`render`]), patches and
//! diffs between revisions ([`patch`], [`diff`]), plan storage under `.nasaq/plans/` ([`store`])
//! and the planning modes as data ([`modes`]). No model calls here: Al-Mukhattit lives in
//! `nasaq-planner`.

pub mod checks;
pub mod diff;
pub mod exec;
pub mod model;
pub mod modes;
pub mod patch;
pub mod render;
pub mod store;
pub mod validate;

use std::path::PathBuf;

pub use diff::{Diff, diff};
pub use model::*;
pub use modes::Mode;
pub use patch::{Op, Patch, PatchError};
pub use store::{Decision, GateEntry, GateStatus, PlanStore, Proposal, ProposalStatus, Saved};
pub use validate::{Check, Finding, Report, Severity, masked_check, review_check, suite_waits, validate};

/// Why a plan operation failed.
#[derive(Debug, thiserror::Error)]
pub enum MimarError {
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: std::io::Error },
    #[error(transparent)]
    Storage(#[from] nasaq_storage::StorageError),
    #[error("{path}: {message}")]
    Yaml { path: PathBuf, message: String },
    #[error("planning modes: {0}")]
    Modes(String),
    #[error("there's no plan yet: plan a request first (`nasaq plan REQ-0001`)")]
    NoPlan,
    #[error("no plan revision {0}")]
    NoRevision(u32),
    #[error("no proposal `{0}`")]
    NoProposal(String),
    #[error("the patch was made against rev {base}, but rev {live} is live now")]
    Conflict { base: u32, live: u32 },
    #[error(transparent)]
    Patch(#[from] PatchError),
    #[error("another NASAQ is saving the plan; try again")]
    Busy,
}
