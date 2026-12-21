//! The stage `assign` (pipeline.md §7): check G1, read the inputs, assign the stale bricks, let the
//! `muwazzi` role review their scores (optional), compute waves, coordinator, budget and
//! requirements, save the revision, open G2.
//!
//! Input (`assign_plan` and `nasaq assign` build it): `review?` (bool, default true).

use std::path::Path;
use std::sync::Arc;

use futures_util::future::BoxFuture;
use nasaq_domain::stage::{ArtifactRef, GateSpec, Question, StageInfo, StageOutcome};
use nasaq_domain::{NewEvent, Value};
use nasaq_mimar::{GateStatus, Plan, PlanStore};
use nasaq_pipeline::{Stage, StageCx};
use serde_json::json;

use crate::assign::{self, Job, Outcome};
use crate::edit::{self, Edit, Edited, Loaded};
use crate::model::*;
use crate::{AssignError, AssignStore, Environment, Reviewer, gate, review};

/// The assigner stage.
pub struct Muwazzi {
    env: Arc<dyn Environment>,
    reviewer: Option<Arc<dyn Reviewer>>,
}

impl Muwazzi {
    /// The stage, reading the pool and catalog from `env` and reviewing scores through `reviewer`.
    pub fn new(env: Arc<dyn Environment>, reviewer: Option<Arc<dyn Reviewer>>) -> Self {
        Self { env, reviewer }
    }
}

/// The live plan, if G1 approved it; else why not.
pub fn approved_plan(root: &Path) -> Result<Plan, AssignError> {
    let store = PlanStore::new(root);
    let live = store.live()?.ok_or(nasaq_mimar::MimarError::NoPlan)?;
    let (status, rev, _) = store.gate_status(&live.meta.request)?;
    if status != GateStatus::Approved || rev != Some(live.meta.rev) {
        return Err(AssignError::Input(format!(
            "plan rev {} ({}) isn't approved at G1 yet (G1: {}); approve it first (`nasaq plan gate approve`)",
            live.meta.rev,
            live.meta.request,
            status.name()
        )));
    }
    Ok(live)
}

/// One pass, then the review of its fresh bricks and a second pass with the review's scores.
/// Returns the outcome and what the review did.
pub async fn reviewed(
    root: &Path,
    reviewer: Option<&dyn Reviewer>,
    job: &mut Job<'_>,
    log: &(dyn Fn(NewEvent) + Sync),
) -> (Outcome, AssignerInfo) {
    let first = assign::run(job);
    let mut info = AssignerInfo { role: ROLE.into(), ..AssignerInfo::default() };
    let Some(reviewer) = reviewer.filter(|_| !first.fresh.is_empty()) else { return (first, info) };
    let input = review::prompt(job.inputs.plan, &first.plus, &first.fresh);
    match reviewer.review(root, &input).await {
        Err(e) => {
            log(NewEvent::new("assign.review").payload(json!({ "bricks": first.fresh, "adjusted": [], "error": e })));
            info.error = Some(e);
            (first, info)
        }
        Ok(ans) => {
            let applied = review::apply(&ans.output, &first.plus, &first.fresh, &ans.model);
            job.adjust.extend(applied.adjust.clone());
            job.force.extend(first.fresh.iter().cloned());
            let second = assign::run(job);
            log(NewEvent::new("assign.review").payload(json!({
                "bricks": first.fresh, "model": ans.model, "adjusted": applied.adjusted, "ignored": applied.ignored,
                "cost_usd": ans.cost_usd,
            })));
            info.model = Some(ans.model);
            info.reviewed = true;
            info.input_tokens = ans.input_tokens;
            info.output_tokens = ans.output_tokens;
            info.cost_usd = ans.cost_usd;
            (second, info)
        }
    }
}

/// [`edit::apply`] with the review of the bricks it assigns again.
pub async fn apply_reviewed(
    root: &Path,
    env: &dyn Environment,
    reviewer: Option<&dyn Reviewer>,
    e: &Edit,
    log: &(dyn Fn(NewEvent) + Sync),
) -> Result<Edited, AssignError> {
    let prepared = edit::prepare(root, env, e)?;
    let mut job = prepared.job(e);
    let (outcome, info) = reviewed(root, reviewer, &mut job, log).await;
    edit::finish(root, &prepared, e, outcome, info, log)
}

/// What an assigner run would write, without saving or calling a model.
pub fn dry_run(root: &Path, env: &dyn Environment) -> Result<MimarPlus, AssignError> {
    let plan = approved_plan(root)?;
    let store = AssignStore::new(root);
    let current = store.current()?;
    let old = current.as_ref().and_then(|c| PlanStore::new(root).revision(c.meta.plan_rev).ok());
    let loaded = Loaded::new(root, env, plan)?;
    let out = assign::run(&Job::new(loaded.inputs(), current.as_ref(), old.as_ref()));
    Ok(out.plus)
}

/// The summary line of a run.
fn summary(o: &Outcome, plus: &MimarPlus) -> String {
    let n = o.fresh.len();
    let kept = plus.assignments.len().saturating_sub(n);
    match (n, kept) {
        (0, _) => format!("Kept every assignment; plan rev {}", plus.meta.plan_rev),
        (n, 0) => format!("Assigned {n} brick{}", if n == 1 { "" } else { "s" }),
        (n, k) => format!("Assigned {n} brick{} again, kept {k}", if n == 1 { "" } else { "s" }),
    }
}

impl Stage for Muwazzi {
    fn info(&self) -> StageInfo {
        StageInfo {
            id: "assign".into(),
            title: "Assign · Al-Muwazzi".into(),
            consumes: vec![
                "mimar".into(),
                "warsha-catalog".into(),
                "model-registry".into(),
                "policy".into(),
                "budget".into(),
            ],
            produces: vec!["mimar-plus".into()],
            gate: Some(GateSpec { id: "G2".into(), title: "Approve the assignment and budget".into() }),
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

impl Muwazzi {
    async fn go(&self, cx: &StageCx) -> Result<StageOutcome, AssignError> {
        let review_on = cx.input.get("review").and_then(Value::as_bool).unwrap_or(true);
        let total = if review_on { 4 } else { 3 };
        cx.progress(1, total, "Reading the approved plan, the model pool and the Hiraf");
        let plan = approved_plan(&cx.root)?;
        let store = AssignStore::new(&cx.root);
        let current = store.current()?;
        let old = current.as_ref().and_then(|c| PlanStore::new(&cx.root).revision(c.meta.plan_rev).ok());
        let loaded = Loaded::new(&cx.root, self.env.as_ref(), plan)?;
        let mut job = Job::new(loaded.inputs(), current.as_ref(), old.as_ref());
        cx.progress(2, total, "Scoring difficulty and choosing models");
        let record = |ev: NewEvent| cx.record(ev);
        let (outcome, info) = if review_on {
            let first = assign::run(&job);
            if first.fresh.is_empty() {
                (first, AssignerInfo { role: ROLE.into(), ..AssignerInfo::default() })
            } else {
                cx.progress(3, total, format!("Al-Muwazzi reviews {} brick score(s)", first.fresh.len()));
                reviewed(&cx.root, self.reviewer.as_deref(), &mut job, &record).await
            }
        } else {
            (assign::run(&job), AssignerInfo { role: ROLE.into(), ..AssignerInfo::default() })
        };
        cx.progress(total, total, "Waves, budget and requirements; saving MIMAR+");

        let mut plus = outcome.plus.clone();
        let unchanged = current.as_ref().is_some_and(|c| c.meta.plan_rev == plus.meta.plan_rev)
            && current.as_ref().is_some_and(|c| {
                let mut a = c.clone();
                let mut b = plus.clone();
                a.meta = b.meta.clone();
                b.meta.state = c.meta.state;
                a == b
            });
        let path = store.relative(&store.current_path());
        let saved = if unchanged {
            current.clone().unwrap_or(plus)
        } else {
            plus.meta.cause =
                Cause { kind: CauseKind::Assign, by: "role:muwazzi".into(), summary: summary(&outcome, &plus) };
            plus.meta.assigner = info;
            let saved = store.save(plus)?;
            for ev in edit::events(&saved, &outcome, &Default::default(), "role:muwazzi") {
                cx.record(ev);
            }
            gate::open(&cx.root, &saved, &record)?;
            saved
        };
        let artifacts = vec![
            ArtifactRef { kind: "mimar-plus".into(), path },
            ArtifactRef {
                kind: "mimar-plus-revision".into(),
                path: store.relative(&store.revision_path(saved.meta.rev)),
            },
        ];
        Ok(match saved.meta.state {
            State::Ready => StageOutcome::Done { artifacts },
            State::SentBack => StageOutcome::SendBack {
                to: "plan".into(),
                reason: saved.send_back.as_ref().map(|s| s.reason.clone()).unwrap_or_default(),
            },
            State::NeedsInput => StageOutcome::NeedsInput {
                questions: saved
                    .unassignable
                    .iter()
                    .enumerate()
                    .map(|(i, u)| Question { id: format!("U{}", i + 1), text: u.reason.clone() })
                    .collect(),
            },
        })
    }
}
