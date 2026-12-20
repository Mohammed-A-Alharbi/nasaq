//! `${field}` placeholders in a connection's `mcp = { … }` definition (hiraf/README.md,
//! "Capabilities"), filled in from the connection's field values.

use std::collections::BTreeMap;

use crate::{McpError, Server};

/// `template` with every `${name}` replaced by `fields[name]`.
///
/// A `$` not followed by `{` is kept as it is. An unknown name or a `${` without its `}` is an
/// error; the error names the placeholder, never a value.
pub fn expand(template: &str, fields: &BTreeMap<String, String>) -> Result<String, McpError> {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find('}') else {
            return Err(McpError::Placeholder("a `${` placeholder has no closing `}`".into()));
        };
        let name = after[..end].trim();
        match fields.get(name) {
            Some(value) => out.push_str(value),
            None => {
                return Err(McpError::Placeholder(format!(
                    "unknown placeholder `${{{name}}}`; the connection has {}",
                    if fields.is_empty() {
                        "no fields".to_string()
                    } else {
                        fields.keys().map(|k| format!("`{k}`")).collect::<Vec<_>>().join(", ")
                    }
                )));
            }
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

impl Server {
    /// This definition with `${field}` placeholders filled in: the URL and header values (HTTP), or
    /// the arguments and environment values (stdio). Names, the command and `cwd` stay as they are.
    pub fn expand(&self, fields: &BTreeMap<String, String>) -> Result<Server, McpError> {
        Ok(match self {
            Server::Stdio { command, args, env, cwd } => Server::Stdio {
                command: command.clone(),
                args: args.iter().map(|a| expand(a, fields)).collect::<Result<_, _>>()?,
                env: env.iter().map(|(k, v)| Ok((k.clone(), expand(v, fields)?))).collect::<Result<_, McpError>>()?,
                cwd: cwd.clone(),
            },
            Server::Http { url, headers } => Server::Http {
                url: expand(url, fields)?,
                headers: headers
                    .iter()
                    .map(|(k, v)| Ok((k.clone(), expand(v, fields)?)))
                    .collect::<Result<_, McpError>>()?,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields() -> BTreeMap<String, String> {
        BTreeMap::from([("key".to_string(), "sk-123".to_string()), ("region".to_string(), "eu".to_string())])
    }

    #[test]
    fn fills_in_known_fields() {
        assert_eq!(expand("Bearer ${key}", &fields()).unwrap(), "Bearer sk-123");
        assert_eq!(expand("${region}-${key}${region}", &fields()).unwrap(), "eu-sk-123eu");
        assert_eq!(expand("cost $5 and $x", &fields()).unwrap(), "cost $5 and $x");
        assert_eq!(expand("", &fields()).unwrap(), "");
    }

    #[test]
    fn refuses_unknown_and_unclosed_placeholders() {
        let e = expand("Bearer ${token}", &fields()).unwrap_err().to_string();
        assert!(e.contains("`${token}`") && e.contains("`key`"), "{e}");
        assert!(!e.contains("sk-123"), "values never appear: {e}");
        let e = expand("Bearer ${key", &fields()).unwrap_err().to_string();
        assert!(e.contains("no closing"), "{e}");
    }

    #[test]
    fn expands_a_whole_definition() {
        let http = Server::Http {
            url: "https://mcp.example.com/${region}/mcp".into(),
            headers: BTreeMap::from([("Authorization".into(), "Bearer ${key}".into())]),
        };
        let Server::Http { url, headers } = http.expand(&fields()).unwrap() else { panic!("http") };
        assert_eq!(url, "https://mcp.example.com/eu/mcp");
        assert_eq!(headers["Authorization"], "Bearer sk-123");

        let stdio = Server::Stdio {
            command: "npx".into(),
            args: vec!["-y".into(), "server@${region}".into()],
            env: BTreeMap::from([("API_KEY".into(), "${key}".into())]),
            cwd: None,
        };
        let Server::Stdio { command, args, env, .. } = stdio.expand(&fields()).unwrap() else { panic!("stdio") };
        assert_eq!(command, "npx");
        assert_eq!(args, ["-y", "server@eu"]);
        assert_eq!(env["API_KEY"], "sk-123");

        let bad = Server::Stdio {
            command: "x".into(),
            args: vec![],
            env: BTreeMap::from([("A".into(), "${nope}".into())]),
            cwd: None,
        };
        assert!(matches!(bad.expand(&fields()), Err(McpError::Placeholder(_))));
    }
}
