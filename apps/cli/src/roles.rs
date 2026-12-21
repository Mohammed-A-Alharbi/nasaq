//! Roles in the terminal and the engine: which model each role uses (global config and the
//! project's `.nasaq/project.toml`), changing it, and running a role (pipeline.md §15.1).

use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use nasaq_domain::{NewEvent, Usage, Value};
use nasaq_roles::{Binding, Bindings, Layers, Resolved, RoleDef, RoleUpdate};
use serde_json::json;

use crate::config::Config;
use crate::{provider, store};

/// Where a setting is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Global,
    Project,
}

impl Scope {
    /// `global` or `project`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Global => "global",
            Self::Project => "project",
        }
    }
}

fn project_file(root: &Path) -> std::path::PathBuf {
    root.join(".nasaq").join("project.toml")
}

/// The project's `[roles]`, `[routes]` and `[pool]` (empty when there's no project file).
pub fn project_bindings(root: &Path) -> Result<Bindings> {
    let path = project_file(root);
    match std::fs::read_to_string(&path) {
        Ok(text) => toml::from_str(&text).with_context(|| format!("reading roles in {}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Bindings::default()),
        Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
    }
}

/// The settings in force in `root`, with `request` on top.
pub fn layers(cfg: &Config, root: &Path, request: Bindings) -> Result<Layers> {
    Ok(Layers { request, project: project_bindings(root)?, global: cfg.bindings.clone() })
}

/// Why `provider` can't be used, or `None` when it's connected.
fn reachable(cfg: &Config, provider: &str) -> Option<String> {
    if cfg.find(provider).is_some() || cfg.providers.iter().any(|p| p.manifest_id == provider) {
        None
    } else {
        Some(format!("{provider} isn't connected (`nasaq provider add {provider}`)"))
    }
}

/// The connected default provider and its model, the last thing a role falls back to.
fn last_resort(cfg: &Config) -> Option<(String, String)> {
    let p = cfg.default_provider.as_deref().and_then(|n| cfg.find(n)).or(cfg.providers.first())?;
    Some((p.name.clone(), p.default_model.clone()?))
}

/// Resolves `def`'s model under `layers`.
pub fn resolve(cfg: &Config, layers: &Layers, def: &RoleDef) -> Result<Resolved> {
    Ok(layers.resolve(&def.id, &def.model.default, &def.model.fallback, last_resort(cfg), |p, _| reachable(cfg, p))?)
}

/// Every role with its binding, where it's set, and the model it resolves to.
pub fn list(cfg: &Config, root: &Path) -> Result<Vec<Value>> {
    let layers = layers(cfg, root, Bindings::default())?;
    let mut out = Vec::new();
    for def in nasaq_roles::builtin()? {
        let (binding, source) =
            layers.role(&def.id).unwrap_or((def.model.default.clone(), nasaq_roles::Source::Default));
        let resolved = match resolve(cfg, &layers, &def) {
            Ok(r) => serde_json::to_value(&r)?,
            Err(e) => json!({ "error": format!("{e:#}") }),
        };
        out.push(json!({
            "id": def.id, "display": def.display, "purpose": def.purpose, "available": def.available,
            "binding": binding.to_string(), "source": source, "default": def.model.default.to_string(),
            "fallback": def.model.fallback.iter().map(|b| b.to_string()).collect::<Vec<_>>(),
            "resolved": resolved,
        }));
    }
    Ok(out)
}

/// The routes set in each layer, and the model each resolves to now.
pub fn routes(cfg: &Config, root: &Path) -> Result<Vec<Value>> {
    let layers = layers(cfg, root, Bindings::default())?;
    let mut names: Vec<String> = ["fast", "balanced", "smart"].map(String::from).into();
    for b in [&layers.project, &layers.global] {
        for k in b.routes.keys() {
            if !names.contains(k) {
                names.push(k.clone());
            }
        }
    }
    Ok(names
        .into_iter()
        .map(|name| {
            let (value, source) = if let Some(b) = layers.project.routes.get(&name) {
                (Some(b.to_string()), "project")
            } else if let Some(b) = layers.global.routes.get(&name) {
                (Some(b.to_string()), "global")
            } else {
                (None, "unset")
            };
            json!({ "route": name, "model": value, "source": source })
        })
        .collect())
}

/// What a `set` or `reset` changes.
pub enum Change<'a> {
    Role(&'a str),
    Route(&'a str),
}

/// Sets (`Some`) or clears (`None`) a role or route in `scope`, recording the change in the
/// folder's events. Returns the previous value.
pub fn change(root: &Path, scope: Scope, what: Change<'_>, to: Option<&str>) -> Result<Option<String>> {
    let to = to.map(Binding::parse).transpose().map_err(|e| anyhow!(e))?;
    let (kind, key) = match what {
        Change::Role(r) => {
            nasaq_roles::get(r)?;
            ("role", r)
        }
        Change::Route(r) => {
            if matches!(to, Some(Binding::Route(_))) {
                bail!("a route has to point at a model (provider:model), not another route");
            }
            ("route", r)
        }
    };
    let edit = |b: &mut Bindings| {
        let map = if kind == "role" { &mut b.roles } else { &mut b.routes };
        match &to {
            Some(v) => map.insert(key.to_string(), v.clone()),
            None => map.remove(key),
        }
    };
    let before = match scope {
        Scope::Global => {
            let mut cfg = Config::load()?;
            let before = edit(&mut cfg.bindings);
            cfg.save()?;
            before
        }
        Scope::Project => {
            let path = project_file(root);
            if !path.is_file() {
                bail!("this folder isn't a project yet: `nasaq project add .` first, or leave out --project");
            }
            let text = std::fs::read_to_string(&path)?;
            let mut table: toml::Table =
                toml::from_str(&text).with_context(|| format!("reading {}", path.display()))?;
            let mut b: Bindings = toml::from_str(&text)?;
            let before = edit(&mut b);
            for k in ["roles", "routes", "pool"] {
                table.remove(k);
            }
            if let toml::Value::Table(t) = toml::Value::try_from(&b)? {
                table.extend(t);
            }
            let out = format!("# NASAQ project (pipeline.md §12.2)\n{}", toml::to_string(&table)?);
            nasaq_storage::write_atomic(&path, out.as_bytes())?;
            before
        }
    };
    let before = before.map(|b| b.to_string());
    if let Ok(log) = store::events(root) {
        let ev = NewEvent::new(format!("{kind}.binding_changed")).payload(json!({
            kind: key, "scope": scope.name(), "from": before, "to": to.as_ref().map(|b| b.to_string()),
        }));
        let _ = log.append(ev);
    }
    Ok(before)
}

/// A finished role run, as recorded and shown.
pub struct Outcome {
    pub run: Result<nasaq_roles::RoleRun, nasaq_roles::RoleError>,
    pub resolved: Resolved,
    /// What the run cost in USD, when the model's price is known.
    pub cost_usd: Option<f64>,
}

/// Runs role `id` on `input` in `root`, recording `role.started` / `role.finished`.
/// `model`: a binding for this run only.
pub async fn run(
    http: &reqwest::Client,
    root: &Path,
    id: &str,
    input: &str,
    model: Option<&str>,
    on_update: impl FnMut(RoleUpdate),
) -> Result<Outcome> {
    run_def(http, root, nasaq_roles::get(id)?, input, model, json!({}), on_update).await
}

/// Runs the role definition `def` (a step of a role, or a role with its default changed) like
/// [`run`]; `extra` is added to the `role.finished` payload (the planner's `step`).
pub async fn run_def(
    http: &reqwest::Client,
    root: &Path,
    def: RoleDef,
    input: &str,
    model: Option<&str>,
    extra: Value,
    on_update: impl FnMut(RoleUpdate),
) -> Result<Outcome> {
    let cfg = Config::load()?;
    let mut request = Bindings::default();
    if let Some(m) = model {
        request.roles.insert(def.id.clone(), Binding::parse(m).map_err(|e| anyhow!(e))?);
    }
    let layers = layers(&cfg, root, request)?;
    let resolved = resolve(&cfg, &layers, &def)?;
    let p = cfg
        .find(&resolved.provider)
        .or_else(|| cfg.providers.iter().find(|p| p.manifest_id == resolved.provider))
        .ok_or_else(|| anyhow!("{} isn't connected", resolved.provider))?;
    let conn = provider::connect(p)?;
    let info = crate::pricing::resolve(http, p, &conn, &resolved.model).await;
    let log = store::events(root).ok();
    let record = |ev: NewEvent| {
        if let Some(l) = &log {
            let _ = l.append(ev);
        }
    };
    record(NewEvent::new("role.started").payload(json!({
        "role": def.id, "provider": resolved.provider, "model": resolved.model,
        "binding": resolved.binding, "source": resolved.source, "skipped": resolved.skipped,
    })));
    let started = std::time::Instant::now();
    let run = nasaq_roles::run(http, &conn, &resolved.model, &def, input, on_update).await;
    let usage: Usage = match &run {
        Ok(r) => r.usage,
        Err(e) => e.usage(),
    };
    let mut payload = json!({
        "role": def.id, "provider": resolved.provider, "model": resolved.model,
        "outcome": if run.is_ok() { "done" } else { "failed" },
        "ms": started.elapsed().as_millis() as u64,
        "input_tokens": usage.input_tokens, "output_tokens": usage.output_tokens,
    });
    let cost_usd = info.price.as_ref().map(|price| nasaq_providers::cost_usd(&usage, price));
    payload["cost_usd"] = json!(cost_usd);
    payload["price_source"] = json!(info.price_source);
    match &run {
        Ok(r) => payload["attempts"] = json!(r.attempts),
        Err(e) => payload["error"] = json!(e.to_string()),
    }
    if let (Some(p), Some(x)) = (payload.as_object_mut(), extra.as_object()) {
        p.extend(x.clone());
    }
    record(NewEvent::new("role.finished").payload(payload));
    Ok(Outcome { run, resolved, cost_usd })
}
