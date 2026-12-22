//! Local storage for NASAQ: SQLite databases and atomic file writes (pipeline.md §12).
//!
//! - Databases run in WAL mode with foreign keys on and a busy timeout, so a terminal session, the
//!   daemon and a viewer can use the same file at once.
//! - Each component (events, conversations, projects…) brings its own numbered [`Migration`]s and
//!   applies them with [`Db::migrate`]. Versions are tracked per component in `_migrations`, so
//!   components evolve independently in one database.
//! - Before an existing component's schema changes, the database is copied to a backup file.
//! - A database written by a newer NASAQ is refused rather than misread.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub use rusqlite;
use rusqlite::{Connection, OptionalExtension, params};

/// Why a storage operation failed.
#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("database error: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: std::io::Error },
    #[error(
        "{component} data in {path} was written by a newer NASAQ (schema {found}, this version knows {known}); update NASAQ"
    )]
    NewerSchema { component: String, path: String, found: u32, known: u32 },
    #[error("migration {component} v{version} isn't in order: migrations must be numbered 1, 2, 3…")]
    BadMigrations { component: String, version: u32 },
}

/// Result type for this crate.
pub type Result<T> = std::result::Result<T, StorageError>;

/// One schema step for a component: applied once, in order, inside a transaction.
#[derive(Debug, Clone, Copy)]
pub struct Migration {
    pub version: u32,
    pub sql: &'static str,
}

/// An open SQLite database.
#[derive(Debug)]
pub struct Db {
    conn: Connection,
    path: Option<PathBuf>,
}

fn io_err(path: &Path) -> impl FnOnce(std::io::Error) -> StorageError + '_ {
    move |source| StorageError::Io { path: path.to_path_buf(), source }
}

/// Milliseconds since the Unix epoch.
pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

impl Db {
    /// Open (or create) the database at `path`, creating its folder.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(io_err(dir))?;
        }
        let conn = Connection::open(path)?;
        conn.busy_timeout(Duration::from_secs(5))?;
        // `journal_mode` returns a row, so it's read rather than executed.
        let _: String = conn.query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))?;
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA synchronous = NORMAL;")?;
        Ok(Self { conn, path: Some(path.to_path_buf()) })
    }

    /// A database that lives only in memory (tests, dry runs).
    pub fn memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        Ok(Self { conn, path: None })
    }

    /// The file this database lives in, if any.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// The connection, for queries.
    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    /// The connection, for transactions.
    pub fn conn_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }

    /// The schema version of `component` in this database (0 when it has none yet).
    pub fn version(&self, component: &str) -> Result<u32> {
        self.ensure_table()?;
        let v: Option<u32> = self
            .conn
            .query_row("SELECT MAX(version) FROM _migrations WHERE component = ?1", [component], |r| r.get(0))
            .optional()?
            .flatten();
        Ok(v.unwrap_or(0))
    }

    fn ensure_table(&self) -> Result<()> {
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS _migrations (
                 component  TEXT NOT NULL,
                 version    INTEGER NOT NULL,
                 applied_ms INTEGER NOT NULL,
                 PRIMARY KEY (component, version)
             );",
        )?;
        Ok(())
    }

    /// Bring `component` up to the last of `migrations`. Upgrading a component that already has
    /// data backs the database up first, to `<file>.backup-<component>-v<old>`.
    pub fn migrate(&mut self, component: &str, migrations: &[Migration]) -> Result<()> {
        for (i, m) in migrations.iter().enumerate() {
            if m.version as usize != i + 1 {
                return Err(StorageError::BadMigrations { component: component.into(), version: m.version });
            }
        }
        let known = migrations.len() as u32;
        let current = self.version(component)?;
        if current > known {
            return Err(StorageError::NewerSchema {
                component: component.into(),
                path: self.path.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "memory".into()),
                found: current,
                known,
            });
        }
        if current == known {
            return Ok(());
        }
        if current > 0 {
            self.backup(&format!("{component}-v{current}"))?;
        }
        for m in &migrations[current as usize..] {
            let tx = self.conn.transaction()?;
            tx.execute_batch(m.sql)?;
            tx.execute(
                "INSERT INTO _migrations (component, version, applied_ms) VALUES (?1, ?2, ?3)",
                params![component, m.version, now_ms()],
            )?;
            tx.commit()?;
        }
        Ok(())
    }

    /// Copy the whole database to `<file>.backup-<label>`, replacing an older copy. Returns the
    /// backup's path (none for an in-memory database).
    pub fn backup(&self, label: &str) -> Result<Option<PathBuf>> {
        let Some(path) = &self.path else { return Ok(None) };
        let mut name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
        name.push(format!(".backup-{label}"));
        let target = path.with_file_name(name);
        if target.exists() {
            std::fs::remove_file(&target).map_err(io_err(&target))?;
        }
        self.conn.execute("VACUUM INTO ?1", [target.to_string_lossy()])?;
        Ok(Some(target))
    }
}

/// Where the live copy of NASAQ record `rel` (a path under `.nasaq/`, with `/`, such as
/// `.nasaq/runs/RUN-0001/run.yaml`) is kept once a delivery committed it: `.nasaq/local/live/` and
/// `rel` without `.nasaq/` (ADR 0026). Nothing in the project folder then shadows the committed copy.
pub fn live_record(root: &Path, rel: &str) -> PathBuf {
    let rest = rel.strip_prefix(".nasaq/").unwrap_or(rel);
    let mut p = root.join(".nasaq").join("local").join("live");
    for part in rest.split('/').filter(|s| !s.is_empty()) {
        p.push(part);
    }
    p
}

/// The path of NASAQ record `rel` to read and write: its live copy when a delivery moved it there
/// ([`live_record`]), else the path in the project.
pub fn record(root: &Path, rel: &str) -> PathBuf {
    let live = live_record(root, rel);
    if live.exists() {
        return live;
    }
    let mut p = root.to_path_buf();
    for part in rel.split('/').filter(|s| !s.is_empty()) {
        p.push(part);
    }
    p
}

/// Creates `<root>/.nasaq/local/<sub>` and returns it. `.nasaq/local/` is this computer's own
/// space (attachments, run files, caches): a `.gitignore` in it keeps it out of git even in
/// folders that aren't registered projects.
pub fn local_dir(root: &Path, sub: &str) -> std::io::Result<PathBuf> {
    let local = root.join(".nasaq").join("local");
    let dir = if sub.is_empty() { local.clone() } else { local.join(sub) };
    std::fs::create_dir_all(&dir)?;
    let ignore = local.join(".gitignore");
    if !ignore.exists() {
        std::fs::write(&ignore, "# Local to this computer: never committed.\n*\n")?;
    }
    Ok(dir)
}

/// Write `bytes` to `path` atomically: a temporary file in the same folder, flushed to disk, then
/// renamed over the target. Readers see the old content or the new, never half of it.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir).map_err(io_err(dir))?;
    let mut name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(format!(".{}.tmp", std::process::id()));
    let tmp = dir.join(name);
    let write = || -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        Ok(())
    };
    if let Err(e) = write() {
        std::fs::remove_file(&tmp).ok();
        return Err(StorageError::Io { path: tmp, source: e });
    }
    std::fs::rename(&tmp, path).map_err(|e| {
        std::fs::remove_file(&tmp).ok();
        StorageError::Io { path: path.to_path_buf(), source: e }
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_record_is_read_from_its_live_copy_once_there_is_one() {
        let d = tempfile::tempdir().unwrap();
        let rel = ".nasaq/runs/RUN-0001/run.yaml";
        assert_eq!(record(d.path(), rel), d.path().join(".nasaq/runs/RUN-0001/run.yaml"));
        let live = live_record(d.path(), rel);
        assert_eq!(live, d.path().join(".nasaq/local/live/runs/RUN-0001/run.yaml"));
        std::fs::create_dir_all(live.parent().unwrap()).unwrap();
        std::fs::write(&live, "x").unwrap();
        assert_eq!(record(d.path(), rel), live);
    }

    use super::*;

    const NOTES: &[Migration] = &[
        Migration { version: 1, sql: "CREATE TABLE notes (id INTEGER PRIMARY KEY, body TEXT NOT NULL);" },
        Migration { version: 2, sql: "ALTER TABLE notes ADD COLUMN tag TEXT;" },
    ];

    #[test]
    fn migrations_apply_once_per_component() {
        let mut db = Db::memory().expect("db");
        db.migrate("notes", &NOTES[..1]).expect("v1");
        db.conn().execute("INSERT INTO notes (body) VALUES ('a')", []).expect("insert");
        db.migrate("notes", NOTES).expect("v2");
        db.migrate("notes", NOTES).expect("again is a no-op");
        assert_eq!(db.version("notes").expect("version"), 2);
        assert_eq!(db.version("other").expect("version"), 0, "components are independent");
        let tag: Option<String> = db.conn().query_row("SELECT tag FROM notes", [], |r| r.get(0)).expect("row");
        assert_eq!(tag, None);
    }

    #[test]
    fn newer_schema_is_refused() {
        let mut db = Db::memory().expect("db");
        db.migrate("notes", NOTES).expect("v2");
        let err = db.migrate("notes", &NOTES[..1]).expect_err("older code");
        assert!(matches!(err, StorageError::NewerSchema { found: 2, known: 1, .. }), "{err}");
    }

    #[test]
    fn badly_numbered_migrations_are_refused() {
        let mut db = Db::memory().expect("db");
        let bad = [Migration { version: 2, sql: "" }];
        assert!(matches!(db.migrate("x", &bad), Err(StorageError::BadMigrations { .. })));
    }

    #[test]
    fn a_failed_migration_leaves_no_trace() {
        let mut db = Db::memory().expect("db");
        let broken = [Migration { version: 1, sql: "CREATE TABLE t (a); THIS IS NOT SQL;" }];
        assert!(db.migrate("t", &broken).is_err());
        assert_eq!(db.version("t").expect("version"), 0);
        let tables: i64 = db
            .conn()
            .query_row("SELECT COUNT(*) FROM sqlite_master WHERE name = 't'", [], |r| r.get(0))
            .expect("count");
        assert_eq!(tables, 0, "the transaction rolled back");
    }

    #[test]
    fn file_database_uses_wal_and_backs_up_before_upgrading() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("deep").join("p.sqlite");
        {
            let mut db = Db::open(&path).expect("open");
            let mode: String = db.conn().query_row("PRAGMA journal_mode", [], |r| r.get(0)).expect("mode");
            assert_eq!(mode, "wal");
            db.migrate("notes", &NOTES[..1]).expect("v1");
            db.conn().execute("INSERT INTO notes (body) VALUES ('kept')", []).expect("insert");
        }
        assert!(!dir.path().join("deep").join("p.sqlite.backup-notes-v0").exists(), "no backup for a new component");
        let mut db = Db::open(&path).expect("reopen");
        db.migrate("notes", NOTES).expect("v2");
        let backup = dir.path().join("deep").join("p.sqlite.backup-notes-v1");
        assert!(backup.is_file(), "backup taken before the upgrade");
        let old = Connection::open(&backup).expect("open backup");
        let body: String = old.query_row("SELECT body FROM notes", [], |r| r.get(0)).expect("row");
        assert_eq!(body, "kept");
    }

    #[test]
    fn atomic_write_replaces_and_leaves_no_temp_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("sub").join("a.json");
        write_atomic(&path, b"one").expect("write");
        write_atomic(&path, b"two").expect("overwrite");
        assert_eq!(std::fs::read(&path).expect("read"), b"two");
        let names: Vec<_> =
            std::fs::read_dir(dir.path().join("sub")).expect("dir").map(|e| e.expect("entry").file_name()).collect();
        assert_eq!(names.len(), 1, "{names:?}");
    }
}
