//! Package environments for Hiraf (pipeline.md §10.8, "build environments"): the Python and Node
//! packages a Hirfa's `[requires]` lists, installed once per user and shared by every project and
//! every Hirfa that needs the same set.
//!
//! - Python: a venv at `<data>/warsha/envs/py/<key>/`, made with `uv` when it's installed, else
//!   `python -m venv`; packages with `uv pip` or `pip`.
//! - Node: `<data>/warsha/envs/node/<key>/node_modules`, from `npm install --prefix`.
//!
//! `<key>` is a hash of the sorted package list, so two Hiraf with the same packages share one
//! environment. An environment is ready once its `nasaq-env.json` is written (last); a folder
//! without it is a broken attempt and is rebuilt. Nothing here needs admin rights.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Why an environment couldn't be made.
#[derive(Debug, thiserror::Error)]
pub enum EnvError {
    #[error("no data folder for environments")]
    NoHome,
    #[error("{0}")]
    Missing(String),
    #[error("{what} failed: {detail}")]
    Failed { what: String, detail: String },
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: std::io::Error },
}

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> EnvError + '_ {
    move |source| EnvError::Io { path: path.to_path_buf(), source }
}

/// Which package manager an environment is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Py,
    Node,
}

impl Kind {
    fn dir(self) -> &'static str {
        match self {
            Kind::Py => "py",
            Kind::Node => "node",
        }
    }
}

/// What a ready environment holds (`nasaq-env.json`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Marker {
    pub schema: u32,
    pub kind: Kind,
    pub packages: Vec<String>,
    /// Packages that wouldn't install (the rest are there).
    #[serde(default)]
    pub failed: Vec<String>,
    /// `Python 3.12.4` / `v22.3.0`: a different interpreter later means a rebuild.
    pub runtime: String,
    /// `uv`, `pip` or `npm`.
    pub tool: String,
    pub created_unix: u64,
}

/// A ready environment.
#[derive(Debug, Clone)]
pub struct Env {
    pub dir: PathBuf,
    pub marker: Marker,
}

impl Env {
    /// The venv's Python (Windows `Scripts\python.exe`, else `bin/python`).
    pub fn python(&self) -> Option<PathBuf> {
        venv_python(&self.dir)
    }

    /// The folder to put on `NODE_PATH`.
    pub fn node_modules(&self) -> PathBuf {
        self.dir.join("node_modules")
    }
}

fn venv_python(dir: &Path) -> Option<PathBuf> {
    [dir.join("Scripts").join("python.exe"), dir.join("bin").join("python"), dir.join("bin").join("python3")]
        .into_iter()
        .find(|p| p.is_file())
}

/// `<data>/warsha/envs`.
pub fn envs_dir() -> Option<PathBuf> {
    Some(crate::library_dir()?.parent()?.join("envs"))
}

/// The packages, trimmed, de-duplicated and sorted (the key and the marker use this form).
pub fn normalise(packages: &[String]) -> Vec<String> {
    let mut v: Vec<String> = packages.iter().map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect();
    v.sort_by_key(|p| p.to_ascii_lowercase());
    v.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    v
}

/// The folder name for a package set.
pub fn key(packages: &[String]) -> String {
    let mut h = Sha256::new();
    for p in normalise(packages) {
        h.update(p.to_ascii_lowercase().as_bytes());
        h.update(b"\n");
    }
    h.finalize()[..6].iter().map(|b| format!("{b:02x}")).collect()
}

/// Where the environment for `packages` lives.
pub fn path(kind: Kind, packages: &[String]) -> Option<PathBuf> {
    Some(envs_dir()?.join(kind.dir()).join(key(packages)))
}

/// The ready environment for `packages`, if there is one.
pub fn find(kind: Kind, packages: &[String]) -> Option<Env> {
    find_in(&path(kind, packages)?)
}

fn find_in(dir: &Path) -> Option<Env> {
    let text = std::fs::read_to_string(dir.join("nasaq-env.json")).ok()?;
    let marker: Marker = serde_json::from_str(&text).ok()?;
    let usable = match marker.kind {
        Kind::Py => venv_python(dir).is_some(),
        Kind::Node => dir.join("node_modules").is_dir(),
    };
    usable.then(|| Env { dir: dir.to_path_buf(), marker })
}

fn version(cmd: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(cmd).args(args).stdin(Stdio::null()).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    Some(text.lines().next().unwrap_or("").trim().to_string())
}

fn run(what: &str, cmd: &mut Command) -> Result<(), EnvError> {
    let out = cmd
        .stdin(Stdio::null())
        .env("PIP_DISABLE_PIP_VERSION_CHECK", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .output()
        .map_err(|e| EnvError::Failed { what: what.into(), detail: e.to_string() })?;
    if out.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    let detail: Vec<&str> = err.lines().filter(|l| !l.trim().is_empty()).collect();
    let tail = detail[detail.len().saturating_sub(4)..].join("\n");
    Err(EnvError::Failed { what: what.into(), detail: tail })
}

/// Holds `<dir>.lock` while an environment is built, so two NASAQ processes don't build the same
/// one at once; a lock older than 20 minutes is from a crashed build and is taken over.
struct Lock(PathBuf);

impl Lock {
    fn take(dir: &Path) -> Result<Self, EnvError> {
        let path = dir.with_extension("lock");
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(io(parent))?;
        }
        let deadline = SystemTime::now() + Duration::from_secs(20 * 60);
        loop {
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(_) => return Ok(Lock(path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    let stale = std::fs::metadata(&path)
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| t.elapsed().ok())
                        .is_some_and(|age| age > Duration::from_secs(20 * 60));
                    if stale {
                        let _ = std::fs::remove_file(&path);
                        continue;
                    }
                    if SystemTime::now() > deadline {
                        return Err(EnvError::Missing("another NASAQ is still preparing this environment".into()));
                    }
                    std::thread::sleep(Duration::from_millis(500));
                }
                Err(e) => return Err(EnvError::Io { path, source: e }),
            }
        }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// The ready environment for `packages`, built first when there isn't one (or the interpreter
/// changed). Blocking; it can take minutes the first time. `base_python` is the interpreter to
/// make a Python venv from (`python3`, `python`, or a path).
pub fn ensure(kind: Kind, packages: &[String], base_python: Option<&str>) -> Result<Env, EnvError> {
    let packages = normalise(packages);
    let dir = path(kind, &packages).ok_or(EnvError::NoHome)?;
    let runtime = match kind {
        Kind::Py => {
            let py = base_python.ok_or_else(|| EnvError::Missing("Python isn't installed".into()))?;
            version(py, &["--version"]).ok_or_else(|| EnvError::Missing(format!("`{py} --version` didn't run")))?
        }
        Kind::Node => {
            version("node", &["--version"]).ok_or_else(|| EnvError::Missing("Node isn't installed".into()))?
        }
    };
    if let Some(env) = find_in(&dir)
        && env.marker.runtime == runtime
    {
        return Ok(env);
    }
    let _lock = Lock::take(&dir)?;
    // Another process may have finished it while we waited.
    if let Some(env) = find_in(&dir)
        && env.marker.runtime == runtime
    {
        return Ok(env);
    }
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(io(&dir))?;
    }
    std::fs::create_dir_all(&dir).map_err(io(&dir))?;
    let (tool, failed) = match kind {
        Kind::Py => build_python(&dir, &packages, base_python.unwrap_or("python"))?,
        Kind::Node => build_node(&dir, &packages)?,
    };
    let marker = Marker {
        schema: 1,
        kind,
        packages,
        failed,
        runtime,
        tool,
        created_unix: SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
    };
    let json = serde_json::to_vec_pretty(&marker).map_err(|e| EnvError::Missing(e.to_string()))?;
    let path = dir.join("nasaq-env.json");
    nasaq_storage::write_atomic(&path, &json).map_err(|e| EnvError::Missing(format!("{}: {e}", path.display())))?;
    find_in(&dir).ok_or_else(|| EnvError::Missing("the environment was made but can't be used".into()))
}

/// Installs everything at once; if that fails, one by one, so one bad package doesn't cost the rest.
fn install_each(packages: &[String], mut install: impl FnMut(&[String]) -> Result<(), EnvError>) -> Vec<String> {
    if packages.is_empty() || install(packages).is_ok() {
        return Vec::new();
    }
    packages.iter().filter(|p| install(std::slice::from_ref(*p)).is_err()).cloned().collect()
}

fn build_python(dir: &Path, packages: &[String], base: &str) -> Result<(String, Vec<String>), EnvError> {
    let uv = version("uv", &["--version"]).is_some();
    if uv {
        run("uv venv", Command::new("uv").args(["venv", "--quiet", "--python", base]).arg(dir))?;
    } else {
        run("python -m venv", Command::new(base).args(["-m", "venv"]).arg(dir))?;
    }
    let py = venv_python(dir).ok_or_else(|| EnvError::Missing("the venv has no Python".into()))?;
    let failed = install_each(packages, |pkgs| {
        if uv {
            run(
                "uv pip install",
                Command::new("uv").args(["pip", "install", "--quiet", "--python"]).arg(&py).args(pkgs),
            )
        } else {
            run("pip install", Command::new(&py).args(["-m", "pip", "install", "--quiet"]).args(pkgs))
        }
    });
    Ok((if uv { "uv" } else { "pip" }.into(), failed))
}

fn build_node(dir: &Path, packages: &[String]) -> Result<(String, Vec<String>), EnvError> {
    std::fs::write(dir.join("package.json"), "{\"private\": true}\n").map_err(io(dir))?;
    std::fs::create_dir_all(dir.join("node_modules")).map_err(io(dir))?;
    // `npm` is `npm.cmd` on Windows; Command finds `.cmd` only by its full name.
    let npm = if version("npm", &["--version"]).is_some() { "npm" } else { "npm.cmd" };
    let failed = install_each(packages, |pkgs| {
        run(
            "npm install",
            Command::new(npm).args(["install", "--no-audit", "--no-fund", "--silent", "--prefix"]).arg(dir).args(pkgs),
        )
    });
    Ok(("npm".into(), failed))
}

/// Every environment on disk, ready or not, for `nasaq hirfa env` and clean-ups.
pub fn all() -> Vec<(PathBuf, Option<Marker>)> {
    let Some(root) = envs_dir() else { return Vec::new() };
    let mut out = Vec::new();
    for kind in [Kind::Py, Kind::Node] {
        let Ok(rd) = std::fs::read_dir(root.join(kind.dir())) else { continue };
        for e in rd.filter_map(Result::ok).filter(|e| e.path().is_dir()) {
            let p = e.path();
            out.push((p.clone(), find_in(&p).map(|e| e.marker)));
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_ignores_order_case_and_repeats() {
        let a = key(&["Pillow".into(), "pypdf".into()]);
        assert_eq!(a, key(&["pypdf".into(), "pillow".into(), " pypdf ".into()]));
        assert_ne!(a, key(&["pypdf".into()]));
        assert_eq!(normalise(&["b".into(), "A".into(), "a".into(), "".into()]), ["A", "b"]);
    }

    #[test]
    fn a_folder_without_its_marker_is_not_ready() {
        let d = tempfile::tempdir().unwrap();
        assert!(find_in(d.path()).is_none());
        std::fs::create_dir_all(d.path().join("node_modules")).unwrap();
        let m = Marker {
            schema: 1,
            kind: Kind::Node,
            packages: vec!["x".into()],
            failed: vec![],
            runtime: "v22".into(),
            tool: "npm".into(),
            created_unix: 0,
        };
        std::fs::write(d.path().join("nasaq-env.json"), serde_json::to_string(&m).unwrap()).unwrap();
        assert_eq!(find_in(d.path()).unwrap().marker, m);
    }

    #[test]
    fn one_bad_package_doesnt_cost_the_rest() {
        let mut calls = Vec::new();
        let failed = install_each(&["good".into(), "bad".into(), "fine".into()], |p| {
            calls.push(p.join(","));
            if p.iter().any(|x| x == "bad") { Err(EnvError::Missing("no".into())) } else { Ok(()) }
        });
        assert_eq!(failed, ["bad"]);
        assert_eq!(calls, ["good,bad,fine", "good", "bad", "fine"]);
    }

    /// Builds a real venv with no packages (no network needed) when Python is here.
    #[test]
    fn a_python_environment_is_built_once_and_reused() {
        let Some(py) = ["python3", "python"].into_iter().find(|p| version(p, &["--version"]).is_some()) else {
            eprintln!("skipped: no Python");
            return;
        };
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("py").join("k");
        std::fs::create_dir_all(&dir).unwrap();
        let (tool, failed) = build_python(&dir, &[], py).expect("venv");
        assert!(failed.is_empty() && (tool == "pip" || tool == "uv"));
        assert!(venv_python(&dir).is_some(), "the venv has its own Python");
    }
}
