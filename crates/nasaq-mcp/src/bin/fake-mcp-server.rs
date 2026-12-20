//! A stand-in MCP server over stdio, for this crate's tests only (`tests/stdio.rs`); it is not
//! shipped. Options:
//!
//! * `--era modern` (default): 2026-07-28, `server/discover`, `_meta` required on every request.
//! * `--era legacy`: `initialize` first (answers with 2025-06-18); pings the client once before its
//!   first `tools/list` answer.
//! * `--era legacy-silent`: like legacy, but never answers anything sent before `initialize`.
//! * `--supported <v>`: the one version a modern server supports (default 2026-07-28).
//! * `--sleep`: just sleep (the grandchild the `pids` tool starts).
//!
//! Tools (two `tools/list` pages): `echo`, `image` | `fail`, `pids`, `slow` (`seconds`, default 30), `crash`.
//! `crash` writes `token=<$FAKE_TOKEN>` to stderr and exits with code 3.

use std::io::{BufRead, Write};
use std::time::Duration;

use base64::Engine;
use serde_json::{Value, json};

const MODERN: &str = "2026-07-28";
const LEGACY: &str = "2025-06-18";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--sleep") {
        std::thread::sleep(Duration::from_secs(300));
        return;
    }
    let opt = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let era = opt("--era").unwrap_or_else(|| "modern".into());
    let supported = opt("--supported").unwrap_or_else(|| MODERN.into());
    let mut server = Fake { era, supported, initialized: false, pinged: false, grandchild: None };
    let stdin = std::io::stdin();
    let mut lines = stdin.lock().lines();
    while let Some(Ok(line)) = lines.next() {
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        if let Some(reply) = server.handle(&msg, &mut lines) {
            send(&reply);
        }
    }
    if let Some(mut child) = server.grandchild.take() {
        let _ = child.kill();
    }
}

fn send(v: &Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{v}");
    let _ = out.flush();
}

struct Fake {
    era: String,
    supported: String,
    initialized: bool,
    pinged: bool,
    grandchild: Option<std::process::Child>,
}

fn ok(id: &Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn err(id: &Value, code: i64, message: &str, data: Option<Value>) -> Value {
    let mut e = json!({ "code": code, "message": message });
    if let Some(d) = data {
        e["data"] = d;
    }
    json!({ "jsonrpc": "2.0", "id": id, "error": e })
}

impl Fake {
    fn handle(&mut self, msg: &Value, lines: &mut impl Iterator<Item = std::io::Result<String>>) -> Option<Value> {
        let method = msg.get("method")?.as_str()?.to_string();
        let id = msg.get("id")?.clone(); // notifications get no reply
        let params = msg.get("params").cloned().unwrap_or(json!({}));
        if self.era == "modern" {
            let version = params.pointer("/_meta/io.modelcontextprotocol~1protocolVersion").and_then(Value::as_str);
            match version {
                None => return Some(err(&id, -32602, "missing _meta protocol version", None)),
                Some(v) if v != self.supported => {
                    return Some(err(
                        &id,
                        -32022,
                        "Unsupported protocol version",
                        Some(json!({ "supported": [self.supported], "requested": v })),
                    ));
                }
                Some(_) => {}
            }
            if params.pointer("/_meta/io.modelcontextprotocol~1clientCapabilities").is_none() {
                return Some(err(&id, -32602, "missing client capabilities", None));
            }
        } else if method == "initialize" {
            self.initialized = true;
            return Some(ok(
                &id,
                json!({
                    "protocolVersion": LEGACY,
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": "fake-legacy", "version": "0.9.0" },
                    "instructions": "Legacy fake."
                }),
            ));
        } else if !self.initialized {
            if self.era == "legacy-silent" {
                return None;
            }
            return Some(err(&id, -32600, "server not initialized", None));
        }

        Some(match method.as_str() {
            "server/discover" => ok(
                &id,
                json!({
                    "resultType": "complete",
                    "supportedVersions": [self.supported],
                    "capabilities": { "tools": {} },
                    "_meta": { "io.modelcontextprotocol/serverInfo": { "name": "fake-modern", "version": "1.2.3" } },
                    "instructions": "Use echo to test.",
                    "ttlMs": 0,
                    "cacheScope": "private"
                }),
            ),
            "tools/list" => {
                if self.era != "modern" && !self.pinged {
                    self.pinged = true;
                    send(&json!({ "jsonrpc": "2.0", "id": "srv-ping", "method": "ping" }));
                    // Wait for the client's answer to the ping before answering.
                    let answered = lines.by_ref().map_while(Result::ok).any(|l| {
                        serde_json::from_str::<Value>(&l)
                            .is_ok_and(|v| v.get("id") == Some(&json!("srv-ping")) && v.get("result").is_some())
                    });
                    if !answered {
                        return None;
                    }
                }
                let schema = json!({ "type": "object", "properties": { "text": { "type": "string" } } });
                match params.get("cursor").and_then(Value::as_str) {
                    None => ok(
                        &id,
                        json!({ "tools": [
                            { "name": "echo", "title": "Echo", "description": "Says it back", "inputSchema": schema },
                            { "name": "image", "description": "A tiny picture", "inputSchema": { "type": "object" } }
                        ], "nextCursor": "page-2" }),
                    ),
                    Some("page-2") => ok(
                        &id,
                        json!({ "tools": [
                            { "name": "fail", "inputSchema": { "type": "object" } },
                            { "name": "pids", "inputSchema": { "type": "object" } },
                            { "name": "slow", "inputSchema": { "type": "object" } },
                            { "name": "crash", "inputSchema": { "type": "object" } }
                        ] }),
                    ),
                    Some(_) => err(&id, -32602, "unknown cursor", None),
                }
            }
            "tools/call" => self.call(&id, &params),
            _ => err(&id, -32601, "method not found", None),
        })
    }

    fn call(&mut self, id: &Value, params: &Value) -> Value {
        let name = params.get("name").and_then(Value::as_str).unwrap_or_default();
        let args = params.get("arguments").cloned().unwrap_or(json!({}));
        let modern = self.era == "modern";
        let done = |content: Value, extra: Value| {
            let mut r = json!({ "content": content, "isError": false });
            if modern {
                r["resultType"] = json!("complete");
            }
            if let (Some(r), Some(extra)) = (r.as_object_mut(), extra.as_object()) {
                r.extend(extra.clone());
            }
            ok(id, r)
        };
        match name {
            "echo" => {
                let text = args.get("text").and_then(Value::as_str).unwrap_or_default().to_string();
                done(json!([{ "type": "text", "text": text }]), json!({ "structuredContent": { "echo": text } }))
            }
            "image" => {
                let data = base64::engine::general_purpose::STANDARD.encode([137u8, 80, 78, 71]);
                done(
                    json!([
                        { "type": "text", "text": "a picture" },
                        { "type": "image", "data": data, "mimeType": "image/png" }
                    ]),
                    json!({}),
                )
            }
            "fail" => done(json!([{ "type": "text", "text": "it went wrong" }]), json!({ "isError": true })),
            "pids" => {
                let child = std::env::current_exe()
                    .and_then(|exe| {
                        std::process::Command::new(exe)
                            .arg("--sleep")
                            .stdin(std::process::Stdio::null())
                            .stdout(std::process::Stdio::null())
                            .stderr(std::process::Stdio::null())
                            .spawn()
                    })
                    .ok();
                let child_pid = child.as_ref().map(|c| c.id()).unwrap_or(0);
                self.grandchild = child;
                done(json!([{ "type": "text", "text": format!("{} {child_pid}", std::process::id()) }]), json!({}))
            }
            "slow" => {
                let secs = args.get("seconds").and_then(Value::as_f64).unwrap_or(30.0);
                std::thread::sleep(Duration::from_secs_f64(secs));
                done(json!([{ "type": "text", "text": "finally" }]), json!({}))
            }
            "crash" => {
                eprintln!("about to fail; token={}", std::env::var("FAKE_TOKEN").unwrap_or_default());
                std::process::exit(3);
            }
            other => err(id, -32602, &format!("Unknown tool: {other}"), None),
        }
    }
}
