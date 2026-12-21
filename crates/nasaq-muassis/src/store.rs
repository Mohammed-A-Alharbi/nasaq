//! The environment's files (ADR 0022):
//!
//! ```text
//! .nasaq/env/
//!   env.toml                     desired state (committed)
//!   env.lock                     actual state after the last apply (committed; no paths)
//!   plans/plan-0001.yaml         every environment plan; written once (committed)
//!   reports/readiness-0001.md    every readiness report, and its .json (committed)
//!   container/devcontainer.json  the container tier's definition (committed)
//! .nasaq/local/env/
//!   detection.json               the last detection, with paths
//!   journal-0001.json            the apply journal of plan 1
//!   env.local.toml               machine-specific facts: paths, PATH folders, containers, baseline
//! ```
//!
//! Every file is written atomically; a plan number is taken by linking the finished file into
//! place, so two processes can't both write plan N.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::EnvError;
use crate::model::*;

/// Schema of `env.lock`.
pub const LOCK_SCHEMA: u32 = 1;
/// Schema of `env.local.toml`.
pub const LOCAL_SCHEMA: u32 = 1;

/// A runtime or tool in `env.lock`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct LockedTool {
    pub version: String,
    /// `system` or `managed`.
    pub path_ref: String,
}

/// A Hirfa in `env.lock`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct LockedHirfa {
    pub version: String,
    pub hash: String,
}

/// A connection or MCP server in `env.lock`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct LockedCheck {
    pub status: String,
    pub checked_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<u32>,
}

/// A service in `env.lock`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct LockedService {
    pub image: String,
    pub status: String,
}

/// `[readiness]` in `env.lock`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct LockedReadiness {
    pub ok: bool,
    pub report: String,
}

/// `env.lock` (pipeline.md §8.3): what the last apply found and set up. No absolute paths.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct EnvLock {
    pub schema: u32,
    pub plan: u32,
    pub isolation: Isolation,
    #[serde(default)]
    pub runtimes: BTreeMap<String, LockedTool>,
    #[serde(default)]
    pub tools: BTreeMap<String, LockedTool>,
    #[serde(default)]
    pub hiraf: BTreeMap<String, LockedHirfa>,
    #[serde(default)]
    pub connections: BTreeMap<String, LockedCheck>,
    #[serde(default)]
    pub mcp: BTreeMap<String, LockedCheck>,
    #[serde(default)]
    pub services: BTreeMap<String, LockedService>,
    pub readiness: LockedReadiness,
    pub written_at: String,
}

/// `env.local.toml`: what only holds on this computer.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct EnvLocal {
    pub schema: u32,
    /// Tool → the program's path.
    #[serde(default)]
    pub paths: BTreeMap<String, String>,
    /// Folders to put first on `PATH` for the processes NASAQ starts (managed runtimes).
    #[serde(default)]
    pub path_dirs: Vec<String>,
    /// The container tier's container, and its engine.
    #[serde(default)]
    pub container: Option<String>,
    #[serde(default)]
    pub engine: Option<String>,
    #[serde(default)]
    pub volumes: Vec<String>,
    /// Service → its container.
    #[serde(default)]
    pub services: BTreeMap<String, String>,
    /// The baseline commit.
    #[serde(default)]
    pub baseline: Option<String>,
}

/// The environment files of one project.
#[derive(Debug, Clone)]
pub struct EnvStore {
    root: PathBuf,
}

fn parse_err(path: &Path, e: impl std::fmt::Display) -> EnvError {
    EnvError::Parse { path: path.to_path_buf(), message: e.to_string() }
}

impl EnvStore {
    /// The store of the project at `root`.
    pub fn new(root: &Path) -> Self {
        Self { root: root.to_path_buf() }
    }

    /// The project folder.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// `.nasaq/env/`.
    pub fn dir(&self) -> PathBuf {
        self.root.join(".nasaq").join("env")
    }

    /// `.nasaq/local/env/`, created (with the local `.gitignore`) on first use.
    pub fn local_dir(&self) -> Result<PathBuf, EnvError> {
        nasaq_storage::local_dir(&self.root, "env").map_err(EnvError::io(&self.root))
    }

    /// Asks a running apply to stop after its current step (`env_stop`, `nasaq env stop`).
    pub fn request_stop(&self) -> Result<(), EnvError> {
        let p = self.local_dir()?.join("stop");
        std::fs::write(&p, b"stop\n").map_err(EnvError::io(&p))
    }

    /// Whether a stop was asked for; clears the request so it stops one apply only.
    pub fn take_stop(&self) -> bool {
        let p = self.root.join(".nasaq").join("local").join("env").join("stop");
        p.exists() && std::fs::remove_file(&p).is_ok()
    }

    /// Clears a stale stop request before an apply starts.
    pub fn clear_stop(&self) {
        let _ = self.take_stop();
    }

    /// Plan `id`'s file.
    pub fn plan_path(&self, id: u32) -> PathBuf {
        self.dir().join("plans").join(format!("plan-{id:04}.yaml"))
    }

    /// `env.lock`.
    pub fn lock_path(&self) -> PathBuf {
        self.dir().join("env.lock")
    }

    /// The container definition.
    pub fn container_path(&self) -> PathBuf {
        self.dir().join("container").join("devcontainer.json")
    }

    /// Report `n`'s Markdown file.
    pub fn report_path(&self, n: u32) -> PathBuf {
        self.dir().join("reports").join(format!("readiness-{n:04}.md"))
    }

    /// A path relative to the project, with `/`.
    pub fn relative(&self, path: &Path) -> String {
        path.strip_prefix(&self.root)
            .unwrap_or(path)
            .components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/")
    }

    fn numbers(dir: &Path, prefix: &str, suffix: &str) -> Result<Vec<u32>, EnvError> {
        let entries = match std::fs::read_dir(dir) {
            Ok(e) => e,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(EnvError::Io { path: dir.to_path_buf(), source: e }),
        };
        let mut out: Vec<u32> = entries
            .filter_map(|e| e.ok())
            .filter_map(|e| {
                let n = e.file_name().to_string_lossy().to_string();
                n.strip_prefix(prefix)?.strip_suffix(suffix)?.parse().ok()
            })
            .collect();
        out.sort_unstable();
        Ok(out)
    }

    fn read_yaml<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, EnvError> {
        match std::fs::read_to_string(path) {
            Ok(t) => serde_yaml::from_str(&t).map(Some).map_err(|e| parse_err(path, e)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(EnvError::Io { path: path.to_path_buf(), source: e }),
        }
    }

    fn read_json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, EnvError> {
        match std::fs::read_to_string(path) {
            Ok(t) => serde_json::from_str(&t).map(Some).map_err(|e| parse_err(path, e)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(EnvError::Io { path: path.to_path_buf(), source: e }),
        }
    }

    fn read_toml<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, EnvError> {
        match std::fs::read_to_string(path) {
            Ok(t) => toml::from_str(&t).map(Some).map_err(|e| parse_err(path, e)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(EnvError::Io { path: path.to_path_buf(), source: e }),
        }
    }

    fn write_json<T: Serialize>(path: &Path, v: &T) -> Result<(), EnvError> {
        let text = serde_json::to_string_pretty(v).map_err(|e| parse_err(path, e))?;
        nasaq_storage::write_atomic(path, format!("{text}\n").as_bytes())?;
        Ok(())
    }

    /// Plan numbers, ascending.
    pub fn plan_ids(&self) -> Result<Vec<u32>, EnvError> {
        Self::numbers(&self.dir().join("plans"), "plan-", ".yaml")
    }

    /// Plan `id`.
    pub fn plan(&self, id: u32) -> Result<EnvPlan, EnvError> {
        Self::read_yaml(&self.plan_path(id))?.ok_or(EnvError::NoSuchPlan(id))
    }

    /// The current (newest) plan.
    pub fn current(&self) -> Result<Option<EnvPlan>, EnvError> {
        match self.plan_ids()?.last() {
            Some(id) => self.plan(*id).map(Some),
            None => Ok(None),
        }
    }

    /// Saves `plan` as the next plan: sets `id`, `parent` and `created_unix`.
    pub fn save_plan(&self, mut plan: EnvPlan) -> Result<EnvPlan, EnvError> {
        let dir = self.dir().join("plans");
        std::fs::create_dir_all(&dir).map_err(EnvError::io(&dir))?;
        plan.env_plan = PLAN_SCHEMA;
        if plan.created_unix == 0 {
            plan.created_unix = crate::now_unix();
        }
        for _ in 0..20 {
            let last = self.plan_ids()?.last().copied();
            plan.id = last.unwrap_or(0) + 1;
            plan.parent = last;
            let text = format!(
                "# An environment plan (pipeline.md §8). Written by Al-Muassis; never changed after.\n{}",
                serde_yaml::to_string(&plan).map_err(|e| parse_err(&dir, e))?
            );
            let tmp = dir.join(format!(".plan-{:04}.{}.tmp", plan.id, std::process::id()));
            std::fs::write(&tmp, &text).map_err(EnvError::io(&tmp))?;
            let path = self.plan_path(plan.id);
            let linked = std::fs::hard_link(&tmp, &path);
            let _ = std::fs::remove_file(&tmp);
            match linked {
                Ok(()) => return Ok(plan),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(EnvError::Io { path, source: e }),
            }
        }
        Err(EnvError::Busy)
    }

    fn journal_path(&self, plan: u32) -> Result<PathBuf, EnvError> {
        Ok(self.local_dir()?.join(format!("journal-{plan:04}.json")))
    }

    /// The journal of `plan`: fresh (every step pending) when there's none yet; steps added to
    /// the plan since are added as pending.
    pub fn journal(&self, plan: &EnvPlan) -> Result<Journal, EnvError> {
        let mut j: Journal = Self::read_json(&self.journal_path(plan.id)?)?.unwrap_or_else(|| Journal::new(plan));
        for s in &plan.steps {
            j.entry(&s.id);
        }
        Ok(j)
    }

    /// Saves a journal (after every step change, so a crash loses nothing).
    pub fn save_journal(&self, j: &Journal) -> Result<(), EnvError> {
        Self::write_json(&self.journal_path(j.plan)?, j)
    }

    /// The last detection, if any.
    pub fn detection(&self) -> Result<Option<Detection>, EnvError> {
        Self::read_json(&self.local_dir()?.join("detection.json"))
    }

    /// Saves a detection.
    pub fn save_detection(&self, d: &Detection) -> Result<(), EnvError> {
        Self::write_json(&self.local_dir()?.join("detection.json"), d)
    }

    /// `env.lock`, if any.
    pub fn lock(&self) -> Result<Option<EnvLock>, EnvError> {
        Self::read_toml(&self.lock_path())
    }

    /// Writes `env.lock`.
    pub fn save_lock(&self, lock: &EnvLock) -> Result<(), EnvError> {
        let mut l = lock.clone();
        l.schema = LOCK_SCHEMA;
        let text = format!(
            "# What Al-Muassis set up (pipeline.md §8.3): the actual state, committed. Machine-specific\n\
             # paths are in .nasaq/local/env/env.local.toml. Written by NASAQ; don't edit.\n{}",
            toml::to_string(&l).map_err(|e| parse_err(&self.lock_path(), e))?
        );
        nasaq_storage::write_atomic(&self.lock_path(), text.as_bytes())?;
        Ok(())
    }

    /// `env.local.toml` (empty when missing).
    pub fn local(&self) -> Result<EnvLocal, EnvError> {
        Ok(Self::read_toml(&self.local_dir()?.join("env.local.toml"))?
            .unwrap_or(EnvLocal { schema: LOCAL_SCHEMA, ..EnvLocal::default() }))
    }

    /// Writes `env.local.toml`.
    pub fn save_local(&self, local: &EnvLocal) -> Result<(), EnvError> {
        let mut l = local.clone();
        l.schema = LOCAL_SCHEMA;
        let path = self.local_dir()?.join("env.local.toml");
        let text = toml::to_string(&l).map_err(|e| parse_err(&path, e))?;
        nasaq_storage::write_atomic(&path, text.as_bytes())?;
        Ok(())
    }

    /// Report numbers, ascending.
    pub fn report_numbers(&self) -> Result<Vec<u32>, EnvError> {
        Self::numbers(&self.dir().join("reports"), "readiness-", ".json")
    }

    /// Report `n` (the newest when `None`).
    pub fn report(&self, n: Option<u32>) -> Result<Option<Readiness>, EnvError> {
        let n = match n {
            Some(n) => n,
            None => match self.report_numbers()?.last() {
                Some(n) => *n,
                None => return Ok(None),
            },
        };
        Self::read_json(&self.dir().join("reports").join(format!("readiness-{n:04}.json")))
    }

    /// Saves a report as `.json` and `.md`; sets its number and path.
    pub fn save_report(
        &self,
        mut r: Readiness,
        markdown: impl Fn(&Readiness) -> String,
    ) -> Result<Readiness, EnvError> {
        r.readiness = READINESS_SCHEMA;
        r.n = self.report_numbers()?.last().copied().unwrap_or(0) + 1;
        r.path = self.relative(&self.report_path(r.n));
        nasaq_storage::write_atomic(&self.report_path(r.n), markdown(&r).as_bytes())?;
        Self::write_json(&self.dir().join("reports").join(format!("readiness-{:04}.json", r.n)), &r)?;
        Ok(r)
    }
}
