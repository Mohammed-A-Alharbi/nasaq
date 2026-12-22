//! Secrets in a diff and in output (NASAQ.md §8): a scan of the lines a brick adds, and redaction
//! of text that goes into evidence, events or a model's prompt. Findings never repeat the value.

use std::sync::OnceLock;

use regex::Regex;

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

/// Environment variable names that hold secrets by convention.
pub fn secret_var(name: &str) -> bool {
    let n = name.to_ascii_uppercase();
    ["KEY", "TOKEN", "SECRET", "PASSWORD", "PASSWD", "CREDENTIAL"].iter().any(|w| n.contains(w))
}

/// `text` with everything that looks like a secret replaced by `[secret hidden]`: the patterns
/// above and the values of this process's secret-looking environment variables.
pub fn redact(text: &str) -> String {
    let mut out = text.to_string();
    for (_, re) in patterns() {
        out = re.replace_all(&out, "[secret hidden]").into_owned();
    }
    for (k, v) in std::env::vars() {
        if secret_var(&k) && v.len() >= 8 && out.contains(&v) {
            out = out.replace(&v, "[secret hidden]");
        }
    }
    out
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
    fn redaction_hides_values_and_tails_are_short() {
        let r = redact("key sk-ant-api03-abcdefghijklmnopqrstuvwxyz used");
        assert!(!r.contains("abcdefghij") && r.contains("[secret hidden]"), "{r}");
        let t = tail(&"x".repeat(100), 10);
        assert_eq!(t.chars().count(), 10);
        assert!(t.starts_with('…'));
    }
}
