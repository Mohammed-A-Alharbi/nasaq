//! Gate G1, the plan (pipeline.md §4.4): approve, approve with edits, send back with a comment, or
//! cancel. Policy approves a Lamha plan whose bricks are all low risk on its own. An agent can
//! never decide G1 on a request it submitted (NASAQ.md §8).

use std::path::Path;

use nasaq_domain::NewEvent;
use nasaq_intake::{Store as Intake, SubmitterKind};
use nasaq_mimar::*;
use serde::Serialize;
use serde_json::json;

use crate::PlannerError;

/// Who policy decisions are recorded as.
pub const POLICY: &str = "policy:auto";

/// Where G1 stands, as `plan_gate` sends it.
#[derive(Debug, Clone, Serialize)]
pub struct View {
    pub gate: &'static str,
    pub request: String,
    pub rev: Option<u32>,
    pub status: GateStatus,
    pub auto: bool,
    pub decisions: Vec<Decided>,
}

/// One decision, as sent.
#[derive(Debug, Clone, Serialize)]
pub struct Decided {
    pub decision: Decision,
    pub rev: u32,
    pub by: String,
    pub comment: String,
    pub unix: u64,
}

/// G1 for `request`.
pub fn view(root: &Path, request: &str) -> Result<View, PlannerError> {
    let (status, rev, decisions) = PlanStore::new(root).gate_status(request)?;
    let auto = decisions.last().is_some_and(|d| d.by == POLICY) && status == GateStatus::Approved;
    Ok(View {
        gate: "G1",
        request: request.to_string(),
        rev,
        status,
        auto,
        decisions: decisions
            .into_iter()
            .map(|d| Decided { decision: d.decision, rev: d.rev, by: d.by, comment: d.comment, unix: d.unix })
            .collect(),
    })
}

/// The request G1 is about by default: the live plan's, else the newest revision's.
pub fn default_request(root: &Path) -> Result<String, PlannerError> {
    let store = PlanStore::new(root);
    let plan = match store.live()? {
        Some(p) => p,
        None => store.latest()?.ok_or(MimarError::NoPlan)?,
    };
    Ok(plan.meta.request)
}

/// Whether policy approves `plan` without a person: Lamha, and every active brick low risk.
pub fn auto_approves(plan: &Plan) -> bool {
    let bricks = plan.bricks();
    plan.meta.mode == "lamha"
        && plan.meta.state == RevState::Valid
        && !bricks.is_empty()
        && bricks.iter().all(|b| b.risk == Some(Risk::Low))
}

fn record_decision(
    store: &PlanStore,
    request: &str,
    rev: u32,
    decision: Decision,
    by: &str,
    comment: &str,
    record: &dyn Fn(NewEvent),
) -> Result<(), PlannerError> {
    store.record_gate(GateEntry {
        gate: "G1".into(),
        request: request.to_string(),
        rev,
        decision,
        by: by.to_string(),
        comment: comment.to_string(),
        unix: store::now_unix(),
    })?;
    record(NewEvent::new("gate.decided").payload(json!({
        "gate": "G1", "request": request, "plan_rev": rev, "decision": decision.name(), "by": by, "comment": comment,
    })));
    Ok(())
}

/// Opens G1 after a planner run: records `gate.opened`, or policy's approval for a plan it may
/// approve. Returns the view.
pub fn open(root: &Path, plan: &Plan, record: &dyn Fn(NewEvent)) -> Result<View, PlannerError> {
    let store = PlanStore::new(root);
    let request = &plan.meta.request;
    if plan.meta.state == RevState::Valid {
        if auto_approves(plan) {
            let why = "Lamha plan with only low-risk bricks (pipeline.md §4.4)";
            record_decision(&store, request, plan.meta.rev, Decision::Approve, POLICY, why, record)?;
        } else {
            record(NewEvent::new("gate.opened").payload(json!({
                "gate": "G1", "request": request, "plan_rev": plan.meta.rev,
            })));
        }
    }
    view(root, request)
}

/// A decision at G1.
pub struct Decide<'a> {
    pub decision: Decision,
    /// Default: the live plan's request.
    pub request: Option<&'a str>,
    pub comment: Option<&'a str>,
    pub patch: Option<Patch>,
    /// `user:<name>` or `agent:<name>`.
    pub by: &'a str,
}

/// Records a decision at G1 and returns the new view. `approve_with_edits` applies its patch first
/// (it must leave no errors) and approves the new revision.
pub fn decide(root: &Path, d: Decide<'_>, record: &dyn Fn(NewEvent)) -> Result<View, PlannerError> {
    let store = PlanStore::new(root);
    let request = match d.request {
        Some(r) => nasaq_intake::store::normalize_request_id(r),
        None => default_request(root)?,
    };
    // An agent never decides a gate on its own request.
    if d.by.starts_with("agent:")
        && let Ok(r) = Intake::new(root).load_request(&request)
        && r.submitter.kind == SubmitterKind::Agent
        && r.submitter.id == d.by
    {
        return Err(PlannerError::NotAllowed(format!(
            "{} submitted {request}; an agent can't decide G1 on its own request",
            d.by
        )));
    }
    let comment = d.comment.map(str::trim).unwrap_or_default().to_string();
    let (status, rev, _) = store.gate_status(&request)?;
    if status == GateStatus::Cancelled {
        return Err(PlannerError::Input(format!("{request} was cancelled at G1")));
    }
    let latest = store.revisions()?.into_iter().rev().find(|p| p.meta.request == request);
    if latest.as_ref().is_some_and(|p| p.meta.state == RevState::Draft)
        && matches!(d.decision, Decision::Approve | Decision::ApproveWithEdits)
        && latest.as_ref().map(|p| p.meta.rev) > rev
    {
        return Err(PlannerError::Input(format!(
            "{request}'s newest revision is a draft with validator errors; fix it before approving"
        )));
    }
    let rev = match (d.decision, rev) {
        (_, None) => return Err(PlannerError::Input(format!("{request} has no valid plan revision to decide on"))),
        (Decision::SendBack, Some(_)) if comment.is_empty() => {
            return Err(PlannerError::Input("say what to change: send_back needs a comment".into()));
        }
        (Decision::ApproveWithEdits, Some(_)) => {
            let patch = d.patch.ok_or_else(|| PlannerError::Input("approve_with_edits needs a patch".into()))?;
            let cause = Cause {
                kind: CauseKind::GateEdit,
                by: d.by.to_string(),
                summary: if patch.summary.is_empty() { "Edited at G1".into() } else { patch.summary.clone() },
                proposal: None,
            };
            let live = store.live()?.ok_or(MimarError::NoPlan)?;
            let mode = nasaq_mimar::modes::load(root)
                .ok()
                .and_then(|all| nasaq_mimar::modes::find(&all, &live.meta.mode).cloned());
            let mut next_patch = patch;
            if next_patch.base_rev.is_none() {
                next_patch.base_rev = Some(live.meta.rev);
            }
            let (_, report, _) = store.preview_patch(&next_patch, mode.as_ref())?;
            if !report.ok() {
                return Err(PlannerError::Input(format!(
                    "the edits leave validator errors: {}",
                    report.error_lines().join("; ")
                )));
            }
            let (saved, _) = store.apply_patch(&next_patch, cause, mode.as_ref())?;
            for ev in crate::revision_events(Some(&live), &saved.plan) {
                record(ev);
            }
            saved.plan.meta.rev
        }
        (_, Some(r)) => r,
    };
    record_decision(&store, &request, rev, d.decision, d.by, &comment, record)?;
    view(root, &request)
}
