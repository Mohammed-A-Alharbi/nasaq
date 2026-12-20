//! Model gateway: turns a canonical [`ChatRequest`] into a provider call and
//! normalizes the streamed reply into [`StreamEvent`]s. See plan §11.6. Image generation
//! (the `image` model capability) is [`generate_image`].

mod anthropic;
mod images;
mod openai;
mod sse;

pub use images::{GeneratedImage, ImageRequest, ImageResult, InputImage, MAX_IMAGES, generate_image};

use std::collections::BTreeMap;

use futures_util::StreamExt;
use nasaq_domain::{ChatRequest, Role, StreamEvent, Usage, Value};
use nasaq_providers::{AdapterKind, Connection};
use tokio::sync::mpsc;

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum GatewayError {
    #[error("authentication failed (HTTP {0}); check the API key")]
    Auth(u16),
    #[error("rate limited (HTTP 429): {0}")]
    RateLimited(String),
    #[error("provider overloaded (HTTP {0}): {1}")]
    Overloaded(u16, String),
    #[error("provider error (HTTP {0}): {1}")]
    Provider(u16, String),
    #[error("network error: {0}")]
    Network(String),
    #[error("bad stream data: {0}")]
    Protocol(String),
    /// The provider has no image generation API (its manifest has no `images`).
    #[error("{0} can't generate images; pick a model with the `image` capability on another provider")]
    ImagesUnsupported(String),
    /// The provider's safety system refused the prompt or the result; retrying the same input won't help.
    #[error("the provider refused the request under its content policy: {0}")]
    ContentPolicy(String),
    /// The request can't be sent as it is (checked before any network call).
    #[error("invalid request: {0}")]
    InvalidRequest(String),
}

impl GatewayError {
    /// Worth retrying after a pause.
    pub fn is_transient(&self) -> bool {
        matches!(self, Self::RateLimited(_) | Self::Overloaded(..) | Self::Network(_))
    }
}

pub type EventStream = mpsc::Receiver<Result<StreamEvent, GatewayError>>;
type Decoded = Vec<Result<StreamEvent, GatewayError>>;

/// Start a streaming chat call. Events arrive on the returned channel; the
/// last item is either `StreamEvent::Done` or an error.
pub async fn stream_chat(
    http: &reqwest::Client,
    conn: &Connection<'_>,
    req: &ChatRequest,
) -> Result<EventStream, GatewayError> {
    let (url, body) = match conn.manifest.kind {
        AdapterKind::OpenaiCompatible => {
            (format!("{}/chat/completions", conn.base_url), openai::body(req, &conn.manifest.quirks))
        }
        AdapterKind::Anthropic => (format!("{}/messages", conn.base_url), anthropic::body(req)),
    };
    let resp = conn
        .authorize(http.post(url))
        .header("accept", "text/event-stream")
        .json(&body)
        .send()
        .await
        .map_err(|e| GatewayError::Network(e.to_string()))?;

    let status = resp.status().as_u16();
    if !resp.status().is_success() {
        let text = resp.text().await.unwrap_or_default();
        return Err(status_error(status, &text));
    }

    let kind = conn.manifest.kind;
    let (tx, rx) = mpsc::channel(64);
    tokio::spawn(async move {
        let mut bytes = resp.bytes_stream();
        let mut parser = sse::Parser::default();
        let mut state = DecodeState::default();
        while let Some(chunk) = bytes.next().await {
            let chunk = match chunk {
                Ok(c) => c,
                Err(e) => {
                    let _ = tx.send(Err(GatewayError::Network(e.to_string()))).await;
                    return;
                }
            };
            for data in parser.push(&chunk) {
                let events = match kind {
                    AdapterKind::OpenaiCompatible => openai::decode(&data, &mut state),
                    AdapterKind::Anthropic => anthropic::decode(&data, &mut state),
                };
                for ev in events {
                    let done = matches!(ev, Ok(StreamEvent::Done { .. }) | Err(_));
                    if tx.send(ev).await.is_err() || done {
                        return;
                    }
                }
            }
        }
        // Stream ended without an explicit terminator.
        for ev in state.finish() {
            let _ = tx.send(ev).await;
        }
    });
    Ok(rx)
}

/// The error for a failed HTTP call with `status` and response body `text` (cut to 500 characters).
fn status_error(status: u16, text: &str) -> GatewayError {
    let text: String = text.chars().take(500).collect();
    match status {
        401 | 403 => GatewayError::Auth(status),
        429 => GatewayError::RateLimited(text),
        500..=599 => GatewayError::Overloaded(status, text),
        _ => GatewayError::Provider(status, text),
    }
}

/// A tool call whose arguments are still streaming in.
#[derive(Default)]
struct PendingCall {
    id: String,
    name: String,
    args: String,
}

impl PendingCall {
    fn into_event(self, fallback_id: u64) -> StreamEvent {
        let arguments = if self.args.trim().is_empty() {
            Value::Object(Default::default())
        } else {
            // Unparseable arguments are passed through as a string; the tool
            // layer reports the error back to the model.
            serde_json::from_str(&self.args).unwrap_or(Value::String(self.args))
        };
        let id = if self.id.is_empty() { format!("call_{fallback_id}") } else { self.id };
        StreamEvent::ToolCall { id, name: self.name, arguments }
    }
}

#[derive(Default)]
struct DecodeState {
    usage: Usage,
    stop_reason: Option<String>,
    calls: BTreeMap<u64, PendingCall>,
    finished: bool,
}

impl DecodeState {
    /// Flush pending tool calls, then usage, then `Done` (once).
    fn finish(&mut self) -> Decoded {
        if self.finished {
            return vec![];
        }
        self.finished = true;
        let mut out: Decoded = std::mem::take(&mut self.calls).into_iter().map(|(i, c)| Ok(c.into_event(i))).collect();
        out.push(Ok(StreamEvent::Usage { usage: self.usage }));
        out.push(Ok(StreamEvent::Done { stop_reason: self.stop_reason.take() }));
        out
    }
}

fn role_str(r: Role) -> &'static str {
    match r {
        Role::System => "system",
        Role::User => "user",
        Role::Assistant => "assistant",
    }
}

#[cfg(test)]
pub(crate) mod test_util {
    use super::*;

    pub fn texts(evs: &[Result<StreamEvent, GatewayError>]) -> String {
        evs.iter()
            .filter_map(|e| match e {
                Ok(StreamEvent::TextDelta { text }) => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }

    pub fn calls(evs: &[Result<StreamEvent, GatewayError>]) -> Vec<(String, String, Value)> {
        evs.iter()
            .filter_map(|e| match e {
                Ok(StreamEvent::ToolCall { id, name, arguments }) => {
                    Some((id.clone(), name.clone(), arguments.clone()))
                }
                _ => None,
            })
            .collect()
    }
}
