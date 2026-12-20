//! The stage contract's data (pipeline.md §3.2): what a stage is, what it consumes and produces,
//! and how a run ends. Stages never call each other; they exchange artifacts and events.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A stage's id: `intake`, `plan`, `assign`, `init`, or another registered stage.
pub type StageId = String;

/// A kind of artifact a stage reads or writes, e.g. `request`, `sources`, `mimar`, `mimar-plus`.
pub type ArtifactKind = String;

/// A human gate after a stage (G0–G3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateSpec {
    /// `G0`…`G3`.
    pub id: String,
    /// What the person decides there.
    pub title: String,
}

/// A stage as the pipeline lists it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StageInfo {
    pub id: StageId,
    pub title: String,
    pub consumes: Vec<ArtifactKind>,
    pub produces: Vec<ArtifactKind>,
    pub gate: Option<GateSpec>,
    /// False for stages in the plan that aren't built yet.
    pub available: bool,
}

/// A file a stage wrote, relative to the project root.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactRef {
    pub kind: ArtifactKind,
    pub path: String,
}

/// Something a stage needs answered before it can go on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Question {
    pub id: String,
    pub text: String,
}

/// What a stage would do, without doing it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StagePreview {
    pub summary: String,
    pub would_produce: Vec<ArtifactKind>,
}

/// How a stage run ended.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum StageOutcome {
    /// Finished; these artifacts were written.
    Done { artifacts: Vec<ArtifactRef> },
    /// Stopped to ask (clarification, a missing connection or Hirfa).
    NeedsInput { questions: Vec<Question> },
    /// An earlier stage has to run again.
    SendBack { to: StageId, reason: String },
    /// Didn't work.
    Failed { error: String },
}

impl StageOutcome {
    /// `done`, `needs_input`, `send_back` or `failed`.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Done { .. } => "done",
            Self::NeedsInput { .. } => "needs_input",
            Self::SendBack { .. } => "send_back",
            Self::Failed { .. } => "failed",
        }
    }
}

/// Input given to a stage run (free-form; each stage documents its fields).
pub type StageInput = Value;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outcomes_serialise_with_their_name() {
        let done =
            StageOutcome::Done { artifacts: vec![ArtifactRef { kind: "hello".into(), path: "a/b.yaml".into() }] };
        let v = serde_json::to_value(&done).unwrap();
        assert_eq!(v["outcome"], "done");
        assert_eq!(v["artifacts"][0]["path"], "a/b.yaml");
        assert_eq!(done.name(), "done");
        let back: StageOutcome = serde_json::from_value(v).unwrap();
        assert_eq!(back, done);
        assert_eq!(StageOutcome::Failed { error: "x".into() }.name(), "failed");
    }
}
