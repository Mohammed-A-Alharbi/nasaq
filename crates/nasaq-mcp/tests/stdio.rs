//! The stdio transport against `fake-mcp-server` (src/bin), modern and legacy.

use std::collections::BTreeMap;
use std::time::Duration;

use nasaq_mcp::{Client, McpError, PROTOCOL_VERSION, Server};
use serde_json::json;

const FAKE: &str = env!("CARGO_BIN_EXE_fake-mcp-server");
const TIMEOUT: Duration = Duration::from_secs(20);

fn server(args: &[&str], env: &[(&str, &str)]) -> Server {
    Server::Stdio {
        command: FAKE.to_string(),
        args: args.iter().map(|a| a.to_string()).collect(),
        env: env.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<BTreeMap<_, _>>(),
        cwd: None,
    }
}

async fn connect(args: &[&str]) -> Client {
    Client::connect(&server(args, &[]), &reqwest::Client::new(), TIMEOUT).await.expect("connect")
}

async fn gone_soon(pid: u32) -> bool {
    for _ in 0..100 {
        if !nasaq_platform::process::is_running(pid) {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    false
}

#[tokio::test]
async fn modern_server_lists_and_calls_tools() {
    let mut c = connect(&[]).await;
    let info = c.server_info().clone();
    assert_eq!(info.protocol_version, PROTOCOL_VERSION);
    assert_eq!((info.name.as_str(), info.version.as_str()), ("fake-modern", "1.2.3"));
    assert_eq!(info.instructions.as_deref(), Some("Use echo to test."));

    let tools = c.list_tools().await.unwrap();
    let names: Vec<_> = tools.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["echo", "image", "fail", "pids", "slow", "crash"], "both pages");
    assert_eq!(tools[0].title.as_deref(), Some("Echo"));
    assert_eq!(tools[0].input_schema["properties"]["text"]["type"], "string");

    let r = c.call_tool("echo", json!({ "text": "مرحبا" }), TIMEOUT).await.unwrap();
    assert_eq!(r.text, "مرحبا");
    assert_eq!(r.structured, Some(json!({ "echo": "مرحبا" })));
    assert!(!r.is_error);

    let r = c.call_tool("image", json!(null), TIMEOUT).await.unwrap();
    assert_eq!(r.text, "a picture");
    assert_eq!(r.images, [("image/png".to_string(), vec![137, 80, 78, 71])]);

    let r = c.call_tool("fail", json!({}), TIMEOUT).await.unwrap();
    assert!(r.is_error);
    assert_eq!(r.text, "it went wrong");

    let e = c.call_tool("nope", json!({}), TIMEOUT).await.unwrap_err();
    assert!(matches!(e, McpError::Protocol { code: -32602, ref message } if message.contains("nope")), "{e}");
    c.close().await;
}

#[tokio::test]
async fn legacy_server_gets_the_initialize_handshake() {
    let mut c = connect(&["--era", "legacy"]).await;
    let info = c.server_info().clone();
    assert_eq!(info.protocol_version, "2025-06-18", "the server's choice among legacy versions");
    assert_eq!(info.name, "fake-legacy");
    assert_eq!(info.instructions.as_deref(), Some("Legacy fake."));
    // The fake pings before answering its first tools/list; the client must answer the ping.
    let tools = c.list_tools().await.unwrap();
    assert_eq!(tools.len(), 6);
    let r = c.call_tool("echo", json!({ "text": "hi" }), TIMEOUT).await.unwrap();
    assert_eq!(r.text, "hi");
    c.close().await;
}

#[tokio::test]
async fn silent_legacy_server_is_found_after_the_probe_times_out() {
    let c = Client::connect(&server(&["--era", "legacy-silent"], &[]), &reqwest::Client::new(), Duration::from_secs(4))
        .await
        .expect("falls back to initialize");
    assert_eq!(c.server_info().protocol_version, "2025-06-18");
    c.close().await;
}

#[tokio::test]
async fn no_common_version_is_an_error() {
    let e = Client::connect(&server(&["--supported", "2099-01-01"], &[]), &reqwest::Client::new(), TIMEOUT)
        .await
        .err()
        .expect("no common version");
    assert!(matches!(e, McpError::NoCommonVersion { ref offered } if offered == &["2099-01-01"]), "{e}");
}

#[tokio::test]
async fn slow_calls_time_out_and_the_client_keeps_working() {
    let mut c = connect(&[]).await;
    let e = c.call_tool("slow", json!({ "seconds": 1 }), Duration::from_millis(300)).await.unwrap_err();
    assert!(matches!(e, McpError::Timeout { .. }), "{e}");
    assert!(e.to_string().contains("tools/call `slow`"), "{e}");
    // The late answer to the timed-out call is skipped; the next call gets its own answer.
    let r = c.call_tool("echo", json!({ "text": "after" }), TIMEOUT).await.unwrap();
    assert_eq!(r.text, "after");
    c.close().await;
}

#[tokio::test]
async fn a_crash_is_reported_with_stderr_and_secrets_redacted() {
    let secret = "sk-very-secret-value";
    let mut c = Client::connect(&server(&[], &[("FAKE_TOKEN", secret)]), &reqwest::Client::new(), TIMEOUT)
        .await
        .expect("connect");
    let e = c.call_tool("crash", json!({}), TIMEOUT).await.unwrap_err();
    let text = e.to_string();
    assert!(matches!(e, McpError::Closed(_)), "{text}");
    assert!(text.contains("exit code 3"), "{text}");
    assert!(text.contains("token=[redacted]"), "stderr is included, redacted: {text}");
    assert!(!text.contains(secret), "{text}");
    assert!(!c.stderr_tail().contains(secret));
    // Later calls fail cleanly too.
    assert!(c.call_tool("echo", json!({}), TIMEOUT).await.is_err());
}

#[tokio::test]
async fn a_missing_program_cannot_start() {
    let s = Server::Stdio {
        command: "nasaq-no-such-mcp-server-program".into(),
        args: vec![],
        env: BTreeMap::new(),
        cwd: None,
    };
    let e = Client::connect(&s, &reqwest::Client::new(), TIMEOUT).await.err().expect("no such program");
    assert!(matches!(e, McpError::Start(_)), "{e}");
}

#[tokio::test]
async fn dropping_the_client_stops_the_server_and_its_children() {
    let mut c = connect(&[]).await;
    let r = c.call_tool("pids", json!({}), TIMEOUT).await.unwrap();
    let pids: Vec<u32> = r.text.split_whitespace().filter_map(|p| p.parse().ok()).collect();
    let [server_pid, child_pid] = pids[..] else { panic!("two pids: {}", r.text) };
    assert!(child_pid != 0, "the fake started its child");
    assert!(nasaq_platform::process::is_running(server_pid));
    assert!(nasaq_platform::process::is_running(child_pid));
    drop(c);
    assert!(gone_soon(server_pid).await, "server {server_pid} still running");
    assert!(gone_soon(child_pid).await, "grandchild {child_pid} still running");
}

#[tokio::test]
async fn closing_the_client_stops_the_server_and_its_children() {
    let mut c = connect(&["--era", "legacy"]).await;
    let r = c.call_tool("pids", json!({}), TIMEOUT).await.unwrap();
    let pids: Vec<u32> = r.text.split_whitespace().filter_map(|p| p.parse().ok()).collect();
    c.close().await;
    for pid in pids {
        assert!(gone_soon(pid).await, "{pid} still running after close");
    }
}
