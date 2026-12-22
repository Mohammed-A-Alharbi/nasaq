//! What an acceptance check command does, read from its text (mimar.md §9, W10 and W11): whether
//! it runs the project's whole test suite, and whether it judges a command by filtering its
//! output instead of by its exit status. Deterministic and shell-agnostic: the command is split
//! into its simple commands at `&&`, `||`, `;` and `|`.

/// The simple commands of `check`, each as its words (quotes removed).
fn segments(check: &str) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    let flat = check.replace("&&", "\n").replace("||", "\n").replace([';', '|'], "\n");
    for part in flat.lines() {
        let mut words: Vec<String> = Vec::new();
        let mut target = false;
        for w in part.split_whitespace() {
            // Redirections (`2>&1`, `> out.txt`, `</dev/null`) aren't arguments.
            let redirect = w.trim_start_matches(|c: char| c.is_ascii_digit() || c == '&');
            if target {
                target = false;
                continue;
            }
            if redirect.starts_with('>') || redirect.starts_with('<') {
                target = redirect.trim_start_matches(['>', '<', '&']).is_empty();
                continue;
            }
            let w = w.trim_matches(|c| c == '"' || c == '\'');
            if !w.is_empty() {
                words.push(w.to_string());
            }
        }
        if !words.is_empty() {
            out.push(words);
        }
    }
    out
}

/// Whether `w` names a Python interpreter (`python`, `python3`, `py`, a venv's `python.exe`).
fn is_python(w: &str) -> bool {
    let name = w.rsplit(['/', '\\']).next().unwrap_or(w).to_ascii_lowercase();
    let name = name.strip_suffix(".exe").unwrap_or(&name);
    name == "py"
        || name == "python"
        || name.strip_prefix("python").is_some_and(|v| v.chars().all(|c| c.is_ascii_digit() || c == '.'))
}

/// Positional arguments of `args` (not flags, not a flag's value for the flags in `valued`).
fn positional<'a>(args: &'a [String], valued: &[&str]) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut skip = false;
    for a in args {
        if skip {
            skip = false;
            continue;
        }
        if a.starts_with('-') {
            skip = valued.contains(&a.as_str());
            continue;
        }
        out.push(a.as_str());
    }
    out
}

/// Whether one simple command runs a whole test suite.
fn runs_suite(words: &[String]) -> bool {
    let w: Vec<&str> = words.iter().map(String::as_str).collect();
    let first = w.first().copied().unwrap_or("");
    let rest = &words[1.min(words.len())..];
    // python -m unittest [discover …] / python -m pytest …
    if is_python(first) {
        let Some(m) = w.iter().position(|x| *x == "-m") else { return false };
        let module = w.get(m + 1).copied().unwrap_or("");
        let args = &words[(m + 2).min(words.len())..];
        return match module {
            "unittest" => {
                let pos = positional(args, &["-s", "-t", "-p", "-k"]);
                let pattern = args.iter().any(|a| a == "-p" || a == "-k");
                pos.is_empty() || (pos == ["discover"] && !pattern)
            }
            "pytest" => pytest_suite(args),
            _ => false,
        };
    }
    match first {
        "pytest" | "py.test" => pytest_suite(rest),
        "cargo" => {
            w.get(1) == Some(&"test")
                && !rest
                    .iter()
                    .any(|a| matches!(a.as_str(), "-p" | "--package" | "--test" | "--lib" | "--doc" | "--bin"))
                && positional(&words[2.min(words.len())..], &["--features", "-j", "--target"]).is_empty()
        }
        "npm" | "pnpm" | "yarn" | "bun" => {
            let pos = positional(rest, &[]);
            (pos == ["test"] || pos == ["run", "test"] || pos == ["t"]) && !rest.iter().any(|a| a == "--")
        }
        "go" => w.get(1) == Some(&"test") && w.iter().any(|a| a.ends_with("...")),
        "make" => positional(rest, &[]) == ["test"],
        "dotnet" | "flutter" | "dart" => {
            w.get(1) == Some(&"test") && positional(&words[2.min(words.len())..], &[]).is_empty()
        }
        _ => false,
    }
}

fn pytest_suite(args: &[String]) -> bool {
    if args.iter().any(|a| a == "-k" || a.contains("::")) {
        return false;
    }
    positional(args, &["-c", "-p", "--rootdir", "-n", "--cov"])
        .iter()
        .all(|p| matches!(p.trim_end_matches('/'), "." | "tests" | "test" | "src"))
}

/// Whether `check` runs the project's whole test suite (`python -m unittest discover`, `pytest`,
/// `cargo test`, `npm test`, `go test ./...`) rather than the tests of one part.
pub fn whole_suite(check: &str) -> bool {
    segments(check).iter().any(|s| runs_suite(s))
}

/// The text filter `check` judges its command's output with (`grep`, `tail`, `wc`, `awk`…) after
/// a pipe, if it does: on Windows a program's output ends its lines in `\r\n`, so a pattern
/// anchored at the line's end doesn't match there.
pub fn output_filter(check: &str) -> Option<String> {
    let c = check.split("||").next().unwrap_or(check);
    let mut parts = c.split('|');
    parts.next()?;
    parts
        .filter_map(|p| p.split_whitespace().next().map(str::to_string))
        .find(|w| matches!(w.as_str(), "grep" | "egrep" | "tail" | "head" | "wc" | "awk" | "sed" | "tr" | "cut"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_suites_are_told_from_scoped_tests() {
        for whole in [
            "python -m unittest discover -s tests -t .",
            "python -m unittest",
            "python3 -m pytest -q",
            "pytest tests/",
            "cargo test",
            "cargo test --workspace",
            "npm test",
            "npm run test",
            "go test ./...",
            "cd app && python -m unittest discover 2>&1 | tail -n 1",
            ".venv/Scripts/python.exe -m unittest discover -s tests",
        ] {
            assert!(whole_suite(whole), "{whole}");
        }
        for scoped in [
            "python -m unittest tests.test_orders",
            "python -m unittest discover -s tests -p 'test_auth*.py'",
            "pytest tests/test_x.py",
            "pytest -k pagination",
            "cargo test -p nasaq-mimar",
            "cargo test renewals",
            "npm test -- auth.spec.ts",
            "test -f RUNNING.md",
            "python tools/coverage.py shop/pricing.py",
            "review: the docs read well",
        ] {
            assert!(!whole_suite(scoped), "{scoped}");
        }
    }

    #[test]
    fn output_filters_after_a_pipe_are_found() {
        assert_eq!(output_filter("python -m unittest 2>&1 | tail -n 1 | grep -q '^OK'").as_deref(), Some("tail"));
        assert_eq!(output_filter("grep -q foo a.txt"), None);
        assert_eq!(output_filter("python -m unittest tests.test_a"), None);
        assert_eq!(output_filter("cargo test || exit 1"), None);
    }
}
