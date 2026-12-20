//! A test stage: reports a few steps and writes one artifact. It exists so the pipeline, the
//! event log and both front ends can be exercised end to end before the real stages exist.

use std::time::Duration;

use futures_util::future::BoxFuture;
use nasaq_domain::stage::{ArtifactRef, Question, StageInfo, StageOutcome};

use crate::{Stage, StageCx};

/// The `dummy` stage. Input (all optional): `steps` (default 3), `delay_ms` between steps
/// (default 400), `ask: true` to end with a question, `fail: "<message>"` to fail.
pub struct Dummy;

impl Stage for Dummy {
    fn info(&self) -> StageInfo {
        StageInfo {
            id: "dummy".into(),
            title: "Test stage".into(),
            consumes: Vec::new(),
            produces: vec!["hello".into()],
            gate: None,
            available: true,
        }
    }

    fn run<'a>(&'a self, cx: &'a StageCx) -> BoxFuture<'a, StageOutcome> {
        Box::pin(async move {
            let steps = cx.input["steps"].as_u64().unwrap_or(3).clamp(1, 100) as u32;
            let delay = Duration::from_millis(cx.input["delay_ms"].as_u64().unwrap_or(400).min(10_000));
            for step in 1..=steps {
                tokio::time::sleep(delay).await;
                cx.progress(step, steps, format!("Step {step} of {steps}"));
            }
            if let Some(error) = cx.input["fail"].as_str() {
                return StageOutcome::Failed { error: error.to_string() };
            }
            if cx.input["ask"].as_bool() == Some(true) {
                return StageOutcome::NeedsInput {
                    questions: vec![Question { id: "Q1".into(), text: "Which name should the greeting use?".into() }],
                };
            }
            let text = format!("schema_version: 1\nrun: {}\nstage: dummy\nsteps: {steps}\n", cx.run);
            let path = cx.run_dir().map(|d| d.join("hello.yaml"));
            let written = path.map_err(|e| e.to_string()).and_then(|p| {
                nasaq_storage::write_atomic(&p, text.as_bytes()).map_err(|e| format!("{}: {e}", p.display()))
            });
            match written {
                Ok(()) => StageOutcome::Done {
                    artifacts: vec![ArtifactRef {
                        kind: "hello".into(),
                        path: format!(".nasaq/local/runs/{}/hello.yaml", cx.run),
                    }],
                },
                Err(error) => StageOutcome::Failed { error: format!("couldn't write the artifact: {error}") },
            }
        })
    }
}
