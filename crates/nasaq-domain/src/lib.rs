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
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

impl Usage {
    /// Combine two reports of the *same* request (max of each field).
    pub fn merge(&mut self, other: Usage) {
        self.input_tokens = self.input_tokens.max(other.input_tokens);
        self.output_tokens = self.output_tokens.max(other.output_tokens);
        self.cached_input_tokens = self.cached_input_tokens.max(other.cached_input_tokens);
        self.cache_write_input_tokens = self.cache_write_input_tokens.max(other.cache_write_input_tokens);
    }

    /// Add the usage of another request.
    pub fn add(&mut self, other: Usage) {
        self.input_tokens += other.input_tokens;
        self.output_tokens += other.output_tokens;
        self.cached_input_tokens += other.cached_input_tokens;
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
