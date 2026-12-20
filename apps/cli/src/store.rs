//! Where NASAQ keeps what happened in a folder: one SQLite database per project folder,
//! `<data dir>/nasaq/db/projects/<folder>-<hash>.sqlite` (pipeline.md §12.3), holding the folder's
//! saved conversations and its event log. `NASAQ_DATA` replaces `<data dir>/nasaq`.
//!
//! The `<folder>-<hash>` key is the project id for folders that aren't registered projects yet.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use nasaq_events::EventLog;
use nasaq_storage::Db;
use sha2::{Digest, Sha256};

use crate::transcript;

/// NASAQ's data folder.
pub fn data_dir() -> Result<PathBuf> {
    Ok(match std::env::var_os("NASAQ_DATA") {
        Some(d) => PathBuf::from(d),
        None => dirs::data_local_dir().context("no user data directory")?.join("nasaq"),
    })
}

/// The project key for a folder: its name made safe, plus a short hash of the full path.
pub fn project_key(cwd: &Path) -> String {
    let text = cwd.to_string_lossy();
    let hash: String = Sha256::digest(text.as_bytes()).iter().take(4).map(|b| format!("{b:02x}")).collect();
    let name: String = cwd
        .file_name()
        .map(|n| n.to_string_lossy().chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { '_' }).collect())
        .unwrap_or_else(|| "root".into());
    format!("{name}-{hash}")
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_differ_by_path_and_are_safe_names() {
        let a = project_key(Path::new("/home/me/My App"));
        let b = project_key(Path::new("/srv/My App"));
        assert_ne!(a, b);
        assert!(a.starts_with("My_App-"), "{a}");
    }
}
