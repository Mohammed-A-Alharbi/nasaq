//! Al-Muassis, the initializer stage `init` (pipeline.md §8): it turns the requirements of an
//! approved MIMAR+ into a ready project folder, like an infrastructure tool.
//!
//! 1. **Detect** what is there ([`detect`]): runtimes and tools with versions and paths, Docker,
//!    Podman and WSL2, the OS sandbox.
//! 2. **Plan** the difference between the desired state (`.nasaq/env/env.toml` and MIMAR+
//!    `requirements`, [`desired`]) and the actual one ([`plan`]). Nothing changes yet.
//! 3. Gate **G3** ([`gate`]): policy approves only a plan that installs, connects and starts
//!    nothing; otherwise a person decides. An agent never decides its own gate.
//! 4. **Apply** step by step ([`apply`], [`steps`]); each step checks first, so it is idempotent,
//!    and the journal under `.nasaq/local/env/` lets a run resume after a crash.
//! 5. **Verify** and **lock**: the readiness report ([`readiness`]), `env.lock` and a baseline.
//!
//! What only the application can do (the keychain, installing Hiraf, testing a connection, asking
//! the `muassis` role) is behind [`Host`]; running programs and finding them has a default
//! implementation through `nasaq-platform`. Storage and rules: ADR 0022.

pub mod apply;
pub mod container;
pub mod desired;
pub mod detect;
pub mod drift;
pub mod gate;
pub mod guides;
pub mod isolation;
pub mod model;
pub mod plan;
pub mod readiness;
pub mod runtimes;
pub mod stage;
pub mod steps;
pub mod store;
pub mod version;

#[cfg(test)]
mod testkit;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::future::BoxFuture;
use serde::{Deserialize, Serialize};

pub use model::*;
pub use stage::Muassis;
pub use store::EnvStore;

/// Why an environment operation failed.
#[derive(Debug, thiserror::Error)]
pub enum EnvError {
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: std::io::Error },
    #[error(transparent)]
    Storage(#[from] nasaq_storage::StorageError),
    #[error(transparent)]
    Mimar(#[from] nasaq_mimar::MimarError),
    #[error(transparent)]
    Assign(#[from] nasaq_assign::AssignError),
    #[error("{path}: {message}")]
    Parse { path: PathBuf, message: String },
    #[error("there is no environment plan yet: run `nasaq env plan` first")]
    NoPlan,
    #[error("no environment plan {0}")]
    NoSuchPlan(u32),
    #[error("plan {given} was decided, but plan {current} is current now; look at it first")]
    Conflict { given: u32, current: u32 },
    #[error("{0}")]
    Input(String),
    #[error("{0}")]
    NotAllowed(String),
    #[error("another NASAQ is saving the environment plan; try again")]
    Busy,
}

impl EnvError {
    pub(crate) fn io(path: &Path) -> impl FnOnce(std::io::Error) -> EnvError + '_ {
        move |source| EnvError::Io { path: path.to_path_buf(), source }
    }
}

/// A program to run, without a shell.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Cmd {
    /// A program name (found on `PATH`) or a path.
    pub program: String,
    pub args: Vec<String>,
    /// The folder it runs in (the project when `None`).
    pub cwd: Option<PathBuf>,
    /// Extra environment variables (never secrets: those are added by the application at start).
    pub env: BTreeMap<String, String>,
    pub timeout: Duration,
}

impl Cmd {
    /// `program args…` with a 60-second limit.
    pub fn new(program: &str, args: &[&str]) -> Self {
        Self {
            program: program.into(),
            args: args.iter().map(|a| a.to_string()).collect(),
            timeout: Duration::from_secs(60),
            ..Self::default()
        }
    }

    /// Runs in `dir`.
    pub fn cwd(mut self, dir: &Path) -> Self {
        self.cwd = Some(dir.to_path_buf());
        self
    }

    /// At most `secs` seconds.
    pub fn timeout(mut self, secs: u64) -> Self {
        self.timeout = Duration::from_secs(secs);
        self
    }

    /// The command line, for people (`git init -b main`).
    pub fn line(&self) -> String {
        std::iter::once(self.program.as_str()).chain(self.args.iter().map(String::as_str)).collect::<Vec<_>>().join(" ")
    }
}

/// How a program ended.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CmdOut {
    /// `None` when it was stopped (timeout) or killed by a signal.
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
}

impl CmdOut {
    /// Exit code 0.
    pub fn ok(&self) -> bool {
        self.code == Some(0)
    }

    /// The last lines of both outputs, at most `max` characters.
    pub fn tail(&self, max: usize) -> String {
        let all = format!("{}{}", self.stdout, self.stderr);
        let trimmed = all.trim_end();
        let start = trimmed.char_indices().rev().nth(max.saturating_sub(1)).map(|(i, _)| i).unwrap_or(0);
        trimmed[start..].to_string()
    }

    /// The first non-empty line of stdout, else of stderr.
    pub fn first_line(&self) -> String {
        self.stdout.lines().chain(self.stderr.lines()).map(str::trim).find(|l| !l.is_empty()).unwrap_or("").to_string()
    }
}

/// A Hirfa as the environment sees it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct HirfaState {
    pub id: String,
    /// Versions in the user's library (newest first): what can be pinned.
    pub installed: Vec<String>,
    /// NASAQ has a copy it can install into the library without asking for a source: shipped
    /// with `nasaq`, or found in a Hiraf folder outside the library (`NASAQ_HIRAF`).
    pub bundled: bool,
    /// The project's pin in `.nasaq/hiraf.lock`: version and hash.
    pub pinned: Option<(String, String)>,
    /// Python and Node packages its environment needs.
    pub packages: Vec<String>,
    /// Those packages are prepared.
    pub env_ready: bool,
}

/// A connection field, without its value.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct FieldState {
    pub name: String,
    pub label: String,
    pub secret: bool,
    pub set: bool,
}

/// A connection as the environment sees it (no secret values, ever).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ConnectionState {
    pub id: String,
    /// An installed Hirfa defines it.
    pub known: bool,
    /// Its fields are saved (secrets in the keychain).
    pub set_up: bool,
    /// An MCP server.
    pub mcp: bool,
    pub fields: Vec<FieldState>,
}

/// A connection test's result.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ConnectionTest {
    pub detail: String,
    /// The MCP server's tools.
    pub tools: Vec<String>,
}

/// A managed runtime NASAQ installed.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Installed {
    pub version: String,
    /// The folder with its programs.
    pub bin_dir: PathBuf,
}

/// What the stage needs from the application. Running and finding programs default to the real
/// system ([`System`]); the rest is the application's (keychain, Hiraf, the role runner).
pub trait Host: Send + Sync {
    /// Runs `cmd`, at most its timeout.
    fn run<'a>(&'a self, cmd: &'a Cmd) -> BoxFuture<'a, Result<CmdOut, String>> {
        System.run(cmd)
    }

    /// Where `program` is: NASAQ's managed runtimes first, then `PATH`.
    fn locate(&self, program: &str) -> Option<PathBuf> {
        System.locate(program)
    }

    /// The OS.
    fn os(&self) -> OsInfo {
        System.os()
    }

    /// WSL (Windows only).
    fn wsl(&self) -> Wsl {
        System.wsl()
    }

    /// The host tier's OS sandbox: `enforced`, `unavailable` or `not_on_this_os`.
    fn sandbox(&self) -> String {
        System.sandbox()
    }

    /// Installs a managed runtime (`node`) for this user; `want` is the version asked for.
    fn install_runtime<'a>(&'a self, name: &'a str, want: &'a str) -> BoxFuture<'a, Result<Installed, String>> {
        Box::pin(async move { Err(format!("NASAQ can't install {name} {want} here")) })
    }

    /// The Hirfa `id` in `root`.
    fn hirfa(&self, _root: &Path, id: &str) -> HirfaState {
        HirfaState { id: id.into(), ..HirfaState::default() }
    }

    /// Installs a bundled Hirfa into the library; returns its version.
    fn install_hirfa(&self, _root: &Path, id: &str) -> Result<String, String> {
        Err(format!("NASAQ doesn't ship `{id}`: install it with `nasaq hirfa install <source>`"))
    }

    /// Pins `id` at `version` (the newest when `None`) in `.nasaq/hiraf.lock`; returns the pin.
    fn pin_hirfa(&self, _root: &Path, id: &str, _version: Option<&str>) -> Result<(String, String), String> {
        Err(format!("can't pin `{id}` here"))
    }

    /// Prepares the Hirfa's package environment from the shared cache.
    fn prepare_hirfa_env(&self, _root: &Path, id: &str) -> Result<String, String> {
        Err(format!("can't prepare `{id}`'s packages here"))
    }

    /// The connection `id` in `root`.
    fn connection(&self, _root: &Path, id: &str) -> ConnectionState {
        ConnectionState { id: id.into(), ..ConnectionState::default() }
    }

    /// Tests the connection (an MCP server is started once and its tools listed).
    fn test_connection<'a>(&'a self, _root: &'a Path, id: &'a str) -> BoxFuture<'a, Result<ConnectionTest, String>> {
        Box::pin(async move { Err(format!("can't test `{id}` here")) })
    }

    /// Asks the `muassis` role about a failed step (`input` is the prompt); `Err` when no model
    /// is connected or the call failed.
    fn diagnose<'a>(&'a self, _root: &'a Path, _input: &'a str) -> BoxFuture<'a, Result<Diagnosis, String>> {
        Box::pin(async move { Err("no model is connected".to_string()) })
    }
}

/// The real computer: programs through `nasaq-platform` (no console window, the whole process
/// tree stopped on a timeout).
#[derive(Debug, Clone, Copy, Default)]
pub struct System;

impl System {
    /// [`Host::run`] on this computer.
    pub fn run<'a>(&'a self, cmd: &'a Cmd) -> BoxFuture<'a, Result<CmdOut, String>> {
        Box::pin(async move {
            use tokio::io::AsyncReadExt;
            let program = if Path::new(&cmd.program).components().count() > 1 {
                PathBuf::from(&cmd.program)
            } else {
                self.locate(&cmd.program).ok_or_else(|| format!("`{}` isn't installed (not on PATH)", cmd.program))?
            };
            let mut c = tokio::process::Command::new(&program);
            c.args(&cmd.args)
                .envs(&cmd.env)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .kill_on_drop(true);
            if let Some(d) = &cmd.cwd {
                c.current_dir(d);
            }
            let mut g = nasaq_platform::process::spawn(&mut c, None).map_err(|e| format!("{}: {e}", cmd.line()))?;
            let mut out = g.child.stdout.take();
            let mut err = g.child.stderr.take();
            let read = async {
                let mut a = Vec::new();
                let mut b = Vec::new();
                if let Some(o) = out.as_mut() {
                    let _ = o.read_to_end(&mut a).await;
                }
                if let Some(e) = err.as_mut() {
                    let _ = e.read_to_end(&mut b).await;
                }
                (a, b)
            };
            let run = async {
                let (a, b) = tokio::join!(read, g.child.wait());
                (a, b)
            };
            match tokio::time::timeout(cmd.timeout, run).await {
                Ok(((a, b), status)) => Ok(CmdOut {
                    code: status.ok().and_then(|s| s.code()),
                    stdout: String::from_utf8_lossy(&a).into_owned(),
                    stderr: String::from_utf8_lossy(&b).into_owned(),
                    timed_out: false,
                }),
                Err(_) => {
                    g.tree.kill();
                    Ok(CmdOut { code: None, timed_out: true, ..CmdOut::default() })
                }
            }
        })
    }

    /// [`Host::locate`] on this computer.
    pub fn locate(&self, program: &str) -> Option<PathBuf> {
        runtimes::managed_bin_dirs()
            .and_then(|dirs| nasaq_platform::system::which_in(program, &dirs))
            .or_else(|| nasaq_platform::system::which(program))
    }

    /// [`Host::os`] on this computer.
    pub fn os(&self) -> OsInfo {
        let o = nasaq_platform::system::os_info();
        OsInfo { family: o.family.into(), version: o.version, arch: o.arch.into() }
    }

    /// [`Host::wsl`] on this computer.
    pub fn wsl(&self) -> Wsl {
        let w = nasaq_platform::system::wsl();
        Wsl { applicable: w.applicable, available: w.available, version: w.version, distros: w.distros }
    }

    /// [`Host::sandbox`] on this computer.
    pub fn sandbox(&self) -> String {
        use nasaq_platform::process::{WriteGuardStatus, write_guard_support};
        match write_guard_support() {
            WriteGuardStatus::Enforced => "enforced",
            WriteGuardStatus::Unavailable(_) => "unavailable",
            WriteGuardStatus::NotOnThisOs | WriteGuardStatus::Off => "not_on_this_os",
        }
        .into()
    }
}

impl Host for System {}

/// Unix seconds now.
pub fn now_unix() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// `2026-12-21T08:10:00Z` for unix seconds `t`.
pub fn iso_time(t: u64) -> String {
    let days = (t / 86_400) as i64;
    let secs = t % 86_400;
    // Civil date from days since 1970-01-01 (H. Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", secs / 3600, secs / 60 % 60, secs % 60)
}
