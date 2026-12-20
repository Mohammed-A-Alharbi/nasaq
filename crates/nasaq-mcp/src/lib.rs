//! An MCP client (L2): connect to a Model Context Protocol server, list its tools and call them.
//! It is what runs the `mcp` method of a capability (pipeline.md §10.9, ADR 0014): a Hirfa
//! connection's `mcp = { url, headers }` or `mcp = { command, args, env }` becomes a [`Server`],
//! [`Server::expand`] fills in its `${field}` placeholders, and [`Client`] does the rest.
//!
//! **Protocol.** NASAQ speaks MCP [`PROTOCOL_VERSION`] (2026-07-28, stateless: every request
//! carries its version and capabilities in `_meta`) and falls back to the `initialize` handshake of
//! the [legacy versions](LEGACY_PROTOCOL_VERSIONS) for servers that don't know it yet:
//! * stdio: `server/discover` is sent first. A result or a modern error (`-32022` unsupported
//!   version and its kin) means a modern server; any other error, or no answer within half the
//!   connect timeout, means a legacy one, which then gets `initialize` + `notifications/initialized`.
//! * Streamable HTTP: the same `server/discover` as a POST; `400`/`404`/`405` without a modern
//!   JSON-RPC error body, or a non-modern JSON-RPC error, means legacy.
//!
//! **Transports.** stdio (one JSON message per line; the server runs under
//! `nasaq_platform::process`, so it and every process it starts are stopped when the client is
//! closed, dropped or times out at start) and Streamable HTTP (JSON or SSE answers; the legacy
//! `Mcp-Session-Id`; the modern `MCP-Protocol-Version`, `Mcp-Method`, `Mcp-Name` and
//! `x-mcp-header` → `Mcp-Param-*` headers). The old HTTP+SSE transport (2024-11-05) is not supported.
//!
//! **Secrets.** Header and environment values may hold keys. They are passed in by the caller
//! (from the keychain), never read from files, and every error text and [`Client::stderr_tail`]
//! has them replaced by `[redacted]`. Put secrets in `env` or `headers`, not in `args`.
//!
//! NASAQ declares no client capabilities, so it never answers sampling, elicitation or roots
//! requests; a modern `input_required` result is reported as [`McpError::Unsupported`].

mod error;
mod headers;
mod http;
mod jsonrpc;
mod placeholder;
mod stdio;

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use base64::Engine;
use serde::Deserialize;
use serde_json::{Value, json};

pub use error::{McpError, REDACTED};
pub use placeholder::expand;

use error::Redactor;
use headers::HeaderParam;
use http::HttpTransport;
use jsonrpc::Outcome;
use stdio::StdioTransport;

/// The MCP protocol version NASAQ speaks first.
pub const PROTOCOL_VERSION: &str = "2026-07-28";

/// The older, `initialize`-based protocol versions NASAQ falls back to, newest first.
pub const LEGACY_PROTOCOL_VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// Every protocol version NASAQ supports, newest first.
pub fn supported_versions() -> Vec<&'static str> {
    std::iter::once(PROTOCOL_VERSION).chain(LEGACY_PROTOCOL_VERSIONS.iter().copied()).collect()
}

/// JSON-RPC error codes that only modern servers send (2026-07-28 §Error Codes).
const HEADER_MISMATCH: i64 = -32020;
const MISSING_CLIENT_CAPABILITY: i64 = -32021;
const UNSUPPORTED_PROTOCOL_VERSION: i64 = -32022;

/// The most `tools/list` pages read (a guard against a server that never stops paging).
const MAX_PAGES: usize = 1000;

/// How to reach an MCP server: the `mcp = { … }` of a Hirfa connection.
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum Server {
    /// A local server started as a child process, spoken to over stdin and stdout.
    Stdio {
        /// The program (`npx`, `uvx`, a path…); looked up in `PATH`.
        command: String,
        /// Its arguments (no secrets here: they may show in process lists).
        #[serde(default)]
        args: Vec<String>,
        /// Extra environment variables, on top of NASAQ's own (keys go here).
        #[serde(default)]
        env: BTreeMap<String, String>,
        /// The working folder; NASAQ's own when `None`.
        #[serde(default)]
        cwd: Option<PathBuf>,
    },
    /// A server reached over Streamable HTTP.
    Http {
        /// The MCP endpoint, for example `https://mcp.example.com/mcp`.
        url: String,
        /// Headers sent with every request (for example `Authorization`).
        #[serde(default)]
        headers: BTreeMap<String, String>,
    },
}

impl std::fmt::Debug for Server {
    /// Shows the shape of the definition with environment and header values hidden.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let hidden = |m: &BTreeMap<String, String>| m.keys().map(|k| (k.clone(), REDACTED)).collect::<BTreeMap<_, _>>();
        match self {
            Server::Stdio { command, args, env, cwd } => f
                .debug_struct("Stdio")
                .field("command", command)
                .field("args", args)
                .field("env", &hidden(env))
                .field("cwd", cwd)
                .finish(),
            Server::Http { headers, .. } => {
                f.debug_struct("Http").field("url", &"…").field("headers", &hidden(headers)).finish()
            }
        }
    }
}

impl Server {
    /// The values that must never appear in error text: environment and header values.
    fn redactor(&self) -> Redactor {
        match self {
            Server::Stdio { env, .. } => Redactor::new(env.values().map(String::as_str)),
            Server::Http { headers, .. } => Redactor::new(headers.values().map(String::as_str)),
        }
    }
}

/// Who the server is, from its `server/discover` or `initialize` answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerInfo {
    /// The server's name (self-reported; for display only).
    pub name: String,
    /// The server's version (self-reported; for display only).
    pub version: String,
    /// The protocol version in use.
    pub protocol_version: String,
    /// The server's guidance for models on how to use it, if it gives any.
    pub instructions: Option<String>,
}

/// One tool on the server.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolInfo {
    /// The name to call it by.
    pub name: String,
    /// A display name, if the server gives one.
    pub title: Option<String>,
    /// What it does, for the model.
    pub description: Option<String>,
    /// The JSON Schema of its arguments.
    pub input_schema: Value,
    /// The JSON Schema of its structured result, if it declares one.
    pub output_schema: Option<Value>,
}

/// What a tool call returned.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CallResult {
    /// The text blocks joined by newlines, plus the text of embedded resources and a line for each
    /// resource link. When the server sent only structured content, its JSON.
    pub text: String,
    /// The images, as (media type, bytes).
    pub images: Vec<(String, Vec<u8>)>,
    /// The structured result (`structuredContent`), if any.
    pub structured: Option<Value>,
    /// Whether the tool reported a failure (`isError`); the text says what went wrong.
    pub is_error: bool,
}

enum Transport {
    Stdio(Box<StdioTransport>),
    Http(HttpTransport),
}

/// A connection to one MCP server. Dropping it stops a stdio server and everything it started.
pub struct Client {
    transport: Transport,
    info: ServerInfo,
    modern: bool,
    next_id: u64,
    /// The timeout for requests that don't take their own (`tools/list`).
    timeout: Duration,
    redactor: Redactor,
    /// `x-mcp-header` arguments per tool (modern HTTP only), from the last `list_tools`.
    header_params: HashMap<String, Vec<HeaderParam>>,
    rejected: Vec<(String, String)>,
}

impl Client {
    /// Start or reach the server and agree on a protocol version, all within `timeout` (which is
    /// also the timeout for [`Client::list_tools`]). `http` is used for HTTP servers.
    pub async fn connect(server: &Server, http: &reqwest::Client, timeout: Duration) -> Result<Self, McpError> {
        let redactor = server.redactor();
        let started = Instant::now();
        let connected = async {
            let (transport, stdio) = match server {
                Server::Stdio { command, args, env, cwd } => {
                    (Transport::Stdio(Box::new(StdioTransport::spawn(command, args, env, cwd.as_deref())?)), true)
                }
                Server::Http { url, headers } => (Transport::Http(HttpTransport::new(url, headers, http)?), false),
            };
            let mut client = Client {
                transport,
                info: ServerInfo {
                    name: String::new(),
                    version: String::new(),
                    protocol_version: PROTOCOL_VERSION.into(),
                    instructions: None,
                },
                modern: true,
                next_id: 1,
                timeout,
                redactor: redactor.clone(),
                header_params: HashMap::new(),
                rejected: Vec::new(),
            };
            client.negotiate(stdio, started, timeout).await?;
            Ok(client)
        };
        connected.await.map_err(|e: McpError| e.redacted(&redactor))
    }

    /// Who the server is and the protocol version in use.
    pub fn server_info(&self) -> &ServerInfo {
        &self.info
    }

    /// Every tool the server offers (all pages).
    ///
    /// Over modern HTTP, a tool whose `x-mcp-header` annotations break the rules is left out, as
    /// the spec requires; [`Client::rejected_tools`] says which and why.
    pub async fn list_tools(&mut self) -> Result<Vec<ToolInfo>, McpError> {
        let redactor = self.redactor.clone();
        self.list_all().await.map_err(|e| e.redacted(&redactor))
    }

    /// Call tool `name` with `args` (a JSON object; `null` means no arguments), waiting at most
    /// `timeout`. A tool's own failure is a result with `is_error`; an `Err` means the call
    /// itself failed.
    pub async fn call_tool(&mut self, name: &str, args: Value, timeout: Duration) -> Result<CallResult, McpError> {
        let redactor = self.redactor.clone();
        self.call_tool_inner(name, args, timeout).await.map_err(|e| e.redacted(&redactor))
    }

    /// Tools the last [`Client::list_tools`] left out, with the reason.
    pub fn rejected_tools(&self) -> &[(String, String)] {
        &self.rejected
    }

    /// The last part of what a stdio server wrote to stderr (secrets redacted); empty for HTTP.
    pub fn stderr_tail(&self) -> String {
        match &self.transport {
            Transport::Stdio(s) => self.redactor.apply(&s.stderr_tail()),
            Transport::Http(_) => String::new(),
        }
    }

    /// Close the connection: a stdio server gets its stdin closed and a moment to exit before its
    /// process tree is stopped; a legacy HTTP session is ended with `DELETE`.
    pub async fn close(self) {
        match self.transport {
            Transport::Stdio(s) => s.close().await,
            Transport::Http(h) => h.close().await,
        }
    }

    /// Work out which era the server is from and set up the connection for it.
    async fn negotiate(&mut self, stdio: bool, started: Instant, timeout: Duration) -> Result<(), McpError> {
        let remaining = || timeout.saturating_sub(started.elapsed());
        if let Transport::Http(h) = &mut self.transport {
            h.modern = true;
            h.protocol_version = Some(PROTOCOL_VERSION.into());
        }
        // A silent legacy stdio server must leave time for `initialize`.
        let probe_timeout = if stdio { timeout / 2 } else { remaining() };
        let probe = self.send_request("server/discover", json!({}), &[], probe_timeout, "server/discover").await;
        let legacy_version = match probe {
            Ok(Ok(result)) => {
                let offered = string_list(result.get("supportedVersions"));
                if offered.iter().any(|v| v == PROTOCOL_VERSION) {
                    self.info = modern_info(&result);
                    return Ok(());
                }
                pick_legacy(&offered).ok_or(McpError::NoCommonVersion { offered })?
            }
            Ok(Err(err)) if err.code == UNSUPPORTED_PROTOCOL_VERSION => {
                let offered = string_list(err.data.as_ref().and_then(|d| d.get("supported")));
                pick_legacy(&offered).ok_or(McpError::NoCommonVersion { offered })?
            }
            Ok(Err(err)) if matches!(err.code, HEADER_MISMATCH | MISSING_CLIENT_CAPABILITY) => return Err(err.into()),
            Ok(Err(_)) => LEGACY_PROTOCOL_VERSIONS[0],
            Err(McpError::Timeout { .. }) if stdio => LEGACY_PROTOCOL_VERSIONS[0],
            Err(McpError::Http { status: 400 | 404 | 405, .. }) => LEGACY_PROTOCOL_VERSIONS[0],
            Err(e) => return Err(e),
        };
        self.initialize(legacy_version, remaining()).await
    }

    /// The legacy handshake: `initialize`, then `notifications/initialized`.
    async fn initialize(&mut self, version: &str, timeout: Duration) -> Result<(), McpError> {
        self.modern = false;
        if let Transport::Http(h) = &mut self.transport {
            h.modern = false;
            h.protocol_version = None;
        }
        let params = json!({
            "protocolVersion": version,
            "capabilities": {},
            "clientInfo": client_info(),
        });
        let result = self.send_request("initialize", params, &[], timeout, "initialize").await??;
        let agreed = result.get("protocolVersion").and_then(Value::as_str).unwrap_or_default().to_string();
        if !LEGACY_PROTOCOL_VERSIONS.contains(&agreed.as_str()) {
            return Err(McpError::NoCommonVersion { offered: vec![agreed] });
        }
        let server = result.get("serverInfo");
        self.info = ServerInfo {
            name: text_at(server, "name"),
            version: text_at(server, "version"),
            protocol_version: agreed.clone(),
            instructions: result.get("instructions").and_then(Value::as_str).map(str::to_string),
        };
        let initialized = jsonrpc::notification("notifications/initialized", None);
        match &mut self.transport {
            Transport::Stdio(s) => s.send(&initialized).await?,
            Transport::Http(h) => {
                h.protocol_version = Some(agreed);
                h.notify(&initialized, timeout.max(Duration::from_secs(1))).await?;
            }
        }
        Ok(())
    }

    /// Send one request (adding the modern `_meta`) and return the server's answer as it is.
    async fn send_request(
        &mut self,
        method: &str,
        mut params: Value,
        extra: &[(String, String)],
        timeout: Duration,
        action: &str,
    ) -> Result<Outcome, McpError> {
        if self.modern
            && let Some(obj) = params.as_object_mut()
        {
            obj.insert(
                "_meta".into(),
                json!({
                    "io.modelcontextprotocol/protocolVersion": PROTOCOL_VERSION,
                    "io.modelcontextprotocol/clientInfo": client_info(),
                    "io.modelcontextprotocol/clientCapabilities": {},
                }),
            );
        }
        let id = self.next_id;
        self.next_id += 1;
        let msg = jsonrpc::request(id, method, params);
        match &mut self.transport {
            Transport::Stdio(s) => s.request(id, &msg, timeout, action).await,
            Transport::Http(h) => h.request(id, &msg, extra, timeout, action).await,
        }
    }

    /// A request whose answer must be a complete result.
    async fn call(
        &mut self,
        method: &str,
        params: Value,
        extra: &[(String, String)],
        timeout: Duration,
        action: &str,
    ) -> Result<Value, McpError> {
        let result = self.send_request(method, params, extra, timeout, action).await?.map_err(McpError::from)?;
        match result.get("resultType").and_then(Value::as_str) {
            None | Some("complete") => Ok(result),
            Some("input_required") => {
                let asked = result
                    .get("inputRequests")
                    .and_then(Value::as_object)
                    .map(|m| {
                        m.values()
                            .filter_map(|r| r.get("method").and_then(Value::as_str))
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .unwrap_or_default();
                Err(McpError::Unsupported(if asked.is_empty() {
                    "more input".to_string()
                } else {
                    format!("more input ({asked})")
                }))
            }
            Some(other) => Err(McpError::Invalid(format!("an unknown result type `{other}`"))),
        }
    }

    fn http_modern(&self) -> bool {
        self.modern && matches!(self.transport, Transport::Http(_))
    }

    async fn list_all(&mut self) -> Result<Vec<ToolInfo>, McpError> {
        let mut tools = Vec::new();
        let mut cursor: Option<String> = None;
        let mut header_params = HashMap::new();
        let mut rejected = Vec::new();
        for _ in 0..MAX_PAGES {
            let params = match &cursor {
                Some(c) => json!({ "cursor": c }),
                None => json!({}),
            };
            let result = self.call("tools/list", params, &[], self.timeout, "tools/list").await?;
            let page = result
                .get("tools")
                .and_then(Value::as_array)
                .ok_or_else(|| McpError::Invalid("a tools/list answer without `tools`".into()))?;
            for raw in page {
                let Some(tool) = parse_tool(raw) else { continue };
                if self.http_modern() {
                    match headers::header_params(&tool.input_schema) {
                        Ok(params) => {
                            if !params.is_empty() {
                                header_params.insert(tool.name.clone(), params);
                            }
                        }
                        Err(reason) => {
                            rejected.push((tool.name.clone(), reason));
                            continue;
                        }
                    }
                }
                tools.push(tool);
            }
            let next = result.get("nextCursor").and_then(Value::as_str).filter(|c| !c.is_empty()).map(str::to_string);
            if next.is_none() || next == cursor {
                self.header_params = header_params;
                self.rejected = rejected;
                return Ok(tools);
            }
            cursor = next;
        }
        Err(McpError::Invalid(format!("tools/list went on for more than {MAX_PAGES} pages")))
    }

    async fn call_tool_inner(&mut self, name: &str, args: Value, timeout: Duration) -> Result<CallResult, McpError> {
        let args = match args {
            Value::Null => json!({}),
            Value::Object(_) => args,
            _ => return Err(McpError::Invalid("tool arguments must be a JSON object".into())),
        };
        let action = format!("tools/call `{name}`");
        let mut retried = false;
        loop {
            let extra = match self.header_params.get(name) {
                Some(params) if self.http_modern() => headers::param_headers(params, &args),
                _ => Vec::new(),
            };
            let params = json!({ "name": name, "arguments": args.clone() });
            match self.call("tools/call", params, &extra, timeout, &action).await {
                // The tool's headers changed (or were never listed): refresh and try once more.
                Err(McpError::Protocol { code: HEADER_MISMATCH, .. }) if self.http_modern() && !retried => {
                    retried = true;
                    self.list_all().await?;
                }
                Ok(result) => return Ok(call_result(&result)),
                Err(e) => return Err(e),
            }
        }
    }
}

fn client_info() -> Value {
    json!({ "name": "nasaq", "version": env!("CARGO_PKG_VERSION") })
}

fn string_list(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
        .unwrap_or_default()
}

/// The newest legacy version among `offered` that NASAQ supports.
fn pick_legacy(offered: &[String]) -> Option<&'static str> {
    LEGACY_PROTOCOL_VERSIONS.iter().copied().find(|v| offered.iter().any(|o| o == v))
}

fn text_at(v: Option<&Value>, key: &str) -> String {
    v.and_then(|v| v.get(key)).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn modern_info(result: &Value) -> ServerInfo {
    let server = result.get("_meta").and_then(|m| m.get("io.modelcontextprotocol/serverInfo"));
    ServerInfo {
        name: text_at(server, "name"),
        version: text_at(server, "version"),
        protocol_version: PROTOCOL_VERSION.into(),
        instructions: result.get("instructions").and_then(Value::as_str).map(str::to_string),
    }
}

fn parse_tool(raw: &Value) -> Option<ToolInfo> {
    let name = raw.get("name")?.as_str()?.to_string();
    let text = |k: &str| raw.get(k).and_then(Value::as_str).map(str::to_string);
    Some(ToolInfo {
        name,
        title: text("title"),
        description: text("description"),
        input_schema: raw.get("inputSchema").filter(|s| s.is_object()).cloned().unwrap_or(json!({ "type": "object" })),
        output_schema: raw.get("outputSchema").filter(|s| !s.is_null()).cloned(),
    })
}

/// Turn a `tools/call` result into a [`CallResult`].
fn call_result(result: &Value) -> CallResult {
    let mut texts: Vec<String> = Vec::new();
    let mut images = Vec::new();
    let decode = |data: &str| base64::engine::general_purpose::STANDARD.decode(data.trim()).ok();
    for block in result.get("content").and_then(Value::as_array).into_iter().flatten() {
        let field = |k: &str| block.get(k).and_then(Value::as_str);
        match field("type") {
            Some("text") => texts.push(field("text").unwrap_or_default().to_string()),
            Some("image") => match field("data").and_then(decode) {
                Some(bytes) => images.push((field("mimeType").unwrap_or("image/png").to_string(), bytes)),
                None => texts.push("[an image the server sent could not be decoded]".into()),
            },
            Some("resource") => {
                let res = block.get("resource");
                let get = |k: &str| res.and_then(|r| r.get(k)).and_then(Value::as_str);
                let mime = get("mimeType").unwrap_or_default();
                if let Some(t) = get("text") {
                    texts.push(t.to_string());
                } else if let (true, Some(bytes)) = (mime.starts_with("image/"), get("blob").and_then(decode)) {
                    images.push((mime.to_string(), bytes));
                } else {
                    texts.push(format!("[resource {}]", get("uri").unwrap_or("(no uri)")));
                }
            }
            Some("resource_link") => {
                let uri = field("uri").unwrap_or("(no uri)");
                texts.push(match field("name") {
                    Some(n) if n != uri => format!("[link: {n} {uri}]"),
                    _ => format!("[link: {uri}]"),
                });
            }
            Some("audio") => texts.push("[audio, which NASAQ doesn't play]".into()),
            _ => {}
        }
    }
    let structured = result.get("structuredContent").cloned();
    let mut text = texts.join("\n");
    if text.is_empty()
        && let Some(s) = &structured
    {
        text = s.to_string();
    }
    CallResult { text, images, structured, is_error: result.get("isError").and_then(Value::as_bool).unwrap_or(false) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_every_kind_of_content_block() {
        let result = json!({
            "content": [
                { "type": "text", "text": "first" },
                { "type": "image", "data": "AQID", "mimeType": "image/jpeg" },
                { "type": "resource", "resource": { "uri": "file:///a.txt", "text": "inside" } },
                { "type": "resource", "resource": { "uri": "file:///b.png", "mimeType": "image/png", "blob": "BAU=" } },
                { "type": "resource_link", "uri": "file:///c.rs", "name": "c.rs" },
                { "type": "image", "data": "not base64!", "mimeType": "image/png" }
            ],
            "structuredContent": { "n": 1 },
            "isError": true
        });
        let r = call_result(&result);
        assert_eq!(r.text, "first\ninside\n[link: c.rs file:///c.rs]\n[an image the server sent could not be decoded]");
        assert_eq!(r.images, [("image/jpeg".to_string(), vec![1, 2, 3]), ("image/png".to_string(), vec![4, 5])]);
        assert_eq!(r.structured, Some(json!({ "n": 1 })));
        assert!(r.is_error);
    }

    #[test]
    fn structured_only_results_have_text() {
        let r = call_result(&json!({ "content": [], "structuredContent": { "ok": true } }));
        assert_eq!(r.text, r#"{"ok":true}"#);
        assert!(!r.is_error);
    }

    #[test]
    fn server_definitions_read_from_toml() {
        #[derive(Deserialize)]
        struct Conn {
            mcp: Server,
        }
        let http: Conn = toml::from_str(
            r#"mcp = { url = "https://mcp.example.com/mcp/", headers = { Authorization = "Bearer ${key}" } }"#,
        )
        .unwrap();
        assert!(
            matches!(http.mcp, Server::Http { ref url, ref headers } if url.ends_with("/mcp/") && headers.len() == 1)
        );
        let stdio: Conn = toml::from_str(
            r#"mcp = { command = "npx", args = ["-y", "some-mcp-server"], env = { API_KEY = "${key}" } }"#,
        )
        .unwrap();
        assert!(
            matches!(stdio.mcp, Server::Stdio { ref command, ref args, .. } if command == "npx" && args.len() == 2)
        );
    }

    #[test]
    fn debug_hides_values() {
        let s = Server::Http {
            url: "https://x.example/mcp?key=sk-1".into(),
            headers: BTreeMap::from([("Authorization".into(), "Bearer sk-1".into())]),
        };
        let text = format!("{s:?}");
        assert!(!text.contains("sk-1") && text.contains("Authorization"), "{text}");
    }

    #[test]
    fn picks_the_newest_common_legacy_version() {
        assert_eq!(pick_legacy(&["2025-03-26".into(), "2025-06-18".into()]), Some("2025-06-18"));
        assert_eq!(pick_legacy(&["2099-01-01".into()]), None);
    }
}
