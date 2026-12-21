//! The drift check (pipeline.md §8.5): `env.lock` against what is there now. Runtimes and tools
//! whose version moved or that went missing, Hiraf whose pin changed or that changed on disk, and
//! services that stopped. Reading only; the next plan turns drift into `~` (fix) steps.

use std::path::Path;

use serde::Serialize;

use crate::{EnvError, EnvStore, Host};

/// One difference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Item {
    /// `runtime:node`, `hirfa:core-tools`, `service:postgres`.
    pub what: String,
    /// `changed`, `missing`, `stopped` or `unpinned`.
    pub kind: String,
    pub lock: String,
    pub now: String,
}

/// The drift of the project at `root`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Drift {
    pub ok: bool,
    /// There is an `env.lock` to compare with.
    pub locked: bool,
    pub items: Vec<Item>,
}

fn item(what: String, kind: &str, lock: impl Into<String>, now: impl Into<String>) -> Item {
    Item { what, kind: kind.into(), lock: lock.into(), now: now.into() }
}

/// Compares `env.lock` with this computer now.
pub async fn check(root: &Path, host: &dyn Host) -> Result<Drift, EnvError> {
    let store = EnvStore::new(root);
    let Some(lock) = store.lock()? else { return Ok(Drift { ok: true, locked: false, items: Vec::new() }) };
    let mut items = Vec::new();
    let tools = lock
        .runtimes
        .iter()
        .map(|(n, t)| (format!("runtime:{n}"), crate::detect::runtime_tools(n).0.to_string(), t))
        .chain(lock.tools.iter().map(|(n, t)| (format!("tool:{n}"), n.clone(), t)));
    for (what, tool, locked) in tools {
        let now = crate::steps::fresh(host, &tool).await;
        match (&now.version, now.found) {
            (Some(v), true) if *v == locked.version && now.source.name() == locked.path_ref => {}
            (Some(v), true) => items.push(item(
                what,
                "changed",
                format!("{} ({})", locked.version, locked.path_ref),
                format!("{v} ({})", now.source.name()),
            )),
            _ => items.push(item(what, "missing", locked.version.clone(), "not found")),
        }
    }
    for (id, locked) in &lock.hiraf {
        let h = host.hirfa(root, id);
        match &h.pinned {
            None => items.push(item(
                format!("hirfa:{id}"),
                "unpinned",
                locked.version.clone(),
                "no pin in .nasaq/hiraf.lock",
            )),
            Some((v, sha)) if *v != locked.version || *sha != locked.hash => {
                items.push(item(format!("hirfa:{id}"), "changed", locked.version.clone(), v.clone()))
            }
            Some((v, _)) if !h.installed.contains(v) => {
                items.push(item(format!("hirfa:{id}"), "missing", v.clone(), "not installed"))
            }
            _ => {}
        }
    }
    if !lock.services.is_empty() {
        let local = store.local()?;
        let engine = local.engine.clone().unwrap_or_else(|| "docker".into());
        for (name, svc) in &lock.services {
            let cname = local.services.get(name).cloned().unwrap_or_else(|| crate::container::service_name(root, name));
            let state = crate::container::state(host, &engine, &cname).await;
            if state.as_deref() != Some("running") {
                items.push(item(
                    format!("service:{name}"),
                    "stopped",
                    svc.status.clone(),
                    state.unwrap_or_else(|| "gone".into()),
                ));
            }
        }
    }
    Ok(Drift { ok: items.is_empty(), locked: true, items })
}
