//! Gate G3, the environment (pipeline.md §4.4): what will be installed, created, connected and
//! started, which secrets are needed, and the isolation tier. Decisions go to
//! `.nasaq/plans/gates.yaml` beside G1 and G2 (`gate: "G3"`, `rev`: the environment plan).
//!
//! Policy (outside the model) approves on its own only a plan with no step that needs approval and
//! nothing blocked, unless `[env] auto_approve = false`. A blocked plan can't be approved. An agent
//! can never decide G3 on a request it submitted (NASAQ.md §8).

use std::path::Path;

use nasaq_domain::NewEvent;
use nasaq_mimar::{Decision, GateEntry, PlanStore};
use serde::Serialize;
use serde_json::json;

use crate::model::*;
use crate::{EnvError, EnvStore};

/// Who policy decisions are recorded as.
pub const POLICY: &str = "policy:auto";

/// Steps a G3 edit can't leave out.
pub const REQUIRED: &[&str] = &["workspace", "isolation", "readiness", "lock"];

/// Where G3 stands for a plan.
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

/// G3, as `env_gate` sends it.
#[derive(Debug, Clone, Serialize)]
pub struct View {
    pub gate: &'static str,
    pub request: Option<String>,
    pub plan: Option<u32>,
    pub status: Status,
    pub auto: bool,
    pub blocked: Vec<String>,
    pub options: Vec<PlanOption>,
    pub needs_approval: Vec<String>,
    pub secrets: Vec<String>,
    pub isolation: Option<IsolationChoice>,
    pub decisions: Vec<Decided>,
    /// The plan as diff lines (pipeline.md §9.5).
    pub diff: Vec<crate::model::DiffLine>,
}

/// The request G3 entries are filed under (`env` without a MIMAR+).
fn request_of(plan: &EnvPlan) -> String {
    plan.request.clone().unwrap_or_else(|| "env".into())
}

fn entries(root: &Path) -> Result<Vec<GateEntry>, EnvError> {
    Ok(PlanStore::new(root).gates()?.items.into_iter().filter(|e| e.gate == "G3").collect())
}

/// Where G3 stands for `plan`, and the last decision on it.
pub fn status(root: &Path, plan: &EnvPlan) -> Result<(Status, Option<GateEntry>), EnvError> {
    let last = entries(root)?.into_iter().rev().find(|e| e.rev == plan.id);
    let s = match &last {
        None => Status::Awaiting,
        Some(d) => match d.decision {
            Decision::Approve | Decision::ApproveWithEdits => Status::Approved,
            Decision::SendBack => Status::SentBack,
            Decision::Cancel => Status::Cancelled,
        },
    };
    Ok((s, last))
}

/// G3 for the current plan.
pub fn view(root: &Path) -> Result<View, EnvError> {
    let Some(plan) = EnvStore::new(root).current()? else {
        return Ok(View {
            gate: "G3",
            request: None,
            plan: None,
            status: Status::None,
            auto: false,
            blocked: vec!["there is no environment plan yet (`nasaq env plan`)".into()],
            options: Vec::new(),
            needs_approval: Vec::new(),
            secrets: Vec::new(),
            isolation: None,
            decisions: Vec::new(),
            diff: Vec::new(),
        });
    };
    let (status, last) = status(root, &plan)?;
    let decisions = entries(root)?
        .into_iter()
        .filter(|e| e.request == request_of(&plan))
        .map(|d| Decided { decision: d.decision, rev: d.rev, by: d.by, comment: d.comment, unix: d.unix })
        .collect();
    Ok(View {
        gate: "G3",
        request: plan.request.clone(),
        plan: Some(plan.id),
        status,
        auto: status == Status::Approved && last.is_some_and(|d| d.by == POLICY),
        blocked: plan.blocked.clone(),
        options: plan.options.clone(),
        needs_approval: plan.steps.iter().filter(|s| s.needs_approval).map(|s| s.id.clone()).collect(),
        secrets: plan.summary.secrets.clone(),
        isolation: Some(plan.isolation.clone()),
        decisions,
        diff: crate::plan::diff_lines(&plan),
    })
}

fn record(
    root: &Path,
    plan: &EnvPlan,
    decision: Decision,
    by: &str,
    comment: &str,
    log: &dyn Fn(NewEvent),
) -> Result<(), EnvError> {
    PlanStore::new(root).record_gate(GateEntry {
        gate: "G3".into(),
        request: request_of(plan),
        rev: plan.id,
        decision,
        by: by.into(),
        comment: comment.into(),
        unix: crate::now_unix(),
    })?;
    log(NewEvent::new("gate.decided").payload(json!({
        "gate": "G3", "request": plan.request, "env_plan": plan.id, "decision": decision.name(), "by": by, "comment": comment,
    })));
    Ok(())
}

/// Opens G3 for a new plan: policy's approval when it may, else `gate.opened`.
pub fn open(root: &Path, plan: &EnvPlan, log: &dyn Fn(NewEvent)) -> Result<(), EnvError> {
    if !plan.needs_gate {
        return record(
            root,
            plan,
            Decision::Approve,
            POLICY,
            "nothing to install, connect, start or download (pipeline.md §4.4)",
            log,
        );
    }
    log(NewEvent::new("gate.opened").payload(json!({ "gate": "G3", "request": plan.request, "env_plan": plan.id })));
    Ok(())
}

/// Refuses an agent deciding G3 on a request it submitted.
pub fn check_submitter(root: &Path, plan: &EnvPlan, by: &str) -> Result<(), EnvError> {
    let Some(request) = &plan.request else { return Ok(()) };
    if by.starts_with("agent:")
        && let Ok(r) = nasaq_intake::Store::new(root).load_request(request)
        && r.submitter.kind == nasaq_intake::SubmitterKind::Agent
        && r.submitter.id == by
    {
        return Err(EnvError::NotAllowed(format!(
            "{by} submitted {request}; an agent can't decide G3 on its own request"
        )));
    }
    Ok(())
}

/// A G3 decision.
pub struct Decide<'a> {
    pub decision: Decision,
    pub comment: Option<&'a str>,
    /// For `approve_with_edits`: steps to leave out.
    pub remove: Vec<String>,
    pub by: &'a str,
    /// The plan decided on; `None`: the current one.
    pub plan: Option<u32>,
}

/// Recounts a plan's summary and whether it needs a person.
pub fn summarise(p: &mut EnvPlan, auto_approve: bool) {
    let secrets = p
        .summary
        .secrets
        .iter()
        .filter(|c| p.steps.iter().any(|s| s.id == format!("connection:{c}")))
        .cloned()
        .collect();
    p.summary = Summary {
        add: p.steps.iter().filter(|s| s.change == Change::Add).count() as u32,
        fix: p.steps.iter().filter(|s| s.change == Change::Fix).count() as u32,
        check: p.steps.iter().filter(|s| s.change == Change::Check).count() as u32,
        needs_approval: p.steps.iter().filter(|s| s.needs_approval).count() as u32,
        guided: p.steps.iter().filter(|s| !s.can_auto).count() as u32,
        secrets,
    };
    p.needs_gate = p.summary.needs_approval > 0 || !p.blocked.is_empty() || !auto_approve;
}

/// Records a decision on the current plan (an edit first makes a new plan); returns the plan now
/// current.
pub fn decide(root: &Path, d: Decide<'_>, auto_approve: bool, log: &dyn Fn(NewEvent)) -> Result<EnvPlan, EnvError> {
    let store = EnvStore::new(root);
    let plan = store.current()?.ok_or(EnvError::NoPlan)?;
    if let Some(given) = d.plan
        && given != plan.id
    {
        return Err(EnvError::Conflict { given, current: plan.id });
    }
    check_submitter(root, &plan, d.by)?;
    let comment = d.comment.unwrap_or("").trim();
    match d.decision {
        Decision::Approve => {
            if !plan.blocked.is_empty() {
                return Err(EnvError::NotAllowed(format!(
                    "the plan is blocked: {}; choose one of its options instead",
                    plan.blocked.join("; ")
                )));
            }
            record(root, &plan, Decision::Approve, d.by, comment, log)?;
            Ok(plan)
        }
        Decision::ApproveWithEdits => {
            if d.remove.is_empty() {
                return Err(EnvError::Input("approve_with_edits needs `edits.remove`: the steps to leave out".into()));
            }
            for id in &d.remove {
                if REQUIRED.contains(&id.as_str()) {
                    return Err(EnvError::NotAllowed(format!("the step `{id}` can't be left out")));
                }
                if plan.step(id).is_none() {
                    return Err(EnvError::Input(format!("the plan has no step `{id}`")));
                }
            }
            let mut next = plan.clone();
            next.steps.retain(|s| !d.remove.contains(&s.id));
            let services: Vec<String> =
                d.remove.iter().filter_map(|id| id.strip_prefix("service:").map(|n| format!("service {n} "))).collect();
            next.blocked.retain(|b| !services.iter().any(|s| b.contains(s.as_str())));
            if next.blocked.is_empty() {
                next.options.clear();
            }
            next.unchanged.extend(d.remove.iter().map(|id| format!("{id} left out at G3")));
            summarise(&mut next, auto_approve);
            if !next.blocked.is_empty() {
                return Err(EnvError::NotAllowed(format!("still blocked: {}", next.blocked.join("; "))));
            }
            next.cause = Cause {
                kind: CauseKind::GateEdit,
                by: d.by.into(),
                summary: format!("Left out {}", d.remove.join(", ")),
            };
            next.created_unix = 0;
            let saved = store.save_plan(next)?;
            log(plan_event(&saved));
            record(root, &saved, Decision::ApproveWithEdits, d.by, comment, log)?;
            Ok(saved)
        }
        Decision::SendBack => {
            if comment.is_empty() {
                return Err(EnvError::Input(
                    "send_back needs a comment: what should change in the requirements".into(),
                ));
            }
            record(root, &plan, Decision::SendBack, d.by, comment, log)?;
            Ok(plan)
        }
        Decision::Cancel => {
            record(root, &plan, Decision::Cancel, d.by, comment, log)?;
            Ok(plan)
        }
    }
}

/// The `env.plan_created` event for a saved plan.
pub fn plan_event(p: &EnvPlan) -> NewEvent {
    NewEvent::new("env.plan_created").payload(json!({
        "plan": p.id, "parent": p.parent, "request": p.request, "steps": p.steps.iter().map(|s| &s.id).collect::<Vec<_>>(),
        "needs_gate": p.needs_gate, "cause": p.cause,
    }))
}
