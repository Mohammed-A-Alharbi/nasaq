//! A brick's outputs (ADR 0029): the files its commands leave in the worktree that Git ignores, such
//! as a virtual environment, `node_modules` or a pipeline's state. A merge doesn't carry them, so
//! they are kept next to the worktree between attempts (and across a crash), are in the checkout
//! the brick is verified in, and are moved into the project when the run is delivered (G4).
//! Caches (`__pycache__`, `.pytest_cache`…) and NASAQ's own `.nasaq/` aren't outputs.

use std::path::{Path, PathBuf};

use crate::git::Git;

/// Most entries kept for one brick; past it the rest are left out (and said so).
pub const MAX_ENTRIES: usize = 2_000;

/// Whether `rel` (a path from `git ls-files`, `/` separated) is a cache or NASAQ's own, not output.
fn skipped(rel: &str) -> bool {
    let rel = rel.trim_end_matches('/');
    rel.split('/').any(|part| {
        matches!(
            part,
            "__pycache__" | ".pytest_cache" | ".mypy_cache" | ".ruff_cache" | ".nasaq" | ".git" | ".DS_Store"
        )
    }) || rel.ends_with(".pyc")
        || rel.ends_with(".pyo")
}

/// Where brick `code`'s outputs in run `run` are kept, next to its worktree `wt`.
pub fn stash_of(wt: &Path) -> PathBuf {
    let name = wt.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    wt.with_file_name(format!("{name}.outputs"))
}

/// The outputs in the worktree `wt`: ignored, untracked entries (a folder that is ignored as a
/// whole is one entry, `name/`), without caches.
pub async fn list(wt: &Path) -> Vec<String> {
    let out = Git::new(wt)
        .run(&["ls-files", "--others", "--ignored", "--exclude-standard", "--directory", "-z"])
        .await
        .unwrap_or_default();
    out.split('\0')
        .map(str::trim)
        .filter(|p| !p.is_empty() && !skipped(p))
        .map(String::from)
        .take(MAX_ENTRIES)
        .collect()
}

/// Moves `from` to `to` (a rename, or a copy and delete across volumes), replacing what is there.
fn move_path(from: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if to.is_dir() {
        std::fs::remove_dir_all(to)?;
    } else if to.exists() {
        std::fs::remove_file(to)?;
    }
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    copy_tree(from, to)?;
    if from.is_dir() { std::fs::remove_dir_all(from) } else { std::fs::remove_file(from) }
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    if from.is_dir() {
        std::fs::create_dir_all(to)?;
        for e in std::fs::read_dir(from)? {
            let e = e?;
            copy_tree(&e.path(), &to.join(e.file_name()))?;
        }
        Ok(())
    } else {
        std::fs::copy(from, to).map(|_| ())
    }
}

/// The entries directly in `dir`, as paths under `rel` (`/` separated).
fn children(dir: &Path, rel: &str, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.filter_map(Result::ok) {
        let name = e.file_name().to_string_lossy().to_string();
        let r = if rel.is_empty() { name } else { format!("{rel}/{name}") };
        out.push(r);
    }
}

/// Moves the outputs of worktree `from` into the folder `to`, entry by entry (replacing what an
/// earlier stash held); how many entries moved.
pub async fn take(from: &Path, to: &Path) -> usize {
    let mut n = 0;
    for rel in list(from).await {
        let rel = rel.trim_end_matches('/');
        if move_path(&from.join(rel), &to.join(rel)).is_ok() {
            n += 1;
        }
    }
    n
}

/// Moves what the folder `from` holds into `to`, leaving whatever `to` has already: an existing
/// file is never replaced, an existing folder is merged into. The paths moved.
pub fn put(from: &Path, to: &Path) -> Vec<String> {
    let mut moved = Vec::new();
    put_in(from, to, "", &mut moved);
    moved
}

fn put_in(from: &Path, to: &Path, rel: &str, moved: &mut Vec<String>) {
    let mut entries = Vec::new();
    children(from, rel, &mut entries);
    for r in entries {
        let name = r.rsplit('/').next().unwrap_or(&r).to_string();
        let (src, dst) = (from.join(&name), to.join(&name));
        if dst.is_dir() && src.is_dir() {
            put_in(&src, &dst, &r, moved);
        } else if !dst.exists() && move_path(&src, &dst).is_ok() {
            moved.push(r);
        }
    }
}

/// Moves the outputs of worktree `wt` to its stash (after an attempt, or one a crash left).
pub async fn stash(wt: &Path) -> usize {
    if !wt.is_dir() {
        return 0;
    }
    take(wt, &stash_of(wt)).await
}

/// Puts the stashed outputs of `wt` back into the new worktree `wt` (before an attempt).
pub fn restore(wt: &Path) -> Vec<String> {
    let s = stash_of(wt);
    if !s.is_dir() {
        return Vec::new();
    }
    let moved = put(&s, wt);
    let _ = std::fs::remove_dir_all(&s);
    moved
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git(dir: &Path, args: &[&str]) {
        let ok = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@localhost"])
            .args(args)
            .current_dir(dir)
            .output()
            .unwrap()
            .status
            .success();
        assert!(ok, "git {args:?}");
    }

    #[tokio::test]
    async fn ignored_outputs_are_kept_between_attempts_and_delivered_without_replacing() {
        let dir = tempfile::tempdir().unwrap();
        let wt = dir.path().join("RUN-0001-1.1.1.1");
        std::fs::create_dir_all(wt.join("state")).unwrap();
        git(&wt, &["init", "-q"]);
        std::fs::write(wt.join(".gitignore"), "state/*\n!state/.gitkeep\n.venv/\n__pycache__/\n").unwrap();
        std::fs::write(wt.join("state/.gitkeep"), "").unwrap();
        git(&wt, &["add", "-A"]);
        git(&wt, &["commit", "-q", "-m", "base"]);
        std::fs::write(wt.join("state/step1.done"), "1").unwrap();
        std::fs::create_dir_all(wt.join(".venv/bin")).unwrap();
        std::fs::write(wt.join(".venv/pyvenv.cfg"), "home = x").unwrap();
        std::fs::create_dir_all(wt.join("__pycache__")).unwrap();
        std::fs::write(wt.join("__pycache__/a.pyc"), "x").unwrap();
        let mut found = list(&wt).await;
        found.sort();
        assert_eq!(found, [".venv/", "state/step1.done"]);

        assert_eq!(stash(&wt).await, 2);
        assert!(!wt.join("state/step1.done").exists() && stash_of(&wt).join("state/step1.done").is_file());
        let mut back = restore(&wt);
        back.sort();
        assert_eq!(back, [".venv", "state/step1.done"]);
        assert!(wt.join(".venv/pyvenv.cfg").is_file() && !stash_of(&wt).exists());

        // Delivery: the project's own files stay as they are.
        let project = dir.path().join("project");
        std::fs::create_dir_all(project.join("state")).unwrap();
        std::fs::write(project.join("state/step1.done"), "mine").unwrap();
        stash(&wt).await;
        let moved = put(&stash_of(&wt), &project);
        assert_eq!(moved, [".venv"]);
        assert_eq!(std::fs::read_to_string(project.join("state/step1.done")).unwrap(), "mine");
    }
}
