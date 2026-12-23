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

    /// `git args…`; `Err` with Git's message when it exits non-zero. A command another Git holds a
    /// lock against is tried again for a while; a lock on a NASAQ branch left by a Git that died
    /// (killed with its engine) is removed once it is [`STALE_LOCK`] old.
    pub async fn run(&self, args: &[&str]) -> Result<String, ExecError> {
        let start = std::time::Instant::now();
        let mut wait = Duration::from_millis(100);
        loop {
            let out = self.raw(args, 120).await?;
            if out.ok() {
                return Ok(out.stdout);
            }
            if out.timed_out {
                return Err(ExecError::Git(format!("git {} timed out", args.join(" "))));
            }
            let text = format!("{}\n{}", out.stderr, out.stdout);
            if let Some(lock) = held_lock(&text).map(|l| self.dir.join(l))
                && start.elapsed() < LOCK_PATIENCE
            {
                if nasaq_lock(&lock) && lock_age(&lock).is_some_and(|a| a >= STALE_LOCK) {
                    let _ = std::fs::remove_file(&lock);
                } else {
                    tokio::time::sleep(wait).await;
                    wait = (wait * 2).min(Duration::from_secs(1));
                }
                continue;
            }
            return Err(ExecError::Git(format!("git {}: {}", args.join(" "), out.tail(600))));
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
        let _lock = self.worktree_lock().await;
        if path.exists() {
            self.remove_worktree(path).await;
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
        let _lock = self.worktree_lock().await;
        if path.exists() {
            self.remove_worktree(path).await;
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
        let _lock = self.worktree_lock().await;
        self.remove_worktree(path).await;
    }

    /// Holds the repository's worktree lock while worktrees are added, removed or pruned.
    /// Builders in parallel lanes do this at the same time, and `git worktree prune` deletes the
    /// records of a worktree another lane is still adding (its `gitdir` isn't written yet), which
    /// fails that `git worktree add`. The lock is a file in Git's common folder, made with
    /// `create_new`, so it holds across processes too. It names its process: a lock whose process
    /// is gone (an engine killed while holding it) is stale at once, any lock after two minutes.
    async fn worktree_lock(&self) -> WorktreeLock {
        let common = self.run(&["rev-parse", "--git-common-dir"]).await.unwrap_or_else(|_| ".git".into());
        let common = PathBuf::from(common.trim());
        let path = if common.is_absolute() { common } else { self.dir.join(common) }.join("nasaq-worktrees.lock");
        let start = std::time::Instant::now();
        loop {
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut f) => {
                    use std::io::Write;
                    let _ = f.write_all(std::process::id().to_string().as_bytes());
                    return WorktreeLock { path: Some(path) };
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    let age = std::fs::metadata(&path)
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| t.elapsed().ok())
                        .unwrap_or_default();
                    let owner = std::fs::read_to_string(&path).ok().and_then(|t| t.trim().parse::<u32>().ok());
                    let gone = match owner {
                        Some(pid) => pid != std::process::id() && !nasaq_platform::process::is_running(pid),
                        // Just made, its process id not written yet.
                        None => age > Duration::from_secs(5),
                    };
                    let stale = gone || age > Duration::from_secs(120);
                    if stale {
                        let _ = std::fs::remove_file(&path);
                        continue;
                    }
                    if start.elapsed() > Duration::from_secs(180) {
                        // Better to go on than to stall a run on a lock nobody releases.
                        return WorktreeLock { path: None };
                    }
                    tokio::time::sleep(Duration::from_millis(25)).await;
                }
                // No lock possible (a read-only Git folder): go on unlocked, as before.
                Err(_) => return WorktreeLock { path: None },
            }
        }
    }

    async fn remove_worktree(&self, path: &Path) {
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

    /// The best common ancestor of `a` and `b`.
    pub async fn merge_base(&self, a: &str, b: &str) -> Result<String, ExecError> {
        Ok(self.run(&["merge-base", a, b]).await?.trim().to_string())
    }

    /// Whether commit `a` is `b` or an ancestor of it.
    pub async fn is_ancestor(&self, a: &str, b: &str) -> bool {
        self.raw(&["merge-base", "--is-ancestor", a, b], 60).await.is_ok_and(|o| o.ok())
    }

    /// The files that conflict when `theirs` is merged into `ours` (empty: it merges cleanly).
    pub async fn conflicts(&self, ours: &str, theirs: &str) -> Result<Vec<String>, ExecError> {
        let out = self.raw(&["merge-tree", "--write-tree", "--name-only", "--no-messages", ours, theirs], 120).await?;
        if out.ok() {
            return Ok(Vec::new());
        }
        if out.timed_out || out.stdout.trim().is_empty() {
            return Err(ExecError::Git(format!("git merge-tree: {}", out.tail(400))));
        }
        let mut files: Vec<String> =
            out.stdout.lines().skip(1).map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect();
        files.dedup();
        Ok(files)
    }

    /// The merge commit on `branch` whose second parent is `head`, if `head` was merged into it.
    pub async fn merge_of(&self, branch: &str, head: &str) -> Option<String> {
        let out = self.run(&["log", "--merges", "--format=%H %P", branch]).await.ok()?;
        out.lines().find_map(|l| {
            let mut p = l.split_whitespace();
            let sha = p.next()?;
            p.any(|x| x == head).then(|| sha.to_string())
        })
    }

    /// The merge commits on `branch` after `base`, oldest first: `(sha, parents, unix, brick)` with
    /// the brick from the `Nasaq-Brick:` trailer.
    pub async fn merges(&self, base: &str, branch: &str) -> Vec<(String, Vec<String>, u64, String)> {
        let range = format!("{base}..{branch}");
        let fmt = "--format=%H%x09%P%x09%ct%x09%(trailers:key=Nasaq-Brick,valueonly,separator=%x20)";
        let Ok(out) = self.run(&["log", "--merges", "--reverse", fmt, &range]).await else { return Vec::new() };
        out.lines()
            .filter_map(|l| {
                let mut p = l.splitn(4, '\t');
                let sha = p.next()?.to_string();
                let parents = p.next()?.split_whitespace().map(String::from).collect();
                let unix = p.next()?.parse().unwrap_or(0);
                Some((sha, parents, unix, p.next().unwrap_or("").trim().to_string()))
            })
            .collect()
    }

    /// In this worktree: moves the branch to `onto` and applies the changes from `from_base` to
    /// `from_head` on top, three-way; returns the files left with conflict markers. `patch` is a
    /// scratch file outside the worktree.
    pub async fn rebase_apply(
        &self,
        from_base: &str,
        from_head: &str,
        onto: &str,
        patch: &Path,
    ) -> Result<Vec<String>, ExecError> {
        let diff = self.run(&["diff", "--binary", "--no-color", "--no-ext-diff", from_base, from_head]).await?;
        self.run(&["reset", "-q", "--hard", onto]).await?;
        if diff.trim().is_empty() {
            return Ok(Vec::new());
        }
        nasaq_storage::write_atomic(patch, diff.as_bytes()).map_err(|e| ExecError::Git(e.to_string()))?;
        let p = patch.to_string_lossy().to_string();
        let out = self.raw(&["apply", "--3way", "--whitespace=nowarn", &p], 120).await?;
        let _ = std::fs::remove_file(patch);
        let unmerged = self.run(&["diff", "--name-only", "--diff-filter=U"]).await.unwrap_or_default();
        let files: Vec<String> = unmerged.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect();
        if !out.ok() && files.is_empty() {
            return Err(ExecError::Git(format!("git apply --3way: {}", out.tail(400))));
        }
        Ok(files)
    }
}

impl Git {
    // ---- delivery (G4, ADR 0026) ---------------------------------------------------------------

    /// Stages `paths` (forced past `.gitignore`: NASAQ's records) and commits them with `message`;
    /// `None` when nothing changed.
    pub async fn commit_paths(&self, message: &str, paths: &[String]) -> Result<Option<String>, ExecError> {
        for chunk in paths.chunks(50) {
            let mut args = vec!["add", "-f", "-A", "--"];
            args.extend(chunk.iter().map(String::as_str));
            self.run(&args).await?;
        }
        let staged = self.raw(&["diff", "--cached", "--quiet"], 60).await?;
        if staged.ok() {
            return Ok(None);
        }
        let mut args = self.identity().await;
        args.extend(["commit", "--no-verify", "-q", "-m", message]);
        self.run(&args).await?;
        Ok(Some(self.rev("HEAD").await?))
    }

    /// The repository's remotes.
    pub async fn remotes(&self) -> Vec<String> {
        self.run(&["remote"])
            .await
            .map(|o| o.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect())
            .unwrap_or_default()
    }

    /// The URL of remote `name` as configured (before any `insteadOf` rewrite).
    pub async fn remote_url(&self, name: &str) -> Option<String> {
        let key = format!("remote.{name}.url");
        self.run(&["config", "--get", &key]).await.ok().map(|u| u.trim().to_string()).filter(|u| !u.is_empty())
    }

    /// `git fetch <remote> <branch>`: the remote's branch, as `refs/remotes/<remote>/<branch>`.
    pub async fn fetch(&self, remote: &str, branch: &str) -> Result<String, ExecError> {
        let spec = format!("+refs/heads/{branch}:refs/remotes/{remote}/{branch}");
        let out = self.raw(&["fetch", "-q", "--no-tags", remote, &spec], 300).await?;
        if !out.ok() {
            return Err(ExecError::Git(format!("git fetch {remote} {branch}: {}", out.tail(400))));
        }
        Ok(format!("refs/remotes/{remote}/{branch}"))
    }

    /// `git push <remote> <branch>`, never forced: a remote branch that moved elsewhere fails it.
    pub async fn push(&self, remote: &str, branch: &str) -> Result<(), ExecError> {
        let spec = format!("refs/heads/{branch}:refs/heads/{branch}");
        let out = self.raw(&["push", "-q", "--no-verify", remote, &spec], 600).await?;
        if !out.ok() {
            return Err(ExecError::Git(format!("git push {remote} {branch}: {}", out.tail(600))));
        }
        Ok(())
    }

    /// Deletes branch `name`.
    pub async fn delete_branch(&self, name: &str) -> Result<(), ExecError> {
        self.run(&["branch", "-q", "-D", name]).await.map(|_| ())
    }

    /// Whether `path` (relative) is tracked in the index.
    pub async fn tracked(&self, path: &str) -> bool {
        self.raw(&["ls-files", "--error-unmatch", "--", path], 30).await.is_ok_and(|o| o.ok())
    }

    /// The content of `path` at `rev`, if it is there.
    pub async fn show_bytes(&self, rev: &str, path: &str) -> Option<Vec<u8>> {
        self.run(&["show", &format!("{rev}:{path}")]).await.ok().map(String::into_bytes)
    }

    /// The branches checked out in any worktree of the repository.
    pub async fn checked_out(&self) -> Vec<String> {
        self.run(&["worktree", "list", "--porcelain"])
            .await
            .map(|o| o.lines().filter_map(|l| l.strip_prefix("branch refs/heads/")).map(String::from).collect())
            .unwrap_or_default()
    }

    /// Merges `branch` into the branch checked out here with a merge commit (`--no-ff`); a merge
    /// that fails is aborted, leaving the branch and the work tree as they were.
    pub async fn merge_here(&self, branch: &str, message: &str) -> Result<String, ExecError> {
        let mut args = self.identity().await;
        args.extend(["merge", "--no-ff", "--no-edit", "--no-verify", "-q", "-m", message, branch]);
        let out = self.raw(&args, 300).await?;
        if !out.ok() {
            let _ = self.raw(&["merge", "--abort"], 60).await;
            return Err(ExecError::Git(format!("git merge {branch}: {}", out.tail(600))));
        }
        self.rev("HEAD").await
    }
}

/// How long a command waits for another Git's lock before it fails.
const LOCK_PATIENCE: Duration = Duration::from_secs(15);

/// A lock on a NASAQ branch this old belongs to a Git that died: a live one holds it for
/// milliseconds.
pub const STALE_LOCK: Duration = Duration::from_secs(5);

/// The lock file Git's message says it couldn't create because it exists
/// (`Unable to create '<path>.lock': File exists.`).
fn held_lock(text: &str) -> Option<PathBuf> {
    let rest = &text[text.find("Unable to create '")? + "Unable to create '".len()..];
    let path = &rest[..rest.find("': File exists")?];
    path.ends_with(".lock").then(|| PathBuf::from(path))
}

/// Whether `lock` guards a NASAQ branch (`refs/heads/nasaq/…` or its reflog), which only NASAQ
/// writes; a person's own locks (the index, their branches) are never removed.
fn nasaq_lock(lock: &Path) -> bool {
    let p = lock.to_string_lossy().replace('\\', "/");
    p.ends_with(".lock") && (p.contains("/refs/heads/nasaq/") || p.contains("/logs/refs/heads/nasaq/"))
}

fn lock_age(lock: &Path) -> Option<Duration> {
    std::fs::metadata(lock).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok())
}

/// The repository's worktree lock, released when dropped.
struct WorktreeLock {
    path: Option<PathBuf>,
}

impl Drop for WorktreeLock {
    fn drop(&mut self) {
        if let Some(p) = &self.path {
            let _ = std::fs::remove_file(p);
        }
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
    async fn a_worktree_lock_left_by_a_dead_process_is_taken_over_at_once() {
        // An engine killed while holding the lock leaves the file behind.
        let (_dir, g) = repo().await;
        let mut child =
            std::process::Command::new("git").arg("--version").stdout(std::process::Stdio::null()).spawn().unwrap();
        let dead = child.id();
        child.wait().unwrap();
        std::fs::write(g.dir().join(".git/nasaq-worktrees.lock"), dead.to_string()).unwrap();
        let data = tempfile::tempdir().unwrap();
        let t = std::time::Instant::now();
        g.worktree_add(&data.path().join("w"), "nasaq/run-0001-w", "main").await.unwrap();
        assert!(t.elapsed() < Duration::from_secs(20), "not held up by a dead lock: {:?}", t.elapsed());
        g.worktree_remove(&data.path().join("w")).await;
    }

    #[tokio::test]
    async fn a_branch_lock_left_by_a_killed_git_is_cleared_and_a_persons_lock_is_not() {
        // A Git killed with its engine leaves `refs/heads/<branch>.lock`; the next engine's
        // `git worktree add -b` for that branch failed with "cannot lock ref" and blocked the brick.
        let (_dir, g) = repo().await;
        let refs = g.dir().join(".git/refs/heads/nasaq");
        std::fs::create_dir_all(&refs).unwrap();
        let lock = refs.join("run-0001-1.1.1.5.lock");
        std::fs::write(&lock, "").unwrap();
        let old = std::time::SystemTime::now() - Duration::from_secs(60);
        std::fs::File::options().write(true).open(&lock).unwrap().set_modified(old).unwrap();
        let data = tempfile::tempdir().unwrap();
        g.worktree_add(&data.path().join("w"), "nasaq/run-0001-1.1.1.5", "main").await.unwrap();
        assert!(g.branch_exists("nasaq/run-0001-1.1.1.5").await && !lock.exists());
        g.worktree_remove(&data.path().join("w")).await;
        // A lock on a person's branch stays, however old: the command fails instead.
        let theirs = g.dir().join(".git/refs/heads/feature.lock");
        std::fs::write(&theirs, "").unwrap();
        std::fs::File::options().write(true).open(&theirs).unwrap().set_modified(old).unwrap();
        assert!(g.run(&["branch", "feature", "main"]).await.is_err());
        assert!(theirs.exists());
    }

    #[test]
    fn the_lock_in_gits_message_is_found() {
        let msg = "fatal: cannot lock ref 'refs/heads/nasaq/run-0001-1.1.1.5': Unable to create \
                   'C:/p/.git/refs/heads/nasaq/run-0001-1.1.1.5.lock': File exists.\n\nAnother git process";
        let lock = held_lock(msg).unwrap();
        assert_eq!(lock, PathBuf::from("C:/p/.git/refs/heads/nasaq/run-0001-1.1.1.5.lock"));
        assert!(nasaq_lock(&lock));
        assert!(!nasaq_lock(Path::new("C:/p/.git/index.lock")));
        assert!(held_lock("fatal: not a git repository").is_none());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn worktrees_added_and_removed_in_parallel_all_succeed() {
        // Parallel lanes add and remove worktrees at once; an unlocked `git worktree prune` in
        // one of them deleted the records of a worktree another was still adding.
        let (_dir, g) = repo().await;
        let data = tempfile::tempdir().unwrap();
        for round in 0..3 {
            let jobs: Vec<_> = (0..6)
                .map(|i| {
                    let (g, path) = (g.clone(), data.path().join(format!("w{i}")));
                    tokio::spawn(async move {
                        let added = g.worktree_add(&path, &format!("nasaq/run-0001-{i}"), "main").await;
                        let checkout = path.with_extension("verify");
                        let detached = g.worktree_detached(&checkout, "main").await;
                        g.worktree_remove(&checkout).await;
                        g.worktree_remove(&path).await;
                        (added, detached)
                    })
                })
                .collect();
            for j in jobs {
                let (added, detached) = j.await.unwrap();
                assert!(added.is_ok() && detached.is_ok(), "round {round}: {added:?} {detached:?}");
            }
        }
        assert!(!g.dir().join(".git/nasaq-worktrees.lock").exists(), "the lock is released");
    }

    #[tokio::test]
    async fn conflicts_are_named_rebased_three_way_and_merges_found_once() {
        let (_dir, g) = repo().await;
        let base = g.rev("HEAD").await.unwrap();
        g.create_branch("nasaq/run-0001", &base).await.unwrap();
        let data = tempfile::tempdir().unwrap();
        // Two bricks change the same line of a.txt from the same base.
        let (wa, wb) = (data.path().join("a"), data.path().join("b"));
        g.worktree_add(&wa, "nasaq/run-0001-a", "nasaq/run-0001").await.unwrap();
        g.worktree_add(&wb, "nasaq/run-0001-b", "nasaq/run-0001").await.unwrap();
        std::fs::write(wa.join("a.txt"), "one from a\n").unwrap();
        std::fs::write(wa.join("only-a.txt"), "a\n").unwrap();
        let ha = Git::new(&wa).commit_all("a").await.unwrap().unwrap();
        std::fs::write(wb.join("a.txt"), "one from b\n").unwrap();
        std::fs::write(wb.join("only-b.txt"), "b\n").unwrap();
        let hb = Git::new(&wb).commit_all("b").await.unwrap().unwrap();
        assert!(g.conflicts(&base, &ha).await.unwrap().is_empty(), "a merges cleanly first");
        let ma = g.merge_into("nasaq/run-0001", "nasaq/run-0001-a", "merge a").await.unwrap();
        let tip = g.rev("nasaq/run-0001").await.unwrap();
        assert!(g.is_ancestor(&ha, &tip).await && !g.is_ancestor(&hb, &tip).await);
        assert_eq!(g.merge_of("nasaq/run-0001", &ha).await.as_deref(), Some(ma.as_str()), "found, not merged again");
        assert_eq!(g.conflicts(&tip, &hb).await.unwrap(), ["a.txt"]);
        assert!(g.merge_into("nasaq/run-0001", "nasaq/run-0001-b", "merge b").await.is_err(), "never forced");
        assert_eq!(g.rev("nasaq/run-0001").await.unwrap(), tip, "the run branch didn't move");

        // Rebase and resolve: b's changes on the run branch's head, the conflict left marked.
        let w = Git::new(&wb);
        let files = w.rebase_apply(&base, &hb, &tip, &data.path().join("b.patch")).await.unwrap();
        assert_eq!(files, ["a.txt"]);
        let text = std::fs::read_to_string(wb.join("a.txt")).unwrap();
        assert!(text.contains("<<<<<<<") && text.contains("one from a") && text.contains("one from b"), "{text}");
        assert!(wb.join("only-a.txt").is_file() && wb.join("only-b.txt").is_file());
        std::fs::write(wb.join("a.txt"), "one from a and b\n").unwrap();
        w.commit_all("resolved").await.unwrap();
        g.merge_into("nasaq/run-0001", "nasaq/run-0001-b", "merge b").await.unwrap();
        let merges = g.merges(&base, "nasaq/run-0001").await;
        assert_eq!(merges.len(), 2);
        g.worktree_remove(&wa).await;
        g.worktree_remove(&wb).await;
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
