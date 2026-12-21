//! Al-Muwazzi in the app (pipeline.md §7): the assigner stage with the model pool built from the
//! user's keys and `[pool]`/`[routes]`, the Hiraf catalog from the installed Hiraf, the `muwazzi`
//! role through its binding, the `nasaq assign` commands, and the engine protocol's assignment
//! commands. Both front ends build their replies with the functions here.

pub mod api;
pub mod cli;

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use anyhow::{Result, anyhow};
use futures_util::future::BoxFuture;
use nasaq_assign::edit::{self, StaleList};
use nasaq_assign::inputs::{CapabilityInfo, ConnectionInfo, HirfaInfo, MethodInfo, Price};
use nasaq_assign::{AssignStore, Catalog, Environment, MimarPlus, Muwazzi, Pool, PoolModel, ReviewAnswer, Reviewer};
use nasaq_domain::Value;
use nasaq_mimar::PlanStore;
use nasaq_roles::{Binding, Bindings};
use serde_json::json;

use crate::capabilities::{is_local, model_caps, models_of};
use crate::config::Config;

/// The pool and catalog for a project, read from the user's config and the installed Hiraf.
pub struct AppEnv;

/// The models bricks may get in `root`: every model of every connected provider that `[pool]`
/// allows, plus the models `[routes]` name.
pub fn pool(cfg: &Config, root: &Path) -> Result<Pool> {
    let layers = crate::roles::layers(cfg, root, Bindings::default())?;
    let allow = layers.pool();
    let mut models: Vec<PoolModel> = Vec::new();
    let mut seen = BTreeSet::new();
    let mut add = |p: &crate::config::ProviderConnection, m: &str, models: &mut Vec<PoolModel>| {
        if m.contains('*') || !allow.allows(&p.name, m) {
            return;
        }
        let id = format!("{}:{m}", p.name);
        if !seen.insert(id.clone()) {
            return;
        }
        let cache = nasaq_providers::ModelCache::path_for(&p.name)
            .ok()
            .and_then(|path| nasaq_providers::ModelCache::load(&path));
        let info = crate::pricing::lookup(&cfg.prices, p, m, cache.as_ref().and_then(|c| c.get(m)));
        models.push(PoolModel {
            id,
            local: is_local(p),
            capabilities: model_caps(cfg, p, m),
            context_tokens: info.context_tokens,
            price: info.price.map(|x| Price { input: x.input, output: x.output, cached_input: x.cached_input }),
        });
    };
    for p in &cfg.providers {
        for m in models_of(p) {
            add(p, &m, &mut models);
        }
    }
    let mut routes = std::collections::BTreeMap::new();
    let mut names: BTreeSet<String> = ["fast", "balanced", "smart"].map(String::from).into();
    for b in [&layers.request, &layers.project, &layers.global] {
        names.extend(b.routes.keys().cloned());
    }
    for name in names {
        if let Some(Binding::Model { provider, model }) = layers.route(&name) {
            let p = cfg.find(&provider).or_else(|| cfg.providers.iter().find(|p| p.manifest_id == provider));
            if let Some(p) = p {
                add(p, &model, &mut models);
                routes.insert(name, format!("{}:{model}", p.name));
            }
        }
    }
    let default_model = cfg
        .default_provider
        .as_deref()
        .and_then(|n| cfg.find(n))
        .or(cfg.providers.first())
        .and_then(|p| p.default_model.as_ref().map(|m| format!("{}:{m}", p.name)))
        .filter(|id| models.iter().any(|m| &m.id == id));
    Ok(Pool { models, routes, default_model })
}

/// The installed, enabled Hiraf of `root` and the connections set up.
pub fn catalog(cfg: &Config, root: &Path) -> Catalog {
    let cat = nasaq_warsha::Catalog::discover(root);
    let hiraf = cat
        .hiraf
        .iter()
        .filter(|h| h.enabled)
        .map(|h| HirfaInfo {
            id: h.id.clone(),
            version: h.version.clone(),
            name: h.name.clone(),
            description: h.description.clone(),
            skills: cat.skills.iter().filter(|s| s.hirfa == h.id).map(|s| s.name.clone()).collect(),
            capabilities: cat
                .capabilities
                .iter()
                .filter(|c| c.hirfa == h.id)
                .map(|c| CapabilityInfo {
                    id: c.id.clone(),
                    summary: c.summary.clone(),
                    tool: c.tool_name(),
                    methods: c
                        .methods
                        .iter()
                        .map(|m| MethodInfo { kind: m.kind.name().into(), connection: m.connection.clone() })
                        .collect(),
                })
                .collect(),
            connections: cat
                .connections
                .iter()
                .filter(|c| c.hirfa == h.id)
                .map(|c| ConnectionInfo { id: c.id.clone(), mcp: c.mcp.is_some() })
                .collect(),
            runtimes: h.requires.runtimes.clone(),
            tools: h.requires.tools.clone(),
        })
        .collect();
    // Set up means saved; the keychain isn't read here.
    let connected = cfg.connections.keys().cloned().collect();
    Catalog { hiraf, connected }
}

impl Environment for AppEnv {
    fn pool(&self, root: &Path) -> std::result::Result<Pool, String> {
        let cfg = Config::load().map_err(|e| format!("{e:#}"))?;
        pool(&cfg, root).map_err(|e| format!("{e:#}"))
    }

    fn catalog(&self, root: &Path) -> std::result::Result<Catalog, String> {
        let cfg = Config::load().map_err(|e| format!("{e:#}"))?;
        Ok(catalog(&cfg, root))
    }

    fn default_cap(&self) -> Option<f64> {
        Config::load().ok().and_then(|c| c.budget_cap_usd)
    }
}

/// The `muwazzi` role, run with its binding.
pub struct RoleReviewer {
    http: reqwest::Client,
}

impl Reviewer for RoleReviewer {
    fn review<'a>(
        &'a self,
        root: &'a Path,
        input: &'a str,
    ) -> BoxFuture<'a, std::result::Result<ReviewAnswer, String>> {
        Box::pin(async move {
            let def = nasaq_roles::get("muwazzi").map_err(|e| e.to_string())?;
            let out = crate::roles::run_def(&self.http, root, def, input, None, json!({ "stage": "assign" }), |_| {})
                .await
                .map_err(|e| format!("{e:#}"))?;
            let run = out.run.map_err(|e| e.to_string())?;
            Ok(ReviewAnswer {
                output: run.output,
                model: format!("{}:{}", out.resolved.provider, out.resolved.model),
                input_tokens: run.usage.input_tokens,
                output_tokens: run.usage.output_tokens,
                cost_usd: out.cost_usd,
            })
        })
    }
}

/// The reviewer for this app.
pub fn reviewer(http: &reqwest::Client) -> Arc<dyn Reviewer> {
    Arc::new(RoleReviewer { http: http.clone() })
}

/// The assigner stage for this app.
pub fn stage(http: &reqwest::Client) -> Muwazzi {
    Muwazzi::new(Arc::new(AppEnv), Some(reviewer(http)))
}

/// The MIMAR+ revision `rev`, or the current one.
pub fn pick(root: &Path, rev: Option<u32>) -> Result<Option<MimarPlus>> {
    let store = AssignStore::new(root);
    Ok(match rev {
        Some(r) => Some(store.revision(r)?),
        None => store.current()?,
    })
}

fn gate_name(root: &Path) -> String {
    edit::gate_view(root, &AppEnv).map(|v| v.status.name().to_string()).unwrap_or_else(|_| "none".into())
}

/// The `assignment` message for `plus` (a dry run when `dry_run`), with `format`.
pub fn assignment_value(root: &Path, plus: Option<MimarPlus>, dry_run: bool, format: Option<&str>) -> Result<Value> {
    let live = PlanStore::new(root).live()?.map(|p| p.meta.rev);
    let list = edit::stale_list(root, &AppEnv).ok();
    let current = AssignStore::new(root).current()?.map(|c| c.meta.rev);
    let Some(plus) = plus else {
        return Ok(json!({
            "type": "assignment", "rev": null, "plan_rev": null, "live_plan_rev": live, "state": null, "dry_run": dry_run,
            "gate": "none", "stale": [], "mimar_plus": null,
        }));
    };
    // Staleness is against the current revision only.
    let is_current = !dry_run && Some(plus.meta.rev) == current;
    let stale: Vec<String> = match (&list, is_current) {
        (Some(l), true) => l.items.iter().map(|i| i.brick.clone()).collect(),
        _ => Vec::new(),
    };
    let plus = match (&list, is_current) {
        (Some(l), true) => edit::with_stale(plus, l),
        _ => plus,
    };
    let mut v = json!({
        "type": "assignment", "rev": if dry_run { Value::Null } else { json!(plus.meta.rev) },
        "plan_rev": plus.meta.plan_rev, "live_plan_rev": live, "state": plus.meta.state.name(), "dry_run": dry_run,
        "gate": if dry_run { "none".to_string() } else { gate_name(root) }, "stale": stale,
        "mimar_plus": serde_json::to_value(&plus)?,
    });
    match format.unwrap_or("json") {
        "json" => {}
        "markdown" => {
            let plan = PlanStore::new(root).revision(plus.meta.plan_rev).ok();
            v["markdown"] = json!(nasaq_assign::render::markdown(&plus, plan.as_ref()));
        }
        other => return Err(anyhow!("format must be json or markdown, not `{other}`")),
    }
    Ok(v)
}

/// The `assignment` message for revision `rev` (default: the current one).
pub fn assignment_message(root: &Path, rev: Option<u32>, format: Option<&str>) -> Result<Value> {
    assignment_value(root, pick(root, rev)?, false, format)
}

/// The `brick_assignment` message for `brick` in revision `rev` (default: current).
pub fn brick_message(root: &Path, rev: Option<u32>, brick: &str) -> Result<Value> {
    let plus = pick(root, rev)?.ok_or(nasaq_assign::AssignError::NothingAssigned)?;
    let plan = PlanStore::new(root).revision(plus.meta.plan_rev)?;
    let node = plan.find(brick).ok_or_else(|| anyhow!("no brick {brick} in plan rev {}", plus.meta.plan_rev))?;
    let list = if rev.is_none() { edit::stale_list(root, &AppEnv).ok() } else { None };
    let reasons: Vec<String> =
        list.and_then(|l| l.items.into_iter().find(|i| i.brick == brick)).map(|i| i.reasons).unwrap_or_default();
    let mut a = plus.assignments.get(brick).cloned();
    if let Some(x) = a.as_mut() {
        x.stale = !reasons.is_empty();
    }
    Ok(json!({
        "type": "brick_assignment", "rev": plus.meta.rev, "brick": brick, "title": node.title, "status": node.status.name(),
        "wave": plus.wave_of(brick).map(|w| w.id.clone()), "assignment": a, "stale": !reasons.is_empty(), "stale_reasons": reasons,
        "unassignable": plus.unassignable.iter().filter(|u| u.brick == brick).collect::<Vec<_>>(),
    }))
}

/// The `assign_revisions` message.
pub fn revisions_message(root: &Path) -> Result<Value> {
    let store = AssignStore::new(root);
    let current = store.current()?.map(|c| c.meta.rev);
    let items: Vec<Value> = store
        .revisions()?
        .iter()
        .rev()
        .map(|p| {
            json!({
                "rev": p.meta.rev, "parent_rev": p.meta.parent_rev, "plan_rev": p.meta.plan_rev, "request": p.meta.request,
                "state": p.meta.state.name(), "cause": p.meta.cause, "estimated_usd": p.budget.estimated_usd,
                "bricks": p.assignments.len(), "created_unix": p.meta.created_unix, "current": Some(p.meta.rev) == current,
            })
        })
        .collect();
    Ok(json!({ "type": "assign_revisions", "current_rev": current, "items": items }))
}

/// The `assign_diff` message between two revisions.
pub fn diff_message(root: &Path, from: u32, to: u32) -> Result<Value> {
    let store = AssignStore::new(root);
    let d = nasaq_assign::diff::diff(&store.revision(from)?, &store.revision(to)?);
    let mut v = serde_json::to_value(&d)?;
    v["type"] = json!("assign_diff");
    Ok(v)
}

/// The `assign_stale` message.
pub fn stale_value(list: &StaleList) -> Value {
    json!({
        "type": "assign_stale", "rev": list.rev, "plan_rev": list.plan_rev, "live_plan_rev": list.live_plan_rev,
        "items": list.items, "removed": list.removed,
    })
}

/// The `assign_gate` message.
pub fn gate_message(root: &Path) -> Result<Value> {
    let v = edit::gate_view(root, &AppEnv)?;
    let mut out = serde_json::to_value(&v)?;
    out["type"] = json!("assign_gate");
    Ok(out)
}

/// The `assign_edited` message for a saved edit.
pub fn edited_message(e: &edit::Edited) -> Value {
    json!({
        "type": "assign_edited", "rev": e.plus.meta.rev, "parent_rev": e.plus.meta.parent_rev,
        "state": e.plus.meta.state.name(), "cause": e.plus.meta.cause, "diff": e.diff, "budget": e.plus.budget,
    })
}
