//! Gate G2, the assignment and budget (pipeline.md §4.4): approve, approve with edits, send back to
//! the planner with a comment, or cancel. Policy approves on its own only when the cost has a cap,
//! every brick has a price within it, and nothing is unassignable, stale or waiting to be
//! connected; and, for a request in the hotfix fast lane, when what it adds is priced and costs at
//! most `[fast_lane] max_usd` (pipeline.md §9.2). The view carries the delta against the last
//! revision G2 approved: added cost, new and changed bricks, new requirements (§9.4). An agent can
//! never decide G2 on a request it submitted (NASAQ.md §8).

use std::path::Path;

use nasaq_domain::NewEvent;
use nasaq_intake::{Store as Intake, SubmitterKind};
use nasaq_mimar::{Decision, GateEntry, PlanStore};
use serde::Serialize;
use serde_json::json;

use std::collections::{BTreeMap, BTreeSet};

use crate::model::{CapSource, MimarPlus, Requirements, State};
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
    /// What this revision adds to the last one G2 approved.
    pub delta: Option<Delta>,
}

/// Bricks of a delta assignment.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct DeltaBricks {
    /// Not in the approved revision.
    pub new: Vec<String>,
    /// The brick itself changed in the plan.
    pub changed: Vec<String>,
    /// The brick is the same; its assignment (model, agent…) isn't.
    pub reassigned: Vec<String>,
    pub kept: u32,
}

/// Requirements the approved revision didn't have.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct NewRequirements {
    pub runtimes: BTreeMap<String, String>,
    pub system_tools: Vec<String>,
    pub hiraf: Vec<String>,
    pub connections: Vec<String>,
    pub to_connect: Vec<String>,
    pub mcp_servers: Vec<String>,
    pub services: Vec<String>,
    pub ports: Vec<u16>,
}

impl NewRequirements {
    /// True when nothing is new.
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }
}

/// Whether policy may approve in the fast lane, one line per check.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FastLane {
    pub eligible: bool,
    pub why: Vec<String>,
}

/// A MIMAR+ revision against the last one G2 approved.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Delta {
    pub from: u32,
    pub added_usd: f64,
    pub estimated_usd: f64,
    pub bricks: DeltaBricks,
    pub new_requirements: NewRequirements,
    pub fast_lane: FastLane,
}

fn new_in<T: Ord + Clone>(now: &[T], before: &[T]) -> Vec<T> {
    let b: BTreeSet<&T> = before.iter().collect();
    now.iter().filter(|x| !b.contains(x)).cloned().collect()
}

/// What `now` requires that `before` didn't.
pub fn new_requirements(now: &Requirements, before: &Requirements) -> NewRequirements {
    NewRequirements {
        runtimes: now
            .runtimes
            .iter()
            .filter(|(k, v)| before.runtimes.get(*k) != Some(*v))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        system_tools: new_in(&now.system_tools, &before.system_tools),
        hiraf: new_in(&now.hiraf, &before.hiraf),
        connections: new_in(&now.connections, &before.connections),
        to_connect: new_in(&now.to_connect, &before.to_connect),
        mcp_servers: new_in(&now.mcp_servers, &before.mcp_servers),
        services: new_in(&now.services, &before.services),
        ports: new_in(&now.ports, &before.ports),
    }
}

/// The newest MIMAR+ revision before `plus` that G2 approved.
fn approved_base(root: &Path, plus: &MimarPlus) -> Result<Option<MimarPlus>, AssignError> {
    let approved = PlanStore::new(root)
        .gates()?
        .items
        .into_iter()
        .filter(|e| e.gate == "G2" && e.rev < plus.meta.rev)
        .filter(|e| matches!(e.decision, Decision::Approve | Decision::ApproveWithEdits))
        .map(|e| e.rev)
        .max();
    match approved {
        Some(r) => Ok(AssignStore::new(root).revision(r).ok()),
        None => Ok(None),
    }
}

/// `plus` against the last revision G2 approved, or `None` when none was.
pub fn delta(root: &Path, plus: &MimarPlus) -> Result<Option<Delta>, AssignError> {
    let Some(base) = approved_base(root, plus)? else { return Ok(None) };
    let mut bricks = DeltaBricks::default();
    let strip = |a: &crate::model::Assignment| {
        let mut v = serde_json::to_value(a).unwrap_or_default();
        if let Some(o) = v.as_object_mut() {
            o.remove("stale");
        }
        v
    };
    for (code, a) in &plus.assignments {
        match base.assignments.get(code) {
            None => bricks.new.push(code.clone()),
            Some(b) if b.fingerprint != a.fingerprint => bricks.changed.push(code.clone()),
            Some(b) if strip(b) != strip(a) => bricks.reassigned.push(code.clone()),
            Some(_) => bricks.kept += 1,
        }
    }
    for v in [&mut bricks.new, &mut bricks.changed, &mut bricks.reassigned] {
        v.sort_by_key(|c| crate::model::code_key(c));
    }
    let added_usd = ((plus.budget.estimated_usd - base.budget.estimated_usd) * 10_000.0).round() / 10_000.0;
    let new_requirements = new_requirements(&plus.requirements, &base.requirements);
    let fast_lane = fast_lane(root, plus, &bricks, added_usd);
    Ok(Some(Delta {
        from: base.meta.rev,
        added_usd,
        estimated_usd: plus.budget.estimated_usd,
        bricks,
        new_requirements,
        fast_lane,
    }))
}

/// Whether policy approves `plus` in the hotfix fast lane: the request's lane is `fast`,
/// `[fast_lane] enabled`, the revision is ready with nothing unassignable or waiting to be
/// connected, every new or changed brick has a price, and the added cost is at most
/// `[fast_lane] max_usd` (and within the cap when there is one).
fn fast_lane(root: &Path, plus: &MimarPlus, bricks: &DeltaBricks, added_usd: f64) -> FastLane {
    let mut why = Vec::new();
    let mut ok = true;
    let mut check = |pass: bool, line: String| {
        ok &= pass;
        why.push(line);
    };
    let request = &plus.meta.request;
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
    check(
        plus.meta.state == State::Ready && plus.unassignable.is_empty(),
        format!("MIMAR+ {}", if plus.meta.state == State::Ready { "ready" } else { "not ready" }),
    );
    check(
        plus.requirements.to_connect.is_empty(),
        if plus.requirements.to_connect.is_empty() {
            "nothing new to connect".into()
        } else {
            format!("to connect: {}", plus.requirements.to_connect.join(", "))
        },
    );
    let unpriced: Vec<&str> = bricks
        .new
        .iter()
        .chain(&bricks.changed)
        .chain(&bricks.reassigned)
        .filter(|c| plus.assignments.get(*c).is_none_or(|a| a.estimate.ai_cost_usd.is_none()))
        .map(String::as_str)
        .collect();
    check(
        unpriced.is_empty(),
        if unpriced.is_empty() {
            "every new brick priced".into()
        } else {
            format!("no price: {}", unpriced.join(", "))
        },
    );
    check(
        added_usd <= settings.max_usd,
        format!(
            "${added_usd:.2} added, {} ${:.2}",
            if added_usd <= settings.max_usd { "within" } else { "over" },
            settings.max_usd
        ),
    );
    let b = &plus.budget;
    let within = b.ai_cost_usd_cap.is_none_or(|c| b.estimated_usd <= c) && b.over_brick_cap.is_empty();
    check(within, if within { "within the cost caps".into() } else { "over a cost cap".into() });
    FastLane { eligible: ok, why }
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
            delta: None,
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
    let delta = delta(root, &plus)?;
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
        delta,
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
    record_lane(root, plus, decision, by, comment, None, log)
}

fn record_lane(
    root: &Path,
    plus: &MimarPlus,
    decision: Decision,
    by: &str,
    comment: &str,
    lane: Option<&str>,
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
    let mut payload = json!({
        "gate": "G2", "request": plus.meta.request, "assign_rev": plus.meta.rev, "plan_rev": plus.meta.plan_rev,
        "decision": decision.name(), "by": by, "comment": comment,
    });
    if let Some(l) = lane {
        payload["lane"] = json!(l);
    }
    log(NewEvent::new("gate.decided").request(plus.meta.request.clone()).payload(payload));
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
    if let Some(d) = delta(root, plus)?
        && d.fast_lane.eligible
    {
        let why = format!("Hotfix fast lane: {}", d.fast_lane.why.join("; "));
        return record_lane(root, plus, Decision::Approve, POLICY, &why, Some("fast"), log);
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
