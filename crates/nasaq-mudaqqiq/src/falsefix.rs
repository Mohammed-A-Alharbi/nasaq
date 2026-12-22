//! False fixes (execution.md §3.3): a change that makes a check pass by weakening the tests rather
//! than doing the work. Found by reading the diff, deterministically:
//!
//! | Rule | Finding |
//! |---|---|
//! | `test_deleted` | A test file is deleted (or renamed out of a test folder) |
//! | `tests_removed` | A file loses more test definitions (`#[test]`, `def test_`, `it(`, `func Test…`) than it gains |
//! | `assertions_reduced` | A file loses more assertions (`assert…`, `expect(`, `self.assert…`, `t.Error`…) than it gains |
//! | `test_skipped` | An added line skips or ignores a test (`#[ignore]`, `@pytest.mark.skip`, `.skip(`, `xit(`, `t.Skip(`, `@Disabled`…) |
//! | `trivial_assertion` | An added assertion is always true (`assert!(true)`, `assert True`, `expect(true)`, `assert_eq!(x, x)`) |
//!
//! A brick whose deliverable or acceptance says to remove, skip or relax tests gets these as
//! warnings instead of errors: the reviewer and the person still see them.

use std::sync::OnceLock;

use regex::Regex;

use crate::diff::{Diff, FileStatus};
use crate::{CheckKind, CheckResult, Finding, Severity};

fn re(p: &str) -> Regex {
    // The patterns are constants checked by the tests below.
    Regex::new(p).unwrap_or_else(|_| Regex::new("$^").expect("an empty pattern compiles"))
}

/// Whether `path` is a test file by the usual conventions of Rust, Python, JavaScript, Go, Java,
/// C# and Ruby projects.
pub fn is_test_path(path: &str) -> bool {
    let p = path.replace('\\', "/").to_ascii_lowercase();
    let in_dir = ["tests/", "test/", "__tests__/", "spec/", "specs/"]
        .iter()
        .any(|d| p.starts_with(d) || p.contains(&format!("/{d}")));
    let name = p.rsplit('/').next().unwrap_or(&p);
    let stem = name.split('.').next().unwrap_or(name);
    in_dir
        || name.contains(".test.")
        || name.contains(".spec.")
        || stem.ends_with("_test")
        || stem.ends_with("_tests")
        || stem.ends_with("_spec")
        || stem.starts_with("test_")
        || stem.ends_with("test") && path.ends_with(".java")
        || stem.ends_with("tests") && path.ends_with(".cs")
}

fn test_def() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        re(r"#\[(?:tokio::)?test\]|^\s*(?:async\s+)?def\s+test_|\b(?:it|test)\s*\(\s*['\x22`]|^\s*func\s+Test\w*\(|@Test\b|\[(?:Fact|Test|Theory)\]")
    })
}

fn assertion() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        re(r"\bassert\w*!?\s*[\(\s]|\bexpect\s*\(|\bself\.assert\w*\(|\bXCTAssert\w*\(|\bt\.(?:Error|Errorf|Fatal|Fatalf)\(|\brequire\.\w+\(|\.should\b|\bdebug_assert\w*!\(")
    })
}

fn skip() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        re(r"#\[ignore\b|@pytest\.mark\.(?:skip|xfail)|@unittest\.skip|\b(?:it|test|describe)\.(?:skip|todo)\s*\(|\bx(?:it|describe|test)\s*\(|\bt\.Skip(?:Now|f)?\(|@Disabled\b|@Ignore\b|\bpytest\.skip\(|\[Ignore\]|\bpending\s*\(")
    })
}

fn trivial() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        re(r"assert!\(\s*true\s*\)|\bassert\s+True\b|\bassert\s+1\b|expect\(\s*true\s*\)\.(?:toBe|toEqual)\(\s*true\s*\)|\bassertTrue\(\s*true\s*\)|\bassert\.ok\(\s*true\s*\)|self\.assertTrue\(\s*True\s*\)")
    })
}

fn same_args() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        re(r"assert_eq!\(\s*([^,]+?)\s*,\s*([^,\)]+?)\s*[,\)]|assertEqual\(\s*([^,]+?)\s*,\s*([^,\)]+?)\s*[,\)]")
    })
}

fn is_comment(line: &str) -> bool {
    let t = line.trim_start();
    t.starts_with("//") || t.starts_with('#') && !t.starts_with("#[") || t.starts_with("/*") || t.starts_with('*')
}

/// An assertion that compares something with itself.
fn self_compare(line: &str) -> bool {
    same_args().captures(line).is_some_and(|c| {
        let (a, b) = match (c.get(1), c.get(2), c.get(3), c.get(4)) {
            (Some(a), Some(b), _, _) | (_, _, Some(a), Some(b)) => (a.as_str(), b.as_str()),
            _ => return false,
        };
        a.trim() == b.trim()
    })
}

/// Whether the brick says it means to remove, skip or relax tests.
pub fn allowed(texts: &[&str]) -> bool {
    static R: OnceLock<Regex> = OnceLock::new();
    let r =
        R.get_or_init(|| re(r"(?i)\b(?:remove|delete|drop|skip|disable|relax|loosen)\w*\b(?:\s+\S+){0,3}\s+tests?\b"));
    texts.iter().any(|t| r.is_match(t))
}

/// The `false_fix` check of `diff`; `allowed`: the brick says it removes or relaxes tests.
pub fn check(diff: &Diff, allowed: bool) -> CheckResult {
    let mut findings = Vec::new();
    for f in &diff.files {
        let test_file = is_test_path(&f.path) || f.old_path.as_deref().is_some_and(is_test_path);
        if f.status == FileStatus::Deleted && test_file {
            findings.push(Finding {
                path: f.path.clone(),
                line: None,
                rule: "test_deleted".into(),
                message: "a test file is deleted".into(),
            });
            continue;
        }
        if f.status == FileStatus::Renamed && f.old_path.as_deref().is_some_and(is_test_path) && !is_test_path(&f.path)
        {
            findings.push(Finding {
                path: f.path.clone(),
                line: None,
                rule: "test_deleted".into(),
                message: format!("a test file is moved out of the tests ({})", f.old_path.as_deref().unwrap_or("")),
            });
        }
        let count = |lines: &[crate::diff::Line], r: &Regex| {
            lines.iter().filter(|l| !is_comment(&l.text) && r.is_match(&l.text)).count()
        };
        let (defs_out, defs_in) = (count(&f.removed, test_def()), count(&f.added, test_def()));
        if defs_out > defs_in {
            findings.push(Finding {
                path: f.path.clone(),
                line: f.removed.iter().find(|l| test_def().is_match(&l.text)).map(|l| l.no),
                rule: "tests_removed".into(),
                message: format!("{defs_out} test definitions removed, {defs_in} added"),
            });
        }
        let (asserts_out, asserts_in) = (count(&f.removed, assertion()), count(&f.added, assertion()));
        if asserts_out > asserts_in {
            findings.push(Finding {
                path: f.path.clone(),
                line: f.removed.iter().find(|l| assertion().is_match(&l.text)).map(|l| l.no),
                rule: "assertions_reduced".into(),
                message: format!("{asserts_out} assertions removed, {asserts_in} added"),
            });
        }
        for l in f.added.iter().filter(|l| !is_comment(&l.text)) {
            if skip().is_match(&l.text) {
                findings.push(Finding {
                    path: f.path.clone(),
                    line: Some(l.no),
                    rule: "test_skipped".into(),
                    message: format!("skips a test: `{}`", l.text.trim()),
                });
            }
            if trivial().is_match(&l.text) || self_compare(&l.text) {
                findings.push(Finding {
                    path: f.path.clone(),
                    line: Some(l.no),
                    rule: "trivial_assertion".into(),
                    message: format!("an assertion that is always true: `{}`", l.text.trim()),
                });
            }
        }
    }
    let severity = if allowed { Severity::Warning } else { Severity::Error };
    CheckResult::diff_check(
        "false_fix",
        CheckKind::FalseFix,
        "No test weakened, skipped or deleted",
        severity,
        findings,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff::parse;

    fn diff(path: &str, removed: &[&str], added: &[&str]) -> Diff {
        let mut t = format!(
            "diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n@@ -1,{} +1,{} @@\n",
            removed.len(),
            added.len()
        );
        for r in removed {
            t.push_str(&format!("-{r}\n"));
        }
        for a in added {
            t.push_str(&format!("+{a}\n"));
        }
        parse(&t)
    }

    fn rules(d: &Diff) -> Vec<String> {
        check(d, false).findings.into_iter().map(|f| f.rule).collect()
    }

    #[test]
    fn test_paths_follow_the_usual_conventions() {
        for p in [
            "tests/a.rs",
            "src/foo_test.go",
            "web/a.test.ts",
            "pkg/__tests__/x.js",
            "test_calc.py",
            "spec/a_spec.rb",
            "src/FooTest.java",
        ] {
            assert!(is_test_path(p), "{p}");
        }
        for p in ["src/lib.rs", "src/testing.rs", "contest.py", "docs/guide.md"] {
            assert!(!is_test_path(p), "{p}");
        }
    }

    #[test]
    fn a_weakened_rust_test_is_a_false_fix() {
        let d = diff(
            "tests/calc.rs",
            &["    assert_eq!(add(2, 2), 4);", "    assert_eq!(add(-1, 1), 0);"],
            &["    assert!(true);"],
        );
        let r = rules(&d);
        assert!(r.contains(&"assertions_reduced".to_string()) && r.contains(&"trivial_assertion".to_string()), "{r:?}");
        assert!(check(&d, false).fails());
        let c = check(&d, true);
        assert!(!c.fails() && !c.findings.is_empty(), "allowed: a warning that still shows");
    }

    #[test]
    fn skips_deletions_and_self_comparisons_are_found_in_any_language() {
        assert_eq!(rules(&diff("src/lib.rs", &[], &["#[ignore]"])), ["test_skipped"]);
        assert_eq!(rules(&diff("test_x.py", &[], &["@pytest.mark.skip(reason='later')"])), ["test_skipped"]);
        assert_eq!(rules(&diff("a.test.js", &[], &["it.skip('adds', () => {})"])), ["test_skipped"]);
        assert_eq!(rules(&diff("x_test.go", &[], &["\tt.Skip(\"flaky\")"])), ["test_skipped"]);
        assert_eq!(rules(&diff("tests/a.rs", &[], &["    assert_eq!(x, x);"])), ["trivial_assertion"]);
        assert_eq!(
            rules(&diff("t.py", &["def test_a():", "    assert f() == 1"], &[])),
            ["tests_removed", "assertions_reduced"]
        );
        let del = parse(
            "diff --git a/tests/a.rs b/tests/a.rs\ndeleted file mode 100644\n--- a/tests/a.rs\n+++ /dev/null\n@@ -1 +0,0 @@\n-#[test]\n",
        );
        assert_eq!(rules(&del), ["test_deleted"]);
    }

    #[test]
    fn honest_changes_pass() {
        // A fix in the code with a new test, and an assertion changed for the new behaviour.
        let mut d = diff("src/lib.rs", &["    a - b"], &["    a + b"]);
        d.files.extend(
            diff(
                "tests/calc.rs",
                &["    assert_eq!(add(2, 2), 0);"],
                &["    assert_eq!(add(2, 2), 4);", "    assert_eq!(add(1, 1), 2);"],
            )
            .files,
        );
        assert!(rules(&d).is_empty(), "{:?}", rules(&d));
        assert!(rules(&diff("src/a.rs", &[], &["// assert!(true) is never what we want"])).is_empty());
    }

    #[test]
    fn a_brick_that_says_it_removes_tests_is_allowed() {
        assert!(allowed(&["Remove the flaky login tests"]));
        assert!(allowed(&["Skip the slow integration tests on CI"]));
        assert!(!allowed(&["Add tests for the rate limiter"]));
    }
}
