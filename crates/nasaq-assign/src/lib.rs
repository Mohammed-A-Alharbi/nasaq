//! Al-Muwazzi, the assigner stage `assign` (pipeline.md §7): it reads the live plan once G1 has
//! approved it and writes MIMAR+: a difficulty score, a model route, Hiraf, tools and connections
//! per brick ([`assign`]), deterministic waves ([`waves`]), the coordinator, the budget with
//! cheaper options when it is over ([`budget`]), and the requirements for Stage 3. Later runs assign
//! only stale bricks ([`stale`]); every other assignment is kept byte for byte. Pins, re-assignment
//! and budget options are edits ([`edit`]); gate G2 is in [`gate`]. Past runs' results
//! ([`history`]) start bricks like ones that failed on a route one route up.
//!
//! Everything here is code. The one model call (the `muwazzi` role reviewing the scores) is behind
//! [`Reviewer`]; the application resolves the role's binding and calls it. The model pool and the
//! Hiraf catalog come from [`Environment`], which the application builds from the user's keys and
//! the installed Hiraf.

pub mod assign;
pub mod budget;
pub mod diff;
pub mod difficulty;
pub mod edit;
pub mod gate;
pub mod history;
pub mod inputs;
pub mod matching;
pub mod model;
pub mod render;
pub mod review;
pub mod route;
pub mod stage;
pub mod stale;
pub mod store;
pub mod waves;

#[cfg(test)]
mod testkit;

use std::path::{Path, PathBuf};

use futures_util::future::BoxFuture;
use serde_json::Value;

pub use inputs::{Catalog, Facts, Inputs, Pool, PoolModel, Settings};
pub use model::*;
pub use stage::Muwazzi;
pub use store::AssignStore;

/// Why an assignment operation failed.
#[derive(Debug, thiserror::Error)]
pub enum AssignError {
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: std::io::Error },
    #[error(transparent)]
    Storage(#[from] nasaq_storage::StorageError),
    #[error(transparent)]
    Mimar(#[from] nasaq_mimar::MimarError),
    #[error("{path}: {message}")]
    Yaml { path: PathBuf, message: String },
    #[error("nothing is assigned yet: run `nasaq assign` first")]
    NothingAssigned,
    #[error("no assignment revision {0}")]
    NoRevision(u32),
    #[error("the edit was made against assignment rev {base}, but rev {current} is current now")]
    Conflict { base: u32, current: u32 },
    #[error("{0}")]
    Input(String),
    #[error("{0}")]
    NotAllowed(String),
    #[error("{0}")]
    Setup(String),
    #[error("another NASAQ is saving the assignment; try again")]
    Busy,
}

/// The model pool and the Hiraf catalog for a project.
pub trait Environment: Send + Sync {
    /// The models bricks may get in the project at `root`.
    fn pool(&self, root: &Path) -> Result<Pool, String>;
    /// The installed, enabled Hiraf and the connections set up for `root`.
    fn catalog(&self, root: &Path) -> Result<Catalog, String>;
    /// The user's cost cap for every project (USD), used when neither the request nor the project
    /// sets one.
    fn default_cap(&self) -> Option<f64> {
        None
    }
}

/// The `muwazzi` role's checked answer.
#[derive(Debug, Clone, PartialEq)]
pub struct ReviewAnswer {
    pub output: Value,
    /// `provider:model`.
    pub model: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cost_usd: Option<f64>,
}

/// Calls the `muwazzi` role.
pub trait Reviewer: Send + Sync {
    /// Runs the review prompt `input` for the project at `root`. `Err`: no valid answer (with why).
    fn review<'a>(&'a self, root: &'a Path, input: &'a str) -> BoxFuture<'a, Result<ReviewAnswer, String>>;
}

#[cfg(test)]
mod stage_tests;
