//! Detection (pipeline.md §8.1 step 1): which runtimes and tools are on this computer, their
//! versions and paths, whether NASAQ manages them, Docker, Podman, WSL2 and the OS sandbox.
//! Nothing is installed, started or changed; every program is asked with a time limit, in
//! parallel.

use std::path::Path;

use futures_util::future::join_all;

use crate::model::*;
use crate::{Cmd, Host};

/// The tools detection looks for: id, the programs to try, the version arguments, a time limit.
pub const TOOLS: &[(&str, &[&str], &[&str], u64)] = &[
    ("git", &["git"], &["--version"], 20),
    ("uv", &["uv"], &["--version"], 20),
    ("python", &["python3", "python"], &["--version"], 20),
    ("node", &["node"], &["--version"], 20),
    ("npm", &["npm"], &["--version"], 30),
    ("rustc", &["rustc"], &["--version"], 20),
    ("cargo", &["cargo"], &["--version"], 20),
    ("flutter", &["flutter"], &["--version"], 90),
    ("go", &["go"], &["version"], 20),
    ("docker", &["docker"], &["--version"], 20),
    ("podman", &["podman"], &["--version"], 20),
];

/// The tool that provides runtime `name` (`rust` → `rustc`), and the one beside it.
pub fn runtime_tools(name: &str) -> (&str, Option<&'static str>) {
    match name {
        "rust" => ("rustc", Some("cargo")),
        "node" => ("node", Some("npm")),
        "dart" => ("flutter", None),
        other => (other, None),
    }
}

/// Flutter writes its version into the SDK; reading it is much faster than `flutter --version`.
fn flutter_version_file(program: &Path) -> Option<String> {
    let sdk = program.parent()?.parent()?;
    let text = std::fs::read_to_string(sdk.join("bin").join("cache").join("flutter.version.json")).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    v["frameworkVersion"].as_str().map(String::from)
}

/// Looks for tool `id` under each of `programs` and asks its version with `args`.
pub async fn detect_one(host: &dyn Host, id: &str, programs: &[&str], args: &[&str], secs: u64) -> ToolInfo {
    let managed = crate::runtimes::managed_bin_dirs().unwrap_or_default();
    for program in programs {
        let Some(path) = host.locate(program) else { continue };
        let source = if managed.iter().any(|d| path.starts_with(d)) { Source::Managed } else { Source::System };
        let shown = Some(path.display().to_string());
        if id == "flutter"
            && let Some(v) = flutter_version_file(&path)
        {
            return ToolInfo {
                id: id.into(),
                found: true,
                version: Some(v.clone()),
                source,
                path: shown,
                raw: Some(format!("Flutter {v}")),
            };
        }
        let cmd = Cmd { program: path.display().to_string(), ..Cmd::new("", args) }.timeout(secs);
        let Ok(out) = host.run(&cmd).await else { continue };
        if !out.ok() {
            // A stand-in (the Store's python.exe) or a broken install: try the next name.
            continue;
        }
        let raw = out.first_line();
        let version = crate::version::extract(&raw).or_else(|| crate::version::extract(&out.stdout));
        return ToolInfo { id: id.into(), found: true, version, source, path: shown, raw: Some(raw) };
    }
    ToolInfo { id: id.into(), ..ToolInfo::default() }
}

/// Docker's `info` line, `<server version> <container OS>`, says whether it runs Linux images:
/// Docker Desktop set to Windows containers can't run the images the container tier uses.
pub fn windows_containers(info: &str) -> bool {
    info.split_whitespace().nth(1).is_some_and(|os| os.eq_ignore_ascii_case("windows"))
}

/// What NASAQ tells you to do when Docker runs Windows containers.
pub const WINDOWS_CONTAINERS: &str = "Docker runs Windows containers; NASAQ's container tier needs Linux containers \
     (Docker Desktop: right-click its tray icon, then Switch to Linux containers)";

async fn engine(host: &dyn Host, t: &ToolInfo, args: &[&str]) -> Engine {
    if !t.found {
        return Engine { detail: "not installed".into(), ..Engine::default() };
    }
    let program = t.path.clone().unwrap_or_else(|| t.id.clone());
    let cmd = Cmd { program, ..Cmd::new("", args) }.timeout(20);
    match host.run(&cmd).await {
        Ok(o) if o.ok() && windows_containers(&o.first_line()) => {
            Engine { found: true, version: t.version.clone(), running: false, detail: WINDOWS_CONTAINERS.into() }
        }
        Ok(o) if o.ok() && !o.first_line().is_empty() => Engine {
            found: true,
            version: t.version.clone(),
            running: true,
            detail: format!("server {}", o.first_line().split_whitespace().next().unwrap_or("")),
        },
        Ok(o) if o.timed_out => Engine {
            found: true,
            version: t.version.clone(),
            running: false,
            detail: "its server didn't answer in time".into(),
        },
        Ok(o) => Engine {
            found: true,
            version: t.version.clone(),
            running: false,
            detail: format!("installed, not running: {}", o.tail(200).lines().last().unwrap_or("").trim()),
        },
        Err(e) => Engine { found: true, version: t.version.clone(), running: false, detail: e },
    }
}

/// Detects everything on this computer.
pub async fn detect(host: &dyn Host) -> Detection {
    let tools: Vec<ToolInfo> =
        join_all(TOOLS.iter().map(|(id, programs, args, secs)| detect_one(host, id, programs, args, *secs))).await;
    let get = |id: &str| tools.iter().find(|t| t.id == id).cloned().unwrap_or_default();
    let (d, p) = (get("docker"), get("podman"));
    let (docker, podman) = futures_util::join!(
        engine(host, &d, &["info", "--format", "{{.ServerVersion}} {{.OSType}}"]),
        engine(host, &p, &["info", "--format", "{{.Version.Version}}"]),
    );
    let preferred = if docker.running {
        Some("docker")
    } else if podman.running {
        Some("podman")
    } else {
        None
    };
    Detection {
        detection: DETECTION_SCHEMA,
        os: host.os(),
        containers: Containers { docker, podman, wsl: host.wsl(), preferred: preferred.map(String::from) },
        tools,
        sandbox: host.sandbox(),
        detected_unix: crate::now_unix(),
    }
}

/// One line per tool (`git 2.47.1 (system)`), then the OS, the sandbox, the container engines
/// and WSL, for people.
pub fn lines(d: &Detection) -> Vec<String> {
    let mut out: Vec<String> = d
        .tools
        .iter()
        .map(|t| match (&t.version, t.found) {
            (Some(v), true) => format!("{} {v} ({})", t.id, t.source.name()),
            (None, true) => format!("{} ({}, version unknown)", t.id, t.source.name()),
            _ => format!("{} missing", t.id),
        })
        .collect();
    out.push(format!("os: {} {} {}", d.os.family, d.os.version, d.os.arch));
    out.push(format!("sandbox: {}", d.sandbox));
    for (name, e) in [("docker", &d.containers.docker), ("podman", &d.containers.podman)] {
        if e.found {
            out.push(format!("{name} engine: {}", if e.running { "running" } else { &e.detail }));
        }
    }
    let w = &d.containers.wsl;
    if w.applicable {
        out.push(match (w.available, &w.version) {
            (true, Some(v)) => format!(
                "wsl {v}: {}",
                if w.distros.is_empty() { "no distributions".into() } else { w.distros.join(", ") }
            ),
            (true, None) => "wsl: available".into(),
            _ => "wsl: not installed".into(),
        });
    }
    out
}
