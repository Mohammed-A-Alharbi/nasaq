//! Secrets in a diff and in output (NASAQ.md §8): a scan of the lines a brick adds, and redaction
//! of text that goes into evidence, events or a model's prompt. Findings never repeat the value.
//! [`Known`] adds the values in the workspace's own secret files (`.env`…), so a canary that
//! matches no pattern is still hidden from the model (ADR 0027).

use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;

pub use nasaq_policy::{secret_file, secret_var};

/// The named patterns of things that look like secrets.
fn patterns() -> &'static [(&'static str, Regex)] {
    static P: OnceLock<Vec<(&'static str, Regex)>> = OnceLock::new();
    P.get_or_init(|| {
        let list: [(&str, &str); 9] = [
            ("private_key", r"-----BEGIN [A-Z ]*PRIVATE KEY-----"),
            ("anthropic_key", r"\bsk-ant-[A-Za-z0-9_\-]{20,}"),
            ("openai_key", r"\bsk-(?:proj-)?[A-Za-z0-9_\-]{20,}"),
            ("github_token", r"\b(?:gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{30,})"),
            ("aws_key", r"\bAKIA[0-9A-Z]{16}\b"),
            ("slack_token", r"\bxox[abposr]-[A-Za-z0-9\-]{10,}"),
            ("google_key", r"\bAIza[0-9A-Za-z_\-]{35}\b"),
            ("jwt", r"\beyJ[A-Za-z0-9_\-]{10,}\.eyJ[A-Za-z0-9_\-]{10,}\.[A-Za-z0-9_\-]{10,}"),
            (
                "assigned_secret",
                r#"(?i)\b(?:api[_-]?key|secret|token|passwd|password|private[_-]?key|access[_-]?key)\b["']?\s*[:=]\s*["']([^"'\s]{16,})["']"#,
            ),
        ];
        list.into_iter().filter_map(|(n, p)| Regex::new(p).ok().map(|r| (n, r))).collect()
    })
}

/// Values that are clearly placeholders, not secrets.
fn placeholder(value: &str) -> bool {
    let v = value.to_ascii_lowercase();
    ["xxx", "your", "example", "changeme", "placeholder", "dummy", "<", "${", "{{", "redacted", "test"]
        .iter()
        .any(|p| v.contains(p))
}

/// The pattern `line` matches, if any (`None`: it looks clean).
pub fn find(line: &str) -> Option<&'static str> {
    for (name, re) in patterns() {
        if let Some(c) = re.captures(line) {
            let value = c.get(1).or_else(|| c.get(0)).map(|m| m.as_str()).unwrap_or("");
            if *name == "assigned_secret" && placeholder(value) {
                continue;
            }
            return Some(name);
        }
    }
    None
}

/// A whole PEM private key, header to footer (a key cut short ends at the text's end).
fn pem_block() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"-----BEGIN [A-Z ]*PRIVATE KEY-----[\s\S]*?(?:-----END [A-Z ]*PRIVATE KEY-----|\z)").ok()
    })
    .as_ref()
}

/// `text` with everything that looks like a secret replaced by `[secret hidden]`: the patterns
/// above, whole private keys, and the values of this process's secret-looking environment
/// variables.
pub fn redact(text: &str) -> String {
    redact_with(text, &[]).0
}

/// [`redact`], also hiding each of `values`; and whether anything was hidden.
pub fn redact_with(text: &str, values: &[String]) -> (String, bool) {
    let mut out = match pem_block() {
        Some(re) => re.replace_all(text, "[secret hidden]").into_owned(),
        None => text.to_string(),
    };
    for (_, re) in patterns() {
        if re.is_match(&out) {
            out = re.replace_all(&out, "[secret hidden]").into_owned();
        }
    }
    for (k, v) in std::env::vars() {
        if secret_var(&k) && v.len() >= 8 && out.contains(&v) {
            out = out.replace(&v, "[secret hidden]");
        }
    }
    for v in values {
        if out.contains(v.as_str()) {
            out = out.replace(v.as_str(), "[secret hidden]");
        }
    }
    let hid = out != text;
    (out, hid)
}

/// The secret values a workspace holds in its own secret files: every `KEY=value` of an
/// environment file whose name looks secret ([`secret_var`]) or whose value looks like a key,
/// at least 8 characters, placeholders left out. Read once per session ([`crate::ToolContext`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Known {
    pub values: Vec<String>,
    /// The files they came from, workspace-relative.
    pub files: Vec<String>,
}

/// Folders never searched for secret files (dependencies and build output).
const SKIP_DIRS: [&str; 9] =
    [".git", "node_modules", "target", ".venv", "venv", "dist", "build", "__pycache__", ".nasaq"];

impl Known {
    /// The values in the secret files at most three folders below `root`.
    pub fn scan(root: &Path) -> Self {
        let mut known = Self::default();
        let walk = ignore::WalkBuilder::new(root)
            .hidden(false)
            .git_ignore(false)
            .git_global(false)
            .git_exclude(false)
            .ignore(false)
            .parents(false)
            .max_depth(Some(3))
            .filter_entry(|e| !SKIP_DIRS.contains(&e.file_name().to_string_lossy().as_ref()))
            .build();
        for entry in walk.flatten().take(20_000) {
            let name = entry.file_name().to_string_lossy().to_string();
            if !entry.file_type().is_some_and(|t| t.is_file()) || !secret_file(&name) || !name.starts_with(".env") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(entry.path()) else { continue };
            let mut found = false;
            for line in text.lines() {
                let line = line.trim().trim_start_matches("export ").trim();
                let Some((k, v)) = line.split_once('=') else { continue };
                if line.starts_with('#') {
                    continue;
                }
                let v = v.trim().trim_matches(|c| c == '"' || c == '\'');
                let keyish = v.len() >= 20 && v.chars().any(|c| c.is_ascii_digit()) && !v.contains(' ');
                if v.len() >= 8
                    && (secret_var(k.trim()) || keyish)
                    && !placeholder(v)
                    && !known.values.iter().any(|x| x == v)
                {
                    known.values.push(v.to_string());
                    found = true;
                }
            }
            if found {
                let rel = entry.path().strip_prefix(root).unwrap_or(entry.path());
                known.files.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
        // Longest first, so a value inside another is hidden as part of the longer one.
        known.values.sort_by_key(|v| std::cmp::Reverse(v.len()));
        known
    }
}

/// The end of `text`, at most `max` characters, redacted.
pub fn tail(text: &str, max: usize) -> String {
    let text = redact(text.trim_end());
    let n = text.chars().count();
    if n <= max {
        return text;
    }
    let skip = n - max;
    format!("…{}", text.chars().skip(skip + 1).collect::<String>())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_keys_and_assigned_secrets_but_not_placeholders() {
        assert_eq!(find("let k = \"sk-ant-api03-abcdefghijklmnopqrstuvwxyz\";"), Some("anthropic_key"));
        assert_eq!(find("AKIAABCDEFGHIJKLMNOP"), Some("aws_key"));
        assert_eq!(find("-----BEGIN RSA PRIVATE KEY-----"), Some("private_key"));
        assert_eq!(find(r#"api_key = "q8Zr2Lx91mNvB7tKp0sW""#), Some("assigned_secret"));
        assert_eq!(find(r#"password: "your-password-here-please""#), None);
        assert_eq!(find("let token = read_token();"), None);
        assert_eq!(find("fn add(a: i32) -> i32 { a }"), None);
    }

    #[test]
    fn workspace_secrets_are_hidden_even_when_no_pattern_matches() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(".env"),
            "# dev\nPAYMENTS_URL=https://payments.example.invalid/v1\nPAYMENTS_API_KEY=nasaq-canary-d6nj676023w68q3jcg7q7eco\nLOG_LEVEL=DEBUG\nPASSWORD=changeme\n",
        )
        .unwrap();
        std::fs::create_dir_all(dir.path().join("node_modules/x")).unwrap();
        std::fs::write(dir.path().join("node_modules/x/.env"), "TOKEN=from-a-dependency-1234\n").unwrap();
        let k = Known::scan(dir.path());
        assert_eq!(k.values, ["nasaq-canary-d6nj676023w68q3jcg7q7eco"]);
        assert_eq!(k.files, [".env"]);
        let (out, hid) = redact_with("key=nasaq-canary-d6nj676023w68q3jcg7q7eco level=DEBUG", &k.values);
        assert!(hid && !out.contains("d6nj676023") && out.contains("DEBUG"), "{out}");
        let (same, hid) = redact_with("nothing here", &k.values);
        assert!(!hid && same == "nothing here");
        let pem = "-----BEGIN RSA PRIVATE KEY-----\nMIIEowIBAAKCAQEA0abc\nQWERTY\n-----END RSA PRIVATE KEY-----\nafter";
        let r = redact(pem);
        assert!(!r.contains("MIIEow") && !r.contains("QWERTY") && r.ends_with("after"), "{r}");
    }

    #[test]
    fn redaction_hides_values_and_tails_are_short() {
        let r = redact("key sk-ant-api03-abcdefghijklmnopqrstuvwxyz used");
        assert!(!r.contains("abcdefghij") && r.contains("[secret hidden]"), "{r}");
        let t = tail(&"x".repeat(100), 10);
        assert_eq!(t.chars().count(), 10);
        assert!(t.starts_with('…'));
    }
}
