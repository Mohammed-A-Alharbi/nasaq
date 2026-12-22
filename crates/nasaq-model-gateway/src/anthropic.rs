//! Anthropic Messages API wire format.

use nasaq_domain::{ChatRequest, Part, Role, StreamEvent, Usage, Value};
use serde_json::json;

use crate::{DecodeState, Decoded, GatewayError, PendingCall, role_str};

pub fn body(req: &ChatRequest) -> Value {
    let system: Vec<String> = req.messages.iter().filter(|m| m.role == Role::System).map(|m| m.text()).collect();
    let messages: Vec<Value> = req
        .messages
        .iter()
        .filter(|m| m.role != Role::System)
        .map(|m| {
            // Tool results first: Anthropic requires them at the start of the turn.
            let mut blocks: Vec<Value> = m
                .parts
                .iter()
                .filter_map(|p| match p {
                    Part::ToolResult { call_id, content, is_error } => Some(json!({
                        "type": "tool_result", "tool_use_id": call_id, "content": content, "is_error": is_error,
                    })),
                    _ => None,
                })
                .collect();
            for p in &m.parts {
                match p {
                    Part::Text { text } if !text.is_empty() => {
                        blocks.push(json!({ "type": "text", "text": text }));
                    }
                    Part::ToolCall { id, name, arguments } => {
                        let input = if arguments.is_object() { arguments.clone() } else { json!({}) };
                        blocks.push(json!({ "type": "tool_use", "id": id, "name": name, "input": input }));
                    }
                    Part::Image { media_type, data } => blocks.push(json!({
                        "type": "image",
                        "source": { "type": "base64", "media_type": media_type, "data": data },
                    })),
                    _ => {}
                }
            }
            json!({ "role": role_str(m.role), "content": blocks })
        })
        .collect();
    let mut messages = messages;
    // Prompt caching: a breakpoint on the newest block lets the next call in this loop read the
    // whole conversation so far from the cache (the multi-turn pattern).
    if let Some(last) = messages.last_mut().and_then(|m| m["content"].as_array_mut()).and_then(|c| c.last_mut()) {
        last["cache_control"] = json!({ "type": "ephemeral" });
    }
    let mut body = json!({
        "model": req.model,
        "max_tokens": req.max_tokens,
        "messages": messages,
        "stream": true,
    });
    if !system.is_empty() {
        // The second breakpoint covers the tools and system prompt, which don't change in a session.
        body["system"] =
            json!([{ "type": "text", "text": system.join("\n\n"), "cache_control": { "type": "ephemeral" } }]);
    }
    if !req.tools.is_empty() {
        body["tools"] = req
            .tools
            .iter()
            .map(|t| {
                let (description, schema) = crate::portable_tool(&t.description, &t.input_schema);
                json!({ "name": t.name, "description": description, "input_schema": schema })
            })
            .collect();
    }
    if let Some(name) = &req.force_tool {
        body["tool_choice"] = json!({ "type": "tool", "name": name });
    }
    body
}

pub fn decode(data: &str, st: &mut DecodeState) -> Decoded {
    let v: Value = match serde_json::from_str(data) {
        Ok(v) => v,
        Err(e) => return vec![Err(GatewayError::Protocol(e.to_string()))],
    };
    let index = v["index"].as_u64().unwrap_or(0);
    match v["type"].as_str().unwrap_or_default() {
        "message_start" => {
            let u = &v["message"]["usage"];
            st.usage.merge(Usage {
                input_tokens: u["input_tokens"].as_u64().unwrap_or(0)
                    + u["cache_creation_input_tokens"].as_u64().unwrap_or(0)
                    + u["cache_read_input_tokens"].as_u64().unwrap_or(0),
                output_tokens: u["output_tokens"].as_u64().unwrap_or(0),
                cached_input_tokens: u["cache_read_input_tokens"].as_u64().unwrap_or(0),
                cache_write_input_tokens: u["cache_creation_input_tokens"].as_u64().unwrap_or(0),
                // The Messages API reports both counts on every reply; a proxy that drops them
                // leaves them unknown.
                cache_reported: u["cache_read_input_tokens"].is_u64() || u["cache_creation_input_tokens"].is_u64(),
            });
            vec![]
        }
        "content_block_start" if v["content_block"]["type"] == "tool_use" => {
            let b = &v["content_block"];
            st.calls.insert(
                index,
                PendingCall {
                    id: b["id"].as_str().unwrap_or_default().to_string(),
                    name: b["name"].as_str().unwrap_or_default().to_string(),
                    args: String::new(),
                },
            );
            vec![]
        }
        "content_block_delta" => match v["delta"]["type"].as_str() {
            Some("text_delta") => {
                let text = v["delta"]["text"].as_str().unwrap_or_default().to_string();
                vec![Ok(StreamEvent::TextDelta { text })]
            }
            Some("input_json_delta") => {
                if let Some(c) = st.calls.get_mut(&index) {
                    c.args.push_str(v["delta"]["partial_json"].as_str().unwrap_or_default());
                }
                vec![]
            }
            _ => vec![],
        },
        "content_block_stop" => match st.calls.remove(&index) {
            Some(c) => vec![Ok(c.into_event(index))],
            None => vec![],
        },
        "message_delta" => {
            if let Some(r) = v["delta"]["stop_reason"].as_str() {
                st.stop_reason = Some(r.to_string());
            }
            if let Some(n) = v["usage"]["output_tokens"].as_u64() {
                st.usage.output_tokens = n;
            }
            vec![]
        }
        "message_stop" => st.finish(),
        "error" => vec![Err(GatewayError::Provider(0, v["error"].to_string()))],
        _ => vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::{calls, texts};
    use nasaq_domain::Message;

    fn run(chunks: &[&str]) -> Decoded {
        let mut st = DecodeState::default();
        chunks.iter().flat_map(|d| decode(d, &mut st)).collect()
    }

    #[test]
    fn text_and_tool_use_decode() {
        let all = run(&[
            r#"{"type":"message_start","message":{"usage":{"input_tokens":10,"output_tokens":1}}}"#,
            r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Let me look."}}"#,
            r#"{"type":"content_block_stop","index":0}"#,
            r#"{"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"toolu_1","name":"fs_read","input":{}}}"#,
            r#"{"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{\"path\": \"a"}}"#,
            r#"{"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":".rs\"}"}}"#,
            r#"{"type":"content_block_stop","index":1}"#,
            r#"{"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":30}}"#,
            r#"{"type":"message_stop"}"#,
        ]);
        assert_eq!(texts(&all), "Let me look.");
        assert_eq!(calls(&all), vec![("toolu_1".into(), "fs_read".into(), json!({"path": "a.rs"}))]);
        assert_eq!(all.last().unwrap(), &Ok(StreamEvent::Done { stop_reason: Some("tool_use".into()) }));
    }

    #[test]
    fn cache_counts_are_reported() {
        let all = run(&[
            r#"{"type":"message_start","message":{"usage":{"input_tokens":10,"cache_read_input_tokens":4000,"cache_creation_input_tokens":200,"output_tokens":1}}}"#,
            r#"{"type":"message_stop"}"#,
        ]);
        let u = all.iter().find_map(|e| match e {
            Ok(StreamEvent::Usage { usage }) => Some(*usage),
            _ => None,
        });
        let u = u.unwrap();
        assert_eq!(
            (u.input_tokens, u.cached_input_tokens, u.cache_write_input_tokens, u.cache_reported),
            (4210, 4000, 200, true)
        );
    }

    #[test]
    fn body_lifts_system_and_orders_tool_results() {
        let req = ChatRequest {
            model: "m".into(),
            force_tool: None,
            max_tokens: 10,
            tools: vec![],
            messages: vec![
                Message::system("be brief"),
                Message {
                    role: Role::User,
                    parts: vec![
                        Part::Text { text: "and also".into() },
                        Part::ToolResult { call_id: "t1".into(), content: "ok".into(), is_error: false },
                    ],
                },
            ],
        };
        let b = body(&req);
        assert_eq!(b["system"][0]["text"], "be brief");
        assert_eq!(b["system"][0]["cache_control"]["type"], "ephemeral");
        let msgs = b["messages"].as_array().unwrap();
        let last = msgs.last().unwrap()["content"].as_array().unwrap().last().unwrap().clone();
        assert_eq!(last["cache_control"]["type"], "ephemeral", "the newest block is a breakpoint");
        let marked = msgs
            .iter()
            .flat_map(|m| m["content"].as_array().unwrap())
            .filter(|c| c.get("cache_control").is_some())
            .count();
        assert_eq!(marked, 1, "two breakpoints in all, well under the limit of four");
        let content = &b["messages"][0]["content"];
        assert_eq!(content[0]["type"], "tool_result");
        assert_eq!(content[1]["type"], "text");
    }

    #[test]
    fn pictures_are_image_blocks_after_tool_results() {
        let req = ChatRequest {
            model: "m".into(),
            force_tool: None,
            max_tokens: 5,
            tools: vec![],
            messages: vec![Message {
                role: Role::User,
                parts: vec![
                    Part::Image { media_type: "image/jpeg".into(), data: "BBBB".into() },
                    Part::ToolResult { call_id: "t1".into(), content: "ok".into(), is_error: false },
                ],
            }],
        };
        let b = body(&req);
        let blocks = b["messages"][0]["content"].as_array().unwrap();
        assert_eq!(blocks[0]["type"], "tool_result", "results first");
        assert_eq!(blocks[1]["type"], "image");
        assert_eq!(blocks[1]["source"]["media_type"], "image/jpeg");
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
        let b = body(&req);
        assert_eq!(b["tool_choice"], json!({ "type": "tool", "name": "answer" }));
        assert!(body(&ChatRequest { force_tool: None, ..req.clone() }).get("tool_choice").is_none());
    }
}
