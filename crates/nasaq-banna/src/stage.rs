//! The `build` stage (pipeline.md §3.2): `run_stage` with `{"brick": "1.1.1.1"}` starts a run for
//! the brick (the same start rules as `run_start`) and advances it until it waits at a B-gate or
//! ends. It is done when the brick reached `in_review` or `done`, with the evidence pack and the
//! run as its artifacts.

use std::sync::Arc;

use futures_util::future::BoxFuture;
use nasaq_domain::stage::{ArtifactRef, GateSpec, StageInfo, StageOutcome};
use nasaq_pipeline::{Stage, StageCx};

use crate::run::BrickState;
use crate::{Exec, ExecHost, StartOptions};

/// The `build` stage.
pub struct Banna {
    pub host: Arc<dyn ExecHost>,
}

/// What the pipeline lists for it.
pub fn info() -> StageInfo {
    StageInfo {
        id: "build".into(),
        title: "Build · Al-Banna".into(),
        consumes: vec!["mimar-plus".into(), "env".into(), "readiness-report".into()],
        produces: vec!["code".into(), "evidence".into()],
        gate: Some(GateSpec { id: "B".into(), title: "Review the brick".into() }),
        available: true,
    }
}

impl Stage for Banna {
    fn info(&self) -> StageInfo {
        info()
    }

    fn run<'a>(&'a self, cx: &'a StageCx) -> BoxFuture<'a, StageOutcome> {
        Box::pin(async move {
            let Some(brick) = cx.input.get("brick").and_then(|b| b.as_str()) else {
                return StageOutcome::Failed { error: "the build stage needs {\"brick\": \"<code>\"}".into() };
            };
            let by = cx.input.get("by").and_then(|b| b.as_str()).unwrap_or("user:local");
            let exec = Exec::new(&cx.root, self.host.clone()).with_notices();
            cx.progress(1, 2, format!("Starting a run for brick {brick}"));
            let id = match exec.start(&StartOptions { brick: brick.into(), by: by.into() }).await {
                Ok(id) => id,
                Err(e) => return StageOutcome::Failed { error: e.to_string() },
            };
            exec.announce(&id);
            cx.progress(2, 2, format!("Building brick {brick} in {id}"));
            match exec.advance(&id).await {
                Ok(run) => match run.brick(brick).map(|b| b.state) {
                    Some(BrickState::InReview | BrickState::Done) => StageOutcome::Done {
                        artifacts: vec![
                            ArtifactRef {
                                kind: "evidence".into(),
                                path: format!(".nasaq/evidence/{brick}/evidence.yaml"),
                            },
                            ArtifactRef { kind: "run".into(), path: format!(".nasaq/runs/{id}/run.yaml") },
                        ],
                    },
                    Some(s) => StageOutcome::Failed {
                        error: format!(
                            "brick {brick} is {} in {id}: {}",
                            s.name(),
                            run.brick(brick).and_then(|b| b.reason.clone()).unwrap_or_default()
                        ),
                    },
                    None => StageOutcome::Failed { error: format!("brick {brick} isn't in {id}") },
                },
                Err(e) => StageOutcome::Failed { error: e.to_string() },
            }
        })
    }
}
