//! MIMAR+ storage next to the plan (ADR 0020):
//!
//! ```text
//! .nasaq/plans/
//!   mimar-plus.yaml                  the current MIMAR+: the newest assignment revision
//!   assign-revisions/rev-0001.yaml   every assignment revision; written once, never changed
//!   gates.yaml                       G1 and G2 decisions (shared with the plan store)
//! ```
//!
//! Files are written atomically; a revision number is taken by linking the finished file into
//! place, so two processes can't both write rev N.

use std::path::{Path, PathBuf};

use crate::AssignError;
use crate::model::{MIMAR_PLUS_SCHEMA, MimarPlus};

/// The MIMAR+ files of one project.
#[derive(Debug, Clone)]
pub struct AssignStore {
    root: PathBuf,
}

impl AssignStore {
    /// The store of the project at `root`.
    pub fn new(root: &Path) -> Self {
        Self { root: root.to_path_buf() }
    }

    /// `.nasaq/plans/`.
    pub fn dir(&self) -> PathBuf {
        self.root.join(".nasaq").join("plans")
    }

    /// The current MIMAR+ file.
    pub fn current_path(&self) -> PathBuf {
        self.dir().join("mimar-plus.yaml")
    }

    /// Revision `rev`'s file.
    pub fn revision_path(&self, rev: u32) -> PathBuf {
        self.dir().join("assign-revisions").join(format!("rev-{rev:04}.yaml"))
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

    fn read(&self, path: &Path) -> Result<Option<MimarPlus>, AssignError> {
        match std::fs::read_to_string(path) {
            Ok(text) => serde_yaml::from_str(&text)
                .map(Some)
                .map_err(|e| AssignError::Yaml { path: path.to_path_buf(), message: e.to_string() }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(AssignError::Io { path: path.to_path_buf(), source: e }),
        }
    }

    /// Revision numbers on disk, ascending.
    pub fn revision_numbers(&self) -> Result<Vec<u32>, AssignError> {
        let dir = self.dir().join("assign-revisions");
        let entries = match std::fs::read_dir(&dir) {
            Ok(e) => e,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(AssignError::Io { path: dir, source: e }),
        };
        let mut out: Vec<u32> = entries
            .filter_map(|e| e.ok())
            .filter_map(|e| {
                let n = e.file_name().to_string_lossy().to_string();
                n.strip_prefix("rev-")?.strip_suffix(".yaml")?.parse().ok()
            })
            .collect();
        out.sort_unstable();
        Ok(out)
    }

    /// Revision `rev`.
    pub fn revision(&self, rev: u32) -> Result<MimarPlus, AssignError> {
        self.read(&self.revision_path(rev))?.ok_or(AssignError::NoRevision(rev))
    }

    /// Every revision, oldest first.
    pub fn revisions(&self) -> Result<Vec<MimarPlus>, AssignError> {
        self.revision_numbers()?.into_iter().map(|r| self.revision(r)).collect()
    }

    /// The current MIMAR+, if any.
    pub fn current(&self) -> Result<Option<MimarPlus>, AssignError> {
        self.read(&self.current_path())
    }

    /// Saves `plus` as the next revision: sets `rev`, `parent_rev` (the current revision) and
    /// `created_unix`, and makes it current.
    pub fn save(&self, mut plus: MimarPlus) -> Result<MimarPlus, AssignError> {
        let parent = self.current()?.map(|p| p.meta.rev);
        plus.mimar_plus = MIMAR_PLUS_SCHEMA;
        plus.meta.parent_rev = parent;
        if plus.meta.created_unix == 0 {
            plus.meta.created_unix = nasaq_mimar::store::now_unix();
        }
        for a in plus.assignments.values_mut() {
            a.stale = false;
        }
        let dir = self.dir().join("assign-revisions");
        std::fs::create_dir_all(&dir).map_err(|e| AssignError::Io { path: dir.clone(), source: e })?;
        for _ in 0..20 {
            let rev = self.revision_numbers()?.last().copied().unwrap_or(0) + 1;
            plus.meta.rev = rev;
            let text = serde_yaml::to_string(&plus)
                .map_err(|e| AssignError::Yaml { path: PathBuf::new(), message: e.to_string() })?;
            let tmp = dir.join(format!(".rev-{rev:04}.{}.tmp", std::process::id()));
            std::fs::write(&tmp, &text).map_err(|e| AssignError::Io { path: tmp.clone(), source: e })?;
            let path = self.revision_path(rev);
            let linked = std::fs::hard_link(&tmp, &path);
            let _ = std::fs::remove_file(&tmp);
            match linked {
                Ok(()) => {
                    nasaq_storage::write_atomic(&self.current_path(), text.as_bytes())?;
                    return Ok(plus);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(AssignError::Io { path, source: e }),
            }
        }
        Err(AssignError::Busy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn revisions_are_numbered_and_the_newest_is_current() {
        let d = tempfile::tempdir().unwrap();
        let s = AssignStore::new(d.path());
        assert!(s.current().unwrap().is_none());
        let plus = crate::testkit::plus();
        let one = s.save(plus.clone()).unwrap();
        assert_eq!((one.meta.rev, one.meta.parent_rev), (1, None));
        let two = s.save(plus).unwrap();
        assert_eq!((two.meta.rev, two.meta.parent_rev), (2, Some(1)));
        assert_eq!(s.current().unwrap().unwrap().meta.rev, 2);
        assert_eq!(s.revision_numbers().unwrap(), [1, 2]);
        assert_eq!(s.relative(&s.revision_path(2)), ".nasaq/plans/assign-revisions/rev-0002.yaml");
        assert_eq!(s.revision(1).unwrap(), one);
        assert!(matches!(s.revision(9), Err(AssignError::NoRevision(9))));
    }
}
