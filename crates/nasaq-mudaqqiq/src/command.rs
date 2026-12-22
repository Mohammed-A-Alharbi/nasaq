//! Acceptance and project checks: a command run by code in a folder (the builder's worktree for
//! its self-check, a clean checkout for verification), in a POSIX shell on every OS (Git's bash on
//! Windows, so one plan's checks mean the same everywhere; PowerShell only when Windows has no Git
//! bash), with a time limit,
//! without the engine's secret-looking environment variables, and stopped together with
//! everything it starts.

use std::process::Stdio;
use std::time::{Duration, Instant};

use nasaq_platform::process;
use nasaq_platform::shell::Shell;
use tokio::io::{AsyncRead, AsyncReadExt};

use crate::{CheckKind, CheckResult, Severity, secrets};

/// Default time limit of one check, in seconds (`[verify] timeout_secs`).
pub const DEFAULT_TIMEOUT_SECS: u64 = 600;
/// Most characters of output kept.
pub const TAIL_CHARS: usize = 4000;

/// A check to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckSpec {
    /// `acceptance:1`, `project:1`.
    pub id: String,
    pub kind: CheckKind,
    /// The acceptance item, or what the check is.
    pub text: String,
    pub command: String,
}

async fn read_all(pipe: Option<impl AsyncRead + Unpin>) -> Vec<u8> {
    let mut buf = Vec::new();
    if let Some(mut p) = pipe {
        let _ = p.read_to_end(&mut buf).await;
    }
    buf
}

/// Runs `spec` in `dir`, at most `timeout` seconds.
pub async fn run(spec: &CheckSpec, dir: &std::path::Path, timeout: u64) -> CheckResult {
    let started = Instant::now();
    let shell = Shell::posix().unwrap_or_else(Shell::detect);
    let mut cmd = shell.command(&spec.command);
    cmd.current_dir(dir).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    for (k, _) in std::env::vars() {
        if secrets::secret_var(&k) {
            cmd.env_remove(&k);
        }
    }
    let mut result = CheckResult {
        id: spec.id.clone(),
        kind: spec.kind,
        text: spec.text.clone(),
        command: Some(spec.command.clone()),
        ok: false,
        severity: Severity::Error,
        exit_code: None,
        timed_out: false,
        ms: 0,
        output_tail: String::new(),
        findings: Vec::new(),
    };
    let process::GuardedChild { mut child, tree, .. } = match process::spawn(&mut cmd, None) {
        Ok(g) => g,
        Err(e) => {
            result.output_tail = format!("could not start {}: {e}", shell.name());
            return result;
        }
    };
    let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
    let wait = async {
        tokio::join!(
            async {
                let status = child.wait().await;
                tree.kill();
                status
            },
            read_all(stdout),
            read_all(stderr),
        )
    };
    match tokio::time::timeout(Duration::from_secs(timeout.max(1)), wait).await {
        Ok((status, out, err)) => {
            let code = status.ok().and_then(|s| s.code());
            let mut text = String::from_utf8_lossy(&out).into_owned();
            let err = String::from_utf8_lossy(&err);
            if !err.trim().is_empty() {
                text.push_str("\n[stderr]\n");
                text.push_str(&err);
            }
            result.exit_code = code;
            result.ok = code == Some(0);
            result.output_tail = secrets::tail(&text, TAIL_CHARS);
        }
        Err(_) => {
            tree.kill();
            result.timed_out = true;
            result.output_tail = format!("timed out after {timeout}s and was stopped, with everything it started");
        }
    }
    result.ms = started.elapsed().as_millis() as u64;
    result
}

/// The acceptance checks of `brick` (items without a `check`, or with a `review: …` one, are left to
/// the review).
pub fn acceptance(brick: &nasaq_mimar::Node) -> Vec<CheckSpec> {
    brick
        .acceptance
        .iter()
        .enumerate()
        .filter_map(|(i, a)| {
            let c = a.check.as_deref()?.trim();
            (!c.is_empty() && nasaq_mimar::review_check(c).is_none()).then(|| CheckSpec {
                id: format!("acceptance:{}", i + 1),
                kind: CheckKind::Acceptance,
                text: a.text.clone(),
                command: c.to_string(),
            })
        })
        .collect()
}

/// The project's checks, `commands` in order, without the ones an acceptance item already runs.
pub fn project(commands: &[String], acceptance: &[CheckSpec]) -> Vec<CheckSpec> {
    commands
        .iter()
        .map(|c| c.trim())
        .filter(|c| !c.is_empty() && !acceptance.iter().any(|a| a.command == *c))
        .enumerate()
        .map(|(i, c)| CheckSpec {
            id: format!("project:{}", i + 1),
            kind: CheckKind::Project,
            text: format!("Project check `{c}`"),
            command: c.to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn review_checks_are_left_to_the_reviewer() {
        let mut b = nasaq_mimar::Node::new("1.1.1.1", nasaq_mimar::NodeType::Brick, "B");
        b.acceptance = vec![
            nasaq_mimar::Acceptance { text: "runs".into(), check: Some("cargo test".into()) },
            nasaq_mimar::Acceptance { text: "reads well".into(), check: Some("review: the docs read well".into()) },
        ];
        let specs = acceptance(&b);
        assert_eq!(specs.len(), 1);
        assert_eq!(specs[0].command, "cargo test");
    }

    use super::*;

    fn spec(cmd: &str) -> CheckSpec {
        CheckSpec { id: "acceptance:1".into(), kind: CheckKind::Acceptance, text: "t".into(), command: cmd.into() }
    }

    #[tokio::test]
    async fn a_check_passes_fails_and_times_out() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "hello").unwrap();
        let ok = run(&spec("git --version"), dir.path(), 30).await;
        assert!(ok.ok && ok.output_tail.contains("git version"), "{ok:?}");
        let bad = run(&spec("git definitely-not-a-command"), dir.path(), 30).await;
        assert!(!bad.ok && bad.exit_code.is_some_and(|c| c != 0), "{bad:?}");
        // Checks are bash on every OS (Git's bash on Windows).
        let sh = run(&spec("x=$((2+3)); test \"$x\" = 5 && grep -q hello a.txt"), dir.path(), 30).await;
        assert!(sh.ok, "{sh:?}");
        let t = run(&spec("sleep 20"), dir.path(), 1).await;
        assert!(t.timed_out && !t.ok, "{t:?}");
    }

    #[test]
    fn project_checks_leave_out_what_acceptance_runs() {
        let a = vec![spec("cargo test")];
        let p = project(&["cargo test".into(), "cargo clippy".into(), " ".into()], &a);
        assert_eq!(p.len(), 1);
        assert_eq!((p[0].id.as_str(), p[0].command.as_str()), ("project:1", "cargo clippy"));
    }
}
