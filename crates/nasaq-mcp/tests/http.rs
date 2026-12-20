//! The Streamable HTTP transport against a small fake server on 127.0.0.1 (JSON and SSE answers,
//! modern and legacy servers).

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nasaq_mcp::{Client, McpError, PROTOCOL_VERSION, Server};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const TIMEOUT: Duration = Duration::from_secs(20);
const TOKEN: &str = "Bearer sk-test-0123456789";

/// One request the fake received.
#[derive(Debug, Clone)]
struct Req {
    method: String,
    headers: HashMap<String, String>,
    body: Value,
}

impl Req {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }
    fn rpc_method(&self) -> &str {
        self.body.get("method").and_then(Value::as_str).unwrap_or_default()
    }
}

enum Reply {
    Json(u16, Vec<(&'static str, String)>, Value),
    Sse(Vec<Value>),
    Text(u16, String),
    Accepted,
    Hang,
}

type Log = Arc<Mutex<Vec<Req>>>;

/// Serve `handler` on a free local port; returns the MCP URL and the log of requests.
async fn serve(handler: impl Fn(&Req) -> Reply + Send + Sync + 'static) -> (String, Log) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/mcp", listener.local_addr().unwrap());
    let log: Log = Arc::default();
    let handler = Arc::new(handler);
    let log2 = log.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else { return };
            let handler = handler.clone();
            let log = log2.clone();
            tokio::spawn(async move {
                let Some(req) = read_request(&mut sock).await else { return };
                log.lock().unwrap().push(req.clone());
                let reply = handler(&req);
                let (head, body) = match reply {
                    Reply::Json(status, extra, v) => {
                        let body = v.to_string().into_bytes();
                        let mut head = format!(
                            "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
                            body.len()
                        );
                        for (k, v) in extra {
                            head.push_str(&format!("{k}: {v}\r\n"));
                        }
                        (head, body)
                    }
                    Reply::Sse(events) => {
                        let mut body = String::from(": hello\n\n");
                        for e in events {
                            body.push_str(&format!("event: message\ndata: {e}\n\n"));
                        }
                        ("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n".to_string(), body.into_bytes())
                    }
                    Reply::Text(status, text) => (
                        format!(
                            "HTTP/1.1 {status} X\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n",
                            text.len()
                        ),
                        text.into_bytes(),
                    ),
                    Reply::Accepted => ("HTTP/1.1 202 Accepted\r\nContent-Length: 0\r\n".to_string(), Vec::new()),
                    Reply::Hang => {
                        tokio::time::sleep(Duration::from_secs(60)).await;
                        return;
                    }
                };
                let _ = sock.write_all(format!("{head}Connection: close\r\n\r\n").as_bytes()).await;
                let _ = sock.write_all(&body).await;
                let _ = sock.shutdown().await;
            });
        }
    });
    (url, log)
}

async fn read_request(sock: &mut tokio::net::TcpStream) -> Option<Req> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        let n = sock.read(&mut chunk).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let mut lines = head.split("\r\n");
    let method = lines.next()?.split(' ').next()?.to_string();
    let headers: HashMap<String, String> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
        .collect();
    let len: usize = headers.get("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut body = buf[head_end + 4..].to_vec();
    while body.len() < len {
        let n = sock.read(&mut chunk).await.ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    Some(Req { method, headers, body: serde_json::from_slice(&body).unwrap_or(Value::Null) })
}

fn http() -> reqwest::Client {
    reqwest::Client::builder().no_proxy().build().unwrap()
}

fn server(url: &str) -> Server {
    Server::Http { url: url.to_string(), headers: BTreeMap::from([("Authorization".to_string(), TOKEN.to_string())]) }
}

fn result(req: &Req, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": req.body["id"], "result": result })
}

fn rpc_error(req: &Req, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": req.body["id"], "error": { "code": code, "message": message } })
}

fn text_result(req: &Req, text: &str) -> Value {
    result(req, json!({ "resultType": "complete", "content": [{ "type": "text", "text": text }] }))
}

/// A modern (2026-07-28) server.
fn modern(req: &Req) -> Reply {
    if req.header("mcp-protocol-version") != Some(PROTOCOL_VERSION) {
        return Reply::Text(400, "missing protocol version".into());
    }
    match req.rpc_method() {
        "server/discover" => Reply::Json(
            200,
            vec![],
            result(
                req,
                json!({
                    "resultType": "complete",
                    "supportedVersions": [PROTOCOL_VERSION, "2025-11-25"],
                    "capabilities": { "tools": {} },
                    "_meta": { "io.modelcontextprotocol/serverInfo": { "name": "fake-http", "version": "2.0.0" } },
                    "ttlMs": 0,
                    "cacheScope": "private"
                }),
            ),
        ),
        "tools/list" => {
            let page = match req.body["params"].get("cursor").and_then(Value::as_str) {
                None => json!({ "resultType": "complete", "nextCursor": "2", "tools": [
                    { "name": "echo", "inputSchema": { "type": "object", "properties": { "text": { "type": "string" } } } },
                    { "name": "region", "inputSchema": { "type": "object", "properties": {
                        "region": { "type": "string", "x-mcp-header": "Region" } } } },
                    { "name": "bad_header", "inputSchema": { "type": "object", "properties": {
                        "n": { "type": "number", "x-mcp-header": "N" } } } }
                ] }),
                Some(_) => json!({ "resultType": "complete", "tools": [
                    { "name": "streamed", "inputSchema": { "type": "object" } },
                    { "name": "slow", "inputSchema": { "type": "object" } }
                ] }),
            };
            Reply::Json(200, vec![], result(req, page))
        }
        "tools/call" => {
            let name = req.body["params"]["name"].as_str().unwrap_or_default();
            if req.header("mcp-name") != Some(name) {
                return Reply::Json(400, vec![], rpc_error(req, -32020, "Mcp-Name header mismatch"));
            }
            match name {
                "echo" => Reply::Json(
                    200,
                    vec![],
                    text_result(req, req.body["params"]["arguments"]["text"].as_str().unwrap_or("")),
                ),
                "region" => {
                    match (req.header("mcp-param-region"), req.body["params"]["arguments"]["region"].as_str()) {
                        (Some(h), Some(b)) if h == b => {
                            Reply::Json(200, vec![], text_result(req, &format!("region {h}")))
                        }
                        _ => Reply::Json(400, vec![], rpc_error(req, -32020, "Mcp-Param-Region header mismatch")),
                    }
                }
                "streamed" => Reply::Sse(vec![
                    json!({ "jsonrpc": "2.0", "method": "notifications/progress", "params": { "progress": 1 } }),
                    text_result(req, "streamed answer"),
                ]),
                "slow" => Reply::Hang,
                _ => Reply::Json(200, vec![], rpc_error(req, -32602, "Unknown tool")),
            }
        }
        _ => Reply::Json(404, vec![], rpc_error(req, -32601, "Method not found")),
    }
}

/// A legacy (2025-06-18) server with sessions.
fn legacy(req: &Req) -> Reply {
    if req.method == "DELETE" {
        return Reply::Text(200, String::new());
    }
    let method = req.rpc_method();
    if method == "initialize" {
        let r = result(
            req,
            json!({
                "protocolVersion": "2025-06-18",
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "fake-http-legacy", "version": "0.5.0" },
                "instructions": "Old but gold."
            }),
        );
        return Reply::Json(200, vec![("Mcp-Session-Id", "sess-1".to_string())], r);
    }
    if req.header("mcp-session-id") != Some("sess-1") {
        return Reply::Text(400, "Bad Request: No valid session ID provided".into());
    }
    if req.header("mcp-protocol-version") != Some("2025-06-18") {
        return Reply::Text(400, "Bad Request: Unsupported protocol version".into());
    }
    if req.body.get("id").is_none() || method.is_empty() {
        return Reply::Accepted; // notifications and the client's replies
    }
    match method {
        "tools/list" => Reply::Sse(vec![
            json!({ "jsonrpc": "2.0", "id": "p1", "method": "ping" }),
            result(
                req,
                json!({ "tools": [{ "name": "echo", "description": "Echo", "inputSchema": { "type": "object" } }] }),
            ),
        ]),
        "tools/call" => {
            Reply::Sse(vec![result(req, json!({ "content": [{ "type": "text", "text": "legacy echo" }] }))])
        }
        _ => Reply::Json(200, vec![], rpc_error(req, -32601, "Method not found")),
    }
}

#[tokio::test]
async fn modern_server_over_json_and_sse() {
    let (url, log) = serve(modern).await;
    let mut c = Client::connect(&server(&url), &http(), TIMEOUT).await.unwrap();
    assert_eq!(c.server_info().protocol_version, PROTOCOL_VERSION);
    assert_eq!(c.server_info().name, "fake-http");

    let tools = c.list_tools().await.unwrap();
    let names: Vec<_> = tools.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["echo", "region", "streamed", "slow"], "two pages; the bad x-mcp-header tool left out");
    assert_eq!(c.rejected_tools().len(), 1);
    assert_eq!(c.rejected_tools()[0].0, "bad_header");

    assert_eq!(c.call_tool("echo", json!({ "text": "json" }), TIMEOUT).await.unwrap().text, "json");
    assert_eq!(c.call_tool("streamed", json!({}), TIMEOUT).await.unwrap().text, "streamed answer");
    assert_eq!(c.call_tool("region", json!({ "region": "eu-west" }), TIMEOUT).await.unwrap().text, "region eu-west");

    let log = log.lock().unwrap().clone();
    for req in &log {
        assert_eq!(req.method, "POST");
        assert_eq!(req.header("authorization"), Some(TOKEN));
        assert_eq!(req.header("mcp-protocol-version"), Some(PROTOCOL_VERSION));
        assert_eq!(req.header("mcp-method"), Some(req.rpc_method()));
        assert!(
            req.header("accept").is_some_and(|a| a.contains("application/json") && a.contains("text/event-stream"))
        );
        assert!(req.header("mcp-session-id").is_none());
        assert_eq!(req.body["params"]["_meta"]["io.modelcontextprotocol/protocolVersion"], PROTOCOL_VERSION);
        assert_eq!(req.body["params"]["_meta"]["io.modelcontextprotocol/clientInfo"]["name"], "nasaq");
    }
    let region = log.iter().find(|r| r.body["params"]["name"] == "region").unwrap();
    assert_eq!(region.header("mcp-param-region"), Some("eu-west"));
    c.close().await;
}

#[tokio::test]
async fn a_header_mismatch_refreshes_the_tool_list_and_retries() {
    let (url, log) = serve(modern).await;
    let mut c = Client::connect(&server(&url), &http(), TIMEOUT).await.unwrap();
    // Called before list_tools: NASAQ doesn't know about x-mcp-header yet.
    let r = c.call_tool("region", json!({ "region": "me-central" }), TIMEOUT).await.unwrap();
    assert_eq!(r.text, "region me-central");
    let methods: Vec<String> = log.lock().unwrap().iter().map(|r| r.rpc_method().to_string()).collect();
    assert_eq!(methods, ["server/discover", "tools/call", "tools/list", "tools/list", "tools/call"]);
}

#[tokio::test]
async fn legacy_server_gets_a_session() {
    let (url, log) = serve(legacy).await;
    let mut c = Client::connect(&server(&url), &http(), TIMEOUT).await.unwrap();
    let info = c.server_info().clone();
    assert_eq!((info.name.as_str(), info.protocol_version.as_str()), ("fake-http-legacy", "2025-06-18"));
    assert_eq!(info.instructions.as_deref(), Some("Old but gold."));
    let tools = c.list_tools().await.unwrap();
    assert_eq!(tools.len(), 1);
    assert_eq!(c.call_tool("echo", json!({}), TIMEOUT).await.unwrap().text, "legacy echo");
    c.close().await;

    let log = log.lock().unwrap().clone();
    let init = log.iter().find(|r| r.rpc_method() == "initialize").unwrap();
    assert!(init.header("mcp-protocol-version").is_none(), "no version header before initialize");
    assert_eq!(init.body["params"]["protocolVersion"], "2025-11-25");
    assert!(log.iter().any(|r| r.rpc_method() == "notifications/initialized"));
    let ping_reply = log.iter().find(|r| r.body["id"] == "p1").expect("the ping was answered");
    assert_eq!(ping_reply.body["result"], json!({}));
    let delete = log.iter().find(|r| r.method == "DELETE").expect("the session was ended");
    assert_eq!(delete.header("mcp-session-id"), Some("sess-1"));
}

#[tokio::test]
async fn http_errors_never_show_the_key() {
    let (url, _) = serve(|req: &Req| {
        Reply::Text(401, format!("invalid credentials: {}", req.header("authorization").unwrap_or_default()))
    })
    .await;
    let e = Client::connect(&server(&url), &http(), TIMEOUT).await.err().expect("unauthorised");
    let text = e.to_string();
    assert!(matches!(e, McpError::Http { status: 401, .. }), "{text}");
    assert!(!text.contains("sk-test-0123456789"), "{text}");
    assert!(text.contains("[redacted]"), "{text}");
}

#[tokio::test]
async fn slow_http_calls_time_out() {
    let (url, _) = serve(modern).await;
    let mut c = Client::connect(&server(&url), &http(), TIMEOUT).await.unwrap();
    let e = c.call_tool("slow", json!({}), Duration::from_millis(300)).await.unwrap_err();
    assert!(matches!(e, McpError::Timeout { .. }), "{e}");
    assert_eq!(c.call_tool("echo", json!({ "text": "still here" }), TIMEOUT).await.unwrap().text, "still here");
}

#[tokio::test]
async fn an_unreachable_server_is_a_network_error() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/mcp?key=sk-in-the-query", listener.local_addr().unwrap());
    drop(listener);
    let e = Client::connect(&server(&url), &http(), TIMEOUT).await.err().expect("nothing listens");
    let text = e.to_string();
    assert!(matches!(e, McpError::Network(_)), "{text}");
    assert!(!text.contains("sk-in-the-query"), "the URL is left out: {text}");
}
