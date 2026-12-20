//! Agent roles (pipeline.md §15): what each role is for, which model it uses ([`binding`]), and
//! the runner that calls the model and returns output checked against the role's schema.
//!
//! Structured output is a forced tool call: the role's output schema becomes the only tool's
//! input schema and the model must call it, which every supported API can do. The arguments are
//! checked with JSON Schema; when they don't match, the errors go back to the model and it tries
//! again, up to the role's `max_attempts`.

pub mod binding;

use std::time::Duration;

use nasaq_domain::{ChatRequest, Message, Part, Role, StreamEvent, ToolSpec, Usage, Value};
use nasaq_model_gateway::{GatewayError, stream_chat};
use nasaq_providers::Connection;
use serde::{Deserialize, Serialize};

pub use binding::{Binding, Bindings, Layers, Pool, Resolved, Source};

/// Schema version of role definition files.
pub const ROLE_SCHEMA: u32 = 1;

/// A role's name in English and Arabic.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Display {
    pub en: String,
    pub ar: String,
}

/// A role's default model and where it falls back to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelSpec {
    pub default: Binding,
    #[serde(default)]
    pub fallback: Vec<Binding>,
}

/// What a role must return.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OutputSpec {
    /// The tool the model calls to answer.
    pub name: String,
    pub description: String,
    /// JSON Schema the answer must match.
    pub schema: Value,
}

/// A role's limits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Budgets {
    #[serde(default = "three")]
    pub max_attempts: u32,
    #[serde(default = "four_k")]
    pub max_tokens: u32,
}

fn three() -> u32 {
    3
}

fn four_k() -> u32 {
    4096
}

impl Default for Budgets {
    fn default() -> Self {
        Self { max_attempts: three(), max_tokens: four_k() }
    }
}

/// A role definition (a YAML file; later shipped in the core-agents Hirfa).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoleDef {
    pub schema_version: u32,
    pub id: String,
    pub display: Display,
    pub purpose: String,
    #[serde(default)]
    pub instructions: String,
    pub model: ModelSpec,
    #[serde(default)]
    pub output: Option<OutputSpec>,
    #[serde(default)]
    pub budgets: Budgets,
    /// False for roles whose stage isn't built yet: listed so their model can be chosen.
    #[serde(default = "yes")]
    pub available: bool,
}

fn yes() -> bool {
    true
}

const BUILTIN: [(&str, &str); 4] = [
    ("mukhattit.yaml", include_str!("../roles/mukhattit.yaml")),
    ("muwazzi.yaml", include_str!("../roles/muwazzi.yaml")),
    ("muassis.yaml", include_str!("../roles/muassis.yaml")),
    ("test.yaml", include_str!("../roles/test.yaml")),
];

/// Errors from loading or running a role.
#[derive(Debug, thiserror::Error)]
pub enum RoleError {
    #[error("{file}: {message}")]
    Definition { file: String, message: String },
    #[error("no role `{0}`")]
    Unknown(String),
    #[error("role `{0}` can't run yet: its stage isn't built")]
    NotAvailable(String),
    #[error("role `{0}` has no output schema")]
    NoOutput(String),
    #[error(transparent)]
    Resolve(#[from] binding::ResolveError),
    #[error("model call failed: {0}")]
    Gateway(#[from] GatewayError),
    #[error("no valid output after {attempts} attempts: {}", .errors.join("; "))]
    Invalid { attempts: u32, errors: Vec<String>, usage: Usage },
}

impl RoleError {
    /// Tokens spent before the error, when the model was reached.
    pub fn usage(&self) -> Usage {
        match self {
            Self::Invalid { usage, .. } => *usage,
            _ => Usage::default(),
        }
    }
}

/// The built-in roles, in pipeline order, then the test role.
pub fn builtin() -> Result<Vec<RoleDef>, RoleError> {
    BUILTIN.iter().map(|(file, text)| parse(file, text)).collect()
}

/// The built-in role `id`.
pub fn get(id: &str) -> Result<RoleDef, RoleError> {
    builtin()?.into_iter().find(|r| r.id == id).ok_or_else(|| RoleError::Unknown(id.to_string()))
}

/// Parses and checks a role definition.
pub fn parse(file: &str, text: &str) -> Result<RoleDef, RoleError> {
    let bad = |message: String| RoleError::Definition { file: file.to_string(), message };
    let def: RoleDef = serde_yaml::from_str(text).map_err(|e| bad(e.to_string()))?;
    if def.schema_version != ROLE_SCHEMA {
        return Err(bad(format!("schema_version {} isn't supported (expected {ROLE_SCHEMA})", def.schema_version)));
    }
    if let Some(out) = &def.output {
        jsonschema::validator_for(&out.schema).map_err(|e| bad(format!("output.schema: {e}")))?;
    }
    if def.available && def.output.is_none() {
        return Err(bad("a role that can run needs an `output`".into()));
    }
    Ok(def)
}

/// Progress of a role run.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RoleUpdate {
    /// Attempt `attempt` of `max` begins.
    Attempt { attempt: u32, max: u32 },
    /// The answer didn't match the schema; these errors go back to the model.
    Rejected { attempt: u32, errors: Vec<String> },
}

/// A finished role run.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RoleRun {
    /// The output, valid against the role's schema.
    pub output: Value,
    pub attempts: u32,
    pub usage: Usage,
}

/// Errors in `value` against `schema`, as short readable lines (empty when it matches).
pub fn check(schema: &Value, value: &Value) -> Vec<String> {
    let validator = match jsonschema::validator_for(schema) {
        Ok(v) => v,
        Err(e) => return vec![format!("the schema itself is invalid: {e}")],
    };
    validator
        .iter_errors(value)
        .map(|e| {
            let at = e.instance_path().to_string();
            if at.is_empty() { e.to_string() } else { format!("{at}: {e}") }
        })
        .take(10)
        .collect()
}

/// Runs `def` on `input` with `model` over `conn`, retrying until the output matches the schema.
pub async fn run(
    http: &reqwest::Client,
    conn: &Connection<'_>,
    model: &str,
    def: &RoleDef,
    input: &str,
    mut on_update: impl FnMut(RoleUpdate),
) -> Result<RoleRun, RoleError> {
    if !def.available {
        return Err(RoleError::NotAvailable(def.id.clone()));
    }
    let out = def.output.as_ref().ok_or_else(|| RoleError::NoOutput(def.id.clone()))?;
    let system = format!(
        "{}\n\nYou are {} in NASAQ. {}\nAnswer only by calling the `{}` tool with an object that matches its schema.",
        def.instructions.trim(),
        def.display.en,
        def.purpose,
        out.name
    );
    let mut messages = vec![Message::system(system), Message::user(input)];
    let tool =
        ToolSpec { name: out.name.clone(), description: out.description.clone(), input_schema: out.schema.clone() };
    let max = def.budgets.max_attempts.max(1);
    let mut usage = Usage::default();
    let mut errors = Vec::new();
    for attempt in 1..=max {
        on_update(RoleUpdate::Attempt { attempt, max });
        let req = ChatRequest {
            model: model.to_string(),
            messages: messages.clone(),
            max_tokens: def.budgets.max_tokens,
            tools: vec![tool.clone()],
            force_tool: Some(out.name.clone()),
        };
        let (text, call, used) = call_once(http, conn, &req).await?;
        usage.add(used);
        let (call_id, value) = match call {
            Some((id, v)) => (Some(id), v),
            // Some local models ignore tool_choice and answer in text; take JSON from there.
            None => (None, serde_json::from_str::<Value>(text.trim()).unwrap_or(Value::Null)),
        };
        errors = match &value {
            Value::Null => vec![format!("no `{}` call and no JSON in the answer", out.name)],
            v => check(&out.schema, v),
        };
        if errors.is_empty() {
            return Ok(RoleRun { output: value, attempts: attempt, usage });
        }
        on_update(RoleUpdate::Rejected { attempt, errors: errors.clone() });
        let feedback = format!(
            "That output doesn't match the schema:\n- {}\nCall `{}` again with a corrected object.",
            errors.join("\n- "),
            out.name
        );
        match call_id {
            Some(id) => {
                messages.push(Message {
                    role: Role::Assistant,
                    parts: vec![Part::ToolCall { id: id.clone(), name: out.name.clone(), arguments: value }],
                });
                messages.push(Message {
                    role: Role::User,
                    parts: vec![Part::ToolResult { call_id: id, content: feedback, is_error: true }],
                });
            }
            None => {
                messages.push(Message { role: Role::Assistant, parts: vec![Part::Text { text }] });
                messages.push(Message::user(feedback));
            }
        }
    }
    Err(RoleError::Invalid { attempts: max, errors, usage })
}

/// One model call: the text, the first tool call (id, arguments) and the usage. A rate limit or
/// a network or server error is retried once after a short wait.
async fn call_once(
    http: &reqwest::Client,
    conn: &Connection<'_>,
    req: &ChatRequest,
) -> Result<(String, Option<(String, Value)>, Usage), GatewayError> {
    let mut tries = 0;
    loop {
        tries += 1;
        match collect(stream_chat(http, conn, req).await).await {
            Err(e) if e.is_transient() && tries < 2 => tokio::time::sleep(Duration::from_secs(2)).await,
            other => return other,
        }
    }
}

async fn collect(
    stream: Result<nasaq_model_gateway::EventStream, GatewayError>,
) -> Result<(String, Option<(String, Value)>, Usage), GatewayError> {
    let mut rx = stream?;
    let (mut text, mut call, mut usage) = (String::new(), None, Usage::default());
    while let Some(ev) = rx.recv().await {
        match ev? {
            StreamEvent::TextDelta { text: t } => text.push_str(&t),
            StreamEvent::ToolCall { id, arguments, .. } if call.is_none() => {
                // Arguments that didn't parse arrive as a string; try once more, else keep it so
                // the schema check reports it.
                let v = match arguments {
                    Value::String(s) => serde_json::from_str(&s).unwrap_or(Value::String(s)),
                    v => v,
                };
                call = Some((id, v));
            }
            StreamEvent::ToolCall { .. } => {}
            StreamEvent::Usage { usage: u } => usage.merge(u),
            StreamEvent::Done { .. } => break,
        }
    }
    Ok((text, call, usage))
}

#[cfg(test)]
mod tests;
