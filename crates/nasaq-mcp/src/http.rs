//! The Streamable HTTP transport: each message is a POST to the server's URL; the answer is a
//! JSON body or a Server-Sent Events stream that ends with it.
//!
//! Modern servers (2026-07-28) get the request metadata headers (`MCP-Protocol-Version`,
//! `Mcp-Method`, `Mcp-Name`, `Mcp-Param-*`). Legacy servers (2025-03-26 to 2025-11-25) get the
//! session they hand out on `initialize` (`Mcp-Session-Id`) and, after it, `MCP-Protocol-Version`.

use std::collections::BTreeMap;
use std::time::Duration;

use futures_util::StreamExt;
use reqwest::header::{ACCEPT, CONTENT_TYPE, HeaderMap, HeaderName, HeaderValue};
use serde_json::Value;

use crate::McpError;
use crate::headers::encode_value;
use crate::jsonrpc::{self, Incoming, Outcome};
use crate::stdio::MAX_MESSAGE;

/// How much of an error body is read (and how much of it goes into the error).
const ERROR_BODY_READ: usize = 64 * 1024;
const ERROR_BODY_SHOWN: usize = 300;
/// How long best-effort messages (replies to the server, cancellations, the closing DELETE) may take.
const SIDE_MESSAGE_TIMEOUT: Duration = Duration::from_secs(3);

/// A connection to an HTTP server.
pub(crate) struct HttpTransport {
    http: reqwest::Client,
    url: reqwest::Url,
    headers: HeaderMap,
    /// The `MCP-Protocol-Version` header; `None` before a legacy `initialize` has finished.
    pub protocol_version: Option<String>,
    /// Whether the server speaks a modern (per-request metadata) version.
    pub modern: bool,
    /// The legacy session id from `initialize`.
    session: Option<String>,
}

impl HttpTransport {
    /// A connection to `url`, sending `headers` with every request.
    pub(crate) fn new(url: &str, headers: &BTreeMap<String, String>, http: &reqwest::Client) -> Result<Self, McpError> {
        let url = reqwest::Url::parse(url).map_err(|e| McpError::Start(format!("the server URL isn't valid ({e})")))?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err(McpError::Start(format!(
                "the server URL must start with http:// or https://, not {}://",
                url.scheme()
            )));
        }
        let mut map = HeaderMap::new();
        for (name, value) in headers {
            let n = HeaderName::from_bytes(name.as_bytes())
                .map_err(|_| McpError::Start(format!("`{name}` isn't a valid header name")))?;
            let mut v = HeaderValue::from_str(value)
                .map_err(|_| McpError::Start(format!("the value of header `{name}` isn't a valid header value")))?;
            v.set_sensitive(true);
            map.insert(n, v);
        }
        Ok(Self { http: http.clone(), url, headers: map, protocol_version: None, modern: false, session: None })
    }

    fn post(&self, msg: &Value, extra: &[(String, String)]) -> Result<reqwest::RequestBuilder, McpError> {
        let body = serde_json::to_vec(msg).map_err(|e| McpError::Invalid(format!("encoding a message: {e}")))?;
        let mut rb = self
            .http
            .post(self.url.clone())
            .headers(self.headers.clone())
            .header(CONTENT_TYPE, "application/json")
            .header(ACCEPT, "application/json, text/event-stream");
        if let Some(v) = &self.protocol_version {
            rb = rb.header("MCP-Protocol-Version", v);
        }
        if self.modern {
            if let Some(method) = msg.get("method").and_then(Value::as_str) {
                rb = rb.header("Mcp-Method", encode_value(method));
                if matches!(method, "tools/call" | "resources/read" | "prompts/get") {
                    let params = msg.get("params");
                    let name = params.and_then(|p| p.get("name").or_else(|| p.get("uri"))).and_then(Value::as_str);
                    if let Some(name) = name {
                        rb = rb.header("Mcp-Name", encode_value(name));
                    }
                }
            }
        } else if let Some(s) = &self.session {
            rb = rb.header("Mcp-Session-Id", s);
        }
        for (k, v) in extra {
            rb = rb.header(k.as_str(), v.as_str());
        }
        Ok(rb.body(body))
    }

    /// Send request `msg` (with id `id`) and wait for its answer.
    pub(crate) async fn request(
        &mut self,
        id: u64,
        msg: &Value,
        extra: &[(String, String)],
        timeout: Duration,
        action: &str,
    ) -> Result<Outcome, McpError> {
        match tokio::time::timeout(timeout, self.exchange(id, msg, extra)).await {
            Ok(r) => r,
            Err(_) => {
                // Modern servers treat the closed stream as the cancellation; legacy ones are told.
                if !self.modern {
                    let cancel = jsonrpc::notification(
                        "notifications/cancelled",
                        Some(serde_json::json!({ "requestId": id, "reason": "timed out" })),
                    );
                    let _ = self.notify(&cancel, SIDE_MESSAGE_TIMEOUT).await;
                }
                Err(McpError::Timeout { action: action.to_string(), after: timeout })
            }
        }
    }

    async fn exchange(&mut self, id: u64, msg: &Value, extra: &[(String, String)]) -> Result<Outcome, McpError> {
        let resp = self.post(msg, extra)?.send().await.map_err(network)?;
        let status = resp.status();
        if !self.modern
            && let Some(s) = resp.headers().get("mcp-session-id").and_then(|v| v.to_str().ok())
        {
            self.session = Some(s.to_string());
        }
        if !status.is_success() {
            let body = read_capped(resp, ERROR_BODY_READ).await.unwrap_or_default();
            if let Some(err) = jsonrpc::error_in(&body) {
                return Ok(Err(err));
            }
            return Err(McpError::Http { status: status.as_u16(), detail: snippet(&body) });
        }
        if status == reqwest::StatusCode::ACCEPTED {
            return Err(McpError::Invalid("it accepted the request but sent no answer".into()));
        }
        let content_type =
            resp.headers().get(CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or_default().to_ascii_lowercase();
        if content_type.starts_with("text/event-stream") {
            return self.read_stream(resp, id).await;
        }
        let body = read_capped(resp, MAX_MESSAGE).await?;
        let value: Value = serde_json::from_slice(&body)
            .map_err(|_| McpError::Invalid(format!("the answer isn't JSON (content type `{content_type}`)")))?;
        for m in jsonrpc::messages(value) {
            if let Some(Incoming::Response { id: rid, outcome }) = jsonrpc::classify(m)
                && jsonrpc::id_matches(&rid, id)
            {
                return Ok(outcome);
            }
        }
        Err(McpError::Invalid("the answer isn't a response to the request".into()))
    }

    /// Read an SSE stream until the response to `id` arrives.
    async fn read_stream(&self, resp: reqwest::Response, id: u64) -> Result<Outcome, McpError> {
        let mut stream = resp.bytes_stream();
        let mut parser = SseParser::default();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(network)?;
            for data in parser.push(&chunk)? {
                let Ok(value) = serde_json::from_str::<Value>(&data) else { continue };
                for m in jsonrpc::messages(value) {
                    match jsonrpc::classify(m) {
                        Some(Incoming::Response { id: rid, outcome }) if jsonrpc::id_matches(&rid, id) => {
                            return Ok(outcome);
                        }
                        Some(Incoming::Request { id: rid, method }) => {
                            let reply = jsonrpc::reply_to(rid, &method);
                            let _ = self.notify(&reply, SIDE_MESSAGE_TIMEOUT).await;
                        }
                        _ => {}
                    }
                }
            }
        }
        Err(McpError::Closed("it ended the response stream before answering".into()))
    }

    /// Send a notification (or a reply to the server's request); the server answers `202 Accepted`.
    pub(crate) async fn notify(&self, msg: &Value, timeout: Duration) -> Result<(), McpError> {
        let send = async {
            let resp = self.post(msg, &[])?.send().await.map_err(network)?;
            let status = resp.status();
            if status.is_success() {
                return Ok(());
            }
            let body = read_capped(resp, ERROR_BODY_READ).await.unwrap_or_default();
            match jsonrpc::error_in(&body) {
                Some(err) => Err(err.into()),
                None => Err(McpError::Http { status: status.as_u16(), detail: snippet(&body) }),
            }
        };
        match tokio::time::timeout(timeout, send).await {
            Ok(r) => r,
            Err(_) => Err(McpError::Timeout { action: "a notification".into(), after: timeout }),
        }
    }

    /// End the legacy session, if there is one (best effort).
    pub(crate) async fn close(self) {
        let Some(session) = &self.session else { return };
        let mut rb = self.http.delete(self.url.clone()).headers(self.headers.clone()).header("Mcp-Session-Id", session);
        if let Some(v) = &self.protocol_version {
            rb = rb.header("MCP-Protocol-Version", v);
        }
        let _ = tokio::time::timeout(SIDE_MESSAGE_TIMEOUT, rb.send()).await;
    }
}

/// A reqwest error as text, without the URL (it may carry a key in its query).
fn network(e: reqwest::Error) -> McpError {
    let e = e.without_url();
    let mut text = e.to_string();
    let mut source = std::error::Error::source(&e);
    while let Some(s) = source {
        let s_text = s.to_string();
        if !text.contains(&s_text) {
            text.push_str(": ");
            text.push_str(&s_text);
        }
        source = s.source();
    }
    McpError::Network(text)
}

/// Read a body, refusing one over `max` bytes.
async fn read_capped(resp: reqwest::Response, max: usize) -> Result<Vec<u8>, McpError> {
    let mut out = Vec::new();
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(network)?;
        if out.len() + chunk.len() > max {
            return Err(McpError::Invalid(format!("it sent an answer over {} KiB", max / 1024)));
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

/// The start of an error body, on one line.
fn snippet(body: &[u8]) -> String {
    let text = String::from_utf8_lossy(body);
    let one_line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if one_line.chars().count() <= ERROR_BODY_SHOWN {
        one_line
    } else {
        format!("{}…", one_line.chars().take(ERROR_BODY_SHOWN).collect::<String>())
    }
}

/// Splits a Server-Sent Events stream into the `data` of each event.
#[derive(Debug, Default)]
struct SseParser {
    line: Vec<u8>,
    data: String,
    has_data: bool,
}

impl SseParser {
    /// Feed bytes; returns the data of every event they complete.
    fn push(&mut self, bytes: &[u8]) -> Result<Vec<String>, McpError> {
        let mut events = Vec::new();
        for &b in bytes {
            if b == b'\n' {
                let mut line = std::mem::take(&mut self.line);
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                self.line_done(&line, &mut events);
            } else {
                self.line.push(b);
            }
        }
        if self.line.len() + self.data.len() > MAX_MESSAGE {
            return Err(McpError::Invalid(format!("it sent an event over {} MiB", MAX_MESSAGE / (1024 * 1024))));
        }
        Ok(events)
    }

    fn line_done(&mut self, line: &[u8], events: &mut Vec<String>) {
        if line.is_empty() {
            if self.has_data {
                events.push(std::mem::take(&mut self.data));
                self.has_data = false;
            }
            return;
        }
        if line[0] == b':' {
            return;
        }
        let (field, value) = match line.iter().position(|b| *b == b':') {
            Some(i) => (&line[..i], &line[i + 1..]),
            None => (line, &[][..]),
        };
        let value = value.strip_prefix(b" ").unwrap_or(value);
        if field == b"data" {
            if self.has_data {
                self.data.push('\n');
            }
            self.data.push_str(&String::from_utf8_lossy(value));
            self.has_data = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_events() {
        let mut p = SseParser::default();
        let mut got = p.push(b": keep-alive\r\nevent: message\r\ndata: {\"a\":\r\n").unwrap();
        assert!(got.is_empty());
        got.extend(p.push(b"data: 1}\r\n\r\nid: 2\ndata:{\"b\":2}\n").unwrap());
        assert_eq!(got, ["{\"a\":\n1}"]);
        let got = p.push(b"\n").unwrap();
        assert_eq!(got, ["{\"b\":2}"]);
        assert!(p.push(b"event: ping\n\n").unwrap().is_empty(), "events without data are skipped");
    }

    #[test]
    fn snippets_are_short_and_on_one_line() {
        assert_eq!(snippet(b"Bad\n  Request"), "Bad Request");
        let long = vec![b'a'; ERROR_BODY_SHOWN + 10];
        assert!(snippet(&long).ends_with('…'));
    }

    #[test]
    fn refuses_bad_urls_and_headers() {
        let http = reqwest::Client::new();
        assert!(matches!(HttpTransport::new("not a url", &BTreeMap::new(), &http), Err(McpError::Start(_))));
        assert!(matches!(HttpTransport::new("file:///x", &BTreeMap::new(), &http), Err(McpError::Start(_))));
        let bad = BTreeMap::from([("Authorization".to_string(), "Bearer bad\nvalue".to_string())]);
        let e =
            HttpTransport::new("http://127.0.0.1:1/mcp", &bad, &http).err().map(|e| e.to_string()).unwrap_or_default();
        assert!(e.contains("`Authorization`") && !e.contains("bad"), "{e}");
    }
}
