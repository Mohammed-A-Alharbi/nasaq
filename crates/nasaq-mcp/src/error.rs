//! Errors, and the redaction that keeps header and environment values out of their text.

use std::time::Duration;

/// What can go wrong talking to an MCP server. The text never holds header or environment values.
#[derive(Debug, thiserror::Error)]
pub enum McpError {
    /// The server could not be started (stdio) or the connection could not be set up (HTTP).
    #[error("could not start the MCP server: {0}")]
    Start(String),
    /// The server did not answer in time.
    #[error("the MCP server did not answer {action} within {}", seconds(*after))]
    Timeout {
        /// What NASAQ was waiting for, for example "tools/call `search`".
        action: String,
        /// How long NASAQ waited.
        after: Duration,
    },
    /// The server answered with a JSON-RPC error.
    #[error("the MCP server returned error {code}: {message}")]
    Protocol {
        /// The JSON-RPC error code.
        code: i64,
        /// The server's error message.
        message: String,
    },
    /// The server sent something that isn't valid MCP.
    #[error("the MCP server sent something NASAQ can't read: {0}")]
    Invalid(String),
    /// The HTTP server answered with an error status.
    #[error("the MCP server answered HTTP {status}{}", if detail.is_empty() { String::new() } else { format!(": {detail}") })]
    Http {
        /// The HTTP status code.
        status: u16,
        /// The start of the response body, if any.
        detail: String,
    },
    /// The HTTP request could not be sent or its answer could not be read.
    #[error("could not reach the MCP server: {0}")]
    Network(String),
    /// The server stopped or closed the connection.
    #[error("the MCP server stopped: {0}")]
    Closed(String),
    /// The server speaks no protocol version NASAQ supports.
    #[error("the MCP server supports protocol versions {}; NASAQ supports {}", list(offered), list(&crate::supported_versions()))]
    NoCommonVersion {
        /// The versions the server offered.
        offered: Vec<String>,
    },
    /// The server asked for something NASAQ doesn't provide (for example user input mid-call).
    #[error("the MCP server asked for {0}, which NASAQ doesn't provide yet")]
    Unsupported(String),
    /// A `${field}` placeholder could not be filled in.
    #[error("{0}")]
    Placeholder(String),
}

fn seconds(d: Duration) -> String {
    let s = d.as_secs_f64();
    if s.fract() == 0.0 { format!("{s:.0}s") } else { format!("{s:.1}s") }
}

fn list(v: &[impl AsRef<str>]) -> String {
    if v.is_empty() {
        return "none".into();
    }
    v.iter().map(|s| s.as_ref()).collect::<Vec<_>>().join(", ")
}

impl McpError {
    /// The same error with every secret in `r` replaced.
    pub(crate) fn redacted(self, r: &Redactor) -> Self {
        use McpError::*;
        match self {
            Start(s) => Start(r.apply(&s)),
            Timeout { action, after } => Timeout { action: r.apply(&action), after },
            Protocol { code, message } => Protocol { code, message: r.apply(&message) },
            Invalid(s) => Invalid(r.apply(&s)),
            Http { status, detail } => Http { status, detail: r.apply(&detail) },
            Network(s) => Network(r.apply(&s)),
            Closed(s) => Closed(r.apply(&s)),
            NoCommonVersion { offered } => NoCommonVersion { offered: offered.iter().map(|s| r.apply(s)).collect() },
            Unsupported(s) => Unsupported(r.apply(&s)),
            Placeholder(s) => Placeholder(r.apply(&s)),
        }
    }
}

/// What replaces a secret in error and diagnostic text.
pub const REDACTED: &str = "[redacted]";

/// Values shorter than this are not treated as secrets (they would garble ordinary text).
const MIN_SECRET_LEN: usize = 4;

/// Replaces known secret values (header and environment values) in text.
#[derive(Debug, Clone, Default)]
pub(crate) struct Redactor {
    /// Longest first, so a value that contains another is replaced whole.
    secrets: Vec<String>,
}

impl Redactor {
    /// A redactor for these values, and for each whitespace-separated part of them (so the token in
    /// `Bearer <token>` is hidden even when printed alone).
    pub(crate) fn new<'a>(values: impl IntoIterator<Item = &'a str>) -> Self {
        let mut secrets: Vec<String> = Vec::new();
        for v in values {
            let whole = v.trim();
            if whole.chars().count() >= MIN_SECRET_LEN {
                secrets.push(whole.to_string());
            }
            for part in whole.split_whitespace() {
                if part.chars().count() >= MIN_SECRET_LEN && part != whole {
                    secrets.push(part.to_string());
                }
            }
        }
        secrets.sort_by_key(|s| std::cmp::Reverse(s.len()));
        secrets.dedup();
        Self { secrets }
    }

    /// `text` with every secret replaced by [`REDACTED`].
    pub(crate) fn apply(&self, text: &str) -> String {
        let mut out = text.to_string();
        for s in &self.secrets {
            if out.contains(s.as_str()) {
                out = out.replace(s.as_str(), REDACTED);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_whole_values_and_their_parts() {
        let r = Redactor::new(["Bearer sk-secret-123", "ab", "  plain-value "]);
        let text = "auth Bearer sk-secret-123, token sk-secret-123, plain-value, ab stays";
        let out = r.apply(text);
        assert!(!out.contains("sk-secret-123"), "{out}");
        assert!(!out.contains("plain-value"), "{out}");
        assert!(out.contains("ab stays"), "short values are left alone: {out}");
        assert!(out.contains("auth [redacted]"), "{out}");
    }

    #[test]
    fn error_text_is_redacted() {
        let r = Redactor::new(["hunter22"]);
        let e = McpError::Http { status: 401, detail: "bad key hunter22".into() }.redacted(&r);
        assert_eq!(e.to_string(), "the MCP server answered HTTP 401: bad key [redacted]");
    }

    #[test]
    fn timeouts_read_in_seconds() {
        let e = McpError::Timeout { action: "tools/list".into(), after: Duration::from_millis(1500) };
        assert_eq!(e.to_string(), "the MCP server did not answer tools/list within 1.5s");
    }
}
