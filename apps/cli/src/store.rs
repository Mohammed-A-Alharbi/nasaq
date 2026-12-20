//! Where NASAQ keeps what happened in a folder: one SQLite database per project folder,
//! `<data dir>/nasaq/db/projects/<folder>-<hash>.sqlite` (pipeline.md §12.3), holding the folder's
//! saved conversations and its event log. `NASAQ_DATA` replaces `<data dir>/nasaq`.
//!
//! The `<folder>-<hash>` key is the project id (`nasaq-projects`), registered or not.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use nasaq_events::EventLog;
use nasaq_storage::Db;

use crate::transcript;

/// NASAQ's data folder.
pub fn data_dir() -> Result<PathBuf> {
    Ok(match std::env::var_os("NASAQ_DATA") {
        Some(d) => PathBuf::from(d),
        None => dirs::data_local_dir().context("no user data directory")?.join("nasaq"),
    })
}

/// The project key for a folder (also the project id once it's registered).
pub fn project_key(cwd: &Path) -> String {
    nasaq_projects::folder_key(cwd)
}

/// The database file for a folder.
pub fn db_path(cwd: &Path) -> Result<PathBuf> {
    Ok(data_dir()?.join("db").join("projects").join(format!("{}.sqlite", project_key(cwd))))
}

/// Open a folder's database, bring its schemas up to date, and import conversations saved as JSON
/// files by NASAQ 0.1 (once).
pub fn open(cwd: &Path) -> Result<Db> {
    let path = db_path(cwd)?;
    let mut db = Db::open(&path).with_context(|| format!("opening {}", path.display()))?;
    db.migrate(nasaq_events::COMPONENT, nasaq_events::MIGRATIONS)?;
    db.migrate(transcript::COMPONENT, transcript::MIGRATIONS)?;
    let legacy = data_dir()?.join("sessions").join(project_key(cwd));
    transcript::import_once(&db, &legacy)?;
    Ok(db)
}

/// A folder's event log.
pub fn events(cwd: &Path) -> Result<EventLog> {
    Ok(EventLog::with(open(cwd)?)?)
}

/// The user's project registry, in `<data>/db/nasaq.sqlite`.
pub fn registry() -> Result<nasaq_projects::Registry> {
    let path = data_dir()?.join("db").join("nasaq.sqlite");
    nasaq_projects::Registry::open(&path).with_context(|| format!("opening {}", path.display()))
}

/// Where new projects go by default: `~/NasaqProjects` (`%USERPROFILE%\NasaqProjects` on Windows).
pub fn default_projects_dir() -> Result<PathBuf> {
    Ok(dirs::home_dir().context("no home folder")?.join("NasaqProjects"))
}
