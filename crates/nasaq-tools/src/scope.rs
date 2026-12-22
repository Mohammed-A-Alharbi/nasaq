//! A brick's write scope (execution.md §3.2, §7): the file tools may write only paths that match
//! the brick's touch set, and never NASAQ's own records or Git's, whatever the permission mode.
//! The same patterns let the verifier check a diff ([`TouchSet::matches`], [`protected`]).

use globset::{Glob, GlobBuilder, GlobSet, GlobSetBuilder};

/// Paths no builder writes, in any mode: Git's own folder, the plan, runs, evidence, NASAQ's local
/// data and the project's policy and settings (an agent can't change its own permissions).
pub const PROTECTED: [&str; 9] = [
    ".git",
    ".git/**",
    ".nasaq/plans/**",
    ".nasaq/runs/**",
    ".nasaq/evidence/**",
    ".nasaq/local/**",
    ".nasaq/policy.toml",
    ".nasaq/project.toml",
    ".nasaq/hiraf.lock",
];

fn glob(pattern: &str) -> Result<Glob, String> {
    GlobBuilder::new(pattern).literal_separator(true).build().map_err(|e| format!("`{pattern}`: {e}"))
}

fn set(patterns: &[String]) -> Result<GlobSet, String> {
    let mut b = GlobSetBuilder::new();
    for p in patterns {
        b.add(glob(p)?);
    }
    b.build().map_err(|e| e.to_string())
}

/// Whether `rel` (relative, `/`-separated) is one of the [`PROTECTED`] paths.
pub fn protected(rel: &str) -> bool {
    static SET: std::sync::OnceLock<Option<GlobSet>> = std::sync::OnceLock::new();
    let set = SET.get_or_init(|| set(&PROTECTED.map(String::from)).ok());
    let rel = rel.trim_start_matches("./");
    match set {
        Some(s) => s.is_match(rel),
        // The patterns are constants; if they ever failed to build, protect everything under them.
        None => rel.starts_with(".git") || rel.starts_with(".nasaq/"),
    }
}

/// A brick's touch set, glob-aware: `src/auth/**`, `src/main.rs`, `tests/`. A pattern ending in
/// `/`, or naming a folder without wildcards, covers everything under it.
#[derive(Debug, Clone)]
pub struct TouchSet {
    patterns: Vec<String>,
    set: GlobSet,
}

impl TouchSet {
    /// The touch set of `touches`; `Err` names a pattern that isn't a valid glob.
    pub fn new(touches: &[String]) -> Result<Self, String> {
        let mut all = Vec::new();
        for t in touches {
            let t = t.trim().trim_start_matches("./").replace('\\', "/");
            if t.is_empty() {
                continue;
            }
            if let Some(dir) = t.strip_suffix('/') {
                all.push(format!("{dir}/**"));
                continue;
            }
            all.push(t.clone());
            if !t.contains(['*', '?', '[', '{']) {
                all.push(format!("{t}/**"));
            }
        }
        Ok(Self { set: set(&all)?, patterns: touches.to_vec() })
    }

    /// The patterns as the brick lists them.
    pub fn patterns(&self) -> &[String] {
        &self.patterns
    }

    /// Whether `rel` (relative, `/`-separated) is inside the touch set.
    pub fn matches(&self, rel: &str) -> bool {
        self.set.is_match(rel.trim_start_matches("./"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn touch_sets_are_glob_aware_and_folders_cover_their_files() {
        let t = TouchSet::new(&["src/auth/**".into(), "src/main.rs".into(), "tests/".into(), "docs".into()]).unwrap();
        for ok in ["src/auth/login.rs", "src/auth/a/b.rs", "src/main.rs", "tests/x.rs", "docs/a/b.md"] {
            assert!(t.matches(ok), "{ok}");
        }
        for no in ["src/lib.rs", "src/authx.rs", "README.md", "src/main.rs.bak"] {
            assert!(!t.matches(no), "{no}");
        }
        let star = TouchSet::new(&["src/*.rs".into()]).unwrap();
        assert!(star.matches("src/a.rs") && !star.matches("src/deep/a.rs"), "* stays in one folder");
        assert!(TouchSet::new(&["src/[".into()]).is_err());
    }

    #[test]
    fn nasaqs_records_and_git_are_protected() {
        for p in [".git/config", ".nasaq/plans/mimar.yaml", ".nasaq/runs/RUN-0001/run.yaml", ".nasaq/policy.toml"] {
            assert!(protected(p), "{p}");
        }
        for p in ["src/main.rs", ".nasaq/hiraf/x/SKILL.md", ".gitignore", ".github/workflows/ci.yml"] {
            assert!(!protected(p), "{p}");
        }
    }
}
