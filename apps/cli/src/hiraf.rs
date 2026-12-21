//! Hiraf in the terminal and the engine: install from a folder, a zip or a Git URL, turn on and
//! off, pin, remove, verify, and import MCP configs (pipeline.md §10.6–10.8). The terminal commands
//! and the engine commands both call these, so the desktop app does exactly what `nasaq hirfa` does.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use nasaq_domain::NewEvent;
use nasaq_warsha::install::{self, Inspected, Lock, Scope};
use nasaq_warsha::{Catalog, mcp_import};
use serde_json::{Value, json};

use crate::capabilities;
use crate::config::Config;

/// A scratch folder deleted when dropped.
pub struct Scratch(pub PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch(tag: &str) -> Result<Scratch> {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("nasaq-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    Ok(Scratch(dir))
}

/// Whether `src` names a Git repository rather than a file or folder.
fn is_git_url(src: &str) -> bool {
    src.starts_with("https://") || src.starts_with("ssh://") || src.starts_with("git@")
}

/// The folder `src` refers to: a folder as it is, a `.zip` unpacked, a Git URL cloned (shallow).
/// The scratch folder, when there is one, must live as long as the path is used.
pub fn fetch(src: &str, cwd: &Path) -> Result<(PathBuf, Option<Scratch>)> {
    if is_git_url(src) {
        if src.starts_with('-') || src.contains(char::is_whitespace) {
            bail!("`{src}` isn't a Git URL NASAQ will clone");
        }
        let tmp = scratch("hirfa-git")?;
        let dest = tmp.0.join("repo");
        let out = std::process::Command::new("git")
            .args(["clone", "--depth", "1", "--quiet", "--", src])
            .arg(&dest)
            .env("GIT_TERMINAL_PROMPT", "0")
            .output()
            .context("running git (is it installed?)")?;
        if !out.status.success() {
            bail!("git clone failed: {}", String::from_utf8_lossy(&out.stderr).trim());
        }
        return Ok((dest, Some(tmp)));
    }
    let path = cwd.join(src);
    if path.is_file() && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) {
        let tmp = scratch("hirfa-zip")?;
        install::extract_zip(&path, &tmp.0)?;
        return Ok((tmp.0.clone(), Some(tmp)));
    }
    if path.is_dir() {
        return Ok((path, None));
    }
    bail!("`{src}` isn't a folder, a .zip file or a Git URL (https://, ssh:// or git@)")
}

/// What `inspect` found, for the approval prompt and the engine.
pub fn inspected_json(ins: &Inspected, scope: &Scope) -> Value {
    let dest = install::destination(ins, scope).ok();
    json!({
        "id": ins.id, "name": ins.name, "version": ins.version, "description": ins.description,
        "skills": ins.skills,
        "capabilities": ins.capabilities.iter().map(|(id, runs)| json!({ "id": id, "runs": runs })).collect::<Vec<_>>(),
        "connections": ins.connections, "needs": ins.needs, "imported": ins.imported,
        "uses_cloud": ins.capabilities.iter().any(|(_, r)| r.iter().any(|r| r == "cloud")),
        "destination": dest.as_ref().map(|d| d.display().to_string()),
        "exists": dest.is_some_and(|d| d.exists()),
    })
}

/// Read what `src` would install, without installing it.
pub fn inspect(src: &str, cwd: &Path, project: Option<&Path>) -> Result<Value> {
    let (dir, _keep) = fetch(src, cwd)?;
    let ins = install::inspect(&dir)?;
    Ok(inspected_json(&ins, &scope(project)))
}

fn scope(project: Option<&Path>) -> Scope {
    match project {
        Some(r) => Scope::Project(r.to_path_buf()),
        None => Scope::Library,
    }
}

/// Install `src` into the library (or the project's `.nasaq/hiraf/`). Returns what was installed.
pub fn install_from(src: &str, cwd: &Path, project: Option<&Path>, replace: bool) -> Result<Value> {
    let (dir, _keep) = fetch(src, cwd)?;
    let ins = install::inspect(&dir)?;
    let sc = scope(project);
    let dest = install::install(&ins, &sc, replace)?;
    log(cwd, "hirfa.installed", json!({ "id": ins.id, "version": ins.version, "project": project.is_some() }));
    let mut out = inspected_json(&ins, &sc);
    out["destination"] = json!(dest.display().to_string());
    Ok(out)
}

fn log(root: &Path, kind: &str, payload: Value) {
    if let Ok(l) = crate::store::events(root) {
        let _ = l.append(NewEvent::new(kind).payload(payload));
    }
}

/// Every Hirfa NASAQ can see from `root`, on or off, with versions and pins.
pub fn list(root: &Path) -> Vec<Value> {
    let cat = Catalog::discover(root);
    let lock = Lock::read(root).unwrap_or_default();
    let off_everywhere = install::State::read().disabled;
    cat.hiraf
        .iter()
        .map(|h| {
            let pin = lock.get(&h.id);
            json!({
                "id": h.id, "name": h.name, "version": h.version, "description": h.description,
                "source": h.source.name(), "dir": h.dir.display().to_string(),
                // Every version's folder (what "remove all" deletes), and what the front end may offer.
                "folder": folder(h).display().to_string(),
                "can_pin": h.source == nasaq_warsha::Source::Library,
                "can_remove": h.source != nasaq_warsha::Source::Env,
                "env": env_state(&h.requires),
                "enabled": h.enabled,
                "disabled_everywhere": off_everywhere.contains(&h.id),
                "project_enabled": pin.and_then(|p| p.enabled),
                "versions": h.versions, "pinned": h.pinned, "note": h.note,
                "skills": cat.skills.iter().filter(|s| s.hirfa == h.id).map(|s| &s.name).collect::<Vec<_>>(),
                "capabilities": cat.capabilities.iter().filter(|c| c.hirfa == h.id).map(|c| &c.id).collect::<Vec<_>>(),
                "connections": cat.connections.iter().filter(|c| c.hirfa == h.id).map(|c| &c.id).collect::<Vec<_>>(),
            })
        })
        .collect()
}

/// The `hiraf` folder shipped next to the `nasaq` executable in a release, if there is one.
pub fn bundled_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?.join("hiraf");
    dir.is_dir().then_some(dir)
}

/// Copy `bundled` Hiraf into the library: new or newer ones only.
pub fn sync(bundled: &Path) -> Result<Vec<(String, String, nasaq_warsha::install::Synced)>> {
    let lib = nasaq_warsha::library_dir().ok_or_else(|| anyhow::anyhow!("no data folder for the library"))?;
    std::fs::create_dir_all(&lib).with_context(|| format!("creating {}", lib.display()))?;
    Ok(nasaq_warsha::install::sync_bundled(bundled, &lib)?)
}

/// On every start: when `nasaq` was unpacked from a release with a `hiraf` folder beside it, keep
/// the library's built-in Hiraf in step with it. Runs only when the bundle changed (a stamp holds
/// the executable's path and time); failures are ignored, the library just stays as it was.
pub fn sync_from_release() {
    let Some(dir) = bundled_dir() else { return };
    let Some(lib) = nasaq_warsha::library_dir() else { return };
    let stamp_file = lib.join(".bundled");
    let exe_time = std::env::current_exe()
        .ok()
        .and_then(|e| std::fs::metadata(e).ok())
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let stamp = format!("{}|{exe_time}", dir.display());
    if std::fs::read_to_string(&stamp_file).is_ok_and(|s| s == stamp) {
        return;
    }
    if sync(&dir).is_ok() {
        let _ = std::fs::write(&stamp_file, stamp);
    }
}

/// Whether a Hirfa's packages are prepared: `{state: none|ready|missing, packages, failed, python}`.
fn env_state(r: &nasaq_warsha::Requires) -> Value {
    use nasaq_warsha::env::{Kind, find};
    let mut packages: Vec<String> = r.python_packages.clone();
    packages.extend(r.node_packages.iter().cloned());
    if packages.is_empty() {
        return json!({ "state": "none", "packages": [] });
    }
    let py = (!r.python_packages.is_empty()).then(|| find(Kind::Py, &r.python_packages));
    let node = (!r.node_packages.is_empty()).then(|| find(Kind::Node, &r.node_packages));
    let ready = py.as_ref().is_none_or(Option::is_some) && node.as_ref().is_none_or(Option::is_some);
    let mut failed: Vec<String> = Vec::new();
    for e in [&py, &node].into_iter().flatten().flatten() {
        failed.extend(e.marker.failed.iter().cloned());
    }
    json!({
        "state": if ready { "ready" } else { "missing" },
        "packages": packages,
        "failed": failed,
        "python": py.flatten().and_then(|e| e.python()).map(|p| p.display().to_string()),
    })
}

/// Whether a Hirfa's packages (if it has any) are prepared.
pub fn env_ready(r: &nasaq_warsha::Requires) -> bool {
    env_state(r)["state"] != "missing"
}

/// Prepare the package environments of the given Hiraf (all when `ids` is empty): each package set
/// is installed once per user and shared by every project. Blocking; minutes the first time.
pub fn prepare_envs(root: &Path, ids: &[String]) -> Result<Vec<Value>> {
    use nasaq_warsha::env::{Kind, ensure};
    let cat = Catalog::discover(root);
    for id in ids {
        if cat.hirfa(id).is_none() {
            bail!("no Hirfa `{id}` here (see `nasaq hirfa list`)");
        }
    }
    let base = ["python3", "python"]
        .into_iter()
        .find(|p| std::process::Command::new(p).arg("--version").output().is_ok_and(|o| o.status.success()));
    let mut out = Vec::new();
    for h in cat.hiraf.iter().filter(|h| h.enabled && (ids.is_empty() || ids.contains(&h.id))) {
        let r = &h.requires;
        for (kind, pkgs) in [(Kind::Py, &r.python_packages), (Kind::Node, &r.node_packages)] {
            if pkgs.is_empty() {
                continue;
            }
            let started = std::time::Instant::now();
            let kind_name = if kind == Kind::Py { "python" } else { "node" };
            let item = match ensure(kind, pkgs, base) {
                Ok(e) => json!({ "id": h.id, "kind": kind_name, "ok": true, "dir": e.dir.display().to_string(),
                    "failed": e.marker.failed, "tool": e.marker.tool, "secs": started.elapsed().as_secs() }),
                Err(e) => json!({ "id": h.id, "kind": kind_name, "ok": false, "error": e.to_string() }),
            };
            log(root, "hirfa.env.prepared", item.clone());
            out.push(item);
        }
    }
    Ok(out)
}

/// The folder holding every installed version of `h`: `<library>/<id>/` for the library, the
/// Hirfa's own folder otherwise.
fn folder(h: &nasaq_warsha::Hirfa) -> PathBuf {
    match (h.source, nasaq_warsha::library_dir()) {
        (nasaq_warsha::Source::Library, Some(lib)) => lib.join(&h.id),
        _ => h.dir.clone(),
    }
}

/// Turn a Hirfa on or off, for every project or (with `project`) for this one.
pub fn set_enabled(root: &Path, id: &str, enabled: bool, project: bool) -> Result<()> {
    known(root, id)?;
    install::set_enabled(id, enabled, project.then_some(root))?;
    log(root, if enabled { "hirfa.enabled" } else { "hirfa.disabled" }, json!({ "id": id, "project": project }));
    Ok(())
}

fn known(root: &Path, id: &str) -> Result<()> {
    if Catalog::discover(root).hirfa(id).is_none() {
        bail!("no Hirfa `{id}` here (see `nasaq hirfa list`)");
    }
    Ok(())
}

/// Delete a Hirfa from the library (one version, or all) or from the project.
pub fn remove(root: &Path, id: &str, version: Option<&str>, project: bool) -> Result<Vec<String>> {
    let gone = install::remove(id, version, &scope(project.then_some(root)))?;
    log(root, "hirfa.removed", json!({ "id": id, "version": version, "project": project }));
    Ok(gone.iter().map(|p| p.display().to_string()).collect())
}

/// Pin this project to a version of a library Hirfa (the newest when `None`).
pub fn pin(root: &Path, id: &str, version: Option<&str>) -> Result<Value> {
    let p = install::pin(root, id, version)?;
    log(root, "hirfa.pinned", json!({ "id": id, "version": p.version }));
    Ok(json!({ "id": p.id, "version": p.version, "sha256": p.sha256 }))
}

/// Remove this project's pin on a Hirfa.
pub fn unpin(root: &Path, id: &str) -> Result<()> {
    install::unpin(root, id)?;
    log(root, "hirfa.unpinned", json!({ "id": id }));
    Ok(())
}

/// Check every pin in the project's lock: is the version installed, and is it unchanged?
pub fn verify(root: &Path) -> Result<Vec<Value>> {
    let lock = Lock::read(root)?;
    let lib = nasaq_warsha::library_dir().ok_or_else(|| anyhow!("no data folder for the library"))?;
    let mut out = Vec::new();
    for p in lock.pins.iter().filter(|p| p.version.is_some()) {
        let want = p.version.as_deref().unwrap_or("");
        let found = install::versions(&lib, &p.id).into_iter().find(|(v, _)| v == want);
        let (state, detail) = match found {
            None => ("missing", format!("{} {want} isn't installed", p.id)),
            Some((_, dir)) => match (&p.sha256, install::hash_dir(&dir)) {
                (Some(want_hash), Ok(have)) if *want_hash != have => {
                    ("changed", format!("{} {want} differs from when it was pinned", p.id))
                }
                (_, Err(e)) => ("unreadable", e.to_string()),
                _ => ("ok", format!("{} {want}", p.id)),
            },
        };
        out.push(json!({ "id": p.id, "version": want, "state": state, "detail": detail }));
    }
    Ok(out)
}

/// Import every server in an MCP config: each becomes a Hirfa `mcp-<name>` (re-importing replaces
/// it) and a connection whose secrets go to the keychain. Servers whose config refers to values it
/// doesn't hold (`${input:…}`) are installed but need `nasaq connect add` for those fields.
pub fn import_mcp(root: &Path, text: &str, project: bool) -> Result<Vec<Value>> {
    let servers = mcp_import::parse(text)?;
    let mut out = Vec::new();
    for imp in servers {
        let tmp = scratch("mcp-import")?;
        let dir = tmp.0.join(imp.hirfa_id());
        for (rel, body) in &imp.files {
            let path = dir.join(rel);
            nasaq_storage::write_atomic(&path, body.as_bytes()).map_err(|e| anyhow!("{}: {e}", path.display()))?;
        }
        let ins = install::inspect(&dir)?;
        install::install(&ins, &scope(project.then_some(root)), true)?;
        let connected = if imp.missing.is_empty() {
            capabilities::add_connection(root, &imp.id, &imp.values)?;
            true
        } else {
            false
        };
        log(root, "mcp.imported", json!({ "id": imp.id, "transport": imp.transport, "connected": connected }));
        out.push(json!({
            "id": imp.id, "name": imp.name, "hirfa": imp.hirfa_id(), "capability": format!("mcp.{}", imp.id),
            "transport": imp.transport, "connected": connected, "missing": imp.missing,
            "secrets": imp.secret.iter().collect::<Vec<_>>(), "notes": imp.notes,
        }));
    }
    Ok(out)
}

/// Check a connection works. For an MCP server: connect, list its tools and, for an imported one,
/// write them into its capability summary so the model knows what it can call.
pub async fn test_connection(root: &Path, http: &reqwest::Client, id: &str) -> Result<Value> {
    let cat = Catalog::discover(root);
    let def = cat.connection(id).ok_or_else(|| anyhow!("no installed Hirfa defines the connection `{id}`"))?;
    let values = Config::load()?
        .connections
        .get(id)
        .and_then(|v| v.load(id))
        .ok_or_else(|| anyhow!("`{id}` isn't set up: run `nasaq connect add {id}`"))?;
    let Some(server) = capabilities::mcp_server(def, root) else {
        return Ok(json!({
            "id": id, "ok": true, "kind": "service",
            "detail": "set up; a service is checked the first time a capability uses it",
        }));
    };
    let server = server.expand(&values).map_err(|e| anyhow!("{e}"))?;
    let mut client = nasaq_mcp::Client::connect(&server, http, Duration::from_secs(60))
        .await
        .map_err(|e| anyhow!(hide(&e.to_string(), &values)))?;
    let info = client.server_info().clone();
    let tools = client.list_tools().await;
    let stderr = client.stderr_tail();
    client.close().await;
    let tools = tools.map_err(|e| {
        let tail = if stderr.is_empty() { String::new() } else { format!("\n{stderr}") };
        anyhow!(hide(&format!("{e}{tail}"), &values))
    })?;
    let pairs: Vec<(String, String)> =
        tools.iter().map(|t| (t.name.clone(), t.description.clone().unwrap_or_default())).collect();
    // An imported server's capability lists its tools from now on.
    let mut updated = false;
    if let Some(h) = cat.hirfa(&def.hirfa)
        && cat.capabilities.iter().any(|c| c.hirfa == h.id && c.methods.iter().any(|m| m.tool.as_deref() == Some("*")))
    {
        let path = h.dir.join("hirfa.toml");
        let text = std::fs::read_to_string(&path)?;
        let name = def.name.trim_end_matches(" (MCP)");
        let new = mcp_import::set_summary(&text, &mcp_import::summary(name, &pairs))?;
        if new != text {
            nasaq_storage::write_atomic(&path, new.as_bytes()).map_err(|e| anyhow!("{}: {e}", path.display()))?;
            updated = true;
        }
    }
    log(root, "connection.tested", json!({ "id": id, "ok": true, "tools": pairs.len() }));
    Ok(json!({
        "id": id, "ok": true, "kind": "mcp",
        "server": { "name": info.name, "version": info.version, "protocol": info.protocol_version },
        "tools": tools.iter().map(|t| json!({ "name": t.name, "description": t.description })).collect::<Vec<_>>(),
        "summary_updated": updated,
    }))
}

/// `text` with every connection value of 8+ characters hidden.
fn hide(text: &str, values: &std::collections::BTreeMap<String, String>) -> String {
    values.values().fold(text.to_string(), |t, v| nasaq_secrets::redact(&t, v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources_are_told_apart() {
        assert!(is_git_url("https://github.com/x/y.git") && is_git_url("git@github.com:x/y.git"));
        assert!(!is_git_url("C:/skills/x") && !is_git_url("./x.zip"));
        let d = tempfile::tempdir().unwrap();
        assert!(fetch("no-such-thing", d.path()).is_err());
        std::fs::create_dir_all(d.path().join("kit")).unwrap();
        assert_eq!(fetch("kit", d.path()).unwrap().0, d.path().join("kit"));
    }
}
