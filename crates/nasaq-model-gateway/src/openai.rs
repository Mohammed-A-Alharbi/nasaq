//! OpenAI Chat Completions wire format (OpenAI, OpenRouter, Groq, Gemini
//! compat, Ollama, LM Studio, and other compatible servers).

use nasaq_domain::{ChatRequest, Part, Role, StreamEvent, Usage, Value};
use nasaq_providers::Quirks;
use serde_json::json;

use crate::{DecodeState, Decoded, GatewayError, role_str};

pub fn body(req: &ChatRequest, quirks: &Quirks) -> Value {
    let mut messages = Vec::new();
    for m in &req.messages {
        match m.role {
            Role::System | Role::User => {
                // Tool results must directly follow the assistant's tool_calls.
                for p in &m.parts {
                    if let Part::ToolResult { call_id, content, .. } = p {
                        messages.push(json!({ "role": "tool", "tool_call_id": call_id, "content": content }));
                    }
                }
                let text = m.text();
                let images: Vec<Value> = m
                    .parts
                    .iter()
                    .filter_map(|p| match p {
                        Part::Image { media_type, data } => Some(json!({
                            "type": "image_url",
                            "image_url": { "url": format!("data:{media_type};base64,{data}") },
                        })),
                        _ => None,
                    })
                    .collect();
                if !images.is_empty() && m.role == Role::User {
                    // Tool messages can't carry pictures here, so they follow as a user message.
                    let mut content = Vec::with_capacity(images.len() + 1);
                    content.push(json!({
                        "type": "text",
                        "text": if text.is_empty() { "(pictures from the tool results above)".to_string() } else { text },
                    }));
                    content.extend(images);
                    messages.push(json!({ "role": "user", "content": content }));
                } else if !text.is_empty() {
                    messages.push(json!({ "role": role_str(m.role), "content": text }));
                }
            }
            Role::Assistant => {
                let text = m.text();
                let calls: Vec<Value> = m
                    .tool_calls()
                    .map(|(id, name, args)| {
                        json!({
                            "id": id,
                            "type": "function",
                            "function": { "name": name, "arguments": args.to_string() },
                        })
                    })
                    .collect();
                let mut msg = json!({
                    "role": "assistant",
                    "content": if text.is_empty() { Value::Null } else { Value::String(text) },
                });
                if !calls.is_empty() {
                    msg["tool_calls"] = Value::Array(calls);
                }
                messages.push(msg);
            }
        }
    }
    if quirks.cache_control {
        mark_cache_breakpoints(&mut messages);
    }
    let mut body = json!({ "model": req.model, "messages": messages, "stream": true });
    if quirks.prompt_cache_key {
        body["prompt_cache_key"] = json!(cache_key(req));
    }
    let cap_field = quirks.max_tokens_field.as_deref().unwrap_or("max_tokens");
    body[cap_field] = json!(req.max_tokens);
    if quirks.stream_usage {
        body["stream_options"] = json!({ "include_usage": true });
    }
    if !req.tools.is_empty() {
        body["tools"] = req
            .tools
            .iter()
            .map(|t| {
                let (description, schema) = crate::portable_tool(&t.description, &t.input_schema);
                json!({
                    "type": "function",
                    "function": { "name": t.name, "description": description, "parameters": schema },
                })
            })
            .collect();
    }
    if let Some(name) = &req.force_tool {
        body["tool_choice"] = json!({ "type": "function", "function": { "name": name } });
    }
    body
}

/// A key for the request's stable prefix: the model, the system prompt and the tools' names. Every
/// call of one session shares it, so the provider can send them to the same cache.
fn cache_key(req: &ChatRequest) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(req.model.as_bytes());
    for m in req.messages.iter().filter(|m| m.role == Role::System) {
        h.update([0]);
        h.update(m.text().as_bytes());
    }
    for t in &req.tools {
        h.update([1]);
        h.update(t.name.as_bytes());
    }
    let d = h.finalize();
    format!("nasaq-{}", d.iter().take(8).map(|b| format!("{b:02x}")).collect::<String>())
}

/// Two `cache_control` breakpoints: the end of the system prompt (stable for the session) and the
/// newest message with content (the conversation so far, read back on the next call).
fn mark_cache_breakpoints(messages: &mut [Value]) {
    fn mark(m: &mut Value) -> bool {
        match m["content"].take() {
            Value::String(text) if !text.is_empty() => {
                m["content"] = json!([{ "type": "text", "text": text, "cache_control": { "type": "ephemeral" } }]);
                true
            }
            Value::Array(mut parts) if !parts.is_empty() => {
                if let Some(last) = parts.iter_mut().rev().find(|p| p["type"] == "text") {
                    last["cache_control"] = json!({ "type": "ephemeral" });
                }
                m["content"] = Value::Array(parts);
                true
            }
            other => {
                m["content"] = other;
                false
            }
        }
    }
    if let Some(sys) = messages.iter_mut().find(|m| m["role"] == "system") {
        mark(sys);
    }
    let start = usize::from(messages.first().is_some_and(|m| m["role"] == "system"));
    if let Some(rest) = messages.get_mut(start..) {
        for m in rest.iter_mut().rev() {
            if mark(m) {
                break;
            }
        }
    }
}

pub fn decode(data: &str, st: &mut DecodeState) -> Decoded {
    if data.trim() == "[DONE]" {
        return st.finish();
    }
    let v: Value = match serde_json::from_str(data) {
        Ok(v) => v,
        Err(e) => return vec![Err(GatewayError::Protocol(e.to_string()))],
    };
    if let Some(err) = v.get("error") {
        return vec![Err(GatewayError::Provider(0, err.to_string()))];
    }
    let mut out = Vec::new();
    if let Some(choice) = v["choices"].get(0) {
        let delta = &choice["delta"];
        if let Some(text) = delta["content"].as_str().filter(|t| !t.is_empty()) {
            out.push(Ok(StreamEvent::TextDelta { text: text.to_string() }));
        }
        if let Some(calls) = delta["tool_calls"].as_array() {
            for (pos, c) in calls.iter().enumerate() {
                let idx = c["index"].as_u64().unwrap_or(pos as u64);
                let pending = st.calls.entry(idx).or_default();
                if let Some(id) = c["id"].as_str().filter(|s| !s.is_empty()) {
                    pending.id = id.to_string();
                }
                if let Some(name) = c["function"]["name"].as_str() {
                    pending.name.push_str(name);
                }
                if let Some(args) = c["function"]["arguments"].as_str() {
                    pending.args.push_str(args);
                }
            }
        }
        if let Some(r) = choice["finish_reason"].as_str() {
            st.stop_reason = Some(r.to_string());
        }
    }
    if let Some(u) = v.get("usage").filter(|u| u.is_object()) {
        // Where each server puts its prompt-cache counts: OpenAI, xAI, Groq, Gemini and OpenRouter
        // in `prompt_tokens_details`, DeepSeek as `prompt_cache_hit_tokens`, Moonshot as a top-level
        // `cached_tokens`. A server that reports none (most local ones) leaves them unknown.
        let details = &u["prompt_tokens_details"];
        let read = details["cached_tokens"]
            .as_u64()
            .or_else(|| u["prompt_cache_hit_tokens"].as_u64())
            .or_else(|| u["cached_tokens"].as_u64());
        // OpenRouter reports writes for providers that charge for them.
        let write = details["cache_write_tokens"].as_u64();
        st.usage.merge(Usage {
            input_tokens: u["prompt_tokens"].as_u64().unwrap_or(0),
            output_tokens: u["completion_tokens"].as_u64().unwrap_or(0),
            cached_input_tokens: read.unwrap_or(0),
            cache_write_input_tokens: write.unwrap_or(0),
            cache_reported: read.is_some() || write.is_some(),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::{calls, texts};
    use nasaq_domain::{Message, ToolSpec};

    fn run(chunks: &[&str]) -> Decoded {
        let mut st = DecodeState::default();
        chunks.iter().flat_map(|d| decode(d, &mut st)).collect()
    }

    #[test]
    fn text_stream_decodes() {
        let all = run(&[
            r#"{"choices":[{"delta":{"role":"assistant","content":""}}]}"#,
            r#"{"choices":[{"delta":{"content":"مرحبا"}}]}"#,
            r#"{"choices":[{"delta":{"content":" world"},"finish_reason":"stop"}]}"#,
            r#"{"choices":[],"usage":{"prompt_tokens":5,"completion_tokens":2}}"#,
            "[DONE]",
        ]);
        assert_eq!(texts(&all), "مرحبا world");
        assert!(all.contains(&Ok(StreamEvent::Usage {
            usage: Usage { input_tokens: 5, output_tokens: 2, ..Usage::default() }
        })));
        assert_eq!(all.last().unwrap(), &Ok(StreamEvent::Done { stop_reason: Some("stop".into()) }));
    }

    #[test]
    fn streamed_tool_calls_accumulate() {
        let all = run(&[
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_a","function":{"name":"fs_read","arguments":""}}]}}]}"#,
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"path\":"}}]}}]}"#,
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"a.rs\"}"}},{"index":1,"id":"call_b","function":{"name":"search_glob","arguments":"{}"}}]}}]}"#,
            r#"{"choices":[{"delta":{},"finish_reason":"tool_calls"}]}"#,
            "[DONE]",
        ]);
        let c = calls(&all);
        assert_eq!(c.len(), 2);
        assert_eq!(c[0], ("call_a".into(), "fs_read".into(), json!({"path": "a.rs"})));
        assert_eq!(c[1].1, "search_glob");
    }

    #[test]
    fn body_shapes_tool_round_trip() {
        let req = ChatRequest {
            model: "m".into(),
            force_tool: None,
            max_tokens: 5,
            tools: vec![ToolSpec { name: "t".into(), description: "d".into(), input_schema: json!({}) }],
            messages: vec![
                Message::user("hi"),
                Message {
                    role: Role::Assistant,
                    parts: vec![Part::ToolCall { id: "c1".into(), name: "t".into(), arguments: json!({"x":1}) }],
                },
                Message {
                    role: Role::User,
                    parts: vec![Part::ToolResult { call_id: "c1".into(), content: "ok".into(), is_error: false }],
                },
            ],
        };
        let b = body(&req, &Quirks::default());
        let msgs = b["messages"].as_array().unwrap();
        assert_eq!(msgs[1]["tool_calls"][0]["function"]["arguments"], r#"{"x":1}"#);
        assert_eq!(msgs[1]["content"], Value::Null);
        assert_eq!(msgs[2]["role"], "tool");
        assert_eq!(msgs[2]["tool_call_id"], "c1");
        assert_eq!(b["tools"][0]["function"]["name"], "t");
        assert_eq!(b["max_tokens"], 5);
    }

    #[test]
    fn pictures_follow_tool_results_as_a_user_message() {
        let req = ChatRequest {
            model: "m".into(),
            force_tool: None,
            max_tokens: 5,
            tools: vec![],
            messages: vec![Message {
                role: Role::User,
                parts: vec![
                    Part::ToolResult { call_id: "c1".into(), content: "Attached a.png".into(), is_error: false },
                    Part::Image { media_type: "image/png".into(), data: "AAAA".into() },
                ],
            }],
        };
        let b = body(&req, &Quirks::default());
        let msgs = b["messages"].as_array().unwrap();
        assert_eq!(msgs[0]["role"], "tool");
        assert_eq!(msgs[1]["role"], "user");
        assert_eq!(msgs[1]["content"][1]["image_url"]["url"], "data:image/png;base64,AAAA");
    }

    #[test]
    fn cache_counts_are_read_where_each_server_puts_them_and_missing_means_unknown() {
        let usage = |chunk: &str| {
            run(&[chunk, "[DONE]"])
                .into_iter()
                .find_map(|e| match e {
                    Ok(StreamEvent::Usage { usage }) => Some(usage),
                    _ => None,
                })
                .unwrap()
        };
        let openai = usage(
            r#"{"choices":[],"usage":{"prompt_tokens":2000,"completion_tokens":9,"prompt_tokens_details":{"cached_tokens":1536}}}"#,
        );
        assert_eq!((openai.cached_input_tokens, openai.cache_reported), (1536, true));
        let none_yet = usage(
            r#"{"choices":[],"usage":{"prompt_tokens":2000,"completion_tokens":9,"prompt_tokens_details":{"cached_tokens":0}}}"#,
        );
        assert!(none_yet.cache_known(), "a reported zero is a miss, not unknown");
        let deepseek = usage(
            r#"{"choices":[],"usage":{"prompt_tokens":900,"completion_tokens":9,"prompt_cache_hit_tokens":640,"prompt_cache_miss_tokens":260}}"#,
        );
        assert_eq!(deepseek.cached_input_tokens, 640);
        let openrouter = usage(
            r#"{"choices":[],"usage":{"prompt_tokens":900,"completion_tokens":9,"prompt_tokens_details":{"cached_tokens":0,"cache_write_tokens":800}}}"#,
        );
        assert_eq!(openrouter.cache_write_input_tokens, 800);
        let ollama = usage(r#"{"choices":[],"usage":{"prompt_tokens":900,"completion_tokens":9}}"#);
        assert!(!ollama.cache_known(), "a local server that says nothing is unknown");
    }

    #[test]
    fn cache_markers_follow_the_provider_quirks() {
        let req = ChatRequest {
            model: "m".into(),
            force_tool: None,
            max_tokens: 5,
            tools: vec![ToolSpec { name: "t".into(), description: "d".into(), input_schema: json!({}) }],
            messages: vec![
                Message::system("stable rules"),
                Message::user("the brick"),
                Message {
                    role: Role::Assistant,
                    parts: vec![Part::ToolCall { id: "c1".into(), name: "t".into(), arguments: json!({}) }],
                },
                Message {
                    role: Role::User,
                    parts: vec![Part::ToolResult { call_id: "c1".into(), content: "ok".into(), is_error: false }],
                },
            ],
        };
        let plain = body(&req, &Quirks::default());
        assert!(plain.get("prompt_cache_key").is_none());
        assert!(!plain.to_string().contains("cache_control"), "no markers for servers that don't take them");

        let q = Quirks { prompt_cache_key: true, cache_control: true, ..Quirks::default() };
        let b = body(&req, &q);
        let key = b["prompt_cache_key"].as_str().unwrap().to_string();
        assert!(key.starts_with("nasaq-") && key.len() == 22, "{key}");
        let mut later = req.clone();
        later.messages.push(Message::user("more"));
        assert_eq!(body(&later, &q)["prompt_cache_key"], key.as_str(), "the key follows the stable prefix only");
        let msgs = b["messages"].as_array().unwrap();
        assert_eq!(msgs[0]["content"][0]["cache_control"]["type"], "ephemeral");
        assert_eq!(msgs[0]["content"][0]["text"], "stable rules");
        let last = msgs.last().unwrap();
        assert_eq!(
            (last["role"].as_str(), last["content"][0]["cache_control"]["type"].as_str()),
            (Some("tool"), Some("ephemeral"))
        );
        assert_eq!(b.to_string().matches("cache_control").count(), 2, "two breakpoints");
    }

    #[test]
    fn a_forced_tool_becomes_tool_choice() {
        let req = ChatRequest {
            model: "m".into(),
            max_tokens: 5,
            messages: vec![Message::user("hi")],
            tools: vec![nasaq_domain::ToolSpec {
                name: "answer".into(),
                description: "Give the answer".into(),
                input_schema: json!({ "type": "object" }),
            }],
            force_tool: Some("answer".into()),
        };
        let b = body(&req, &Quirks::default());
        assert_eq!(b["tool_choice"], json!({ "type": "function", "function": { "name": "answer" } }));
        assert!(
            body(&ChatRequest { force_tool: None, ..req.clone() }, &Quirks::default()).get("tool_choice").is_none()
        );
    }
}
