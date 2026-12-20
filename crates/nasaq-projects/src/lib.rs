//! Projects (pipeline.md §5.4, §12.2): a project is a folder with a `.nasaq/` shell, listed in the
//! user's registry so the desktop app and `nasaq project list` can show it.
//!
//! - The project id is the folder's key, `<folder name>-<hash of the full path>`: the same key names
//!   the folder's database, so a folder used with `nasaq` before it was registered keeps its history.
//! - Registering writes `.nasaq/project.toml` (id, name, created) and `.nasaq/.gitignore`
//!   (`local/`) when they're missing, and never touches anything else in the folder.
//! - The registry is a table in `<data>/db/nasaq.sqlite`; removing a project only forgets it.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use nasaq_storage::rusqlite::{OptionalExtension, params};
use nasaq_storage::{Db, Migration, StorageError, write_atomic};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Schema of the registry tables. Versions only ever get appended.
pub const MIGRATIONS: &[Migration] = &[Migration {
    version: 1,
    sql: "CREATE TABLE projects (
              id               TEXT PRIMARY KEY,
              name             TEXT NOT NULL,
              path             TEXT NOT NULL UNIQUE,
              created_unix     INTEGER NOT NULL,
              last_opened_unix INTEGER NOT NULL
          );",
}];

/// The component name the registry schema is tracked under.
pub const COMPONENT: &str = "projects";

/// Schema version of `.nasaq/project.toml`.
pub const PROJECT_FILE_SCHEMA: u32 = 1;

/// Why a project operation failed.
#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    #[error(transparent)]
    Storage(#[from] StorageError),
    #[error("project registry: {0}")]
    Sql(#[from] nasaq_storage::rusqlite::Error),
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: std::io::Error },
    #[error("{0} is not a folder")]
    NotAFolder(PathBuf),
    #[error("{0} already exists and isn't empty; open it with `nasaq project add` instead")]
    NotEmpty(PathBuf),
    #[error("a project name can't be empty")]
    EmptyName,
    #[error("no project `{0}` (see `nasaq project list`)")]
    Unknown(String),
}

/// Result type for this crate.
pub type Result<T> = std::result::Result<T, ProjectError>;

/// A registered project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub path: String,
    pub created_unix: u64,
    pub last_opened_unix: u64,
    /// The folder is still there.
    pub exists: bool,
}

/// `.nasaq/project.toml`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectFile {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub created_unix: u64,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> ProjectError + '_ {
    move |source| ProjectError::Io { path: path.to_path_buf(), source }
}

/// The key of a folder: its name made safe, plus a short hash of the full path.
pub fn key(dir: &Path) -> String {
    let text = dir.to_string_lossy();
    let hash: String = Sha256::digest(text.as_bytes()).iter().take(4).map(|b| format!("{b:02x}")).collect();
    let name: String = dir
        .file_name()
        .map(|n| n.to_string_lossy().chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { '_' }).collect())
        .unwrap_or_else(|| "root".into());
    format!("{name}-{hash}")
}

/// The key of a folder as NASAQ stores it (resolved to its full path first): the project id and the
/// name of the folder's database.
pub fn folder_key(dir: &Path) -> String {
    key(&canonical(dir).unwrap_or_else(|_| dir.to_path_buf()))
}

/// A folder name for a project name: lowercase ASCII letters, digits and '-'; `project` when nothing
/// is left (for example an Arabic name, which stays the project's display name).
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-').to_string();
    if out.is_empty() { "project".into() } else { out }
}

/// The folder as stored: absolute, without `\\?\` on Windows.
fn canonical(dir: &Path) -> Result<PathBuf> {
    let abs = std::fs::canonicalize(dir).map_err(io(dir))?;
    let text = abs.to_string_lossy();
    Ok(match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        _ => abs,
    })
}

/// Write the project shell into `dir` where it's missing; returns the project file.
fn ensure_shell(dir: &Path, name: &str) -> Result<ProjectFile> {
    let shell = dir.join(".nasaq");
    std::fs::create_dir_all(&shell).map_err(io(&shell))?;
    let ignore = shell.join(".gitignore");
    if !ignore.exists() {
        write_atomic(&ignore, b"# Machine-specific state; never committed.\nlocal/\n")?;
    }
    let file = shell.join("project.toml");
    if let Some(existing) = std::fs::read_to_string(&file).ok().and_then(|t| toml::from_str::<ProjectFile>(&t).ok()) {
        return Ok(existing);
    }
    let pf = ProjectFile { schema_version: PROJECT_FILE_SCHEMA, id: key(dir), name: name.into(), created_unix: now() };
    let text = toml::to_string(&pf).unwrap_or_default();
    write_atomic(&file, format!("# NASAQ project (pipeline.md §12.2)\n{text}").as_bytes())?;
    Ok(pf)
}

/// The user's list of projects.
pub struct Registry {
    db: Db,
}

impl Registry {
    /// Open the registry in the database at `path`.
    pub fn open(path: &Path) -> Result<Self> {
        Self::with(Db::open(path)?)
    }

    /// Use an already open database.
    pub fn with(mut db: Db) -> Result<Self> {
        db.migrate(COMPONENT, MIGRATIONS)?;
        Ok(Self { db })
    }

    /// Create a new project: a new (or empty) folder `parent/<slug>` with its shell, registered.
    pub fn create(&self, name: &str, parent: &Path) -> Result<Project> {
        let name = name.trim();
        if name.is_empty() {
            return Err(ProjectError::EmptyName);
        }
        let dir = parent.join(slug(name));
        if dir.exists() {
            if !dir.is_dir() {
                return Err(ProjectError::NotAFolder(dir));
            }
            if std::fs::read_dir(&dir).map_err(io(&dir))?.next().is_some() {
                return Err(ProjectError::NotEmpty(dir));
            }
        }
        std::fs::create_dir_all(&dir).map_err(io(&dir))?;
        self.register(&dir, Some(name))
    }

    /// Register an existing folder (named after the folder unless it has a project file).
    pub fn add(&self, dir: &Path) -> Result<Project> {
        if !dir.is_dir() {
            return Err(ProjectError::NotAFolder(dir.to_path_buf()));
        }
        self.register(dir, None)
    }

    fn register(&self, dir: &Path, name: Option<&str>) -> Result<Project> {
        let dir = canonical(dir)?;
        let fallback = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "project".into());
        let pf = ensure_shell(&dir, name.unwrap_or(&fallback))?;
        let id = key(&dir);
        let path = dir.to_string_lossy().into_owned();
        let t = now();
        self.db.conn().execute(
            "INSERT INTO projects (id, name, path, created_unix, last_opened_unix) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (id) DO UPDATE SET last_opened_unix = ?5",
            params![id, pf.name, path, pf.created_unix as i64, t as i64],
        )?;
        self.get(&id)
    }

    /// One project by id (or a unique id prefix).
    pub fn get(&self, id: &str) -> Result<Project> {
        let mut found: Vec<Project> = self.list()?.into_iter().filter(|p| p.id == id || p.id.starts_with(id)).collect();
        if let Some(i) = found.iter().position(|p| p.id == id) {
            return Ok(found.swap_remove(i));
        }
        match found.len() {
            1 => Ok(found.swap_remove(0)),
            _ => Err(ProjectError::Unknown(id.into())),
        }
    }

    /// The registered project for `dir`, if any.
    pub fn find(&self, dir: &Path) -> Result<Option<Project>> {
        let Ok(dir) = canonical(dir) else { return Ok(None) };
        let id = key(&dir);
        let exists: Option<String> =
            self.db.conn().query_row("SELECT id FROM projects WHERE id = ?1", [&id], |r| r.get(0)).optional()?;
        exists.map(|id| self.get(&id)).transpose()
    }

    /// Mark a project as opened now.
    pub fn touch(&self, id: &str) -> Result<()> {
        self.db.conn().execute("UPDATE projects SET last_opened_unix = ?2 WHERE id = ?1", params![id, now() as i64])?;
        Ok(())
    }

    /// Forget a project; its folder is left alone.
    pub fn remove(&self, id: &str) -> Result<Project> {
        let p = self.get(id)?;
        self.db.conn().execute("DELETE FROM projects WHERE id = ?1", [&p.id])?;
        Ok(p)
    }

    /// All projects, most recently opened first.
    pub fn list(&self) -> Result<Vec<Project>> {
        let mut stmt = self.db.conn().prepare(
            "SELECT id, name, path, created_unix, last_opened_unix FROM projects
             ORDER BY last_opened_unix DESC, name",
        )?;
        let rows = stmt.query_map([], |r| {
            let path: String = r.get(2)?;
            Ok(Project {
                id: r.get(0)?,
                name: r.get(1)?,
                exists: Path::new(&path).is_dir(),
                path,
                created_unix: r.get::<_, i64>(3)? as u64,
                last_opened_unix: r.get::<_, i64>(4)? as u64,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registry() -> Registry {
        Registry::with(Db::memory().expect("db")).expect("registry")
    }

    #[test]
    fn slugs() {
        assert_eq!(slug("  My Shop! v2 "), "my-shop-v2");
        assert_eq!(slug("متجر"), "project");
        assert_eq!(slug("a--b"), "a-b");
    }

    #[test]
    fn create_writes_the_shell_and_registers() {
        let home = tempfile::tempdir().expect("home");
        let reg = registry();
        let p = reg.create("My Shop", home.path()).expect("create");
        assert_eq!(p.name, "My Shop");
        assert!(p.exists && p.path.ends_with("my-shop"), "{}", p.path);
        let shell = Path::new(&p.path).join(".nasaq");
        let pf: ProjectFile =
            toml::from_str(&std::fs::read_to_string(shell.join("project.toml")).expect("file")).expect("toml");
        assert_eq!((pf.id.as_str(), pf.name.as_str()), (p.id.as_str(), "My Shop"));
        assert!(std::fs::read_to_string(shell.join(".gitignore")).expect("ignore").contains("local/"));
        assert_eq!(reg.list().expect("list"), vec![p.clone()]);

        std::fs::write(Path::new(&p.path).join("x.txt"), "x").expect("write");
        assert!(matches!(reg.create("My Shop", home.path()), Err(ProjectError::NotEmpty(_))));
        assert!(matches!(reg.create("  ", home.path()), Err(ProjectError::EmptyName)));
    }

    #[test]
    fn add_keeps_existing_files_and_is_idempotent() {
        let dir = tempfile::tempdir().expect("dir");
        let app = dir.path().join("app");
        std::fs::create_dir_all(app.join(".nasaq")).expect("dirs");
        std::fs::write(app.join(".nasaq").join(".gitignore"), "mine\n").expect("write");
        let reg = registry();
        let a = reg.add(&app).expect("add");
        let b = reg.add(&app).expect("add again");
        assert_eq!(a.id, b.id);
        assert_eq!(a.name, "app");
        assert_eq!(std::fs::read_to_string(app.join(".nasaq").join(".gitignore")).expect("read"), "mine\n");
        assert_eq!(reg.list().expect("list").len(), 1);
        assert_eq!(reg.find(&app).expect("find").map(|p| p.id), Some(a.id.clone()));
        assert!(matches!(reg.add(&app.join("missing")), Err(ProjectError::NotAFolder(_))));
    }

    #[test]
    fn remove_forgets_but_keeps_the_folder_and_prefixes_work() {
        let home = tempfile::tempdir().expect("home");
        let reg = registry();
        let p = reg.create("shop", home.path()).expect("create");
        assert_eq!(reg.get(&p.id[..6]).expect("prefix").id, p.id);
        reg.remove(&p.id).expect("remove");
        assert!(reg.list().expect("list").is_empty());
        assert!(Path::new(&p.path).is_dir(), "folder kept");
        assert!(matches!(reg.remove(&p.id), Err(ProjectError::Unknown(_))));
    }

    #[test]
    fn missing_folders_are_marked() {
        let home = tempfile::tempdir().expect("home");
        let reg = registry();
        let p = reg.create("gone", home.path()).expect("create");
        std::fs::remove_dir_all(&p.path).expect("remove");
        assert!(!reg.list().expect("list")[0].exists);
    }
}
