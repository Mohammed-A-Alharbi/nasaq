//! JSON-RPC 2.0 messages: building requests and sorting what the server sends.

use serde_json::{Value, json};

/// A JSON-RPC error object from the server.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RpcError {
    pub code: i64,
    pub message: String,
    pub data: Option<Value>,
}

impl From<RpcError> for crate::McpError {
    fn from(e: RpcError) -> Self {
        crate::McpError::Protocol { code: e.code, message: e.message }
    }
}

/// The answer to one request: its `result`, or the server's error.
pub(crate) type Outcome = Result<Value, RpcError>;

/// A message from the server, sorted.
#[derive(Debug)]
pub(crate) enum Incoming {
    /// The answer to a request.
    Response { id: Value, outcome: Outcome },
    /// A request from the server (legacy versions only; `ping` is the one NASAQ answers).
    Request { id: Value, method: String },
    /// A notification (progress, log); NASAQ ignores these.
    Notification,
}

/// A request message.
pub(crate) fn request(id: u64, method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

/// A notification message.
pub(crate) fn notification(method: &str, params: Option<Value>) -> Value {
    match params {
        Some(p) => json!({ "jsonrpc": "2.0", "method": method, "params": p }),
        None => json!({ "jsonrpc": "2.0", "method": method }),
    }
}

/// The reply to a request the server sent: `ping` gets an empty result, anything else "method not
/// found" (NASAQ declares no client capabilities, so a well-behaved server asks for nothing else).
pub(crate) fn reply_to(id: Value, method: &str) -> Value {
    if method == "ping" {
        json!({ "jsonrpc": "2.0", "id": id, "result": {} })
    } else {
        json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("NASAQ doesn't support `{method}`") } })
    }
}

/// The messages in a JSON value: one message, or each one of a (legacy) batch.
pub(crate) fn messages(v: Value) -> Vec<Value> {
    match v {
        Value::Array(items) => items,
        other => vec![other],
    }
}

/// Sort one message; `None` if it isn't a JSON-RPC message at all.
pub(crate) fn classify(msg: Value) -> Option<Incoming> {
    let Value::Object(mut m) = msg else { return None };
    if let Some(method) = m.get("method").and_then(Value::as_str).map(str::to_string) {
        return Some(match m.remove("id") {
            Some(id) if !id.is_null() => Incoming::Request { id, method },
            _ => Incoming::Notification,
        });
    }
    let id = m.remove("id").unwrap_or(Value::Null);
    if let Some(err) = m.get("error") {
        return Some(Incoming::Response { id, outcome: Err(rpc_error(err)) });
    }
    let result = m.remove("result")?;
    Some(Incoming::Response { id, outcome: Ok(result) })
}

/// The JSON-RPC error in a response body, if the body is one.
pub(crate) fn error_in(body: &[u8]) -> Option<RpcError> {
    let v: Value = serde_json::from_slice(body).ok()?;
    let err = v.get("error")?;
    err.get("code")?.as_i64()?;
    Some(rpc_error(err))
}

fn rpc_error(err: &Value) -> RpcError {
    RpcError {
        code: err.get("code").and_then(Value::as_i64).unwrap_or(-32603),
        message: err.get("message").and_then(Value::as_str).unwrap_or("(no message)").to_string(),
        data: err.get("data").cloned(),
    }
}

/// Whether a response id is the id NASAQ sent.
pub(crate) fn id_matches(id: &Value, ours: u64) -> bool {
    id.as_u64() == Some(ours) || id.as_str().is_some_and(|s| s == ours.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorts_messages() {
        let r = classify(json!({"jsonrpc":"2.0","id":3,"result":{"a":1}})).unwrap();
        assert!(matches!(r, Incoming::Response { ref id, outcome: Ok(_) } if id_matches(id, 3)));
        let e = classify(json!({"jsonrpc":"2.0","id":"4","error":{"code":-32602,"message":"bad"}})).unwrap();
        let Incoming::Response { id, outcome: Err(err) } = e else { panic!("error response") };
        assert!(id_matches(&id, 4));
        assert_eq!((err.code, err.message.as_str()), (-32602, "bad"));
        assert!(matches!(classify(json!({"jsonrpc":"2.0","id":9,"method":"ping"})), Some(Incoming::Request { .. })));
        assert!(matches!(
            classify(json!({"jsonrpc":"2.0","method":"notifications/progress"})),
            Some(Incoming::Notification)
        ));
        assert!(classify(json!("hello")).is_none());
        assert!(classify(json!({"jsonrpc":"2.0","id":1})).is_none());
    }

    #[test]
    fn answers_ping_and_refuses_the_rest() {
        assert_eq!(reply_to(json!(7), "ping"), json!({"jsonrpc":"2.0","id":7,"result":{}}));
        assert_eq!(reply_to(json!(8), "sampling/createMessage")["error"]["code"], -32601);
    }

    #[test]
    fn finds_errors_in_bodies() {
        let body =
            br#"{"jsonrpc":"2.0","id":1,"error":{"code":-32022,"message":"Unsupported","data":{"supported":["x"]}}}"#;
        let e = error_in(body).unwrap();
        assert_eq!(e.code, -32022);
        assert_eq!(e.data.unwrap()["supported"][0], "x");
        assert!(error_in(b"Bad Request: no session").is_none());
    }
}
