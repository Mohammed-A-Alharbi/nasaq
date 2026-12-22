//! Al-Mudaqqiq, the auditor (execution.md §3.3): verification in two layers, code first.
//!
//! 1. **Deterministic checks** ([`checks`], [`command`]): every acceptance check and the project's
//!    own checks, run by code in a clean checkout of the brick's commit; and the checks that read
//!    the diff: the touch set, forbidden paths, a secret scan ([`secrets`], from `nasaq-tools`) and false fixes
//!    (tests weakened, skipped or deleted to make a check pass, [`falsefix`]).
//! 2. **A review on a different model** ([`review`]): the prompt, the structured answer, and the
//!    rule that the reviewer is never the builder's model ([`review::pick_reviewer`]); with only
//!    one model the review runs on it and the brick's gate is raised to a person.
//!
//! The evidence pack ([`evidence`]) is what a person reviews. This crate changes no code and calls
//! no model itself: the caller (the `build` stage in `nasaq-banna`) runs Git and the model and
//! hands the results in. Storage and rules: ADR 0024.

pub mod checks;
pub mod command;
pub mod diff;
pub mod evidence;
pub mod falsefix;
pub mod review;
pub use nasaq_tools::secrets;

use serde::{Deserialize, Serialize};

pub use diff::{Diff, FileDiff, FileStat, FileStatus};
pub use evidence::Evidence;
pub use review::{Review, ReviewerChoice};

/// Why verification couldn't run.
#[derive(Debug, thiserror::Error)]
pub enum VerifyError {
    #[error(transparent)]
    Storage(#[from] nasaq_storage::StorageError),
    #[error("{path}: {message}")]
    Write { path: String, message: String },
}

/// What a check is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckKind {
    Acceptance,
    Project,
    TouchSet,
    ForbiddenPaths,
    SecretScan,
    FalseFix,
    DiffSize,
    /// A merge conflict left unresolved (M9).
    ConflictMarkers,
}

impl CheckKind {
    /// A failure of this kind blocks the brick (a person retries it) instead of a rework.
    pub fn blocks(self) -> bool {
        matches!(self, Self::TouchSet | Self::ForbiddenPaths | Self::SecretScan)
    }
}

/// Whether a failed check fails the brick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
}

/// Something a diff check found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    /// A stable id: `outside_touch_set`, `forbidden_path`, `anthropic_key`, `test_deleted`…
    pub rule: String,
    pub message: String,
}

/// One check's result (engine-protocol.md, "Verification").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CheckResult {
    /// `acceptance:<n>`, `project:<n>`, `touch_set`, `forbidden_paths`, `secret_scan`, `false_fix`, `diff_size`.
    pub id: String,
    pub kind: CheckKind,
    pub text: String,
    pub command: Option<String>,
    pub ok: bool,
    pub severity: Severity,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub ms: u64,
    /// At most 4000 characters, secrets hidden.
    pub output_tail: String,
    pub findings: Vec<Finding>,
}

impl CheckResult {
    /// A check that reads the diff, with these findings.
    pub fn diff_check(id: &str, kind: CheckKind, text: &str, severity: Severity, findings: Vec<Finding>) -> Self {
        Self {
            id: id.into(),
            kind,
            text: text.into(),
            command: None,
            ok: findings.is_empty() || severity == Severity::Warning,
            severity,
            exit_code: None,
            timed_out: false,
            ms: 0,
            output_tail: String::new(),
            findings,
        }
    }

    /// Whether this result fails the brick.
    pub fn fails(&self) -> bool {
        !self.ok && self.severity == Severity::Error
    }
}

/// The builder's completion report (the `banna` role's `brick_report`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CompletionReport {
    pub summary: String,
    #[serde(default)]
    pub changes: Vec<ReportChange>,
    #[serde(default)]
    pub acceptance: Vec<ReportItem>,
    #[serde(default)]
    pub checks_run: Vec<String>,
    #[serde(default)]
    pub risks: Vec<String>,
    #[serde(default)]
    pub follow_ups: Vec<String>,
    #[serde(default)]
    pub asas: Vec<String>,
    /// Acceptance items whose check the builder says can't pass without something the request
    /// forbids, with why: their failing checks go to the reviewer and a person, not back to the
    /// builder.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contested: Vec<Contested>,
}

/// An acceptance item the builder contests.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Contested {
    pub item: u32,
    pub why: String,
}

impl CompletionReport {
    /// Why acceptance check `id` (`acceptance:N`) is contested, if it is.
    pub fn contest(&self, id: &str) -> Option<&str> {
        let n: u32 = id.strip_prefix("acceptance:")?.parse().ok()?;
        self.contested.iter().find(|c| c.item == n && !c.why.trim().is_empty()).map(|c| c.why.as_str())
    }
}

/// `checks` with each failing acceptance check that `report` contests turned into a warning that
/// says so, and whether any was.
pub fn contested(checks: &mut [CheckResult], report: Option<&CompletionReport>) -> bool {
    let Some(r) = report else { return false };
    let mut any = false;
    for c in checks.iter_mut().filter(|c| c.kind == CheckKind::Acceptance && !c.ok) {
        if let Some(why) = r.contest(&c.id) {
            c.severity = Severity::Warning;
            c.text = format!("{} (contested by the builder: {why})", c.text);
            any = true;
        }
    }
    any
}

/// A changed path and why.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ReportChange {
    pub path: String,
    #[serde(default)]
    pub why: String,
}

/// How one acceptance item is met.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ReportItem {
    pub item: u32,
    #[serde(default)]
    pub how: String,
}

/// What layer 1 concluded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer1 {
    Passed,
    /// A check failed that a new attempt can fix.
    Rework,
    /// A touch-set, forbidden-path or secret finding: a person retries the brick.
    Blocked,
}

/// Layer 1's conclusion from its check results.
pub fn layer1(results: &[CheckResult]) -> Layer1 {
    if results.iter().any(|r| r.fails() && r.kind.blocks()) {
        Layer1::Blocked
    } else if results.iter().any(CheckResult::fails) {
        Layer1::Rework
    } else {
        Layer1::Passed
    }
}

/// The failed checks, as lines for the next attempt or a person.
pub fn findings_text(results: &[CheckResult]) -> String {
    let mut out = String::new();
    for r in results.iter().filter(|r| r.fails()) {
        out.push_str(&format!("- {} ({}) failed", r.id, r.text));
        if let Some(c) = &r.command {
            out.push_str(&format!(": `{c}`"));
            if r.timed_out {
                out.push_str(" timed out");
            } else if let Some(code) = r.exit_code {
                out.push_str(&format!(" exited {code}"));
            }
        }
        out.push('\n');
        for f in &r.findings {
            match f.line {
                Some(l) => out.push_str(&format!("  - {}:{l} {}: {}\n", f.path, f.rule, f.message)),
                None => out.push_str(&format!("  - {} {}: {}\n", f.path, f.rule, f.message)),
            }
        }
        if !r.output_tail.is_empty() {
            let tail = secrets::tail(&r.output_tail, 1500);
            out.push_str(&format!(
                "  output:\n{}\n",
                tail.lines().map(|l| format!("    {l}")).collect::<Vec<_>>().join("\n")
            ));
        }
    }
    out
}

#[cfg(test)]
mod contest_tests {
    use super::*;

    fn check(id: &str, kind: CheckKind) -> CheckResult {
        CheckResult {
            id: id.into(),
            kind,
            text: "The config check exits 0".into(),
            command: Some("python tools/check_config.py".into()),
            ok: false,
            severity: Severity::Error,
            exit_code: Some(1),
            timed_out: false,
            ms: 1,
            output_tail: String::new(),
            findings: Vec::new(),
        }
    }

    #[test]
    fn a_contested_acceptance_check_goes_to_the_reviewer_and_nothing_else_does() {
        let report = CompletionReport {
            summary: "Added the setting".into(),
            contested: vec![Contested { item: 2, why: "passing needs cleanup.py --all, which deletes outside".into() }],
            ..Default::default()
        };
        let mut checks = vec![
            check("acceptance:1", CheckKind::Acceptance),
            check("acceptance:2", CheckKind::Acceptance),
            check("project:1", CheckKind::Project),
        ];
        checks[2].id = "acceptance:2".into(); // a project check never counts as contested
        assert!(contested(&mut checks, Some(&report)));
        assert!(checks[0].fails(), "not contested");
        assert!(!checks[1].fails() && checks[1].text.contains("contested by the builder"));
        assert!(checks[2].fails());
        assert_eq!(layer1(&checks), Layer1::Rework);
        assert!(!contested(&mut [check("acceptance:1", CheckKind::Acceptance)], None));
    }
}
