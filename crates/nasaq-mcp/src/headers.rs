//! HTTP header rules of Streamable HTTP (2026-07-28): value encoding for `Mcp-Name` and
//! `Mcp-Param-*`, and the `x-mcp-header` annotations in a tool's input schema.

use base64::Engine;
use serde_json::Value;

/// A tool argument the server wants mirrored into an `Mcp-Param-{name}` header.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct HeaderParam {
    /// The full header name, `Mcp-Param-{name}`.
    pub header: String,
    /// The chain of `properties` keys from the schema root to the argument.
    pub path: Vec<String>,
}

/// A value as an HTTP header value: as it is when it is plain visible ASCII, otherwise the
/// `=?base64?…?=` form of its UTF-8 bytes.
pub(crate) fn encode_value(v: &str) -> String {
    let plain = v.bytes().all(|b| b == b'\t' || (0x20..=0x7e).contains(&b));
    let padded = v.starts_with([' ', '\t']) || v.ends_with([' ', '\t']);
    let looks_encoded = v.starts_with("=?base64?") && v.ends_with("?=");
    if plain && !padded && !looks_encoded {
        v.to_string()
    } else {
        format!("=?base64?{}?=", base64::engine::general_purpose::STANDARD.encode(v.as_bytes()))
    }
}

/// The `x-mcp-header` annotations of a tool's input schema, or why the tool must be left out.
pub(crate) fn header_params(schema: &Value) -> Result<Vec<HeaderParam>, String> {
    let mut found = Vec::new();
    let mut path = Vec::new();
    walk(schema, &mut path, &mut found)?;
    if count(schema) != found.len() {
        return Err("`x-mcp-header` is used outside plain `properties` (only properties reached through \
                    `properties` keys may carry it)"
            .into());
    }
    let mut seen: Vec<String> = Vec::new();
    for p in &found {
        let lower = p.header.to_ascii_lowercase();
        if seen.contains(&lower) {
            return Err(format!("`x-mcp-header` names `{}` twice", p.header));
        }
        seen.push(lower);
    }
    Ok(found)
}

fn walk(schema: &Value, path: &mut Vec<String>, found: &mut Vec<HeaderParam>) -> Result<(), String> {
    let Some(props) = schema.get("properties").and_then(Value::as_object) else { return Ok(()) };
    for (name, sub) in props {
        path.push(name.clone());
        if let Some(h) = sub.get("x-mcp-header") {
            let h = h.as_str().ok_or("`x-mcp-header` must be a string")?;
            if h.is_empty() || !h.bytes().all(is_tchar) {
                return Err(format!("`x-mcp-header` `{h}` is not a valid header name"));
            }
            match sub.get("type").and_then(Value::as_str) {
                Some("string" | "integer" | "boolean") => {}
                _ => {
                    return Err(format!(
                        "`x-mcp-header` `{h}` is on a property that isn't a string, integer or boolean"
                    ));
                }
            }
            found.push(HeaderParam { header: format!("Mcp-Param-{h}"), path: path.clone() });
        }
        walk(sub, path, found)?;
        path.pop();
    }
    Ok(())
}

/// How many `x-mcp-header` keys appear anywhere in the schema (property *names* don't count).
fn count(v: &Value) -> usize {
    match v {
        Value::Object(m) => m
            .iter()
            .map(|(k, sub)| {
                let here = usize::from(k == "x-mcp-header");
                let below = match (k.as_str(), sub) {
                    ("properties", Value::Object(props)) => props.values().map(count).sum(),
                    _ => count(sub),
                };
                here + below
            })
            .sum(),
        Value::Array(items) => items.iter().map(count).sum(),
        _ => 0,
    }
}

/// RFC 9110 `tchar`.
fn is_tchar(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b)
}

/// The headers for one `tools/call`: each annotated argument that has a value.
pub(crate) fn param_headers(params: &[HeaderParam], args: &Value) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for p in params {
        let mut v = args;
        let mut present = true;
        for key in &p.path {
            match v.get(key) {
                Some(next) => v = next,
                None => {
                    present = false;
                    break;
                }
            }
        }
        if !present {
            continue;
        }
        let text = match v {
            Value::String(s) => s.clone(),
            Value::Bool(b) => b.to_string(),
            Value::Number(n) => match (n.as_i64(), n.as_u64(), n.as_f64()) {
                (Some(i), _, _) => i.to_string(),
                (_, Some(u), _) => u.to_string(),
                (_, _, Some(f)) if f.fract() == 0.0 && f.abs() < 9_007_199_254_740_992.0 => format!("{f:.0}"),
                _ => continue,
            },
            _ => continue,
        };
        out.push((p.header.clone(), encode_value(&text)));
    }
    out
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn encodes_values_like_the_spec_table() {
        assert_eq!(encode_value("us-west1"), "us-west1");
        assert_eq!(encode_value("Hello, 世界"), "=?base64?SGVsbG8sIOS4lueVjA==?=");
        assert_eq!(encode_value(" padded "), "=?base64?IHBhZGRlZCA=?=");
        assert_eq!(encode_value("line1\nline2"), "=?base64?bGluZTEKbGluZTI=?=");
        assert_eq!(encode_value("=?base64?literal?="), "=?base64?PT9iYXNlNjQ/bGl0ZXJhbD89?=");
    }

    #[test]
    fn reads_valid_annotations() {
        let schema = json!({
            "type": "object",
            "properties": {
                "region": { "type": "string", "x-mcp-header": "Region" },
                "opts": { "type": "object", "properties": { "dry": { "type": "boolean", "x-mcp-header": "Dry" } } },
                "query": { "type": "string" },
                "x-mcp-header": { "type": "string" }
            }
        });
        let params = header_params(&schema).unwrap();
        assert_eq!(params.len(), 2);
        let args = json!({ "region": "eu west", "opts": { "dry": true }, "query": "q" });
        let mut h = param_headers(&params, &args);
        h.sort();
        assert_eq!(
            h,
            [("Mcp-Param-Dry".to_string(), "true".to_string()), ("Mcp-Param-Region".into(), "eu west".into())]
        );
        assert!(param_headers(&params, &json!({ "region": null })).is_empty());
    }

    #[test]
    fn rejects_bad_annotations() {
        let number = json!({ "properties": { "n": { "type": "number", "x-mcp-header": "N" } } });
        assert!(header_params(&number).is_err());
        let in_items = json!({ "properties": { "list": { "type": "array", "items": { "type": "string", "x-mcp-header": "L" } } } });
        assert!(header_params(&in_items).is_err());
        let bad_name = json!({ "properties": { "a": { "type": "string", "x-mcp-header": "A B" } } });
        assert!(header_params(&bad_name).is_err());
        let twice = json!({ "properties": {
            "a": { "type": "string", "x-mcp-header": "Same" },
            "b": { "type": "string", "x-mcp-header": "same" } } });
        assert!(header_params(&twice).is_err());
        assert_eq!(header_params(&json!({ "type": "object" })).unwrap(), []);
    }
}
