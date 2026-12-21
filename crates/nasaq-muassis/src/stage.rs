//! The stage `init` (pipeline.md §8): detect, plan (the current plan is kept while nothing
//! changed), G3, then apply the steps. While G3 waits it finishes `needs_input`; a step that needs
//! a person also finishes `needs_input`, a failed step `failed`, and the next run goes on from
//! there.
//!
//! Input (`env_apply`, `run_stage`): `diagnose?` (bool, default true).

use std::sync::Arc;

use futures_util::future::BoxFuture;
use nasaq_domain::stage::{ArtifactRef, GateSpec, Question, StageInfo, StageOutcome};
use nasaq_domain::{NewEvent, Value};
use nasaq_pipeline::{Stage, StageCx};

use crate::apply::{self, Applied, Options, Report};
use crate::{EnvError, EnvStore, Host};

/// Sends a protocol message (the engine's `env_step`).
/// How a stopped apply's question begins, so a front end can tell a stop from a question.
pub const STOPPED: &str = "Setup was stopped before";

pub type Sink = Arc<dyn Fn(Value) + Send + Sync>;

/// The initializer stage.
pub struct Muassis {
    host: Arc<dyn Host>,
    sink: Option<Sink>,
}

impl Muassis {
    /// The stage, doing its work through `host`.
    pub fn new(host: Arc<dyn Host>) -> Self {
        Self { host, sink: None }
    }

    /// Also sends an `env_step` message to `sink` for each step.
    pub fn with_sink(mut self, sink: Sink) -> Self {
        self.sink = Some(sink);
        self
    }

    /// The host it works through.
    pub fn host(&self) -> Arc<dyn Host> {
        self.host.clone()
    }
}

impl Stage for Muassis {
    fn info(&self) -> StageInfo {
        StageInfo {
            id: "init".into(),
            title: "Initialize · Al-Muassis".into(),
            consumes: vec!["mimar-plus".into(), "project-settings".into()],
            produces: vec!["env".into(), "readiness-report".into()],
            gate: Some(GateSpec { id: "G3".into(), title: "Approve the environment plan".into() }),
            available: true,
        }
    }

    fn run<'a>(&'a self, cx: &'a StageCx) -> BoxFuture<'a, StageOutcome> {
        Box::pin(async move {
            match self.go(cx).await {
                Ok(o) => o,
                Err(e) => StageOutcome::Failed { error: e.to_string() },
            }
        })
    }
}

impl Muassis {
    async fn go(&self, cx: &StageCx) -> Result<StageOutcome, EnvError> {
        let diagnose = cx.input.get("diagnose").and_then(Value::as_bool).unwrap_or(true);
        let record = |ev: NewEvent| cx.record(ev);
        cx.progress(1, 3, "Detecting what is on this computer and planning the difference");
        // A plan already being applied goes on; otherwise detect and plan (only a new difference
        // makes a new plan).
        let (plan_id, n, desired) = match apply::in_progress(&cx.root)? {
            Some(p) => {
                let plus = apply::approved_plus(&cx.root)?;
                (p.id, p.steps.len(), apply::desired_now(&cx.root, plus.as_ref(), false)?)
            }
            None => {
                let planned = apply::plan_now(&cx.root, self.host.as_ref(), false, &record).await?;
                (planned.plan.id, planned.plan.steps.len(), planned.desired)
            }
        };
        cx.progress(2, 3, format!("Applying environment plan {plan_id} ({n} steps)"));
        let sink = self.sink.clone();
        let step = move |v: Value| {
            if let Some(s) = &sink {
                s(v);
            }
        };
        let rep = Report { run: &cx.run, step: &step, log: &record };
        let (plan, _journal, applied) =
            apply::apply(&cx.root, self.host.as_ref(), &desired, Options { diagnose }, &rep).await?;
        Ok(match applied {
            Applied::Done => {
                cx.progress(3, 3, "Ready: env.lock and the readiness report are written");
                let store = EnvStore::new(&cx.root);
                let mut artifacts = vec![
                    ArtifactRef { kind: "env".into(), path: store.relative(&crate::desired::path(&cx.root)) },
                    ArtifactRef { kind: "env-lock".into(), path: store.relative(&store.lock_path()) },
                ];
                if let Some(r) = store.report(None)? {
                    artifacts.push(ArtifactRef { kind: "readiness-report".into(), path: r.path });
                }
                StageOutcome::Done { artifacts }
            }
            Applied::AwaitingGate => StageOutcome::NeedsInput {
                questions: vec![Question {
                    id: "G3".into(),
                    text: format!(
                        "Approve environment plan {} (G3): {} step(s) need approval{}",
                        plan.id,
                        plan.summary.needs_approval,
                        if plan.blocked.is_empty() {
                            String::new()
                        } else {
                            format!("; blocked: {}", plan.blocked.join("; "))
                        }
                    ),
                }],
            },
            Applied::NeedsInput(items) => StageOutcome::NeedsInput {
                questions: items.into_iter().map(|(id, text)| Question { id, text }).collect(),
            },
            Applied::Failed(e) => StageOutcome::Failed { error: e },
            Applied::SendBack(why) => StageOutcome::SendBack { to: "assign".into(), reason: why },
            Applied::Stopped(next) => StageOutcome::NeedsInput {
                questions: vec![Question {
                    id: next.clone(),
                    text: format!("{STOPPED} `{next}`. Start it again to continue from there."),
                }],
            },
            Applied::Cancelled => {
                StageOutcome::Failed { error: format!("environment plan {} was cancelled at G3", plan.id) }
            }
        })
    }
}
