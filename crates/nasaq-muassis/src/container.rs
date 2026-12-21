//! The container tier and project services (pipeline.md §8.4) with Docker or Podman.
//!
//! - The definition lives in `.nasaq/env/container/devcontainer.json`, in the `devcontainer.json`
//!   format, so the same environment opens in other tools.
//! - Volumes: `workspace` is the project folder, bind-mounted at `/workspace` (files stay visible
//!   on the host); `nasaq-<project>-data` (persistent) and `nasaq-<project>-cache` (package
//!   caches, disposable); everything else in the container is disposable.
//! - Secrets are never baked into an image or written to a volume: [`exec_args`] passes them by
//!   name (`-e NAME`) when a process starts, with the value in that process's environment only.
//!
//! Every command is built here and run through [`crate::Host::run`]; nothing answers Docker
//! Desktop's own prompts or starts Docker itself.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::desired::{Desired, Service};
use crate::{Cmd, Host};

/// A short, stable name for the project at `root`: its folder name and a hash of its path.
pub fn slug(root: &Path) -> String {
    let name: String = root
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let name = name.trim_matches('-');
    let name: String = name.chars().take(30).collect();
    let hash = Sha256::digest(root.to_string_lossy().as_bytes());
    let short: String = hash.iter().take(3).map(|b| format!("{b:02x}")).collect();
    if name.is_empty() { format!("p-{short}") } else { format!("{name}-{short}") }
}

/// The project's container.
pub fn container_name(root: &Path) -> String {
    format!("nasaq-{}", slug(root))
}

/// The data and cache volumes.
pub fn volumes(root: &Path) -> [String; 2] {
    let s = slug(root);
    [format!("nasaq-{s}-data"), format!("nasaq-{s}-cache")]
}

/// The image for the container tier: `[isolation] image`, else one for the main runtime.
pub fn image(desired: &Desired) -> String {
    if let Some(i) = desired.isolation.image.as_deref().filter(|i| !i.trim().is_empty()) {
        return i.to_string();
    }
    let r = &desired.runtimes;
    let v = |k: &str, d: &str| {
        r.get(k).map(|v| v.trim_start_matches(">=").to_string()).filter(|v| !crate::version::any(v)).unwrap_or(d.into())
    };
    match r.keys().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["node"] => format!("mcr.microsoft.com/devcontainers/javascript-node:{}", v("node", "22")),
        ["python"] => format!("mcr.microsoft.com/devcontainers/python:{}", v("python", "3")),
        ["rust"] => "mcr.microsoft.com/devcontainers/rust:1".into(),
        ["go"] => "mcr.microsoft.com/devcontainers/go:1".into(),
        _ => "mcr.microsoft.com/devcontainers/base:ubuntu".into(),
    }
}

/// `devcontainer.json`: the image, the mounts of pipeline.md §8.4, and devcontainer features for
/// the other runtimes (applied by devcontainer tools; NASAQ itself runs the image as is).
pub fn definition(root: &Path, desired: &Desired) -> Value {
    let [data, cache] = volumes(root);
    let image = image(desired);
    let mut features = serde_json::Map::new();
    for (name, want) in &desired.runtimes {
        let version =
            if crate::version::any(want) { "latest".to_string() } else { want.trim_start_matches(">=").to_string() };
        let feature = match name.as_str() {
            "node" if !image.contains("javascript-node") => "ghcr.io/devcontainers/features/node:1",
            "python" if !image.contains("/python") => "ghcr.io/devcontainers/features/python:1",
            "rust" if !image.contains("/rust") => "ghcr.io/devcontainers/features/rust:1",
            "go" if !image.contains("/go") => "ghcr.io/devcontainers/features/go:1",
            _ => continue,
        };
        features.insert(feature.into(), json!({ "version": version }));
    }
    json!({
        "name": format!("NASAQ · {}", root.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()),
        "image": image,
        "features": features,
        "workspaceMount": "source=${localWorkspaceFolder},target=/workspace,type=bind",
        "workspaceFolder": "/workspace",
        "mounts": [
            format!("source={data},target=/data,type=volume"),
            format!("source={cache},target=/cache,type=volume"),
        ],
        "containerEnv": { "XDG_CACHE_HOME": "/cache", "npm_config_cache": "/cache/npm", "UV_CACHE_DIR": "/cache/uv" },
        "remoteUser": "root",
        "// nasaq": "Written by Al-Muassis (pipeline.md §8.4). Secrets are passed when a process starts, never written here.",
    })
}

/// `docker create` for the project's container (not started).
pub fn create_args(root: &Path, desired: &Desired) -> Vec<String> {
    let [data, cache] = volumes(root);
    let mut a: Vec<String> = vec![
        "create".into(),
        "--name".into(),
        container_name(root),
        "--label".into(),
        format!("nasaq.project={}", slug(root)),
        "--mount".into(),
        format!("type=bind,source={},target=/workspace", root.display()),
        "-v".into(),
        format!("{data}:/data"),
        "-v".into(),
        format!("{cache}:/cache"),
        "-w".into(),
        "/workspace".into(),
        "-e".into(),
        "XDG_CACHE_HOME=/cache".into(),
    ];
    a.push(image(desired));
    a.extend(["sleep".into(), "infinity".into()]);
    a
}

/// `docker exec` arguments for `argv` in the project's container. `secrets` are passed by name
/// only (`-e NAME`); the caller puts their values in the environment of the `docker` process it
/// starts, so they exist only for that process.
pub fn exec_args(root: &Path, secrets: &[&str], argv: &[&str]) -> Vec<String> {
    let mut a = vec!["exec".to_string()];
    for s in secrets {
        a.push("-e".into());
        a.push((*s).into());
    }
    a.push(container_name(root));
    a.extend(argv.iter().map(|s| s.to_string()));
    a
}

/// The container of service `name`.
pub fn service_name(root: &Path, name: &str) -> String {
    format!("nasaq-{}-{name}", slug(root))
}

/// `docker run -d` for a service.
pub fn service_args(root: &Path, name: &str, svc: &Service) -> Vec<String> {
    let mut a: Vec<String> = vec![
        "run".into(),
        "-d".into(),
        "--name".into(),
        service_name(root, name),
        "--label".into(),
        format!("nasaq.project={}", slug(root)),
        "--restart".into(),
        "unless-stopped".into(),
    ];
    for p in &svc.ports {
        let p = if p.contains(':') { p.clone() } else { format!("{p}:{p}") };
        a.push("-p".into());
        // Only this computer can reach it.
        a.push(format!("127.0.0.1:{p}"));
    }
    if let (Some(vol), Some(mount)) = (&svc.volume, &svc.mount) {
        a.push("-v".into());
        a.push(format!("nasaq-{}-{vol}:{mount}", slug(root)));
    }
    let env: BTreeMap<&String, &String> = svc.env.iter().collect();
    for (k, v) in env {
        a.push("-e".into());
        a.push(format!("{k}={v}"));
    }
    a.push(svc.image.clone());
    a
}

async fn run(host: &dyn Host, engine: &str, args: Vec<String>, secs: u64) -> Result<crate::CmdOut, String> {
    let cmd = Cmd { program: engine.into(), args, timeout: std::time::Duration::from_secs(secs), ..Cmd::default() };
    host.run(&cmd).await
}

/// `running`, `exited`… for a container, `None` when there's none by that name.
pub async fn state(host: &dyn Host, engine: &str, name: &str) -> Option<String> {
    let o = run(
        host,
        engine,
        vec!["container".into(), "inspect".into(), "--format".into(), "{{.State.Status}}".into(), name.into()],
        30,
    )
    .await
    .ok()?;
    o.ok().then(|| o.first_line())
}

/// Makes sure the project's container exists and runs: volumes, the container (pulling its image
/// the first time), started. Returns what was done, for the evidence.
pub async fn ensure(host: &dyn Host, engine: &str, root: &Path, desired: &Desired) -> Result<String, (String, String)> {
    let name = container_name(root);
    let mut did = Vec::new();
    for v in volumes(root) {
        let o = run(host, engine, vec!["volume".into(), "create".into(), v.clone()], 60)
            .await
            .map_err(|e| (e, String::new()))?;
        if !o.ok() {
            return Err((format!("`{engine} volume create {v}` failed"), o.tail(2000)));
        }
    }
    match state(host, engine, &name).await {
        Some(s) if s == "running" => did.push(format!("container {name} running")),
        Some(_) => {
            let o = run(host, engine, vec!["start".into(), name.clone()], 120).await.map_err(|e| (e, String::new()))?;
            if !o.ok() {
                return Err((format!("`{engine} start {name}` failed"), o.tail(2000)));
            }
            did.push(format!("container {name} started"));
        }
        None => {
            let o = run(host, engine, create_args(root, desired), 1800).await.map_err(|e| (e, String::new()))?;
            if !o.ok() {
                return Err((format!("`{engine} create` failed for {}", image(desired)), o.tail(2000)));
            }
            let o = run(host, engine, vec!["start".into(), name.clone()], 120).await.map_err(|e| (e, String::new()))?;
            if !o.ok() {
                return Err((format!("`{engine} start {name}` failed"), o.tail(2000)));
            }
            did.push(format!("container {name} created from {} and started", image(desired)));
        }
    }
    let o = run(host, engine, exec_args(root, &[], &["true"]), 60).await.map_err(|e| (e, String::new()))?;
    if !o.ok() {
        return Err((format!("the container {name} doesn't run commands"), o.tail(2000)));
    }
    Ok(did.join("; "))
}

/// Makes sure service `name` runs. Returns its evidence.
pub async fn ensure_service(
    host: &dyn Host,
    engine: &str,
    root: &Path,
    name: &str,
    svc: &Service,
) -> Result<String, (String, String)> {
    let cname = service_name(root, name);
    match state(host, engine, &cname).await {
        Some(s) if s == "running" => Ok(format!("{cname} running ({})", svc.image)),
        Some(_) => {
            let o =
                run(host, engine, vec!["start".into(), cname.clone()], 120).await.map_err(|e| (e, String::new()))?;
            if o.ok() {
                Ok(format!("{cname} started ({})", svc.image))
            } else {
                Err((format!("`{engine} start {cname}` failed"), o.tail(2000)))
            }
        }
        None => {
            let o = run(host, engine, service_args(root, name, svc), 1800).await.map_err(|e| (e, String::new()))?;
            if o.ok() {
                Ok(format!("{cname} running ({})", svc.image))
            } else {
                Err((format!("`{engine} run` failed for {}", svc.image), o.tail(2000)))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_stable_and_safe() {
        let a = slug(Path::new("/home/me/My Shop!"));
        assert!(a.starts_with("my-shop-") && a.len() <= 40, "{a}");
        assert_eq!(a, slug(Path::new("/home/me/My Shop!")));
        assert_ne!(a, slug(Path::new("/other/My Shop!")));
        assert!(container_name(Path::new("/x/y")).starts_with("nasaq-y-"));
    }

    #[test]
    fn the_definition_is_devcontainer_shaped_and_holds_no_secrets() {
        let mut d = Desired::default();
        d.runtimes.insert("node".into(), "22".into());
        d.runtimes.insert("python".into(), "3.12".into());
        let root = Path::new("/p/shop");
        let def = definition(root, &d);
        assert_eq!(def["image"], "mcr.microsoft.com/devcontainers/base:ubuntu");
        assert!(def["features"]["ghcr.io/devcontainers/features/node:1"]["version"] == "22");
        assert_eq!(def["workspaceFolder"], "/workspace");
        assert_eq!(def["mounts"].as_array().unwrap().len(), 2);
        d.runtimes.remove("python");
        assert_eq!(image(&d), "mcr.microsoft.com/devcontainers/javascript-node:22");

        let args = exec_args(root, &["SUPABASE_KEY"], &["npm", "test"]);
        assert_eq!(args[..3], ["exec".to_string(), "-e".into(), "SUPABASE_KEY".into()], "by name, never by value");
        let svc = crate::desired::known_service("postgres").unwrap();
        let run = service_args(root, "postgres", &svc);
        assert!(run.contains(&"127.0.0.1:5433:5432".to_string()), "{run:?}");
        assert!(run.last().unwrap() == "postgres:17");
    }
}
