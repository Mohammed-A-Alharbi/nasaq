//! Core value types shared by every NASAQ engine. This crate does no I/O.

use serde::{Deserialize, Serialize};
pub use serde_json::Value;

/// Who authored a message in the canonical conversation format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
}

/// One piece of a message. Tool results travel in `User` messages; adapters
/// re-shape them for providers that want a separate `tool` role.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Part {
    Text {
        text: String,
    },
    ToolCall {
        id: String,
        name: String,
        arguments: Value,
    },
    ToolResult {
        call_id: String,
        content: String,
        is_error: bool,
    },
    /// A picture for the model to look at, base64-encoded (`image/png`, `image/jpeg`, …).
    Image {
        media_type: String,
        data: String,
    },
}

/// One message in the provider-independent conversation format.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Message {
    pub role: Role,
    pub parts: Vec<Part>,
}

impl Message {
    fn of_text(role: Role, text: impl Into<String>) -> Self {
        Self { role, parts: vec![Part::Text { text: text.into() }] }
    }
    pub fn system(text: impl Into<String>) -> Self {
        Self::of_text(Role::System, text)
    }
    pub fn user(text: impl Into<String>) -> Self {
        Self::of_text(Role::User, text)
    }
    pub fn assistant(text: impl Into<String>) -> Self {
        Self::of_text(Role::Assistant, text)
    }

    /// All text parts joined.
    pub fn text(&self) -> String {
        self.parts
            .iter()
            .filter_map(|p| match p {
                Part::Text { text } => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }

    pub fn tool_calls(&self) -> impl Iterator<Item = (&str, &str, &Value)> {
        self.parts.iter().filter_map(|p| match p {
            Part::ToolCall { id, name, arguments } => Some((id.as_str(), name.as_str(), arguments)),
            _ => None,
        })
    }
}

/// A tool the model may call. `name` must match `^[a-zA-Z0-9_-]{1,64}$`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

/// What a tool call is allowed to affect. Used by the policy engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Capability {
    Read,
    Write,
    Execute,
}

/// The resource a tool call acts on, for policy matching and previews.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "lowercase")]
pub enum Subject {
    None,
    Path(String),
    Command(String),
}

/// Token usage as reported by the provider (never a local estimate).
///
/// Prompt-cache counts are known only when the provider reports them ([`Usage::cache_reported`]):
/// Anthropic always does, OpenAI-compatible servers often do (`prompt_tokens_details`), local
/// servers mostly don't. Unreported counts are unknown, not zero ([`Usage::cache_known`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    /// Input tokens read from a prompt cache (part of `input_tokens`).
    #[serde(default)]
    pub cached_input_tokens: u64,
    /// Input tokens written to a prompt cache this call (part of `input_tokens`); some providers
    /// charge a premium for them.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub cache_write_input_tokens: u64,
    /// The provider reported its prompt-cache counts for this request (for a sum: for at least
    /// one of its requests).
    #[serde(default, skip_serializing_if = "is_false")]
    pub cache_reported: bool,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

fn is_false(b: &bool) -> bool {
    !*b
}

impl Usage {
    /// Combine two reports of the *same* request (max of each field).
    pub fn merge(&mut self, other: Usage) {
        self.input_tokens = self.input_tokens.max(other.input_tokens);
        self.output_tokens = self.output_tokens.max(other.output_tokens);
        self.cached_input_tokens = self.cached_input_tokens.max(other.cached_input_tokens);
        self.cache_write_input_tokens = self.cache_write_input_tokens.max(other.cache_write_input_tokens);
        self.cache_reported |= other.cache_reported;
    }

    /// Add the usage of another request.
    pub fn add(&mut self, other: Usage) {
        self.input_tokens += other.input_tokens;
        self.output_tokens += other.output_tokens;
        self.cached_input_tokens += other.cached_input_tokens;
        self.cache_write_input_tokens += other.cache_write_input_tokens;
        self.cache_reported |= other.cache_reported;
    }

    /// Whether the cache counts mean anything: reported, or non-zero (records written before
    /// [`Usage::cache_reported`] existed).
    pub fn cache_known(&self) -> bool {
        self.cache_reported || self.cached_input_tokens > 0 || self.cache_write_input_tokens > 0
    }
}

/// Prompt-cache use over many requests, counted only from requests whose provider reported it:
/// `None` where it is kept means no request did (unknown, not zero).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheUse {
    /// Input tokens of the requests that reported their cache counts.
    pub input_tokens: u64,
    /// Of those, read from the cache.
    pub read_tokens: u64,
    /// Of those, written to the cache.
    pub write_tokens: u64,
    /// Requests counted.
    #[serde(default)]
    pub calls: u32,
}

impl CacheUse {
    /// Adds request `u` to `total` if its provider reported cache counts.
    pub fn record(total: &mut Option<CacheUse>, u: &Usage) {
        if !u.cache_known() {
            return;
        }
        let t = total.get_or_insert_with(CacheUse::default);
        t.input_tokens += u.input_tokens;
        t.read_tokens += u.cached_input_tokens;
        t.write_tokens += u.cache_write_input_tokens;
        t.calls += 1;
    }

    /// Adds `other` (another set of requests) to `total`; unknown stays unknown.
    pub fn sum(total: &mut Option<CacheUse>, other: Option<CacheUse>) {
        let Some(o) = other else { return };
        let t = total.get_or_insert_with(CacheUse::default);
        t.input_tokens += o.input_tokens;
        t.read_tokens += o.read_tokens;
        t.write_tokens += o.write_tokens;
        t.calls += o.calls;
    }

    /// The share of input read from the cache, 0 to 1 (`None` without input).
    pub fn hit_ratio(&self) -> Option<f64> {
        (self.input_tokens > 0).then(|| self.read_tokens as f64 / self.input_tokens as f64)
    }
}

/// Normalized streaming events, the same for every provider.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum StreamEvent {
    TextDelta {
        text: String,
    },
    /// A complete tool call (arguments fully received and parsed).
    ToolCall {
        id: String,
        name: String,
        arguments: Value,
    },
    Usage {
        usage: Usage,
    },
    Done {
        stop_reason: Option<String>,
    },
}

/// A request to a chat model.
#[derive(Debug, Clone, Default)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<Message>,
    pub max_tokens: u32,
    pub tools: Vec<ToolSpec>,
    /// Make the model answer by calling this tool (one of `tools`): how structured output is
    /// requested, since every supported API can force a tool call.
    pub force_tool: Option<String>,
}

pub mod event;
pub mod stage;
pub use event::{EVENT_SCHEMA, Event, NewEvent};

#[cfg(test)]
mod usage_tests {
    use super::*;

    #[test]
    fn sums_keep_cache_writes_and_unknown_cache_counts_stay_unknown() {
        let anthropic = Usage {
            input_tokens: 100,
            output_tokens: 5,
            cached_input_tokens: 80,
            cache_write_input_tokens: 10,
            cache_reported: true,
        };
        let local = Usage { input_tokens: 50, output_tokens: 5, ..Usage::default() };
        let mut total = Usage::default();
        total.add(anthropic);
        total.add(local);
        assert_eq!((total.input_tokens, total.cached_input_tokens, total.cache_write_input_tokens), (150, 80, 10));
        assert!(total.cache_known());
        assert!(!local.cache_known(), "a local model that reports nothing is unknown, not zero");

        let mut cache = None;
        CacheUse::record(&mut cache, &local);
        assert_eq!(cache, None);
        CacheUse::record(&mut cache, &anthropic);
        let reported_zero = Usage { input_tokens: 100, cache_reported: true, ..Usage::default() };
        CacheUse::record(&mut cache, &reported_zero);
        let c = cache.unwrap();
        assert_eq!((c.input_tokens, c.read_tokens, c.write_tokens, c.calls), (200, 80, 10, 2));
        assert_eq!(c.hit_ratio(), Some(0.4));
        let mut sum = None;
        CacheUse::sum(&mut sum, None);
        assert_eq!(sum, None);
        CacheUse::sum(&mut sum, cache);
        assert_eq!(sum, cache);
    }
}
