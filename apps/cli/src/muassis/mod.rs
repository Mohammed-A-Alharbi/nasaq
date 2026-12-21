//! Al-Muassis in the app (pipeline.md §8): the `init` stage with this app's [`Host`]: Hiraf from
//! Al-Warsha, connections from the config and the OS keychain (never read here: only whether they
//! are set), MCP tests through `nasaq-mcp`, managed Node downloads, and the `muassis` role for
//! diagnoses. The `nasaq env` commands and the engine protocol's environment commands both build
//! their replies with the functions here.

pub mod api;
pub mod cli;

use std::path::Path;
use std::sync::Arc;

use anyhow::Result;
use futures_util::future::BoxFuture;
use nasaq_domain::Value;
use nasaq_muassis::{
    ConnectionState, ConnectionTest, Diagnosis, EnvPlan, EnvStore, FieldState, HirfaState, Host, Installed, Muassis,
    OsCommand,
};
use nasaq_warsha::Catalog;
use serde_json::json;

use crate::config::Config;

/// This app's computer: programs through the platform layer, the rest through the app.
pub struct AppHost {
    http: reqwest::Client,
}

impl AppHost {
    /// The host, downloading through `http`.
    pub fn new(http: &reqwest::Client) -> Self {
        Self { http: http.clone() }
    }
}

/// Whether `id` ships with this `nasaq` (the `hiraf` folder beside the executable).
fn shipped(id: &str) -> bool {
    crate::hiraf::bundled_dir().is_some_and(|d| d.join(id).join("hirfa.toml").is_file())
}

/// The folder of `id` that NASAQ sees outside the user's library (`NASAQ_HIRAF`), if any; it can
/// be installed from there.
fn outside_library(root: &Path, id: &str) -> Option<std::path::PathBuf> {
    let lib = nasaq_warsha::library_dir()?;
    let h = Catalog::discover(root).hirfa(id)?.clone();
    let project = root.join(".nasaq").join("hiraf");
    (!h.dir.starts_with(&lib) && !h.dir.starts_with(&project)).then_some(h.dir)
}

impl Host for AppHost {
    fn install_runtime<'a>(&'a self, name: &'a str, want: &'a str) -> BoxFuture<'a, Result<Installed, String>> {
        Box::pin(async move {
            match name {
                "node" => nasaq_muassis::runtimes::install_node(&self.http, want).await,
                other => Err(format!("NASAQ doesn't install {other} itself")),
            }
        })
    }

    fn hirfa(&self, root: &Path, id: &str) -> HirfaState {
        let cat = Catalog::discover(root);
        let found = cat.hirfa(id);
        // Pins are made against the library only, so only its versions count as installed.
        let installed: Vec<String> = nasaq_warsha::library_dir()
            .map(|lib| nasaq_warsha::install::versions(&lib, id).into_iter().map(|(v, _)| v).collect())
            .unwrap_or_default();
        let pinned = nasaq_warsha::install::Lock::read(root)
            .ok()
            .and_then(|l| l.get(id).cloned())
            .and_then(|p| Some((p.version?, p.sha256.unwrap_or_default())));
        let (packages, env_ready) = match found {
            Some(h) => {
                let mut p = h.requires.python_packages.clone();
                p.extend(h.requires.node_packages.iter().cloned());
                (p, crate::hiraf::env_ready(&h.requires))
            }
            None => (Vec::new(), true),
        };
        let bundled = shipped(id) || outside_library(root, id).is_some();
        HirfaState { id: id.into(), installed, bundled, pinned, packages, env_ready }
    }

    fn install_hirfa(&self, root: &Path, id: &str) -> Result<String, String> {
        if shipped(id) {
            let dir = crate::hiraf::bundled_dir().ok_or("no hiraf folder beside nasaq")?;
            crate::hiraf::sync(&dir).map_err(|e| format!("{e:#}"))?;
        } else if let Some(dir) = outside_library(root, id) {
            crate::hiraf::install_from(&dir.to_string_lossy(), root, None, false).map_err(|e| format!("{e:#}"))?;
        } else {
            return Err(format!(
                "NASAQ has no copy of `{id}` to install; install it with `nasaq hirfa install <folder|zip|git URL>`"
            ));
        }
        let lib = nasaq_warsha::library_dir().ok_or("no data folder for the library")?;
        nasaq_warsha::install::versions(&lib, id)
            .into_iter()
            .next()
            .map(|(v, _)| v)
            .ok_or_else(|| format!("`{id}` didn't install"))
    }

    fn pin_hirfa(&self, root: &Path, id: &str, version: Option<&str>) -> Result<(String, String), String> {
        let v = crate::hiraf::pin(root, id, version).map_err(|e| format!("{e:#}"))?;
        Ok((v["version"].as_str().unwrap_or_default().into(), v["sha256"].as_str().unwrap_or_default().into()))
    }

    fn prepare_hirfa_env(&self, root: &Path, id: &str) -> Result<String, String> {
        let items = crate::hiraf::prepare_envs(root, &[id.to_string()]).map_err(|e| format!("{e:#}"))?;
        let failed: Vec<String> = items
            .iter()
            .filter(|i| i["ok"] != true)
            .map(|i| i["error"].as_str().unwrap_or("failed").to_string())
            .collect();
        if failed.is_empty() {
            Ok(items.iter().filter_map(|i| i["tool"].as_str()).collect::<Vec<_>>().join(", "))
        } else {
            Err(failed.join("; "))
        }
    }

    fn connection(&self, root: &Path, id: &str) -> ConnectionState {
        let cat = Catalog::discover(root);
        let Some(def) = cat.connection(id) else {
            return ConnectionState { id: id.into(), ..ConnectionState::default() };
        };
        let cfg = Config::load().ok();
        let saved = cfg.as_ref().and_then(|c| c.connections.get(id));
        let fields: Vec<FieldState> = def
            .fields
            .iter()
            .map(|f| FieldState {
                name: f.name.clone(),
                label: if f.label.is_empty() { f.name.clone() } else { f.label.clone() },
                secret: f.secret,
                set: saved.is_some_and(|s| s.values.contains_key(&f.name) || s.secrets.contains(&f.name))
                    || (!f.secret && f.default.is_some()),
            })
            .collect();
        ConnectionState {
            id: id.into(),
            known: true,
            // Saved is enough here; the keychain is read only by the test, when it runs.
            set_up: saved.is_some() && fields.iter().all(|f| f.set),
            mcp: def.mcp.is_some(),
            fields,
        }
    }

    fn test_connection<'a>(&'a self, root: &'a Path, id: &'a str) -> BoxFuture<'a, Result<ConnectionTest, String>> {
        Box::pin(async move {
            let v = crate::hiraf::test_connection(root, &self.http, id).await.map_err(|e| format!("{e:#}"))?;
            let tools: Vec<String> = v["tools"]
                .as_array()
                .map(|a| a.iter().filter_map(|t| t["name"].as_str().map(String::from)).collect())
                .unwrap_or_default();
            let detail = match v["kind"].as_str() {
                Some("mcp") => format!(
                    "{} {}",
                    v["server"]["name"].as_str().unwrap_or("server"),
                    v["server"]["version"].as_str().unwrap_or("")
                ),
                _ => v["detail"].as_str().unwrap_or("ok").to_string(),
            };
            Ok(ConnectionTest { detail: detail.trim().to_string(), tools })
        })
    }

    fn diagnose<'a>(&'a self, root: &'a Path, input: &'a str) -> BoxFuture<'a, Result<Diagnosis, String>> {
        Box::pin(async move {
            let cfg = Config::load().map_err(|e| format!("{e:#}"))?;
            if cfg.providers.is_empty() {
                return Err("no model is connected".into());
            }
            // Step output can name folders and hosts: with `cloud = never` it goes only to local models.
            if crate::capabilities::cloud_policy(&cfg, root) == nasaq_warsha::CloudPolicy::Never
                && !crate::roles::local_only(root)
            {
                return Err("not diagnosed: `cloud = never` keeps step output on this computer \
                            (set `local_only = true` in .nasaq/project.toml to diagnose with a local model)"
                    .into());
            }
            let def = nasaq_roles::get("muassis").map_err(|e| e.to_string())?;
            let out = crate::roles::run_def(&self.http, root, def, input, None, json!({ "stage": "init" }), |_| {})
                .await
                .map_err(|e| format!("{e:#}"))?;
            let run = out.run.map_err(|e| e.to_string())?;
            let o = &run.output;
            Ok(Diagnosis {
                cause: o["cause"].as_str().unwrap_or_default().into(),
                fix: o["fix"].as_str().unwrap_or_default().into(),
                commands: o["commands"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .map(|c| OsCommand {
                                os: c["os"].as_str().unwrap_or_default().into(),
                                command: c["command"].as_str().unwrap_or_default().into(),
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                retry: o["retry"].as_bool().unwrap_or(false),
                confidence: o["confidence"].as_str().unwrap_or("low").into(),
                model: format!("{}:{}", out.resolved.provider, out.resolved.model),
                cost_usd: out.cost_usd,
            })
        })
    }
}

/// The initializer stage for this app; `sink` gets the `env_step` messages.
pub fn stage(http: &reqwest::Client, sink: Option<nasaq_muassis::stage::Sink>) -> Muassis {
    let s = Muassis::new(Arc::new(AppHost::new(http)));
    match sink {
        Some(sink) => s.with_sink(sink),
        None => s,
    }
}

/// The journal of `plan`, as the protocol sends it: one object per step, `null` fields left out.
pub fn steps_value(root: &Path, plan: &EnvPlan) -> Value {
    let j = EnvStore::new(root).journal(plan).ok();
    let items: Vec<Value> = plan
        .steps
        .iter()
        .map(|s| {
            let r = j.as_ref().and_then(|j| j.get(&s.id).cloned()).unwrap_or_default();
            let mut v = serde_json::to_value(&r).unwrap_or(Value::Null);
            v["id"] = json!(s.id);
            v["state"] = json!(r.state.name());
            if let Some(o) = v.as_object_mut() {
                o.remove("data");
            }
            v
        })
        .collect();
    json!(items)
}

/// The `env_plan` message for `plan` (or none).
pub fn plan_value(root: &Path, plan: Option<&EnvPlan>, dry_run: bool) -> Value {
    let Some(plan) = plan else {
        return json!({ "type": "env_plan", "plan": null, "dry_run": dry_run, "gate": "none", "steps": [], "diff": [] });
    };
    let gate = if dry_run {
        "none".to_string()
    } else {
        nasaq_muassis::gate::status(root, plan).map(|(s, _)| s.name().to_string()).unwrap_or_else(|_| "none".into())
    };
    json!({
        "type": "env_plan", "plan": plan, "dry_run": dry_run, "gate": gate,
        "steps": if dry_run { json!([]) } else { steps_value(root, plan) },
        "diff": nasaq_muassis::plan::diff_lines(plan),
    })
}

/// The `env_gate` message.
pub fn gate_value(root: &Path) -> Result<Value> {
    let v = nasaq_muassis::gate::view(root)?;
    let mut out = serde_json::to_value(&v)?;
    out["type"] = json!("env_gate");
    Ok(out)
}

/// The `readiness` message for report `n` (the newest when `None`).
pub fn readiness_value(root: &Path, n: Option<u32>) -> Result<Value> {
    let r = EnvStore::new(root).report(n)?;
    let markdown = r.as_ref().map(nasaq_muassis::readiness::markdown);
    Ok(json!({ "type": "readiness", "report": r, "markdown": markdown }))
}

fn file_value(root: &Path, path: &Path) -> Value {
    let text = std::fs::read_to_string(path).ok();
    json!({
        "path": EnvStore::new(root).relative(path), "exists": text.is_some(), "text": text.unwrap_or_default(),
    })
}

/// The `env_files` message.
pub fn files_value(root: &Path) -> Result<Value> {
    let store = EnvStore::new(root);
    let desired = nasaq_muassis::desired::Desired::read(root)?;
    Ok(json!({
        "type": "env_files",
        "env_toml": file_value(root, &nasaq_muassis::desired::path(root)),
        "env_lock": file_value(root, &store.lock_path()),
        "desired": desired,
        "lock": store.lock()?,
        "container": file_value(root, &store.container_path()),
    }))
}

/// The `env_drift` message.
pub async fn drift_value(root: &Path, http: &reqwest::Client) -> Result<Value> {
    let d = nasaq_muassis::drift::check(root, &AppHost::new(http)).await?;
    let log = crate::plan::recorder(root);
    if d.locked {
        log(nasaq_domain::NewEvent::new("env.drift").payload(json!({ "ok": d.ok, "items": d.items })));
    }
    Ok(json!({ "type": "env_drift", "ok": d.ok, "locked": d.locked, "items": d.items }))
}

/// The `env_detection` message.
pub async fn detection_value(root: &Path, http: &reqwest::Client) -> Result<Value> {
    let d = nasaq_muassis::detect::detect(&AppHost::new(http)).await;
    EnvStore::new(root).save_detection(&d)?;
    Ok(json!({ "type": "env_detection", "detection": d }))
}

/// The protocol error code for an environment error.
pub fn code(e: &nasaq_muassis::EnvError) -> &'static str {
    match e {
        nasaq_muassis::EnvError::Conflict { .. } => "conflict",
        nasaq_muassis::EnvError::NotAllowed(_) => "not_allowed",
        _ => "failed",
    }
}
