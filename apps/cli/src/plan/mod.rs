//! Al-Mukhattit in the app (pipeline.md §6): the planner stage calling the `mukhattit` role
//! through the role bindings, the `nasaq plan` commands, and the engine protocol's planning
//! commands. Both front ends build their replies with the functions here.

pub mod api;
pub mod cli;

use std::path::Path;
use std::sync::Arc;

use anyhow::{Result, anyhow};
use futures_util::future::BoxFuture;
use nasaq_domain::{NewEvent, Value};
use nasaq_mimar::modes::{self, Mode};
use nasaq_mimar::{Plan, PlanStore, Report, render};
use nasaq_planner::{Answer, Call, Model, Mukhattit};
use nasaq_roles::Binding;
use serde_json::json;

/// The planner role, run with its binding: the mode's route is the default, so a role bound to
/// a model (request, project or global) still wins.
pub struct RoleModel {
    http: reqwest::Client,
}

impl RoleModel {
    /// The model over `http`.
    pub fn new(http: &reqwest::Client) -> Self {
        Self { http: http.clone() }
    }
}

impl Model for RoleModel {
    fn call<'a>(&'a self, root: &'a Path, call: &'a Call) -> BoxFuture<'a, std::result::Result<Answer, String>> {
        Box::pin(async move {
            let base = nasaq_roles::get("mukhattit").map_err(|e| e.to_string())?;
            let mut def = base.for_step(&call.step).map_err(|e| e.to_string())?;
            def.budgets.max_tokens = call.max_tokens;
            if let Ok(route) = Binding::parse(&call.route)
                && route != def.model.default
            {
                let old = std::mem::replace(&mut def.model.default, route);
                def.model.fallback.insert(0, old);
            }
            let extra = json!({ "step": call.step, "purpose": call.purpose });
            let out = crate::roles::run_def(&self.http, root, def, &call.input, None, extra, |_| {})
                .await
                .map_err(|e| format!("{e:#}"))?;
            let run = out.run.map_err(|e| e.to_string())?;
            Ok(Answer {
                output: run.output,
                model: format!("{}:{}", out.resolved.provider, out.resolved.model),
                input_tokens: run.usage.input_tokens,
                output_tokens: run.usage.output_tokens,
                cost_usd: out.cost_usd,
            })
        })
    }
}

/// The planner stage for this app.
pub fn stage(http: &reqwest::Client) -> Mukhattit {
    Mukhattit::new(Arc::new(RoleModel::new(http)))
}

/// Records events in `root`'s log (a failed write is reported by the next append).
pub fn recorder(root: &Path) -> impl Fn(NewEvent) + use<> {
    let log = crate::store::events(root).ok();
    move |ev| {
        if let Some(l) = &log {
            let _ = l.append(ev);
        }
    }
}

/// The mode a plan was made in, if it's still defined.
pub fn mode_of(root: &Path, plan: &Plan) -> Option<Mode> {
    let all = modes::load(root).ok()?;
    modes::find(&all, &plan.meta.mode).cloned()
}

/// The revision `rev`, or the live one, or the newest draft when nothing is live.
pub fn pick(store: &PlanStore, rev: Option<u32>) -> Result<Option<Plan>> {
    Ok(match rev {
        Some(r) => Some(store.revision(r)?),
        None => match store.live()? {
            Some(p) => Some(p),
            None => store.latest()?,
        },
    })
}

/// A report as the protocol sends it.
pub fn validation(r: &Report) -> Value {
    serde_json::to_value(r).unwrap_or(Value::Null)
}

/// The `plan` message for revision `rev` (default: live, else newest), with `format`
/// (`json`, `markdown`, `tree`).
pub fn plan_message(root: &Path, rev: Option<u32>, format: Option<&str>) -> Result<Value> {
    let store = PlanStore::new(root);
    let live_rev = store.live()?.map(|p| p.meta.rev);
    let Some(plan) = pick(&store, rev)? else {
        return Ok(json!({
            "type": "plan", "rev": null, "live_rev": null, "state": null, "request": null, "gate": "none",
            "plan": null, "validation": null,
        }));
    };
    let report = store.report(&plan, mode_of(root, &plan).as_ref())?;
    let gate = nasaq_planner::gate::view(root, &plan.meta.request)?;
    let mut v = json!({
        "type": "plan", "rev": plan.meta.rev, "live_rev": live_rev, "state": plan.meta.state.name(),
        "request": plan.meta.request, "gate": gate.status.name(), "plan": render::json(&plan),
        "validation": validation(&report),
    });
    match format.unwrap_or("json") {
        "json" => {}
        "markdown" => v["markdown"] = json!(render::markdown(&plan, Some(&report))),
        "tree" => v["tree"] = json!(render::tree(&plan)),
        other => return Err(anyhow!("format must be json, markdown or tree, not `{other}`")),
    }
    Ok(v)
}

/// The `plan_gate` message for `request` (default: the live plan's).
pub fn gate_message(root: &Path, request: Option<&str>) -> Result<Value> {
    let request = match request {
        Some(r) => nasaq_intake::store::normalize_request_id(r),
        None => nasaq_planner::gate::default_request(root)?,
    };
    let v = nasaq_planner::gate::view(root, &request)?;
    let mut out = serde_json::to_value(&v)?;
    out["type"] = json!("plan_gate");
    Ok(out)
}

/// The `plan_revisions` message.
pub fn revisions_message(root: &Path) -> Result<Value> {
    let store = PlanStore::new(root);
    let live = store.live()?.map(|p| p.meta.rev);
    let items: Vec<Value> = store
        .revisions()?
        .iter()
        .rev()
        .map(|p| {
            json!({
                "rev": p.meta.rev, "parent_rev": p.meta.parent_rev, "request": p.meta.request,
                "state": p.meta.state.name(), "errors": p.meta.validator.errors, "warnings": p.meta.validator.warnings,
                "cause": p.meta.cause, "created_unix": p.meta.created_unix, "live": Some(p.meta.rev) == live,
            })
        })
        .collect();
    Ok(json!({ "type": "plan_revisions", "live_rev": live, "items": items }))
}

/// The `plan_diff` message between two revisions.
pub fn diff_message(root: &Path, from: u32, to: u32) -> Result<Value> {
    let store = PlanStore::new(root);
    let d = nasaq_mimar::diff(&store.revision(from)?, &store.revision(to)?);
    let mut v = serde_json::to_value(&d)?;
    v["type"] = json!("plan_diff");
    Ok(v)
}

/// The `planning_modes` message.
pub fn modes_message(root: &Path) -> Result<Value> {
    let items: Vec<Value> = modes::load(root)?
        .iter()
        .map(|m| {
            json!({
                "id": m.id, "display": m.display, "questions": m.questions, "critic": m.critic, "depth": m.depth,
                "bricks": m.bricks, "pillars": m.pillars, "rolling_wave": m.rolling_wave, "route": m.route,
                "max_tokens": m.max_tokens, "fix_rounds": m.fix_rounds, "source": m.source,
            })
        })
        .collect();
    Ok(json!({ "type": "planning_modes", "items": items }))
}

/// The `plan_questions` message for `request`'s open questions.
pub fn questions_message(root: &Path, request: &str) -> Result<Option<Value>> {
    let Some(q) = nasaq_planner::questions::load(root, request)? else { return Ok(None) };
    let limit = modes::load(root).ok().and_then(|all| modes::find(&all, &q.mode).map(|m| m.questions)).unwrap_or(0);
    Ok(Some(json!({
        "type": "plan_questions", "request": q.request, "mode": q.mode, "limit": limit, "questions": q.items,
    })))
}

/// The `plan_edited` message for a revision a patch made.
pub fn edited_message(saved: &nasaq_mimar::Saved, live_rev: Option<u32>, diff: &nasaq_mimar::Diff) -> Value {
    json!({
        "type": "plan_edited", "rev": saved.plan.meta.rev, "state": saved.plan.meta.state.name(),
        "live_rev": live_rev, "validation": validation(&saved.report), "diff": diff,
    })
}
