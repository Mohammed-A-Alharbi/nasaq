//! Gate G2, the assignment and budget (pipeline.md §4.4): approve, approve with edits, send back to
//! the planner with a comment, or cancel. Policy approves on its own only when the cost has a cap,
//! every brick has a price within it, and nothing is unassignable, stale or waiting to be
//! connected. An agent can never decide G2 on a request it submitted (NASAQ.md §8).

use std::path::Path;

use nasaq_domain::NewEvent;
use nasaq_intake::{Store as Intake, SubmitterKind};
use nasaq_mimar::{Decision, GateEntry, PlanStore};
use serde::Serialize;
use serde_json::json;

use crate::model::{CapSource, MimarPlus, State};
use crate::{AssignError, AssignStore};

/// Who policy decisions are recorded as.
pub const POLICY: &str = "policy:auto";

/// Where G2 stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    None,
    Awaiting,
    Approved,
    SentBack,
    Cancelled,
}

impl Status {
    /// The status's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Awaiting => "awaiting",
            Self::Approved => "approved",
            Self::SentBack => "sent_back",
            Self::Cancelled => "cancelled",
        }
    }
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

/// G2, as `assign_gate` sends it.
#[derive(Debug, Clone, Serialize)]
pub struct View {
    pub gate: &'static str,
    pub request: Option<String>,
    pub rev: Option<u32>,
    pub plan_rev: Option<u32>,
    pub status: Status,
    pub auto: bool,
    pub blocked: Vec<String>,
    pub decisions: Vec<Decided>,
}

/// Why `plus` can't be approved now (`live_plan_rev`: the live plan's revision; `stale`: bricks
/// stale against it).
pub fn blocked(plus: &MimarPlus, live_plan_rev: Option<u32>, stale: usize) -> Vec<String> {
    let mut out = Vec::new();
    match plus.meta.state {
        State::Ready => {}
        State::NeedsInput => out.push(format!("{} brick(s) can't be assigned yet", plus.unassignable.len())),
        State::SentBack => out.push("the assigner sent the plan back to the planner".into()),
    }
    if live_plan_rev.is_some_and(|l| l != plus.meta.plan_rev) {
        out.push(format!(
            "the plan moved on to rev {}; assign again (`nasaq assign`)",
            live_plan_rev.unwrap_or_default()
        ));
    } else if stale > 0 {
        out.push(format!("{stale} brick(s) are stale; assign again (`nasaq assign`)"));
    }
    out
}

/// G2 entries for `request`.
fn decisions(root: &Path, request: &str) -> Result<Vec<GateEntry>, AssignError> {
    Ok(PlanStore::new(root).gates()?.items.into_iter().filter(|e| e.gate == "G2" && e.request == request).collect())
}

/// G2 for the current MIMAR+; `blocked` comes from [`blocked`].
pub fn view(root: &Path, blocked: Vec<String>) -> Result<View, AssignError> {
    let Some(plus) = AssignStore::new(root).current()? else {
        return Ok(View {
            gate: "G2",
            request: None,
            rev: None,
            plan_rev: None,
            status: Status::None,
            auto: false,
            blocked: vec!["nothing is assigned yet (`nasaq assign`)".into()],
            decisions: Vec::new(),
        });
    };
    let ds = decisions(root, &plus.meta.request)?;
    let rev = plus.meta.rev;
    let status = match ds.last() {
        None => Status::Awaiting,
        Some(d) if d.decision == Decision::Cancel => Status::Cancelled,
        Some(d) if d.rev < rev => Status::Awaiting,
        Some(d) => match d.decision {
            Decision::Approve | Decision::ApproveWithEdits => Status::Approved,
            Decision::SendBack => Status::SentBack,
            Decision::Cancel => Status::Cancelled,
        },
    };
    let auto = status == Status::Approved && ds.last().is_some_and(|d| d.by == POLICY);
    Ok(View {
        gate: "G2",
        request: Some(plus.meta.request.clone()),
        rev: Some(rev),
        plan_rev: Some(plus.meta.plan_rev),
        status,
        auto,
        blocked,
        decisions: ds
            .into_iter()
            .map(|d| Decided { decision: d.decision, rev: d.rev, by: d.by, comment: d.comment, unix: d.unix })
            .collect(),
    })
}

/// Whether policy approves `plus` without a person (pipeline.md §4.4).
pub fn auto_approves(plus: &MimarPlus) -> bool {
    let b = &plus.budget;
    plus.meta.state == State::Ready
        && plus.unassignable.is_empty()
        && plus.requirements.to_connect.is_empty()
        && matches!(b.cap_source, CapSource::Request | CapSource::Project | CapSource::Default)
        && b.complete
        && b.over_brick_cap.is_empty()
        && b.ai_cost_usd_cap.is_some_and(|c| b.estimated_usd <= c)
}

/// Records a decision on revision `rev`.
pub fn record(
    root: &Path,
    plus: &MimarPlus,
    decision: Decision,
    by: &str,
    comment: &str,
    log: &dyn Fn(NewEvent),
) -> Result<(), AssignError> {
    PlanStore::new(root).record_gate(GateEntry {
        gate: "G2".into(),
        request: plus.meta.request.clone(),
        rev: plus.meta.rev,
        decision,
        by: by.to_string(),
        comment: comment.to_string(),
        unix: nasaq_mimar::store::now_unix(),
    })?;
    log(NewEvent::new("gate.decided").request(plus.meta.request.clone()).payload(json!({
        "gate": "G2", "request": plus.meta.request, "assign_rev": plus.meta.rev, "plan_rev": plus.meta.plan_rev,
        "decision": decision.name(), "by": by, "comment": comment,
    })));
    Ok(())
}

/// Opens G2 after an assigner run: policy's approval when it may, else `gate.opened`.
pub fn open(root: &Path, plus: &MimarPlus, log: &dyn Fn(NewEvent)) -> Result<(), AssignError> {
    if auto_approves(plus) {
        let why = format!(
            "${:.2} within the ${:.2} cap, every brick priced, nothing missing (pipeline.md §4.4)",
            plus.budget.estimated_usd,
            plus.budget.ai_cost_usd_cap.unwrap_or_default()
        );
        return record(root, plus, Decision::Approve, POLICY, &why, log);
    }
    log(NewEvent::new("gate.opened").request(plus.meta.request.clone()).payload(json!({
        "gate": "G2", "request": plus.meta.request, "assign_rev": plus.meta.rev, "plan_rev": plus.meta.plan_rev,
    })));
    Ok(())
}

/// Refuses an agent deciding G2 on a request it submitted.
pub fn check_submitter(root: &Path, request: &str, by: &str) -> Result<(), AssignError> {
    if by.starts_with("agent:")
        && let Ok(r) = Intake::new(root).load_request(request)
        && r.submitter.kind == SubmitterKind::Agent
        && r.submitter.id == by
    {
        return Err(AssignError::NotAllowed(format!(
            "{by} submitted {request}; an agent can't decide G2 on its own request"
        )));
    }
    Ok(())
}
