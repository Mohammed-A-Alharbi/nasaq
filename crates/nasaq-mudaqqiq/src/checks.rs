//! The checks that read a brick's diff: the touch set, forbidden paths, a secret scan of the added
//! lines, false fixes ([`crate::falsefix`]) and the diff's size. They need no checkout and no
//! command; [`crate::command`] runs the acceptance and project checks.

use nasaq_mimar::Node;
use nasaq_tools::{TouchSet, protected};

use crate::diff::Diff;
use crate::{CheckKind, CheckResult, Finding, Severity, falsefix, secrets};

/// Above this many changed lines the diff gets a warning (mimar.md 1·1·1).
pub const DIFF_WARN_LINES: u32 = 400;

/// Files no brick may change besides NASAQ's own records: environment files and keys.
pub fn secret_file(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    name == ".env"
        || (name.starts_with(".env.") && !name.ends_with(".example") && !name.ends_with(".sample"))
        || ["id_rsa", "id_ed25519", "id_ecdsa", "id_dsa", ".netrc", ".npmrc", ".pypirc"].contains(&name.as_str())
        || [".pem", ".key", ".p12", ".pfx", ".keystore"].iter().any(|e| name.ends_with(e))
}

/// `touch_set`: every changed path matches the brick's `touches`.
pub fn touch_set(diff: &Diff, touches: &[String]) -> CheckResult {
    let findings = match TouchSet::new(touches) {
        Ok(set) => diff
            .paths()
            .into_iter()
            .filter(|p| !set.matches(p) && !protected(p))
            .map(|p| Finding {
                path: p.to_string(),
                line: None,
                rule: "outside_touch_set".into(),
                message: format!("changed, but not in the touch set ({})", touches.join(", ")),
            })
            .collect(),
        Err(e) => vec![Finding {
            path: String::new(),
            line: None,
            rule: "bad_touch_set".into(),
            message: format!("the brick's touch set isn't valid: {e}"),
        }],
    };
    CheckResult::diff_check(
        "touch_set",
        CheckKind::TouchSet,
        "Every changed path is in the touch set",
        Severity::Error,
        findings,
    )
}

/// `forbidden_paths`: NASAQ's and Git's records, environment files and keys are never changed.
pub fn forbidden_paths(diff: &Diff) -> CheckResult {
    let findings = diff
        .paths()
        .into_iter()
        .filter(|p| protected(p) || secret_file(p))
        .map(|p| Finding {
            path: p.to_string(),
            line: None,
            rule: "forbidden_path".into(),
            message: if protected(p) {
                "NASAQ's or Git's own record: a brick never changes it".into()
            } else {
                "a file that holds secrets or keys: never committed by a brick".into()
            },
        })
        .collect();
    CheckResult::diff_check(
        "forbidden_paths",
        CheckKind::ForbiddenPaths,
        "No forbidden path changed",
        Severity::Error,
        findings,
    )
}

/// `secret_scan`: no added line looks like a secret. The findings name the pattern, never the value.
pub fn secret_scan(diff: &Diff) -> CheckResult {
    let mut findings = Vec::new();
    for f in &diff.files {
        for l in &f.added {
            if let Some(rule) = secrets::find(&l.text) {
                findings.push(Finding {
                    path: f.path.clone(),
                    line: Some(l.no),
                    rule: rule.into(),
                    message: "an added line looks like a secret (value not shown)".into(),
                });
            }
        }
    }
    CheckResult::diff_check("secret_scan", CheckKind::SecretScan, "No secret in the diff", Severity::Error, findings)
}

/// `diff_size`: a warning above [`DIFF_WARN_LINES`] changed lines.
pub fn diff_size(diff: &Diff) -> CheckResult {
    let (added, removed) = diff.size();
    let mut r = CheckResult::diff_check(
        "diff_size",
        CheckKind::DiffSize,
        &format!("{added} lines added, {removed} removed in {} files", diff.files.len()),
        Severity::Warning,
        Vec::new(),
    );
    if added + removed > DIFF_WARN_LINES {
        r.ok = false;
        r.findings.push(Finding {
            path: String::new(),
            line: None,
            rule: "large_diff".into(),
            message: format!(
                "{} changed lines, above {DIFF_WARN_LINES}: consider splitting the brick",
                added + removed
            ),
        });
    }
    r
}

/// `conflict_markers`: no added line is a merge conflict marker (`<<<<<<< ` or `>>>>>>> `), left
/// after a rebase that wasn't resolved.
pub fn conflict_markers(diff: &Diff) -> CheckResult {
    let mut findings = Vec::new();
    for f in diff.files.iter().filter(|f| !f.binary) {
        for l in &f.added {
            let t = l.text.as_str();
            if t.starts_with("<<<<<<< ") || t.starts_with(">>>>>>> ") || t == "<<<<<<<" || t == ">>>>>>>" {
                findings.push(Finding {
                    path: f.path.clone(),
                    line: Some(l.no),
                    rule: "conflict_marker".into(),
                    message: "a merge conflict marker is left in the file".into(),
                });
            }
        }
    }
    CheckResult::diff_check(
        "conflict_markers",
        CheckKind::ConflictMarkers,
        "No merge conflict left unresolved",
        Severity::Error,
        findings,
    )
}

/// Every diff check for `brick`, in order.
pub fn diff_checks(diff: &Diff, brick: &Node) -> Vec<CheckResult> {
    let mut texts: Vec<&str> = vec![brick.deliverable.as_str(), brick.title.as_str()];
    texts.extend(brick.acceptance.iter().map(|a| a.text.as_str()));
    vec![
        touch_set(diff, &brick.touches),
        forbidden_paths(diff),
        secret_scan(diff),
        falsefix::check(diff, falsefix::allowed(&texts)),
        diff_size(diff),
        conflict_markers(diff),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff::parse;

    fn one(path: &str, added: &str) -> Diff {
        parse(&format!(
            "diff --git a/{path} b/{path}\nnew file mode 100644\n--- /dev/null\n+++ b/{path}\n@@ -0,0 +1 @@\n+{added}\n"
        ))
    }

    #[test]
    fn touch_set_and_forbidden_paths() {
        let d = one("src/other.rs", "x");
        let t = touch_set(&d, &["src/lib.rs".into()]);
        assert!(t.fails() && t.findings[0].path == "src/other.rs");
        assert!(!touch_set(&d, &["src/**".into()]).fails());
        let f = forbidden_paths(&one(".nasaq/plans/gates.yaml", "x"));
        assert!(f.fails());
        assert!(forbidden_paths(&one(".env", "A=1")).fails());
        assert!(!forbidden_paths(&one(".env.example", "A=")).fails());
        assert!(!forbidden_paths(&one("src/main.rs", "x")).fails());
    }

    #[test]
    fn secrets_are_found_without_showing_them() {
        let s = secret_scan(&one("src/cfg.rs", "const K: &str = \"sk-ant-api03-abcdefghijklmnopqrstuvwxyz\";"));
        assert!(s.fails());
        assert!(!serde_json::to_string(&s).unwrap().contains("abcdefghij"), "the value never shows");
        assert!(!secret_scan(&one("src/cfg.rs", "let key = std::env::var(\"API_KEY\");")).fails());
    }

    #[test]
    fn a_conflict_marker_left_fails() {
        assert!(conflict_markers(&one("src/a.rs", "<<<<<<< ours")).fails());
        assert!(conflict_markers(&one("src/a.rs", ">>>>>>> theirs")).fails());
        assert!(!conflict_markers(&one("README.md", "=======")).fails(), "a setext heading is fine");
        assert!(!conflict_markers(&one("src/a.rs", "let x = 1 << 2;")).fails());
    }

    #[test]
    fn a_large_diff_only_warns() {
        let body: String = (0..450).map(|i| format!("+line {i}\n")).collect();
        let d = parse(&format!("diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -0,0 +1,450 @@\n{body}"));
        let r = diff_size(&d);
        assert!(!r.ok && !r.fails() && r.severity == Severity::Warning);
    }
}
