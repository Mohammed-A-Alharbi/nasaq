use std::sync::{Arc, Mutex};

use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::*;

#[test]
fn built_in_roles_load_and_only_the_test_role_runs() {
    let roles = builtin().unwrap();
    let ids: Vec<_> = roles.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["mukhattit", "muwazzi", "muassis", "test"]);
    assert!(roles.iter().filter(|r| r.available).all(|r| r.id == "test"));
    assert_eq!(get("muwazzi").unwrap().display.ar, "الموزِّع");
    assert!(matches!(get("nope"), Err(RoleError::Unknown(_))));
}

#[test]
fn bad_definitions_are_refused() {
    let v2 = "schema_version: 2\nid: x\ndisplay: {en: X, ar: X}\npurpose: p\nmodel: {default: route:fast}\n";
    assert!(parse("x.yaml", v2).unwrap_err().to_string().contains("schema_version 2"));
    let no_output = "schema_version: 1\nid: x\ndisplay: {en: X, ar: X}\npurpose: p\nmodel: {default: route:fast}\n";
    assert!(parse("x.yaml", no_output).unwrap_err().to_string().contains("needs an `output`"));
    let bad_schema = format!("{no_output}output: {{name: o, description: d, schema: {{type: 12}}}}\n");
    assert!(parse("x.yaml", &bad_schema).unwrap_err().to_string().contains("output.schema"));
}

#[test]
fn schema_errors_are_readable() {
    let schema = get("test").unwrap().output.unwrap().schema;
    assert!(check(&schema, &json!({ "summary": "Hi", "language": "en", "words": 1 })).is_empty());
    let errs = check(&schema, &json!({ "summary": "", "language": "english", "extra": 1 }));
    let all = errs.join(" | ");
    assert!(all.contains("/summary"), "{all}");
    assert!(all.contains("/language"), "{all}");
    assert!(all.contains("words"), "{all}");
}

/// A fake OpenAI-compatible server: answers each POST with the next scripted tool-call
/// arguments, and keeps the request bodies.
async fn fake(answers: Vec<&'static str>) -> (String, Arc<Mutex<Vec<Value>>>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let bodies = Arc::new(Mutex::new(Vec::new()));
    let seen = bodies.clone();
    tokio::spawn(async move {
        for args in answers {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = Vec::new();
            let body = loop {
                let mut chunk = [0u8; 8192];
                let n = sock.read(&mut chunk).await.unwrap();
                buf.extend_from_slice(&chunk[..n]);
                let text = String::from_utf8_lossy(&buf).to_string();
                if let Some(i) = text.find("\r\n\r\n") {
                    let len: usize = text[..i]
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse().unwrap())
                        })
                        .unwrap_or(0);
                    if buf.len() >= i + 4 + len {
                        break text[i + 4..i + 4 + len].to_string();
                    }
                }
            };
            seen.lock().unwrap().push(serde_json::from_str::<Value>(&body).unwrap());
            let call = json!({ "choices": [{ "index": 0, "delta": { "tool_calls": [{ "index": 0, "id": "c1", "type": "function",
                "function": { "name": "summary", "arguments": args } }] } }] });
            let end = json!({ "choices": [{ "index": 0, "delta": {}, "finish_reason": "tool_calls" }],
                "usage": { "prompt_tokens": 100, "completion_tokens": 20 } });
            let sse = format!("data: {call}\n\ndata: {end}\n\ndata: [DONE]\n\n");
            let head = "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n";
            sock.write_all(head.as_bytes()).await.unwrap();
            sock.write_all(sse.as_bytes()).await.unwrap();
            sock.shutdown().await.unwrap();
        }
    });
    (url, bodies)
}

fn connection(url: String) -> Connection<'static> {
    let manifest = nasaq_providers::Registry::builtin().get("openai").unwrap();
    Connection { manifest, base_url: url, api_key: Some("test-key".into()) }
}

#[tokio::test]
async fn a_rejected_answer_goes_back_with_its_errors_and_the_second_one_passes() {
    let (url, bodies) =
        fake(vec![r#"{"summary":"","language":"english"}"#, r#"{"summary":"A greeting.","language":"en","words":2}"#])
            .await;
    let conn = connection(url);
    let mut updates = Vec::new();
    let run =
        run(&reqwest::Client::new(), &conn, "gpt-test", &get("test").unwrap(), "Hello there", |u| updates.push(u))
            .await
            .unwrap();
    assert_eq!(run.output["language"], "en");
    assert_eq!(run.attempts, 2);
    assert_eq!((run.usage.input_tokens, run.usage.output_tokens), (200, 40), "both calls counted");
    assert!(matches!(updates[1], RoleUpdate::Rejected { attempt: 1, .. }));

    let bodies = bodies.lock().unwrap();
    assert_eq!(bodies[0]["tool_choice"]["function"]["name"], "summary", "the answer tool is forced");
    let retry = bodies[1]["messages"].as_array().unwrap();
    let feedback = retry.iter().find(|m| m["role"] == "tool").expect("the errors go back as the tool result");
    assert!(feedback["content"].as_str().unwrap().contains("doesn't match the schema"));
}

#[tokio::test]
async fn giving_up_after_the_last_attempt_keeps_the_errors_and_the_tokens() {
    let (url, _) = fake(vec![r#"{"summary":1}"#, r#"{"summary":2}"#, r#"{"summary":3}"#]).await;
    let conn = connection(url);
    let err = run(&reqwest::Client::new(), &conn, "gpt-test", &get("test").unwrap(), "x", |_| {}).await.unwrap_err();
    let RoleError::Invalid { attempts, errors, usage } = err else { panic!("{err}") };
    assert_eq!(attempts, 3);
    assert!(!errors.is_empty());
    assert_eq!(usage.input_tokens, 300);
}

#[tokio::test]
async fn roles_whose_stage_isnt_built_dont_run() {
    let conn = connection("http://127.0.0.1:9".into());
    let err = run(&reqwest::Client::new(), &conn, "m", &get("mukhattit").unwrap(), "x", |_| {}).await.unwrap_err();
    assert!(matches!(err, RoleError::NotAvailable(_)));
}
