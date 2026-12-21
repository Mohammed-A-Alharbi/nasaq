//! Gate G1, the plan (pipeline.md §4.4): approve, approve with edits, send back with a comment, or
//! cancel. Policy approves a Lamha plan whose bricks are all low risk on its own, and a small delta
//! revision of a request in the hotfix fast lane (pipeline.md §9.2, [`fast_lane`]). An agent can
//! never decide G1 on a request it submitted (NASAQ.md §8). A delta revision's view carries its
//! tree diff, impact and open conflicts.

use std::path::Path;

use nasaq_domain::NewEvent;
use nasaq_intake::{Store as Intake, SubmitterKind};
use nasaq_mimar::*;
use serde::Serialize;
use serde_json::json;

use crate::PlannerError;
use crate::impact::{self, Conflict, Impact};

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
    /// What the revision changes, for a revision with a parent.
    pub delta: Option<Delta>,
}

/// A delta revision at G1: the tree diff, the impact and what policy thinks of it.
#[derive(Debug, Clone, Serialize)]
pub struct Delta {
    pub from: u32,
    pub diff: Diff,
    pub impact: Option<Impact>,
    /// Conflicts with bricks in flight still waiting for a person.
    pub conflicts: Vec<Conflict>,
    pub fast_lane: FastLane,
}

/// Whether policy may approve a revision in the fast lane, one line per check.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FastLane {
    pub eligible: bool,
    pub why: Vec<String>,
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
    let store = PlanStore::new(root);
    let delta = match rev.map(|r| store.revision(r)) {
        Some(Ok(plan)) => delta(root, &store, &plan)?,
        _ => None,
    };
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
        delta,
    })
}

/// The delta of `plan` against its parent revision, or `None` for a first revision.
fn delta(root: &Path, store: &PlanStore, plan: &Plan) -> Result<Option<Delta>, PlannerError> {
    let Some(parent) = plan.meta.parent_rev else { return Ok(None) };
    let before = store.revision(parent)?;
    let imp = impact::load(root, &plan.meta.request)?.filter(|i| i.rev == Some(plan.meta.rev) || i.rev.is_none());
    let conflicts = imp.as_ref().map(|i| i.open_conflicts().into_iter().cloned().collect()).unwrap_or_default();
    let fast_lane = fast_lane(root, &before, plan, imp.as_ref());
    Ok(Some(Delta { from: parent, diff: diff(&before, plan), impact: imp, conflicts, fast_lane }))
}

/// Whether policy approves the delta revision `plan` of `before` in the hotfix fast lane: the
/// request's lane is `fast` (decided at intake), `[fast_lane] enabled` is still on, the revision is
/// valid, it supersedes, moves and touches nothing in Asas or the project block (assumptions
/// aside), it adds or changes at most `max_bricks` bricks, each low or medium risk with no
/// approval gate, and no conflict waits for a person.
pub fn fast_lane(root: &Path, before: &Plan, plan: &Plan, imp: Option<&Impact>) -> FastLane {
    let mut why = Vec::new();
    let mut ok = true;
    let mut check = |pass: bool, line: String| {
        ok &= pass;
        why.push(line);
    };
    let request = &plan.meta.request;
    let lane = Intake::new(root).load_classification(request).ok().flatten().map(|c| c.lane);
    check(
        lane == Some(nasaq_intake::model::Lane::Fast),
        match lane {
            Some(l) => format!("lane {} ({request})", l.name()),
            None => format!("{request} has no classification"),
        },
    );
    let settings = nasaq_intake::FastLaneSettings::load(root);
    check(settings.enabled, format!("[fast_lane] enabled = {}", settings.enabled));
    check(plan.meta.state == RevState::Valid, format!("revision {}", plan.meta.state.name()));
    let d = diff(before, plan);
    let asas: Vec<&str> = plan.tree.iter().filter(|p| p.asas).map(|p| p.id.as_str()).collect();
    let in_asas = |code: &str| asas.iter().any(|a| code == *a || code.starts_with(&format!("{a}.")));
    let other: Vec<&str> = d.other.iter().map(|o| o.field.as_str()).filter(|f| *f != "project.assumptions").collect();
    let quiet = d.superseded.is_empty()
        && d.moved.is_empty()
        && other.is_empty()
        && !d.added.iter().map(|a| a.code.as_str()).chain(d.changed.iter().map(|c| c.code.as_str())).any(in_asas);
    check(
        quiet,
        if quiet {
            "no supersede, move, Asas or project change".into()
        } else {
            format!(
                "{} superseded, {} moved, {} project/cycle fields, Asas touched: {}",
                d.superseded.len(),
                d.moved.len(),
                other.len(),
                d.added.iter().any(|a| in_asas(&a.code)) || d.changed.iter().any(|c| in_asas(&c.code))
            )
        },
    );
    let touched: Vec<&Node> = d
        .added
        .iter()
        .map(|a| a.code.as_str())
        .chain(d.changed.iter().map(|c| c.code.as_str()))
        .filter_map(|c| plan.find(c))
        .filter(|n| n.node_type == NodeType::Brick)
        .collect();
    let n = touched.len() as u32;
    check(
        n >= 1 && n <= settings.max_bricks,
        format!("{n} brick(s) added or changed (at most {})", settings.max_bricks),
    );
    let risky: Vec<&str> =
        touched.iter().filter(|b| !matches!(b.risk, Some(Risk::Low | Risk::Medium))).map(|b| b.id.as_str()).collect();
    check(
        risky.is_empty(),
        if risky.is_empty() {
            "risk low or medium".into()
        } else {
            format!("high or unknown risk: {}", risky.join(", "))
        },
    );
    let gated: Vec<&str> = touched
        .iter()
        .filter(|b| b.human_gate.as_ref().is_some_and(|g| g.has(Gate::ApproveBefore) || g.has(Gate::ApproveAfter)))
        .map(|b| b.id.as_str())
        .collect();
    check(
        gated.is_empty(),
        if gated.is_empty() { "no approval gates".into() } else { format!("approval gates on {}", gated.join(", ")) },
    );
    let open = imp.map(|i| i.open_conflicts().len()).unwrap_or(0);
    check(open == 0, if open == 0 { "no conflict waits".into() } else { format!("{open} conflict(s) wait for you") });
    FastLane { eligible: ok, why }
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

#[allow(clippy::too_many_arguments)]
fn record_decision(
    store: &PlanStore,
    request: &str,
    rev: u32,
    decision: Decision,
    by: &str,
    comment: &str,
    lane: Option<&str>,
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
    let mut payload = json!({
        "gate": "G1", "request": request, "plan_rev": rev, "decision": decision.name(), "by": by, "comment": comment,
    });
    if let Some(l) = lane {
        payload["lane"] = json!(l);
    }
    record(NewEvent::new("gate.decided").payload(payload));
    Ok(())
}

/// Opens G1 after a planner run: records `gate.opened`, or policy's approval for a plan it may
/// approve. Returns the view.
pub fn open(root: &Path, plan: &Plan, record: &dyn Fn(NewEvent)) -> Result<View, PlannerError> {
    let store = PlanStore::new(root);
    let request = &plan.meta.request;
    if plan.meta.state == RevState::Valid {
        let fast = match plan.meta.parent_rev.map(|p| store.revision(p)) {
            Some(Ok(before)) => {
                let imp = impact::load(root, request)?.filter(|i| i.rev == Some(plan.meta.rev));
                Some(fast_lane(root, &before, plan, imp.as_ref()))
            }
            _ => None,
        };
        if auto_approves(plan) {
            let why = "Lamha plan with only low-risk bricks (pipeline.md §4.4)";
            record_decision(&store, request, plan.meta.rev, Decision::Approve, POLICY, why, None, record)?;
        } else if let Some(f) = fast.filter(|f| f.eligible) {
            let why = format!("Hotfix fast lane: {}", f.why.join("; "));
            record_decision(&store, request, plan.meta.rev, Decision::Approve, POLICY, &why, Some("fast"), record)?;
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
    record_decision(&store, &request, rev, d.decision, d.by, &comment, None, record)?;
    view(root, &request)
}
