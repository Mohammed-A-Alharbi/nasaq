//! Git for execution (execution.md §5): the run branch, a worktree per brick in NASAQ's data
//! folder, checkpoint commits, the brick's diff, and the merge into the run branch without checking
//! it out. Every command runs through `nasaq-platform` (no console window, stopped on a timeout),
//! with long paths on, no hooks, no signing prompt and no optional locks on reads. NASAQ's commits
//! use the person's Git identity when there is one, else `NASAQ <nasaq@localhost>`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use nasaq_muassis::{Cmd, CmdOut, System};
use nasaq_mudaqqiq::evidence::Commit;

use crate::ExecError;

/// Options every command gets: long paths (Windows), no hooks, no fsmonitor.
const BASE: [&str; 6] = ["-c", "core.longpaths=true", "-c", "core.hooksPath=", "-c", "core.fsmonitor=false"];

/// Runs Git in one folder.
#[derive(Debug, Clone)]
pub struct Git {
    dir: PathBuf,
}

impl Git {
    /// Git in `dir` (the project, or a worktree).
    pub fn new(dir: &Path) -> Self {
        Self { dir: dir.to_path_buf() }
    }

    /// The folder it runs in.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    async fn raw(&self, args: &[&str], secs: u64) -> Result<CmdOut, ExecError> {
        let mut all: Vec<&str> = BASE.to_vec();
        all.extend_from_slice(args);
        let cmd = Cmd::new("git", &all).cwd(&self.dir).timeout(secs);
        System.run(&cmd).await.map_err(ExecError::Git)
    }

    /// `git args…`; `Err` with Git's message when it exits non-zero.
    pub async fn run(&self, args: &[&str]) -> Result<String, ExecError> {
        let out = self.raw(args, 120).await?;
        if out.ok() {
            Ok(out.stdout)
        } else if out.timed_out {
            Err(ExecError::Git(format!("git {} timed out", args.join(" "))))
        } else {
            Err(ExecError::Git(format!("git {}: {}", args.join(" "), out.tail(600))))
        }
    }

    /// Whether `dir` is inside a Git work tree with at least one commit.
    pub async fn has_commits(&self) -> bool {
        self.raw(&["rev-parse", "--verify", "-q", "HEAD"], 30).await.is_ok_and(|o| o.ok())
    }

    /// The commit `rev` names.
    pub async fn rev(&self, rev: &str) -> Result<String, ExecError> {
        Ok(self.run(&["rev-parse", "--verify", &format!("{rev}^{{commit}}")]).await?.trim().to_string())
    }

    /// The checked-out branch, or `None` when `HEAD` is detached.
    pub async fn branch(&self) -> Option<String> {
        let out = self.raw(&["symbolic-ref", "--short", "-q", "HEAD"], 30).await.ok()?;
        out.ok().then(|| out.stdout.trim().to_string()).filter(|b| !b.is_empty())
    }

    /// Whether branch `name` exists.
    pub async fn branch_exists(&self, name: &str) -> bool {
        self.raw(&["show-ref", "--verify", "-q", &format!("refs/heads/{name}")], 30).await.is_ok_and(|o| o.ok())
    }

    /// Creates branch `name` at `at` (fails if it exists).
    pub async fn create_branch(&self, name: &str, at: &str) -> Result<(), ExecError> {
        self.run(&["branch", "--no-track", name, at]).await.map(|_| ())
    }

    /// Uncommitted changes (tracked and untracked), at most a count.
    pub async fn uncommitted(&self) -> usize {
        match self.raw(&["--no-optional-locks", "status", "--porcelain", "--untracked-files=normal"], 60).await {
            Ok(o) if o.ok() => o.stdout.lines().filter(|l| !l.trim().is_empty()).count(),
            _ => 0,
        }
    }

    /// The identity options for a commit: none when the person has one, else NASAQ's.
    async fn identity(&self) -> Vec<&'static str> {
        let has = self.raw(&["config", "user.email"], 30).await.is_ok_and(|o| o.ok() && !o.stdout.trim().is_empty());
        let mut v = vec!["-c", "commit.gpgsign=false"];
        if !has {
            v.extend(["-c", "user.name=NASAQ", "-c", "user.email=nasaq@localhost"]);
        }
        v
    }

    /// Commits everything in the work tree with `message`; `None` when there was nothing to commit.
    pub async fn commit_all(&self, message: &str) -> Result<Option<String>, ExecError> {
        self.run(&["add", "-A"]).await?;
        let staged = self.raw(&["diff", "--cached", "--quiet"], 60).await?;
        if staged.ok() {
            return Ok(None);
        }
        let mut args = self.identity().await;
        args.extend(["commit", "--no-verify", "-q", "-m", message]);
        self.run(&args).await?;
        Ok(Some(self.rev("HEAD").await?))
    }

    /// Commits the work tree's changes to the paths `keep` accepts, with `message`; the other
    /// changes stay out of the commit (and are lost when the worktree goes). Returns the commit,
    /// if there was one, and the paths left out.
    pub async fn commit_scoped(
        &self,
        message: &str,
        keep: &(dyn Fn(&str) -> bool + Sync),
    ) -> Result<(Option<String>, Vec<String>), ExecError> {
        self.run(&["add", "-A"]).await?;
        let staged = self.run(&["diff", "--cached", "--name-only", "-z", "--no-renames"]).await?;
        let out: Vec<String> =
            staged.split('\0').map(str::trim).filter(|p| !p.is_empty() && !keep(p)).map(String::from).collect();
        for chunk in out.chunks(50) {
            let mut args = vec!["reset", "-q", "--"];
            args.extend(chunk.iter().map(String::as_str));
            self.run(&args).await?;
        }
        let staged = self.raw(&["diff", "--cached", "--quiet"], 60).await?;
        if staged.ok() {
            return Ok((None, out));
        }
        let mut args = self.identity().await;
        args.extend(["commit", "--no-verify", "-q", "-m", message]);
        self.run(&args).await?;
        Ok((Some(self.rev("HEAD").await?), out))
    }

    /// The files a commit changed.
    pub async fn files_of(&self, sha: &str) -> Vec<String> {
        self.run(&["show", "--no-color", "--name-only", "--format=", sha])
            .await
            .map(|o| o.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect())
            .unwrap_or_default()
    }

    /// The diff from `base` to `head` (renames found).
    pub async fn diff(&self, base: &str, head: &str) -> Result<String, ExecError> {
        self.run(&["--no-optional-locks", "diff", "--no-color", "--no-ext-diff", "-M", base, head]).await
    }

    /// The commits after `base` up to `head`, oldest first.
    pub async fn log(&self, base: &str, head: &str) -> Vec<Commit> {
        let range = format!("{base}..{head}");
        let Ok(out) = self.run(&["log", "--reverse", "--format=%H%x09%ct%x09%s", &range]).await else {
            return Vec::new();
        };
        out.lines()
            .filter_map(|l| {
                let mut p = l.splitn(3, '\t');
                Some(Commit {
                    sha: p.next()?.to_string(),
                    unix: p.next()?.parse().unwrap_or(0),
                    message: p.next().unwrap_or("").to_string(),
                })
            })
            .collect()
    }

    /// Adds a worktree at `path` on a new branch `branch` from `start`, or on `branch` when it
    /// exists already (a rework); an old worktree left at `path` is removed first.
    pub async fn worktree_add(&self, path: &Path, branch: &str, start: &str) -> Result<(), ExecError> {
        if path.exists() {
            self.worktree_remove(path).await;
        }
        let _ = self.run(&["worktree", "prune"]).await;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| ExecError::io(parent, e))?;
        }
        let p = path.to_string_lossy().to_string();
        if self.branch_exists(branch).await {
            self.run(&["worktree", "add", "-q", &p, branch]).await.map(|_| ())
        } else {
            self.run(&["worktree", "add", "-q", "-b", branch, &p, start]).await.map(|_| ())
        }
    }

    /// Adds a clean, detached worktree of `commit` at `path` (the verifier's checkout).
    pub async fn worktree_detached(&self, path: &Path, commit: &str) -> Result<(), ExecError> {
        if path.exists() {
            self.worktree_remove(path).await;
        }
        let _ = self.run(&["worktree", "prune"]).await;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| ExecError::io(parent, e))?;
        }
        let p = path.to_string_lossy().to_string();
        self.run(&["worktree", "add", "-q", "--detach", &p, commit]).await.map(|_| ())
    }

    /// Removes the worktree at `path`, however it is: `git worktree remove --force`, retried while
    /// Windows still holds files open, then the folder itself and `git worktree prune`.
    pub async fn worktree_remove(&self, path: &Path) {
        let p = path.to_string_lossy().to_string();
        for i in 0..3 {
            if self.run(&["worktree", "remove", "--force", "--force", &p]).await.is_ok() || !path.exists() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(400 * (i + 1))).await;
        }
        for i in 0..3 {
            if !path.exists() || std::fs::remove_dir_all(path).is_ok() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(400 * (i + 1))).await;
        }
        let _ = self.run(&["worktree", "prune"]).await;
    }

    /// Merges `brick_branch` into `run_branch` with a merge commit, without checking either out
    /// (`git merge-tree --write-tree`, Git 2.38+): the run branch moves only if the merge is clean
    /// and nobody moved it meanwhile. Returns the merge commit.
    pub async fn merge_into(&self, run_branch: &str, brick_branch: &str, message: &str) -> Result<String, ExecError> {
        let ours = self.rev(run_branch).await?;
        let theirs = self.rev(brick_branch).await?;
        let out = self.raw(&["merge-tree", "--write-tree", "--no-messages", &ours, &theirs], 120).await?;
        let tree = out.stdout.lines().next().unwrap_or("").trim().to_string();
        if !out.ok() || tree.is_empty() {
            return Err(ExecError::Conflict(format!(
                "{brick_branch} doesn't merge cleanly into {run_branch}: {}",
                out.tail(400)
            )));
        }
        let mut args = self.identity().await;
        args.extend(["commit-tree", &tree, "-p", &ours, "-p", &theirs, "-m", message]);
        let merge = self.run(&args).await?.trim().to_string();
        self.run(&["update-ref", "-m", "nasaq: merge brick", &format!("refs/heads/{run_branch}"), &merge, &ours])
            .await?;
        Ok(merge)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn repo() -> (tempfile::TempDir, Git) {
        let dir = tempfile::tempdir().unwrap();
        let g = Git::new(dir.path());
        g.run(&["init", "-q", "-b", "main"]).await.unwrap();
        g.run(&["config", "user.email", "test@localhost"]).await.unwrap();
        g.run(&["config", "user.name", "Test"]).await.unwrap();
        g.run(&["config", "core.autocrlf", "false"]).await.unwrap();
        std::fs::write(dir.path().join("a.txt"), "one\n").unwrap();
        g.commit_all("init").await.unwrap();
        (dir, g)
    }

    async fn git_show_has(g: &Git, rev: &str, path: &str) -> bool {
        g.run(&["ls-tree", "-r", "--name-only", rev]).await.unwrap().lines().any(|l| l == path)
    }

    #[tokio::test]
    async fn a_brick_builds_in_a_worktree_and_merges_into_the_run_branch() {
        let (dir, g) = repo().await;
        let base = g.rev("HEAD").await.unwrap();
        g.create_branch("nasaq/run-0001", &base).await.unwrap();
        let data = tempfile::tempdir().unwrap();
        let wt = data.path().join("w").join("RUN-0001-1.1.1.1");
        g.worktree_add(&wt, "nasaq/run-0001-1.1.1.1", "nasaq/run-0001").await.unwrap();
        std::fs::write(wt.join("b.txt"), "two\n").unwrap();
        let w = Git::new(&wt);
        let c = w.commit_all("nasaq(1.1.1.1): add b").await.unwrap();
        assert!(c.is_some());
        assert_eq!(w.commit_all("nothing").await.unwrap(), None, "nothing left to commit");
        std::fs::write(wt.join("Cargo.lock"), "lock\n").unwrap();
        std::fs::write(wt.join("b.txt"), "two\nthree\n").unwrap();
        let (c, out) = w.commit_scoped("scoped", &|p| p == "b.txt").await.unwrap();
        assert!(c.is_some());
        assert_eq!(out, ["Cargo.lock"]);
        assert_eq!(w.files_of(c.as_deref().unwrap()).await, ["b.txt"]);
        assert_eq!(w.commit_scoped("again", &|p| p == "b.txt").await.unwrap(), (None, vec!["Cargo.lock".to_string()]));
        let head = w.rev("HEAD").await.unwrap();
        let diff = g.diff(&base, &head).await.unwrap();
        assert!(diff.contains("+two"));
        assert_eq!(g.log(&base, &head).await.len(), 2);
        assert_eq!(g.files_of(&head).await, ["b.txt"]);

        let verify = data.path().join("w").join("RUN-0001-1.1.1.1-verify");
        g.worktree_detached(&verify, &head).await.unwrap();
        assert!(verify.join("b.txt").is_file());
        g.worktree_remove(&verify).await;
        assert!(!verify.exists());

        let merge = g.merge_into("nasaq/run-0001", "nasaq/run-0001-1.1.1.1", "merge brick").await.unwrap();
        assert_eq!(g.rev("nasaq/run-0001").await.unwrap(), merge);
        assert_eq!(g.branch().await.as_deref(), Some("main"), "your branch is never checked out or moved");
        assert_eq!(g.rev("main").await.unwrap(), base);
        assert!(!dir.path().join("b.txt").exists());
        assert!(!git_show_has(&g, "nasaq/run-0001", "Cargo.lock").await, "left out of the brick");
        g.worktree_remove(&wt).await;
        assert!(!wt.exists());
    }
}
