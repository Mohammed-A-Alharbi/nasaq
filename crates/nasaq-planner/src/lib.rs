//! Al-Mukhattit, the planner stage `plan` (pipeline.md §6): it reads a request that intake made
//! ready, asks only blocking questions (or records assumptions), plans Asas when the project has
//! no foundation, decomposes the request into a MIMAR plan through the `mukhattit` role, runs the
//! validator and sends its errors back, runs a critic pass in Mufassal and Shamil, saves the
//! revision and opens gate G1. AI edit proposals ([`propose`]) and G1 decisions ([`gate`]) live
//! here too, so the terminal and the engine protocol share them.
//!
//! The model is behind [`Model`]: the application resolves the role's binding and calls it; this
//! crate only builds the prompts and checks the answers.

mod draft;
pub mod gate;
pub mod impact;
mod prompt;
pub mod propose;
pub mod questions;
mod stage;

use std::path::Path;

use futures_util::future::BoxFuture;
use nasaq_mimar::PlannerInfo;
use serde_json::Value;

pub use stage::{Mukhattit, PlanInput, answered_event, has_foundation, revision_events};

/// The planner role's id and version, as recorded in `meta.planner.role`.
pub const ROLE: &str = "mukhattit@1";

/// One call to the planner role.
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    /// The role step that answers: `questions`, `plan`, `critic` or `patch`.
    pub step: String,
    /// What the call is for, for the logs: `clarify`, `draft`, `fix`, `critic`, `revise`, `delta`,
    /// `propose`.
    pub purpose: String,
    /// The mode's model route (`route:smart`), used unless the role is bound to a model.
    pub route: String,
    /// The most output tokens.
    pub max_tokens: u32,
    /// The user turn.
    pub input: String,
}

/// The role's checked answer to a [`Call`].
#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    pub output: Value,
    /// `provider:model`.
    pub model: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cost_usd: Option<f64>,
}

/// Calls the planner role.
pub trait Model: Send + Sync {
    /// Runs `call` for the project at `root`. `Err`: no valid answer (with why).
    fn call<'a>(&'a self, root: &'a Path, call: &'a Call) -> BoxFuture<'a, Result<Answer, String>>;
}

/// Errors from planning outside a stage run (proposals, gate decisions).
#[derive(Debug, thiserror::Error)]
pub enum PlannerError {
    #[error(transparent)]
    Mimar(#[from] nasaq_mimar::MimarError),
    #[error(transparent)]
    Intake(#[from] nasaq_intake::IntakeError),
    #[error("{0}")]
    Input(String),
    #[error("{0}")]
    NotAllowed(String),
    #[error("{0}")]
    Model(String),
}

/// What the model calls of one run cost, for `meta.planner`.
#[derive(Debug, Clone, Default)]
pub struct Spend {
    pub model: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cost_usd: Option<f64>,
    pub calls: u32,
}

impl Spend {
    /// Adds one answer.
    pub fn add(&mut self, a: &Answer) {
        self.model = a.model.clone();
        self.input_tokens += a.input_tokens;
        self.output_tokens += a.output_tokens;
        self.calls += 1;
        if let Some(c) = a.cost_usd {
            self.cost_usd = Some(self.cost_usd.unwrap_or(0.0) + c);
        }
    }

    /// As `meta.planner`.
    pub fn info(&self) -> PlannerInfo {
        PlannerInfo {
            role: ROLE.into(),
            model: self.model.clone(),
            input_tokens: self.input_tokens,
            output_tokens: self.output_tokens,
            cost_usd: self.cost_usd,
            calls: self.calls,
        }
    }
}

#[cfg(test)]
mod tests;
