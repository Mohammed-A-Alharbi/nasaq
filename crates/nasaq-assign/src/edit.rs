//! Edits to the current MIMAR+: a pin, an unpin, a re-assignment, a budget option, an edit at G2.
//! Each one is a pass over the MIMAR+'s own plan revision with the change applied, saved as the
//! next assignment revision; staleness against a newer plan is left to the next assigner run.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use nasaq_domain::NewEvent;
use nasaq_mimar::{Decision, Plan, PlanStore, Status};
use serde::Serialize;
use serde_json::json;

use crate::assign::{self, Job, Outcome};
use crate::diff::{Diff, diff};
use crate::inputs::{Facts, Inputs, Settings};
use crate::model::*;
use crate::{AssignError, AssignStore, Catalog, Environment, Pool, gate, stale};

/// The plan revision and everything else a pass reads.
#[derive(Debug, Clone)]
pub struct Loaded {
    pub plan: Plan,
    pub pool: Pool,
    pub catalog: Catalog,
    pub settings: Settings,
    pub facts: Facts,
}

impl Loaded {
    /// Reads the settings, facts, pool and catalog for `plan` in `root`.
    pub fn new(root: &Path, env: &dyn Environment, plan: Plan) -> Result<Self, AssignError> {
        let request_cap = nasaq_intake::Store::new(root)
            .load_request(&plan.meta.request)
            .ok()
            .and_then(|r| r.preferences.budget)
            .map(|b| b.ai_cost_usd_cap);
        Ok(Self {
            settings: Settings::load_with_default(root, request_cap, env.default_cap()),
            facts: Facts::scan(root),
            pool: env.pool(root).map_err(AssignError::Setup)?,
            catalog: env.catalog(root).map_err(AssignError::Setup)?,
            plan,
        })
    }

    /// As [`Inputs`].
    pub fn inputs(&self) -> Inputs<'_> {
        Inputs {
            plan: &self.plan,
            pool: &self.pool,
            catalog: &self.catalog,
            settings: &self.settings,
            facts: &self.facts,
        }
    }
}

/// One edit.
#[derive(Debug, Clone, Default)]
pub struct Edit {
    pub kind: CauseKind,
    /// `user:<name>`, `agent:<name>`.
    pub by: String,
    pub summary: String,
    pub pins: BTreeMap<String, Option<String>>,
    pub force: BTreeSet<String>,
    pub defer: Option<Vec<String>>,
    pub cap: Option<f64>,
    /// Must be the current revision when given.
    pub base_rev: Option<u32>,
}

/// A loaded edit, checked, ready for a pass.
pub struct Prepared {
    pub loaded: Loaded,
    pub current: MimarPlus,
}

impl Prepared {
    /// The pass for `edit`.
    pub fn job<'a>(&'a self, edit: &Edit) -> Job<'a> {
        let mut job = Job::new(self.loaded.inputs(), Some(&self.current), Some(&self.loaded.plan));
        job.pins = edit.pins.clone();
        job.force = edit.force.clone();
        job.defer = edit.defer.clone();
        job.cap = edit.cap;
        job
    }
}

/// A saved edit.
#[derive(Debug, Clone, Serialize)]
pub struct Edited {
    pub plus: MimarPlus,
    pub diff: Diff,
}

/// Loads the current MIMAR+ and its plan revision, and checks `edit` against them.
pub fn prepare(root: &Path, env: &dyn Environment, edit: &Edit) -> Result<Prepared, AssignError> {
    let current = AssignStore::new(root).current()?.ok_or(AssignError::NothingAssigned)?;
    if let Some(base) = edit.base_rev
        && base != current.meta.rev
    {
        return Err(AssignError::Conflict { base, current: current.meta.rev });
    }
    let plan = PlanStore::new(root).revision(current.meta.plan_rev)?;
    let loaded = Loaded::new(root, env, plan)?;
    for code in edit.pins.keys().chain(&edit.force) {
        let b = loaded
            .plan
            .bricks()
            .into_iter()
            .find(|b| &b.id == code)
            .ok_or_else(|| {
                AssignError::Input(format!("{code} isn't an active brick of plan rev {}", current.meta.plan_rev))
            })?
            .clone();
        if b.status.frozen() {
            return Err(AssignError::NotAllowed(format!(
                "{code} is {}: its assignment is frozen (pipeline.md §9.3)",
                b.status.name()
            )));
        }
    }
    for (code, pin) in &edit.pins {
        if let Some(p) = pin {
            assign::pin_target(&loaded.pool, p, loaded.settings.local_only)
                .map_err(|why| AssignError::NotAllowed(format!("can't pin {code} to {p}: {why}")))?;
        }
    }
    Ok(Prepared { loaded, current })
}

/// The `assign.revision_created` and per-brick events for `saved`.
pub fn events(
    saved: &MimarPlus,
    outcome: &Outcome,
    pins: &BTreeMap<String, Option<String>>,
    by: &str,
) -> Vec<NewEvent> {
    let m = &saved.meta;
    let mut out = vec![NewEvent::new("assign.revision_created").request(m.request.clone()).payload(json!({
        "rev": m.rev, "parent_rev": m.parent_rev, "plan_rev": m.plan_rev, "request": m.request, "state": m.state.name(),
        "cause": m.cause, "estimated_usd": saved.budget.estimated_usd, "assigner": m.assigner,
    }))];
    for (code, pin) in pins {
        let kind = if pin.is_some() { "assign.brick.pinned" } else { "assign.brick.unpinned" };
        out.push(NewEvent::new(kind).payload(json!({ "brick": code, "rev": m.rev, "binding": pin, "by": by })));
    }
    for code in &outcome.fresh {
        let Some(a) = saved.assignments.get(code) else { continue };
        let why = outcome.stale.get(code).cloned().unwrap_or_else(|| vec![m.cause.kind.name().to_string()]);
        out.push(NewEvent::new("assign.brick.assigned").payload(json!({
            "brick": code, "rev": m.rev, "route": a.model.route, "model": a.model.resolved, "score": a.difficulty.score,
            "why": why,
        })));
    }
    if !saved.unassignable.is_empty() {
        out.push(
            NewEvent::new("assign.unassignable")
                .request(m.request.clone())
                .payload(json!({ "rev": m.rev, "items": saved.unassignable })),
        );
    }
    if let Some(sb) = &saved.send_back {
        out.push(
            NewEvent::new("assign.send_back")
                .request(m.request.clone())
                .payload(json!({ "rev": m.rev, "reason": sb.reason })),
        );
    }
    out
}

/// Saves the pass's result with `edit`'s cause and records the events.
pub fn finish(
    root: &Path,
    prepared: &Prepared,
    edit: &Edit,
    outcome: Outcome,
    assigner: AssignerInfo,
    log: &dyn Fn(NewEvent),
) -> Result<Edited, AssignError> {
    let mut plus = outcome.plus.clone();
    plus.meta.cause = Cause { kind: edit.kind, by: edit.by.clone(), summary: edit.summary.clone() };
    plus.meta.assigner = assigner;
    let saved = AssignStore::new(root).save(plus)?;
    for ev in events(&saved, &outcome, &edit.pins, &edit.by) {
        log(ev);
    }
    let d = diff(&prepared.current, &saved);
    Ok(Edited { plus: saved, diff: d })
}

/// Applies `edit` without a model call.
pub fn apply(root: &Path, env: &dyn Environment, edit: &Edit, log: &dyn Fn(NewEvent)) -> Result<Edited, AssignError> {
    let prepared = prepare(root, env, edit)?;
    let outcome = assign::run(&prepared.job(edit));
    let info = AssignerInfo { role: ROLE.into(), ..AssignerInfo::default() };
    finish(root, &prepared, edit, outcome, info, log)
}

/// The edit that pins (`Some`) or unpins (`None`) `brick`.
pub fn pin_edit(brick: &str, binding: Option<&str>, by: &str, base_rev: Option<u32>) -> Edit {
    let (kind, summary) = match binding {
        Some(b) => (CauseKind::Pin, format!("Pinned {brick} to {b}")),
        None => (CauseKind::Unpin, format!("Unpinned {brick}")),
    };
    Edit {
        kind,
        by: by.into(),
        summary,
        pins: BTreeMap::from([(brick.to_string(), binding.map(String::from))]),
        base_rev,
        ..Edit::default()
    }
}

/// The edit that assigns `brick` again.
pub fn reassign_edit(brick: &str, by: &str, base_rev: Option<u32>) -> Edit {
    Edit {
        kind: CauseKind::Reassign,
        by: by.into(),
        summary: format!("Assigned {brick} again"),
        force: BTreeSet::from([brick.to_string()]),
        base_rev,
        ..Edit::default()
    }
}

/// The edit for budget option `id` of `current` (`kind`: `option`, or `gate_edit` at G2).
pub fn option_edit(
    current: &MimarPlus,
    id: &str,
    kind: CauseKind,
    by: &str,
    base_rev: Option<u32>,
) -> Result<Edit, AssignError> {
    let o =
        current.budget.options.iter().find(|o| o.id.eq_ignore_ascii_case(id)).ok_or_else(|| {
            AssignError::Input(format!("no budget option `{id}` in assignment rev {}", current.meta.rev))
        })?;
    let mut e = Edit { kind, by: by.into(), summary: format!("{}: {}", o.id, o.summary), base_rev, ..Edit::default() };
    match o.kind {
        OptionKind::CheaperRoutes => {
            for c in &o.changes {
                if let Some(r) = &c.to.route {
                    e.pins.insert(c.brick.clone(), Some(format!("route:{r}")));
                }
            }
        }
        OptionKind::FewerBricks => {
            let mut d = current.deferred.clone();
            d.extend(o.defer.iter().cloned());
            e.defer = Some(d);
        }
        OptionKind::RaiseCap => e.cap = o.cap_usd,
    }
    Ok(e)
}

/// Stale bricks of the current MIMAR+ against the live plan.
#[derive(Debug, Clone, Serialize)]
pub struct StaleList {
    pub rev: Option<u32>,
    pub plan_rev: Option<u32>,
    pub live_plan_rev: Option<u32>,
    pub items: Vec<StaleItem>,
    pub removed: Vec<String>,
}

/// One stale brick.
#[derive(Debug, Clone, Serialize)]
pub struct StaleItem {
    pub brick: String,
    pub reasons: Vec<String>,
}

/// What is stale now.
pub fn stale_list(root: &Path, env: &dyn Environment) -> Result<StaleList, AssignError> {
    let plans = PlanStore::new(root);
    let live = plans.live()?;
    let current = AssignStore::new(root).current()?;
    let (Some(live), Some(cur)) = (live.as_ref(), current.as_ref()) else {
        return Ok(StaleList {
            rev: current.as_ref().map(|c| c.meta.rev),
            plan_rev: current.as_ref().map(|c| c.meta.plan_rev),
            live_plan_rev: live.as_ref().map(|l| l.meta.rev),
            items: Vec::new(),
            removed: Vec::new(),
        });
    };
    let old = plans.revision(cur.meta.plan_rev).ok();
    let pool = env.pool(root).map_err(AssignError::Setup)?;
    let (map, removed) = stale::detect(live, old.as_ref(), Some(cur), &pool);
    let mut items: Vec<StaleItem> = map.into_iter().map(|(brick, reasons)| StaleItem { brick, reasons }).collect();
    items.sort_by_key(|i| code_key(&i.brick));
    Ok(StaleList {
        rev: Some(cur.meta.rev),
        plan_rev: Some(cur.meta.plan_rev),
        live_plan_rev: Some(live.meta.rev),
        items,
        removed,
    })
}

/// The current MIMAR+ with `stale` set on the assignments the live plan changed under.
pub fn with_stale(mut plus: MimarPlus, list: &StaleList) -> MimarPlus {
    for i in &list.items {
        if let Some(a) = plus.assignments.get_mut(&i.brick) {
            a.stale = true;
        }
    }
    plus
}

/// G2 for the current MIMAR+, with what blocks approval now.
pub fn gate_view(root: &Path, env: &dyn Environment) -> Result<gate::View, AssignError> {
    let Some(cur) = AssignStore::new(root).current()? else { return gate::view(root, Vec::new()) };
    let list = stale_list(root, env)?;
    gate::view(root, gate::blocked(&cur, list.live_plan_rev, list.items.len()))
}

/// Edits at G2: a budget option and pins.
#[derive(Debug, Clone, Default)]
pub struct GateEdits {
    pub option: Option<String>,
    pub pins: BTreeMap<String, Option<String>>,
}

/// A decision at G2.
pub struct Decide<'a> {
    pub decision: Decision,
    pub comment: Option<&'a str>,
    pub edits: Option<GateEdits>,
    /// `user:<name>` or `agent:<name>`.
    pub by: &'a str,
}

/// Records a decision at G2; `approve_with_edits` saves the edits as a new revision first.
pub fn decide(
    root: &Path,
    env: &dyn Environment,
    d: Decide<'_>,
    log: &dyn Fn(NewEvent),
) -> Result<gate::View, AssignError> {
    let store = AssignStore::new(root);
    let current = store.current()?.ok_or(AssignError::NothingAssigned)?;
    gate::check_submitter(root, &current.meta.request, d.by)?;
    let comment = d.comment.map(str::trim).unwrap_or_default().to_string();
    let before = gate_view(root, env)?;
    if before.status == gate::Status::Cancelled {
        return Err(AssignError::Input(format!("{} was cancelled at G2", current.meta.request)));
    }
    let target = match d.decision {
        Decision::SendBack if comment.is_empty() => {
            return Err(AssignError::Input("say what to change: send_back needs a comment".into()));
        }
        Decision::ApproveWithEdits => {
            let edits = d
                .edits
                .ok_or_else(|| AssignError::Input("approve_with_edits needs edits (an option or pins)".into()))?;
            if edits.option.is_none() && edits.pins.is_empty() {
                return Err(AssignError::Input("approve_with_edits needs edits (an option or pins)".into()));
            }
            let mut e = match &edits.option {
                Some(o) => option_edit(&current, o, CauseKind::GateEdit, d.by, Some(current.meta.rev))?,
                None => Edit {
                    kind: CauseKind::GateEdit,
                    by: d.by.into(),
                    base_rev: Some(current.meta.rev),
                    ..Edit::default()
                },
            };
            e.pins.extend(edits.pins);
            if e.summary.is_empty() {
                e.summary = "Edited at G2".into();
            }
            let saved = apply(root, env, &e, log)?.plus;
            let list = stale_list(root, env)?;
            let blocked = gate::blocked(&saved, list.live_plan_rev, list.items.len());
            if !blocked.is_empty() {
                return Err(AssignError::Input(format!(
                    "saved as rev {}, but it can't be approved: {}",
                    saved.meta.rev,
                    blocked.join("; ")
                )));
            }
            saved
        }
        Decision::Approve if !before.blocked.is_empty() => {
            return Err(AssignError::Input(format!("G2 can't be approved: {}", before.blocked.join("; "))));
        }
        _ => current,
    };
    gate::record(root, &target, d.decision, d.by, &comment, log)?;
    gate_view(root, env)
}

/// Whether `code` is a brick of `plan` that a person may still change.
pub fn editable(plan: &Plan, code: &str) -> bool {
    plan.bricks().iter().any(|b| b.id == code && b.status != Status::Done)
}
