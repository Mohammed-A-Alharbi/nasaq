use std::sync::{Arc, Mutex};

use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::*;

#[test]
fn built_in_roles_load_and_the_planner_and_test_roles_run() {
    let roles = builtin().unwrap();
    let ids: Vec<_> = roles.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["istilam", "mukhattit", "muwazzi", "muassis", "banna", "mudaqqiq", "munassiq", "test"]);
    let runnable: Vec<_> = roles.iter().filter(|r| r.available).map(|r| r.id.as_str()).collect();
    assert_eq!(runnable, ["istilam", "mukhattit", "muwazzi", "muassis", "banna", "mudaqqiq", "munassiq", "test"]);
    assert_eq!(get("istilam").unwrap().output.unwrap().name, "change_type");
    assert_eq!(get("muassis").unwrap().output.unwrap().name, "step_diagnosis");
    assert_eq!(get("muwazzi").unwrap().output.unwrap().name, "difficulty_review");
    let planner = get("mukhattit").unwrap();
    let steps: Vec<_> = planner.steps.keys().map(String::as_str).collect();
    assert_eq!(steps, ["critic", "patch", "plan", "questions"]);
    assert_eq!(planner.for_step("plan").unwrap().output.unwrap().name, "mimar_plan");
    assert!(planner.for_step("nope").is_err());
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
    let mut def = get("muassis").unwrap();
    def.available = false;
    let err = run(&reqwest::Client::new(), &conn, "m", &def, "x", |_| {}).await.unwrap_err();
    assert!(matches!(err, RoleError::NotAvailable(_)));
}

/// A scripted Anthropic reply: an HTTP status and, for 200, the answer's tool input (or text).
enum Reply {
    Status(u16, &'static str),
    Tool(&'static str),
    Text(&'static str),
    /// A tool call cut off at max_tokens.
    Cut,
}

/// A fake Anthropic Messages server that keeps the request bodies.
async fn fake_anthropic(replies: Vec<Reply>) -> (String, Arc<Mutex<Vec<Value>>>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let bodies = Arc::new(Mutex::new(Vec::new()));
    let seen = bodies.clone();
    tokio::spawn(async move {
        for reply in replies {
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
            let ev = |v: Value| format!("event: {}\ndata: {v}\n\n", v["type"].as_str().unwrap());
            let start = ev(
                json!({ "type": "message_start", "message": { "usage": { "input_tokens": 100, "output_tokens": 1 } } }),
            );
            let (events, stop) = match reply {
                Reply::Status(code, msg) => {
                    let body = json!({ "type": "error", "error": { "type": "invalid_request_error", "message": msg } })
                        .to_string();
                    let head = format!(
                        "HTTP/1.1 {code} Bad Request\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                        body.len()
                    );
                    sock.write_all(head.as_bytes()).await.unwrap();
                    sock.write_all(body.as_bytes()).await.unwrap();
                    sock.shutdown().await.unwrap();
                    continue;
                }
                Reply::Tool(args) => (
                    vec![
                        ev(
                            json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "thinking", "thinking": "" } }),
                        ),
                        ev(json!({ "type": "content_block_stop", "index": 0 })),
                        ev(
                            json!({ "type": "content_block_start", "index": 1, "content_block": { "type": "tool_use", "id": "toolu_1", "name": "summary", "input": {} } }),
                        ),
                        ev(
                            json!({ "type": "content_block_delta", "index": 1, "delta": { "type": "input_json_delta", "partial_json": args } }),
                        ),
                        ev(json!({ "type": "content_block_stop", "index": 1 })),
                    ],
                    "tool_use",
                ),
                Reply::Text(t) => (
                    vec![
                        ev(
                            json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "text", "text": "" } }),
                        ),
                        ev(
                            json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "text_delta", "text": t } }),
                        ),
                        ev(json!({ "type": "content_block_stop", "index": 0 })),
                    ],
                    "end_turn",
                ),
                Reply::Cut => (
                    vec![
                        ev(
                            json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "tool_use", "id": "toolu_2", "name": "summary", "input": {} } }),
                        ),
                        ev(
                            json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "input_json_delta", "partial_json": "{\"summary\": \"A gree" } }),
                        ),
                        ev(json!({ "type": "content_block_stop", "index": 0 })),
                    ],
                    "max_tokens",
                ),
            };
            let end = ev(
                json!({ "type": "message_delta", "delta": { "stop_reason": stop }, "usage": { "output_tokens": 20 } }),
            ) + &ev(json!({ "type": "message_stop" }));
            let sse = format!("{start}{}{end}", events.join(""));
            let head = "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n";
            sock.write_all(head.as_bytes()).await.unwrap();
            sock.write_all(sse.as_bytes()).await.unwrap();
            sock.shutdown().await.unwrap();
        }
    });
    (url, bodies)
}

fn anthropic(url: String) -> Connection<'static> {
    let manifest = nasaq_providers::Registry::builtin().get("anthropic").unwrap();
    Connection { manifest, base_url: url, api_key: Some("test-key".into()) }
}

const GOOD: &str = r#"{"summary":"A greeting.","language":"en","words":2}"#;

#[tokio::test]
async fn opus_5_5_is_asked_with_auto_and_a_bad_answer_goes_back_as_text() {
    let (url, bodies) = fake_anthropic(vec![Reply::Tool(r#"{"summary":""}"#), Reply::Tool(GOOD)]).await;
    let run = run(&reqwest::Client::new(), &anthropic(url), "claude-opus-5-5", &get("test").unwrap(), "Hello", |_| {})
        .await
        .unwrap();
    assert_eq!((run.output["language"].as_str(), run.attempts), (Some("en"), 2));
    let bodies = bodies.lock().unwrap();
    for b in bodies.iter() {
        assert!(b.get("tool_choice").is_none(), "no forced tool_choice for claude-opus-5-5: {b}");
        assert!(b["system"][0]["text"].as_str().unwrap().contains("Answer only by calling the `summary` tool"));
    }
    let retry = bodies[1]["messages"].as_array().unwrap();
    assert_eq!(retry.len(), 1, "one user turn, nothing of the model's turn replayed");
    let text = retry[0]["content"][0]["text"].as_str().unwrap();
    assert!(
        text.starts_with("Hello") && text.contains("previous answer was rejected") && text.contains("/summary"),
        "{text}"
    );
}

#[tokio::test]
async fn a_model_that_refuses_forced_tools_is_asked_again_with_auto() {
    let (url, bodies) = fake_anthropic(vec![
        Reply::Status(400, "tool_choice: type \"tool\" and \"any\" are not supported for this model."),
        Reply::Tool(GOOD),
    ])
    .await;
    // A model the manifest doesn't know yet: forcing is tried first.
    let run = run(&reqwest::Client::new(), &anthropic(url), "claude-opus-9", &get("test").unwrap(), "Hello", |_| {})
        .await
        .unwrap();
    assert_eq!(run.attempts, 1, "the refusal isn't an attempt");
    let bodies = bodies.lock().unwrap();
    assert_eq!(bodies[0]["tool_choice"]["type"], "tool");
    assert!(bodies[1].get("tool_choice").is_none());
}

#[tokio::test]
async fn haiku_is_still_forced_and_other_400s_are_errors() {
    let (url, bodies) = fake_anthropic(vec![Reply::Tool(GOOD), Reply::Status(400, "max_tokens: too large")]).await;
    let conn = anthropic(url);
    run(&reqwest::Client::new(), &conn, "claude-haiku-5-5", &get("test").unwrap(), "Hello", |_| {}).await.unwrap();
    assert_eq!(bodies.lock().unwrap()[0]["tool_choice"], json!({ "type": "tool", "name": "summary" }));
    let err = run(&reqwest::Client::new(), &conn, "claude-haiku-5-5", &get("test").unwrap(), "Hello", |_| {})
        .await
        .unwrap_err();
    assert!(matches!(err, RoleError::Gateway(GatewayError::Provider(400, _))), "{err}");
}

#[tokio::test]
async fn json_in_a_text_answer_counts_and_a_cut_off_answer_gets_more_room() {
    let (url, bodies) = fake_anthropic(vec![
        Reply::Cut,
        Reply::Text("Here it is:\n```json\n{\"summary\":\"Hi.\",\"language\":\"en\",\"words\":1}\n```"),
    ])
    .await;
    let mut updates = Vec::new();
    let run = run(&reqwest::Client::new(), &anthropic(url), "claude-sonnet-5-5", &get("test").unwrap(), "Hi", |u| {
        updates.push(u)
    })
    .await
    .unwrap();
    assert_eq!(run.output["summary"], "Hi.");
    let RoleUpdate::Rejected { errors, .. } = &updates[1] else { panic!("{updates:?}") };
    assert!(errors[0].contains("cut off at 400"), "{errors:?}");
    let bodies = bodies.lock().unwrap();
    assert_eq!((bodies[0]["max_tokens"].as_u64(), bodies[1]["max_tokens"].as_u64()), (Some(400), Some(800)));
    assert_eq!(json_in_text("no json here"), None);
    assert_eq!(json_in_text("x {\"a\":1} y"), Some(json!({ "a": 1 })));
}

#[test]
fn arrays_and_objects_sent_as_json_strings_are_repaired() {
    let schema = json!({ "type": "object", "properties": {
        "items": { "type": "array", "items": { "type": "object", "properties": { "tags": { "type": "array" } } } },
        "meta": { "type": "object" }, "name": { "type": "string" } } });
    let mut v = json!({ "items": "[{\"tags\": \"[1, 2]\"}]", "meta": "{\"a\": 1}", "name": "[not touched]" });
    repair(&schema, &mut v);
    assert_eq!(v, json!({ "items": [{ "tags": [1, 2] }], "meta": { "a": 1 }, "name": "[not touched]" }));
    let mut extra = json!({ "items": "[{\"tags\": [1]}]}]" });
    repair(&schema, &mut extra);
    assert_eq!(extra["items"], json!([{ "tags": [1] }]), "stray closing brackets dropped");
    // Closed once too often in the middle: the next element would fall outside the array.
    let mut mid = json!({ "items": "[{\"tags\": [1]}], {\"tags\": [2]}]" });
    repair(&schema, &mut mid);
    assert_eq!(mid["items"], json!([{ "tags": [1] }, { "tags": [2] }]), "stray bracket in the middle dropped");
    let errs = check(&schema, &json!({ "items": "[oops" }));
    assert!(errs[0].contains("sent as a string"), "{errs:?}");
    let mut bad = json!({ "items": "not json" });
    repair(&schema, &mut bad);
    assert_eq!(bad["items"], "not json", "left for the schema check to report");
    let long = format!("{{\"summary\": {}}}", serde_json::to_string(&"x".repeat(1000)).unwrap());
    let errs = check(&get("test").unwrap().output.unwrap().schema, &serde_json::from_str(&long).unwrap());
    assert!(errs.iter().all(|e| e.chars().count() < 400), "{errs:?}");
}

#[tokio::test]
async fn broken_json_text_in_a_tool_call_is_asked_for_again_as_plain_json() {
    let (url, bodies) = fake_anthropic(vec![
        Reply::Tool(r#"{"summary":"Hi.","language":"en","words":1,"tags":"[\"a\"}"}"#),
        Reply::Text("```json\n{\"summary\":\"Hi.\",\"language\":\"en\",\"words\":1,\"tags\":[\"a\"]}\n```"),
    ])
    .await;
    let mut def = get("test").unwrap();
    let out = def.output.as_mut().unwrap();
    out.schema["properties"]["tags"] = json!({ "type": "array", "items": { "type": "string" } });
    let run = run(&reqwest::Client::new(), &anthropic(url), "claude-haiku-5-5", &def, "Hi", |_| {}).await.unwrap();
    assert_eq!(run.output["tags"], json!(["a"]));
    let bodies = bodies.lock().unwrap();
    assert!(bodies[0]["tools"].is_array() && bodies[0]["tool_choice"].is_object());
    assert!(bodies[1].get("tools").is_none_or(|t| t.as_array().is_some_and(Vec::is_empty)), "{}", bodies[1]);
    assert!(bodies[1].get("tool_choice").is_none());
    assert!(bodies[1].to_string().contains("don't call a tool"));
}

#[test]
fn a_feature_slipped_into_the_pillar_list_is_moved_under_a_pillar() {
    let schema = serde_json::json!({
        "type": "object",
        "properties": { "pillars": { "type": "array", "items": {
            "type": "object", "required": ["title", "features"],
            "properties": {
                "title": { "type": "string" },
                "features": { "type": "array", "items": {
                    "type": "object", "required": ["title", "stories"],
                    "properties": { "title": { "type": "string" }, "stories": { "type": "array" } }
                } }
            }
        } } }
    });
    // A feature first (no pillar before it), a real pillar, then two more slipped features.
    let mut v = serde_json::json!({ "pillars": [
        { "title": "Login", "stories": [] },
        { "title": "Billing", "features": [{ "title": "Caps", "stories": [] }] },
        { "title": "Warnings", "stories": [] },
        { "title": "Reports", "stories": [] }
    ] });
    repair(&schema, &mut v);
    assert!(check(&schema, &v).is_empty(), "{:?}", check(&schema, &v));
    let titles =
        |p: &Value| -> Vec<Value> { p["features"].as_array().unwrap().iter().map(|f| f["title"].clone()).collect() };
    let pillars = v["pillars"].as_array().unwrap();
    assert_eq!(pillars.len(), 3, "the slipped features get pillars of their own: {pillars:?}");
    assert_eq!((pillars[0]["title"].as_str(), titles(&pillars[0])), (Some("Login"), vec![json!("Login")]));
    assert_eq!(titles(&pillars[1]), [json!("Caps")], "an existing pillar is left as it was");
    assert_eq!(pillars[2]["title"], "Warnings");
    assert_eq!(titles(&pillars[2]), [json!("Warnings"), json!("Reports")], "slipped items in a row share one");
}
