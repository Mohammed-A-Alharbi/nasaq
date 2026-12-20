//! Importing MCP server configs (pipeline.md §10.7): each server becomes a Hirfa with one connection
//! (Wasla) and one capability, `mcp.<name>`, that calls any of the server's tools.
//!
//! Accepted shapes: `{"mcpServers": {…}}` (Claude Desktop, Claude Code, Cursor), `{"servers": {…}}`
//! (VS Code `mcp.json`) and `{"mcp": {"servers": {…}}}` (VS Code settings). Values that look secret
//! (keys, tokens, `Authorization` headers, VS Code `${input:…}`) become secret connection fields, so
//! the generated `hirfa.toml` never holds one; their values go to the keychain.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::install::{InstallError, slug};

/// One server from an MCP config, ready to install.
#[derive(Debug, Clone)]
pub struct McpImport {
    /// The connection id (`github`); the Hirfa is `mcp-<id>`, the capability `mcp.<id>`.
    pub id: String,
    /// The name used in the config.
    pub name: String,
    /// `stdio` or `http`.
    pub transport: &'static str,
    /// Files of the generated Hirfa: `hirfa.toml` and the capability's input schema.
    pub files: Vec<(String, String)>,
    /// Field values found in the config, secret ones included (they go to the keychain).
    pub values: BTreeMap<String, String>,
    /// Which fields are secret.
    pub secret: BTreeSet<String>,
    /// Fields the config referred to without a value (`${input:…}`, `${env:…}`): the user fills them.
    pub missing: Vec<String>,
    /// Things worth telling the user (an SSE-only server, a disabled entry).
    pub notes: Vec<String>,
}

impl McpImport {
    /// The generated Hirfa's id.
    pub fn hirfa_id(&self) -> String {
        format!("mcp-{}", self.id)
    }
}

/// The input every imported MCP capability takes: the tool's name and its arguments.
pub const CALL_SCHEMA: &str = r#"{
  "type": "object",
  "properties": {
    "tool": { "type": "string", "description": "The MCP tool to call, as the capability summary lists it" },
    "arguments": { "type": "object", "description": "The tool's arguments" }
  },
  "required": ["tool"],
  "additionalProperties": false
}
"#;

/// Every server in an MCP config file.
pub fn parse(text: &str) -> Result<Vec<McpImport>, InstallError> {
    let v: Value = serde_json::from_str(text).map_err(|e| InstallError::Invalid(format!("not JSON: {e}")))?;
    let servers = v
        .get("mcpServers")
        .or_else(|| v.get("servers"))
        .or_else(|| v.get("mcp").and_then(|m| m.get("servers")))
        .and_then(Value::as_object)
        .ok_or_else(|| InstallError::Invalid("no `mcpServers` or `servers` object in this file".into()))?;
    let mut out = Vec::new();
    for (name, def) in servers {
        out.push(server(name, def)?);
    }
    if out.is_empty() {
        return Err(InstallError::Invalid("the config lists no servers".into()));
    }
    Ok(out)
}

/// Keys whose values are secrets.
fn secret_key(key: &str) -> bool {
    const WORDS: [&str; 13] = [
        "key",
        "apikey",
        "token",
        "secret",
        "password",
        "passwd",
        "pat",
        "auth",
        "authorization",
        "credential",
        "credentials",
        "cookie",
        "session",
    ];
    key.to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|w| WORDS.contains(&w) || w.ends_with("token") || w.ends_with("secret") || w.ends_with("apikey"))
}

/// Values that look like a credential whatever their key.
fn secret_value(v: &str) -> bool {
    let known = ["sk-", "ghp_", "gho_", "github_pat_", "glpat-", "xoxb-", "xoxp-", "AIza", "sbp_", "Bearer "];
    known.iter().any(|p| v.starts_with(p))
}

struct Fields {
    defs: Vec<(String, bool, String, Option<String>)>, // name, secret, label, default
    values: BTreeMap<String, String>,
    missing: Vec<String>,
}

impl Fields {
    /// A field for `label`; returns `${field}`.
    fn add(&mut self, label: &str, value: Option<&str>, secret: bool) -> String {
        let mut name: String = slug(label).replace('-', "_");
        if name.is_empty() {
            name = "value".into();
        }
        let base = name.clone();
        let mut n = 2;
        while self.defs.iter().any(|d| d.0 == name) {
            name = format!("{base}_{n}");
            n += 1;
        }
        match value {
            Some(v) => {
                self.values.insert(name.clone(), v.to_string());
            }
            None => self.missing.push(name.clone()),
        }
        self.defs.push((name.clone(), secret, label.to_string(), None));
        format!("${{{name}}}")
    }

    /// `raw` with every `${…}` reference (VS Code inputs and variables) turned into a field, and
    /// the whole value made a field when it's secret.
    fn value(&mut self, label: &str, raw: &str, secret: bool) -> String {
        if raw.contains("${") {
            let mut out = String::new();
            let mut rest = raw;
            while let Some(i) = rest.find("${") {
                out.push_str(&rest[..i]);
                let after = &rest[i + 2..];
                let Some(end) = after.find('}') else {
                    out.push_str(&rest[i..]);
                    rest = "";
                    break;
                };
                let inner = &after[..end];
                let (kind, what) = inner.split_once(':').unwrap_or(("var", inner));
                let label = match kind {
                    "input" => what.to_string(),
                    "env" => format!("{what} (environment variable)"),
                    _ => what.to_string(),
                };
                let is_secret = secret || kind == "input" || secret_key(what);
                out.push_str(&self.add(&label, None, is_secret));
                rest = &after[end + 1..];
            }
            out.push_str(rest);
            return out;
        }
        if secret || secret_value(raw) {
            return self.add(label, Some(raw), true);
        }
        raw.to_string()
    }
}

fn server(name: &str, def: &Value) -> Result<McpImport, InstallError> {
    let id = slug(name);
    if id.is_empty() {
        return Err(InstallError::Invalid(format!("can't make an id from the server name `{name}`")));
    }
    let mut f = Fields { defs: Vec::new(), values: BTreeMap::new(), missing: Vec::new() };
    let mut notes = Vec::new();
    if def.get("disabled").and_then(Value::as_bool) == Some(true) {
        notes.push("marked disabled in the config; imported anyway".into());
    }
    let ty = def.get("type").and_then(Value::as_str).unwrap_or("");
    let url = def.get("url").or_else(|| def.get("serverUrl")).and_then(Value::as_str);
    let mut mcp = toml::map::Map::new();
    let transport = if let Some(url) = url {
        if ty == "sse" {
            notes.push("an SSE server: NASAQ speaks Streamable HTTP, which most such servers also serve".into());
        }
        mcp.insert("url".into(), toml::Value::String(f.value("url", url, false)));
        let mut headers = toml::map::Map::new();
        for (k, v) in def.get("headers").and_then(Value::as_object).into_iter().flatten() {
            let raw = v.as_str().unwrap_or_default();
            let secret = secret_key(k) || k.eq_ignore_ascii_case("authorization");
            // `Authorization: Bearer x` keeps its scheme in the template; only the token is secret.
            let value = match raw.split_once(' ') {
                Some((scheme, token)) if secret && !token.contains("${") => {
                    format!("{scheme} {}", f.value(&format!("{k} token"), token, true))
                }
                _ => f.value(k, raw, secret),
            };
            headers.insert(k.clone(), toml::Value::String(value));
        }
        if !headers.is_empty() {
            mcp.insert("headers".into(), toml::Value::Table(headers));
        }
        "http"
    } else {
        let command = def
            .get("command")
            .and_then(Value::as_str)
            .ok_or_else(|| InstallError::Invalid(format!("server `{name}` has neither `command` nor `url`")))?;
        mcp.insert("command".into(), toml::Value::String(command.to_string()));
        let mut args = Vec::new();
        let mut after_secret_flag = false;
        for a in def.get("args").and_then(Value::as_array).into_iter().flatten() {
            let raw = a.as_str().unwrap_or_default();
            let flagged = after_secret_flag;
            after_secret_flag = raw.starts_with('-') && secret_key(raw) && !raw.contains('=');
            let value = match raw.split_once('=') {
                Some((flag, v)) if flag.starts_with('-') && secret_key(flag) => {
                    format!("{flag}={}", f.value(flag.trim_start_matches('-'), v, true))
                }
                _ => f.value("argument", raw, flagged),
            };
            args.push(toml::Value::String(value));
        }
        if !args.is_empty() {
            mcp.insert("args".into(), toml::Value::Array(args));
        }
        let mut env = toml::map::Map::new();
        for (k, v) in def.get("env").and_then(Value::as_object).into_iter().flatten() {
            let raw = v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string());
            env.insert(k.clone(), toml::Value::String(f.value(k, &raw, secret_key(k))));
        }
        if !env.is_empty() {
            mcp.insert("env".into(), toml::Value::Table(env));
        }
        "stdio"
    };
    let secret: BTreeSet<String> = f.defs.iter().filter(|d| d.1).map(|d| d.0.clone()).collect();
    let fields: Vec<toml::Value> = f
        .defs
        .iter()
        .map(|(n, s, l, d)| {
            let mut t = toml::map::Map::new();
            t.insert("name".into(), toml::Value::String(n.clone()));
            t.insert("secret".into(), toml::Value::Boolean(*s));
            t.insert("label".into(), toml::Value::String(l.clone()));
            if let Some(d) = d {
                t.insert("default".into(), toml::Value::String(d.clone()));
            }
            toml::Value::Table(t)
        })
        .collect();
    let mut conn = toml::map::Map::new();
    conn.insert("id".into(), toml::Value::String(id.clone()));
    conn.insert("name".into(), toml::Value::String(format!("{name} (MCP)")));
    conn.insert("fields".into(), toml::Value::Array(fields));
    conn.insert("mcp".into(), toml::Value::Table(mcp));
    let run = if transport == "http" { "cloud" } else { "local" };
    let manifest = format!(
        "# Generated by `nasaq connect import` from an MCP config (pipeline.md §10.7).\n\
         # Secret values aren't here: they're in the OS keychain under the connection `{id}`.\n\
         [hirfa]\nid = {hid}\nname = {hname}\nversion = \"1.0.0\"\ndescription = {desc}\n\n\
         [[provides.capability]]\nid = {cap}\nsummary = {summary}\neffect = \"write\"\ninput = \"capabilities/call.json\"\n\n\
         \x20 [[provides.capability.method]]\n  id = \"mcp\"\n  kind = \"mcp\"\n  run = \"{run}\"\n  connection = {cid}\n  tool = \"*\"\n  cost = \"free\"\n\n\
         {conn}",
        hid = q(&format!("mcp-{id}")),
        hname = q(&format!("{name} (MCP server)")),
        desc = q(&format!("The {name} MCP server, imported from an MCP config.")),
        cap = q(&format!("mcp.{id}")),
        summary = q(&summary(name, &[])),
        cid = q(&id),
        conn = toml::to_string(&toml::Value::Table({
            let mut t = toml::map::Map::new();
            t.insert("connections".into(), toml::Value::Array(vec![toml::Value::Table(conn)]));
            t
        }))
        .map_err(|e| InstallError::Invalid(e.to_string()))?,
    );
    Ok(McpImport {
        id,
        name: name.to_string(),
        transport,
        files: vec![("hirfa.toml".into(), manifest), ("capabilities/call.json".into(), CALL_SCHEMA.into())],
        values: f.values,
        secret,
        missing: f.missing,
        notes,
    })
}

fn q(s: &str) -> String {
    toml::Value::String(s.to_string()).to_string()
}

/// The capability summary for a server: its tools when known, so the model can pick one.
pub fn summary(name: &str, tools: &[(String, String)]) -> String {
    if tools.is_empty() {
        return format!(
            "Call a tool of the `{name}` MCP server by name with its arguments. Its tools aren't listed yet: `nasaq connect test` lists them."
        );
    }
    let list: Vec<String> = tools
        .iter()
        .take(40)
        .map(|(t, d)| {
            let d: String = d.lines().next().unwrap_or("").chars().take(120).collect();
            if d.is_empty() { t.clone() } else { format!("{t} ({d})") }
        })
        .collect();
    format!("Call a tool of the `{name}` MCP server by name with its arguments. Tools: {}.", list.join("; "))
}

/// Replace the summary in a generated manifest (after a test listed the server's tools).
pub fn set_summary(manifest: &str, summary: &str) -> Result<String, InstallError> {
    let mut doc: toml::Table = toml::from_str(manifest).map_err(|e| InstallError::Invalid(e.to_string()))?;
    let caps = doc
        .get_mut("provides")
        .and_then(|p| p.get_mut("capability"))
        .and_then(|c| c.as_array_mut())
        .ok_or_else(|| InstallError::Invalid("no capability in this manifest".into()))?;
    for c in caps.iter_mut() {
        if let Some(t) = c.as_table_mut() {
            t.insert("summary".into(), toml::Value::String(summary.to_string()));
        }
    }
    let head: String = manifest.lines().take_while(|l| l.starts_with('#')).map(|l| format!("{l}\n")).collect();
    Ok(format!("{head}{}", toml::to_string(&doc).map_err(|e| InstallError::Invalid(e.to_string()))?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn installed(imp: &McpImport) -> crate::Catalog {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join(imp.hirfa_id());
        for (rel, text) in &imp.files {
            std::fs::create_dir_all(dir.join(rel).parent().unwrap()).unwrap();
            std::fs::write(dir.join(rel), text).unwrap();
        }
        crate::Catalog::from_hirfa_dirs(&[(dir, crate::Source::Library)])
    }

    #[test]
    fn secret_keys_are_whole_words() {
        for k in ["GITHUB_PERSONAL_ACCESS_TOKEN", "X-API-Key", "Authorization", "--api-key", "SLACK_BOT_TOKEN", "pat"] {
            assert!(secret_key(k), "{k}");
        }
        for k in ["LOG_LEVEL", "--path", "--port", "MONKEY_MODE", "region"] {
            assert!(!secret_key(k), "{k}");
        }
    }

    #[test]
    fn a_claude_desktop_config_imports_with_its_secret_moved_out() {
        let cfg = r#"{"mcpServers": {
            "GitHub": {"command": "npx", "args": ["-y", "@modelcontextprotocol/server-github"],
                       "env": {"GITHUB_PERSONAL_ACCESS_TOKEN": "ghp_abc123", "LOG_LEVEL": "info"}}
        }}"#;
        let imp = &parse(cfg).unwrap()[0];
        assert_eq!((imp.id.as_str(), imp.transport), ("github", "stdio"));
        let manifest = &imp.files[0].1;
        assert!(!manifest.contains("ghp_abc123"), "no secret in the manifest:\n{manifest}");
        assert!(manifest.contains("LOG_LEVEL = \"info\""), "plain values stay:\n{manifest}");
        assert_eq!(imp.values.get("github_personal_access_token").map(String::as_str), Some("ghp_abc123"));
        assert!(imp.secret.contains("github_personal_access_token"));
        let cat = installed(imp);
        assert!(cat.problems.is_empty(), "{:?}", cat.problems);
        let cap = cat.capability("mcp.github").expect("capability");
        assert_eq!(cap.methods[0].tool.as_deref(), Some("*"));
        assert_eq!(
            cat.connection("github").unwrap().mcp.as_ref().unwrap().env["GITHUB_PERSONAL_ACCESS_TOKEN"],
            "${github_personal_access_token}"
        );
    }

    #[test]
    fn vs_code_http_servers_keep_the_scheme_and_ask_for_inputs() {
        let cfg = r#"{"servers": {
            "docs": {"type": "http", "url": "https://mcp.example.com/mcp",
                     "headers": {"Authorization": "Bearer sk-live-1", "X-Team": "${input:team}"}},
            "old": {"type": "sse", "url": "https://old.example.com/sse"}
        }}"#;
        let all = parse(cfg).unwrap();
        let docs = &all[0];
        assert_eq!(docs.transport, "http");
        let m = &docs.files[0].1;
        assert!(m.contains("Bearer ${authorization_token}"), "{m}");
        assert!(!m.contains("sk-live-1"));
        assert_eq!(docs.missing, ["team"]);
        assert!(docs.secret.contains("team"), "inputs are secret");
        assert!(all[1].notes.iter().any(|n| n.contains("SSE")));
        assert!(installed(docs).problems.is_empty());
    }

    #[test]
    fn secret_arguments_become_fields_and_bad_files_are_refused() {
        let cfg = r#"{"mcpServers": {"db": {"command": "db-mcp", "args": ["--api-key", "abc", "--token=xyz", "--port", "5"]}}}"#;
        let imp = &parse(cfg).unwrap()[0];
        let m = &imp.files[0].1;
        assert!(!m.contains("\"abc\"") && !m.contains("xyz"), "{m}");
        assert!(m.contains("\"5\""), "plain arguments stay");
        assert!(parse("{}").is_err() && parse("not json").is_err());
        assert!(parse(r#"{"mcpServers": {"x": {}}}"#).is_err(), "neither command nor url");
    }

    #[test]
    fn the_summary_lists_the_tools_after_a_test() {
        let imp = &parse(r#"{"mcpServers": {"fs": {"command": "fs-mcp"}}}"#).unwrap()[0];
        let s = summary("fs", &[("read_file".into(), "Read a file\nmore".into()), ("list".into(), String::new())]);
        let m = set_summary(&imp.files[0].1, &s).unwrap();
        assert!(m.starts_with("# Generated"), "the header comment stays");
        let back: toml::Table = toml::from_str(&m).unwrap();
        let got = back["provides"]["capability"][0]["summary"].as_str().unwrap();
        assert!(got.contains("read_file (Read a file)") && got.contains("; list."), "{got}");
    }
}
