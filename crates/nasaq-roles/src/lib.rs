//! Agent roles (pipeline.md §15): what each role is for, which model it uses ([`binding`]), and
//! the runner that calls the model and returns output checked against the role's schema.
//!
//! Structured output is a tool call: the role's output schema becomes the only tool's input
//! schema and the model must call it (forced where the model allows it, else asked for with
//! `auto`; ADR 0012, ADR 0019). The arguments are
//! checked with JSON Schema; when they don't match, the errors go back to the model and it tries
//! again, up to the role's `max_attempts`.

pub mod auto;
pub mod binding;

use std::time::Duration;

use nasaq_domain::{ChatRequest, Message, Part, Role, StreamEvent, ToolSpec, Usage, Value};
use nasaq_model_gateway::{GatewayError, stream_chat};
use nasaq_providers::{AdapterKind, Connection};
use serde::{Deserialize, Serialize};

pub use auto::{AutoRoute, Candidate, Strategy};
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
    /// For roles that answer in several steps (Al-Mukhattit: questions, plan, critic, patch): one
    /// output per step; the stage picks the step and runs it as the role's `output`.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub steps: std::collections::BTreeMap<String, OutputSpec>,
    #[serde(default)]
    pub budgets: Budgets,
    /// False for roles whose stage isn't built yet: listed so their model can be chosen.
    #[serde(default = "yes")]
    pub available: bool,
}

fn yes() -> bool {
    true
}

const BUILTIN: [(&str, &str); 8] = [
    ("istilam.yaml", include_str!("../roles/istilam.yaml")),
    ("mukhattit.yaml", include_str!("../roles/mukhattit.yaml")),
    ("muwazzi.yaml", include_str!("../roles/muwazzi.yaml")),
    ("muassis.yaml", include_str!("../roles/muassis.yaml")),
    ("banna.yaml", include_str!("../roles/banna.yaml")),
    ("mudaqqiq.yaml", include_str!("../roles/mudaqqiq.yaml")),
    ("munassiq.yaml", include_str!("../roles/munassiq.yaml")),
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

impl RoleDef {
    /// This role with step `step`'s output as its output, for [`run`].
    pub fn for_step(&self, step: &str) -> Result<RoleDef, RoleError> {
        let out = self.steps.get(step).ok_or_else(|| RoleError::NoOutput(format!("{}.{step}", self.id)))?;
        let mut def = self.clone();
        def.output = Some(out.clone());
        Ok(def)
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
    for (step, out) in &def.steps {
        jsonschema::validator_for(&out.schema).map_err(|e| bad(format!("steps.{step}.schema: {e}")))?;
    }
    if def.available && def.output.is_none() && def.steps.is_empty() {
        return Err(bad("a role that can run needs an `output` or `steps`".into()));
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
            let msg = if e.instance().is_string() && e.to_string().contains("is not of type") {
                // The usual slip: JSON text inside a string. Say so instead of quoting it back.
                let want = e.to_string().rsplit("is not of type").next().unwrap_or("").trim().to_string();
                format!("sent as a string; send the value itself (type {want}), not JSON text in quotes")
            } else {
                e.to_string()
            };
            // A message quotes the bad value; a whole subtree is no help to the model.
            let msg = if msg.chars().count() > 300 {
                format!("{}… (cut)", msg.chars().take(200).collect::<String>())
            } else {
                msg
            };
            if at.is_empty() { msg } else { format!("{at}: {msg}") }
        })
        .take(10)
        .collect()
}

/// JSON text, also when a model that wrote a nested value as a string closed brackets too
/// many: at the end, or in the middle (the parse stops early). Each fix drops one closing bracket
/// (or a pair) from the run where the parse stopped, and keeps the fix that gets furthest; it gives up when no
/// fix gets further. The result is checked against the schema like any answer.
fn json_text(s: &str) -> Option<Value> {
    // Where parsing stopped (byte offset), and whether only trailing characters were left.
    fn parse(t: &str) -> Result<Value, (usize, bool)> {
        serde_json::from_str::<Value>(t).map_err(|e| {
            let line_start: usize = t.split('\n').take(e.line().saturating_sub(1)).map(|l| l.len() + 1).sum();
            let rest = t.get(line_start..).unwrap_or("");
            let col = rest.char_indices().nth(e.column().saturating_sub(1)).map_or(rest.len(), |(i, _)| i);
            (line_start + col, e.to_string().contains("trailing characters"))
        })
    }
    let closing = |c: char| matches!(c, ']' | '}');
    let mut t = s.trim().to_string();
    for _ in 0..8 {
        let (stop, trailing) = match parse(&t) {
            Ok(v) => return Some(v),
            Err(e) => e,
        };
        if trailing && t[stop..].chars().all(|c| closing(c) || c.is_whitespace()) {
            return parse(&t[..stop]).ok();
        }
        // The closing run around the stop: one of its brackets is the extra one.
        let at_stop = t[stop..].char_indices().take_while(|(_, c)| closing(*c)).map(|(i, _)| stop + i);
        let before = t[..stop].char_indices().rev().take_while(|(_, c)| closing(*c)).map(|(i, _)| i);
        let run: Vec<usize> = at_stop.chain(before).collect();
        // One bracket, or a `]}` / `}]` pair (a whole level closed too early).
        let cuts = run.iter().map(|&i| (i, 1)).chain(run.iter().filter(|&&i| run.contains(&(i + 1))).map(|&i| (i, 2)));
        let mut best: Option<(usize, String)> = None;
        for (i, n) in cuts {
            let mut cand = t.clone();
            cand.replace_range(i..i + n, "");
            let reach = match parse(&cand) {
                Ok(_) => usize::MAX,
                Err((at, _)) => at,
            };
            if reach > stop && best.as_ref().is_none_or(|(r, _)| reach > *r) {
                best = Some((reach, cand));
            }
        }
        t = best?.1;
    }
    None
}

/// Undoes a common slip in tool arguments: an array or object sent as a JSON string where the
/// schema wants the array or object itself. Fixed in place, at any depth the schema describes.
pub fn repair(schema: &Value, value: &mut Value) {
    let wants = |t: &str| match &schema["type"] {
        Value::String(s) => s == t,
        Value::Array(a) => a.iter().any(|x| x == t),
        _ => false,
    };
    if let Value::String(s) = value
        && (wants("array") || wants("object"))
        && let Some(parsed) = json_text(s)
        && ((parsed.is_array() && wants("array")) || (parsed.is_object() && wants("object")))
    {
        *value = parsed;
    }
    match value {
        Value::Object(map) => {
            if let Some(props) = schema["properties"].as_object() {
                for (k, sub) in props {
                    if let Some(v) = map.get_mut(k) {
                        repair(sub, v);
                    }
                }
            }
        }
        Value::Array(items) if schema["items"].is_object() => {
            lift_slipped_items(&schema["items"], items);
            for v in items {
                repair(&schema["items"], v);
            }
        }
        _ => {}
    }
}

/// Undoes a level slip in a list: an item that lacks a required list field (say a pillar without
/// `features`) but has every required field of that list's items (it is really a feature) is put
/// in a new item of its own, named after it; slipped items in a row share one. They are never
/// added to an existing item, which may mean something else (a foundation pillar, say). Models
/// with weaker instruction following (seen with Claude Haiku 5.5 on MIMAR plans) put features
/// straight into the pillar list; this keeps their work instead of failing the whole answer.
fn lift_slipped_items(item_schema: &Value, items: &mut Vec<Value>) {
    let required: Vec<&str> =
        item_schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let props = &item_schema["properties"];
    // The required list field whose own items are objects: where a slipped item belongs.
    let Some(child_key) =
        required.iter().copied().find(|k| props[*k]["type"] == "array" && props[*k]["items"]["type"] == "object")
    else {
        return;
    };
    let child_schema = &props[child_key]["items"];
    let child_required: Vec<&str> =
        child_schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if child_required.is_empty() {
        return;
    }
    let is_slipped = |v: &Value| {
        v.as_object().is_some_and(|m| !m.contains_key(child_key) && child_required.iter().all(|k| m.contains_key(*k)))
    };
    if !items.iter().any(is_slipped) {
        return;
    }
    let mut out: Vec<Value> = Vec::with_capacity(items.len());
    let mut wrapping = false;
    for v in items.drain(..) {
        if is_slipped(&v) {
            if wrapping && let Some(Value::Array(list)) = out.last_mut().and_then(|p| p.get_mut(child_key)) {
                list.push(v);
                continue;
            }
            wrapping = true;
            let mut wrapper = serde_json::Map::new();
            for k in &required {
                if *k != child_key
                    && let Some(x) = v.get(*k)
                    && props[*k]["type"] == "string"
                {
                    wrapper.insert((*k).to_string(), x.clone());
                }
            }
            wrapper.insert(child_key.to_string(), Value::Array(vec![v]));
            out.push(Value::Object(wrapper));
        } else {
            wrapping = false;
            out.push(v);
        }
    }
    *items = out;
}

/// JSON found in a text answer: the whole text, a fenced ```json block, or the outermost braces.
pub fn json_in_text(text: &str) -> Option<Value> {
    let t = text.trim();
    if let Ok(v) = serde_json::from_str::<Value>(t)
        && v.is_object()
    {
        return Some(v);
    }
    if let Some(i) = t.find("```") {
        let rest = &t[i + 3..];
        let rest = rest.strip_prefix("json").unwrap_or(rest);
        if let Some(j) = rest.find("```")
            && let Ok(v) = serde_json::from_str::<Value>(rest[..j].trim())
            && v.is_object()
        {
            return Some(v);
        }
    }
    let (a, b) = (t.find('{')?, t.rfind('}')?);
    serde_json::from_str::<Value>(&t[a..=b]).ok().filter(Value::is_object)
}

/// The most output tokens a retry may ask for after an answer was cut off.
const MAX_TOKENS_CAP: u32 = 64_000;

/// Runs `def` on `input` with `model` over `conn`, retrying until the output matches the schema.
///
/// The answer tool is forced where the model allows it; models whose manifest entry says
/// `forced_tool_choice: false` (or that answer a forced call with HTTP 400) are asked with
/// `tool_choice: auto` and an instruction, and the runner checks that the call came (ADR 0019).
/// On Anthropic a rejected answer goes back as text in the user turn, not as a replayed tool call,
/// so models that bind their thinking to a turn accept the retry.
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
        "{}\n\nYou are {} in NASAQ. {}\nAnswer only by calling the `{}` tool, once, with an object that matches its schema. Don't answer in text.",
        def.instructions.trim(),
        def.display.en,
        def.purpose,
        out.name
    );
    let mut messages = vec![Message::system(system), Message::user(input)];
    let tool =
        ToolSpec { name: out.name.clone(), description: out.description.clone(), input_schema: out.schema.clone() };
    let mut forced = conn.manifest.forced_tool_choice(model);
    let replay_calls = conn.manifest.kind == AdapterKind::OpenaiCompatible;
    let cap = conn
        .manifest
        .model_spec(model)
        .and_then(|m| m.max_output_tokens)
        .map(|m| m.min(MAX_TOKENS_CAP as u64) as u32)
        .unwrap_or(MAX_TOKENS_CAP);
    let mut max_tokens = def.budgets.max_tokens;
    let max = def.budgets.max_attempts.max(1);
    let mut usage = Usage::default();
    let mut errors = Vec::new();
    // After a call whose arguments held a nested value as broken JSON text, the next attempt asks
    // for the object as JSON in the answer's text, with no tool (ADR 0019).
    let mut in_text = false;
    for attempt in 1..=max {
        on_update(RoleUpdate::Attempt { attempt, max });
        let req = ChatRequest {
            model: model.to_string(),
            messages: messages.clone(),
            max_tokens,
            tools: if in_text { Vec::new() } else { vec![tool.clone()] },
            force_tool: (forced && !in_text).then(|| out.name.clone()),
        };
        let answer = match call_once(http, conn, &req).await {
            // A model that refuses forced tool calls: ask again with `auto` (ADR 0019).
            Err(GatewayError::Provider(400, body)) if forced && body.contains("tool_choice") => {
                forced = false;
                call_once(http, conn, &ChatRequest { force_tool: None, ..req }).await?
            }
            other => other?,
        };
        usage.add(answer.usage);
        let (call_id, mut value) = match answer.call {
            Some((id, v)) => (Some(id), v),
            // Some models answer in text (local ones ignoring tool_choice, or `auto`); take JSON from there.
            None => (None, json_in_text(&answer.text).unwrap_or(Value::Null)),
        };
        repair(&out.schema, &mut value);
        errors = match &value {
            Value::Null => vec![format!("no `{}` call and no JSON in the answer", out.name)],
            v => check(&out.schema, v),
        };
        let cut = matches!(answer.stop_reason.as_deref(), Some("max_tokens" | "length"));
        if cut && !errors.is_empty() {
            errors.insert(0, format!("the answer was cut off at {max_tokens} output tokens; keep it shorter"));
            max_tokens = max_tokens.saturating_mul(2).min(cap.max(max_tokens));
        }
        if errors.is_empty() {
            return Ok(RoleRun { output: value, attempts: attempt, usage });
        }
        on_update(RoleUpdate::Rejected { attempt, errors: errors.clone() });
        let stringified = call_id.is_some() && errors.iter().any(|e| e.contains("sent as a string"));
        in_text = in_text || stringified;
        let feedback = if in_text {
            format!(
                "That output doesn't match the schema:\n- {}\nThis time don't call a tool: answer with only the corrected \
                 object as JSON in a ```json block, every nested value written out (no JSON inside strings).",
                errors.join("\n- ")
            )
        } else {
            format!(
                "That output doesn't match the schema:\n- {}\nCall `{}` again with a corrected object.",
                errors.join("\n- "),
                out.name
            )
        };
        match call_id {
            Some(id) if replay_calls && !in_text => {
                messages.push(Message {
                    role: Role::Assistant,
                    parts: vec![Part::ToolCall { id: id.clone(), name: out.name.clone(), arguments: value }],
                });
                messages.push(Message {
                    role: Role::User,
                    parts: vec![Part::ToolResult { call_id: id, content: feedback, is_error: true }],
                });
            }
            None if replay_calls && !in_text => {
                messages.push(Message { role: Role::Assistant, parts: vec![Part::Text { text: answer.text }] });
                messages.push(Message::user(feedback));
            }
            _ => {
                // One user turn with the earlier answer quoted: nothing of the model's turn is
                // replayed, so its thinking never has to be.
                let previous = match &value {
                    Value::Null => answer.text.chars().take(4000).collect::<String>(),
                    v => serde_json::to_string(v).unwrap_or_default(),
                };
                messages.truncate(1);
                messages.push(Message::user(format!(
                    "{input}\n\n---\nYour previous answer was rejected. It was:\n```json\n{previous}\n```\n{feedback}"
                )));
            }
        }
    }
    Err(RoleError::Invalid { attempts: max, errors, usage })
}

/// One model answer: its text, the first tool call (id, arguments), usage and why it stopped.
struct Answer {
    text: String,
    call: Option<(String, Value)>,
    usage: Usage,
    stop_reason: Option<String>,
}

/// One model call. A rate limit or a network or server error is retried once after a short wait.
async fn call_once(http: &reqwest::Client, conn: &Connection<'_>, req: &ChatRequest) -> Result<Answer, GatewayError> {
    let mut tries = 0;
    loop {
        tries += 1;
        match collect(stream_chat(http, conn, req).await).await {
            Err(e) if e.is_transient() && tries < 2 => tokio::time::sleep(Duration::from_secs(2)).await,
            other => return other,
        }
    }
}

async fn collect(stream: Result<nasaq_model_gateway::EventStream, GatewayError>) -> Result<Answer, GatewayError> {
    let mut rx = stream?;
    let mut a = Answer { text: String::new(), call: None, usage: Usage::default(), stop_reason: None };
    while let Some(ev) = rx.recv().await {
        match ev? {
            StreamEvent::TextDelta { text: t } => a.text.push_str(&t),
            StreamEvent::ToolCall { id, arguments, .. } if a.call.is_none() => {
                // Arguments that didn't parse arrive as a string; try once more, else keep it so
                // the schema check reports it.
                let v = match arguments {
                    Value::String(s) => serde_json::from_str(&s).unwrap_or(Value::String(s)),
                    v => v,
                };
                a.call = Some((id, v));
            }
            StreamEvent::ToolCall { .. } => {}
            StreamEvent::Usage { usage: u } => a.usage.merge(u),
            StreamEvent::Done { stop_reason } => {
                a.stop_reason = stop_reason;
                break;
            }
        }
    }
    Ok(a)
}

#[cfg(test)]
mod tests;
