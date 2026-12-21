//! The project's history for the canvas (Canvas C7, pipeline.md §12.1): a timeline across
//! requests, plan revisions, gate decisions, MIMAR+ revisions, environment plans, readiness
//! reports and flows, read from the files (the truth for what the project is); what was current
//! at any moment (the time scrubber); a compare of any two revisions; and the facets the canvas
//! filters by.

use std::collections::BTreeMap;
use std::path::Path;

use nasaq_assign::AssignStore;
use nasaq_mimar::{PlanStore, RevState};
use nasaq_muassis::EnvStore;
use serde::Serialize;
use serde_json::{Value, json};

use crate::ExistingError;

/// Why a revision exists.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CauseView {
    pub kind: String,
    pub by: String,
    pub summary: String,
}

/// One item of the timeline.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Item {
    pub at: u64,
    /// `request`, `plan`, `gate`, `assign`, `env`, `readiness` or `flow`.
    pub kind: String,
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rev: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan_rev: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gate: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decision: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cause: Option<CauseView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ms: Option<u64>,
    pub summary: String,
}

impl Item {
    fn new(at: u64, kind: &str, id: String, summary: String) -> Self {
        Self {
            at,
            kind: kind.into(),
            id,
            rev: None,
            parent: None,
            plan_rev: None,
            request: None,
            state: None,
            gate: None,
            decision: None,
            by: None,
            cause: None,
            outcome: None,
            ms: None,
            summary,
        }
    }
}

/// The timeline's filters.
#[derive(Debug, Clone, Default)]
pub struct Filter {
    /// Empty: every kind.
    pub kinds: Vec<String>,
    pub request: Option<String>,
    pub since: Option<u64>,
    pub until: Option<u64>,
}

/// The timeline, oldest first, and its first and last moments.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Timeline {
    pub items: Vec<Item>,
    pub first: Option<u64>,
    pub last: Option<u64>,
}

const ORDER: [&str; 7] = ["request", "plan", "gate", "assign", "env", "readiness", "flow"];

fn plan_summary(before: Option<&nasaq_mimar::Plan>, p: &nasaq_mimar::Plan) -> String {
    match before {
        None => format!("{} nodes, {} bricks", p.walk().len(), p.bricks().len()),
        Some(b) => {
            let d = nasaq_mimar::diff(b, p);
            let mut parts = Vec::new();
            for (n, label) in [
                (d.added.len(), "added"),
                (d.changed.len(), "changed"),
                (d.moved.len(), "moved"),
                (d.superseded.len(), "superseded"),
            ] {
                if n > 0 {
                    parts.push(format!("{n} {label}"));
                }
            }
            if parts.is_empty() { "no node changes".into() } else { parts.join(", ") }
        }
    }
}

/// Every item, oldest first.
pub fn timeline(root: &Path, f: &Filter) -> Result<Timeline, ExistingError> {
    let mut items = Vec::new();
    let intake = nasaq_intake::Store::new(root);
    for r in intake.requests().unwrap_or_default() {
        let mut i =
            Item::new(r.created_unix, "request", format!("request:{}", r.id), r.text.chars().take(160).collect());
        i.request = Some(r.id.clone());
        i.by = Some(r.submitter.id.clone());
        items.push(i);
        for run in crate::flow::load(root, &r.id).unwrap_or_default() {
            let mut i = Item::new(run.started_unix, "flow", format!("flow:{}", run.id), format!("{} lane", run.lane));
            i.request = Some(r.id.clone());
            i.outcome = Some(run.outcome.clone());
            i.ms = Some(run.ms);
            items.push(i);
        }
    }
    let plans = PlanStore::new(root);
    let revs = plans.revisions()?;
    for p in &revs {
        let m = &p.meta;
        let before = m.parent_rev.and_then(|r| revs.iter().find(|x| x.meta.rev == r));
        let mut i = Item::new(m.created_unix, "plan", format!("plan:{}", m.rev), plan_summary(before, p));
        i.rev = Some(m.rev);
        i.parent = m.parent_rev;
        i.request = Some(m.request.clone());
        i.state = Some(m.state.name().into());
        i.cause = Some(CauseView {
            kind: serde_json::to_value(m.cause.kind)
                .ok()
                .and_then(|v| v.as_str().map(String::from))
                .unwrap_or_default(),
            by: m.cause.by.clone(),
            summary: m.cause.summary.clone(),
        });
        items.push(i);
    }
    for g in plans.gates()?.items {
        let mut i = Item::new(g.unix, "gate", format!("gate:{}:{}", g.gate, g.rev), g.comment.clone());
        i.gate = Some(g.gate.clone());
        i.rev = Some(g.rev);
        i.request = Some(g.request.clone()).filter(|r| r != "env");
        i.decision = Some(g.decision.name().into());
        i.by = Some(g.by.clone());
        items.push(i);
    }
    for a in AssignStore::new(root).revisions()? {
        let m = &a.meta;
        let mut i = Item::new(
            m.created_unix,
            "assign",
            format!("assign:{}", m.rev),
            format!("${:.2}, {} bricks", a.budget.estimated_usd, a.assignments.len()),
        );
        i.rev = Some(m.rev);
        i.parent = m.parent_rev;
        i.plan_rev = Some(m.plan_rev);
        i.request = Some(m.request.clone());
        i.state = serde_json::to_value(m.state).ok().and_then(|v| v.as_str().map(String::from));
        i.cause = Some(CauseView {
            kind: serde_json::to_value(m.cause.kind)
                .ok()
                .and_then(|v| v.as_str().map(String::from))
                .unwrap_or_default(),
            by: m.cause.by.clone(),
            summary: m.cause.summary.clone(),
        });
        items.push(i);
    }
    let env = EnvStore::new(root);
    for id in env.plan_ids()? {
        let Ok(p) = env.plan(id) else { continue };
        let mut i = Item::new(p.created_unix, "env", format!("env:{id}"), p.cause.summary.clone());
        i.rev = Some(id);
        i.parent = p.parent;
        i.plan_rev = p.plan_rev;
        i.request = p.request.clone();
        i.cause = Some(CauseView {
            kind: serde_json::to_value(p.cause.kind)
                .ok()
                .and_then(|v| v.as_str().map(String::from))
                .unwrap_or_default(),
            by: p.cause.by.clone(),
            summary: p.cause.summary.clone(),
        });
        items.push(i);
    }
    for n in env.report_numbers()? {
        let Ok(Some(r)) = env.report(Some(n)) else { continue };
        let mut i = Item::new(
            r.created_unix,
            "readiness",
            format!("readiness:{n}"),
            if r.ready { "ready" } else { "not ready" }.into(),
        );
        i.rev = Some(n);
        i.plan_rev = Some(r.plan);
        i.request = r.request.clone();
        items.push(i);
    }
    let rank = |k: &str| ORDER.iter().position(|o| *o == k).unwrap_or(ORDER.len());
    items.retain(|i| {
        (f.kinds.is_empty() || f.kinds.contains(&i.kind))
            && f.request.as_ref().is_none_or(|r| i.request.as_deref() == Some(r.as_str()))
            && f.since.is_none_or(|s| i.at >= s)
            && f.until.is_none_or(|u| i.at <= u)
    });
    items.sort_by(|a, b| a.at.cmp(&b.at).then(rank(&a.kind).cmp(&rank(&b.kind))).then(a.rev.cmp(&b.rev)));
    Ok(Timeline { first: items.first().map(|i| i.at), last: items.last().map(|i| i.at), items })
}

/// What was current at `at` (unix seconds): the newest revision of each kind, the newest valid
/// plan, and the last decision at each gate.
pub fn at(root: &Path, at: u64) -> Result<Value, ExistingError> {
    let revs = PlanStore::new(root).revisions()?;
    let upto: Vec<&nasaq_mimar::Plan> = revs.iter().filter(|p| p.meta.created_unix <= at).collect();
    let plan_rev = upto.iter().map(|p| p.meta.rev).max();
    let live = upto.iter().filter(|p| p.meta.state == RevState::Valid).map(|p| p.meta.rev).max();
    let assign =
        AssignStore::new(root).revisions()?.into_iter().filter(|a| a.meta.created_unix <= at).map(|a| a.meta.rev).max();
    let env = EnvStore::new(root);
    let env_plan = env
        .plan_ids()?
        .into_iter()
        .filter_map(|id| env.plan(id).ok())
        .filter(|p| p.created_unix <= at)
        .map(|p| p.id)
        .max();
    let readiness = env
        .report_numbers()?
        .into_iter()
        .filter_map(|n| env.report(Some(n)).ok().flatten())
        .filter(|r| r.created_unix <= at)
        .map(|r| r.n)
        .max();
    let mut gates = serde_json::Map::new();
    let entries = PlanStore::new(root).gates()?.items;
    for g in ["G1", "G2", "G3"] {
        let last = entries.iter().filter(|e| e.gate == g && e.unix <= at).max_by_key(|e| e.unix);
        gates.insert(
            g.into(),
            last.map(|e| json!({ "rev": e.rev, "decision": e.decision.name(), "by": e.by, "request": e.request }))
                .unwrap_or(Value::Null),
        );
    }
    Ok(json!({
        "at": at, "plan_rev": plan_rev, "live_plan_rev": live, "assign_rev": assign, "env_plan": env_plan,
        "readiness": readiness, "gates": gates,
    }))
}

/// The difference between any two revisions of `kind` (`plan`, `assign` or `env`).
pub fn compare(root: &Path, kind: &str, from: u32, to: u32) -> Result<Value, ExistingError> {
    let v = match kind {
        "plan" => {
            let s = PlanStore::new(root);
            serde_json::to_value(nasaq_mimar::diff(&s.revision(from)?, &s.revision(to)?))
        }
        "assign" => {
            let s = AssignStore::new(root);
            serde_json::to_value(nasaq_assign::diff::diff(&s.revision(from)?, &s.revision(to)?))
        }
        "env" => {
            let s = EnvStore::new(root);
            return Ok(env_diff(&s.plan(from)?, &s.plan(to)?));
        }
        other => return Err(ExistingError::Input(format!("kind must be plan, assign or env, not `{other}`"))),
    };
    v.map_err(|e| ExistingError::Parse(e.to_string()))
}

/// Steps added, removed and changed (field by field) between two environment plans.
pub fn env_diff(a: &nasaq_muassis::EnvPlan, b: &nasaq_muassis::EnvPlan) -> Value {
    let ids = |p: &nasaq_muassis::EnvPlan| p.steps.iter().map(|s| s.id.clone()).collect::<Vec<_>>();
    let (ia, ib) = (ids(a), ids(b));
    let added: Vec<&String> = ib.iter().filter(|i| !ia.contains(i)).collect();
    let removed: Vec<&String> = ia.iter().filter(|i| !ib.contains(i)).collect();
    let mut changed = Vec::new();
    for s in &b.steps {
        let Some(o) = a.step(&s.id) else { continue };
        let (x, y) = (serde_json::to_value(o).unwrap_or_default(), serde_json::to_value(s).unwrap_or_default());
        let mut fields = Vec::new();
        if let (Some(x), Some(y)) = (x.as_object(), y.as_object()) {
            for (k, v) in y {
                if x.get(k) != Some(v) {
                    fields.push(json!({ "field": k, "from": x.get(k), "to": v }));
                }
            }
        }
        if !fields.is_empty() {
            changed.push(json!({ "step": s.id, "fields": fields }));
        }
    }
    let isolation = (a.isolation != b.isolation).then(|| json!({ "from": a.isolation, "to": b.isolation }));
    json!({ "from": a.id, "to": b.id, "added": added, "removed": removed, "changed": changed, "isolation": isolation })
}

/// The facets of plan revision `rev` (default: the live plan): counts of bricks by status,
/// pillar, risk, wave, route, model and role, and one item per brick to filter.
pub fn facets(root: &Path, rev: Option<u32>) -> Result<Value, ExistingError> {
    let s = PlanStore::new(root);
    let plan = match rev {
        Some(r) => s.revision(r)?,
        None => s.live()?.ok_or(nasaq_mimar::MimarError::NoPlan)?,
    };
    let assigns = AssignStore::new(root).revisions()?;
    let plus = assigns
        .iter()
        .rev()
        .find(|a| a.meta.plan_rev == plan.meta.rev)
        .or_else(|| assigns.iter().rev().find(|a| a.meta.plan_rev <= plan.meta.rev));
    let mut wave_of: BTreeMap<&str, &str> = BTreeMap::new();
    if let Some(p) = plus {
        for w in &p.waves {
            for b in &w.bricks {
                wave_of.insert(b.as_str(), w.id.as_str());
            }
        }
    }
    let mut counts: BTreeMap<&str, BTreeMap<String, u32>> = BTreeMap::new();
    let mut items = Vec::new();
    for b in plan.bricks() {
        let a = plus.and_then(|p| p.assignments.get(&b.id));
        let pillar = b.id.split('.').next().unwrap_or_default().to_string();
        let feature = b.id.split('.').take(2).collect::<Vec<_>>().join(".");
        let risk = b.risk.map(|r| r.name().to_string()).unwrap_or_else(|| "none".into());
        let wave = wave_of.get(b.id.as_str()).map(|w| w.to_string()).unwrap_or_else(|| "none".into());
        let route = a
            .and_then(|a| a.model.route.clone())
            .map(|r| r.trim_start_matches("route:").to_string())
            .unwrap_or_else(|| "none".into());
        let model = a.and_then(|a| a.model.resolved.clone()).unwrap_or_else(|| "none".into());
        let role = a.map(|a| a.agent.clone()).unwrap_or_else(|| "none".into());
        for (k, v) in [
            ("status", b.status.name().to_string()),
            ("pillar", pillar.clone()),
            ("risk", risk.clone()),
            ("wave", wave.clone()),
            ("route", route.clone()),
            ("model", model.clone()),
            ("role", role.clone()),
        ] {
            *counts.entry(k).or_default().entry(v).or_default() += 1;
        }
        items.push(json!({
            "code": b.id, "title": b.title, "pillar": pillar, "feature": feature, "status": b.status.name(),
            "risk": risk, "wave": wave, "route": route, "model": model, "role": role,
        }));
    }
    Ok(json!({ "rev": plan.meta.rev, "assign_rev": plus.map(|p| p.meta.rev), "facets": counts, "items": items }))
}
