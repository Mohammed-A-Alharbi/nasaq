//! End to end: the Hirfa lifecycle (pipeline.md §10.6–10.8) from the terminal and through the
//! engine: install a SKILL.md folder twice as two versions, pin one, catch a changed file, turn it
//! off and back on, remove a version; import an MCP config and test the server.
//! A throwaway data folder and config; the MCP config here has no secrets, so the keychain isn't
//! touched.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

/// An MCP server over stdio with two tools; answers unknown methods the way real servers do.
const FAKE_MCP: &str = r#"import json, sys
def send(o):
    sys.stdout.write(json.dumps(o) + "\n"); sys.stdout.flush()
for line in sys.stdin:
    m = json.loads(line)
    if "id" not in m:
        continue
    meth = m.get("method")
    if meth == "initialize":
        send({"jsonrpc": "2.0", "id": m["id"], "result": {"protocolVersion": m["params"]["protocolVersion"],
              "capabilities": {"tools": {}}, "serverInfo": {"name": "fake-notes", "version": "0.3"}}})
    elif meth == "tools/list":
        send({"jsonrpc": "2.0", "id": m["id"], "result": {"tools": [
            {"name": "add_note", "description": "Add a note", "inputSchema": {"type": "object"}},
            {"name": "list_notes", "description": "List the notes", "inputSchema": {"type": "object"}}]}})
    else:
        send({"jsonrpc": "2.0", "id": m["id"], "error": {"code": -32601, "message": "Method not found"}})
"#;

struct Env {
    home: tempfile::TempDir,
    project: tempfile::TempDir,
}

impl Env {
    fn new() -> Self {
        let home = tempfile::tempdir().expect("home");
        std::fs::write(home.path().join("config.json"), r#"{"schema_version":1}"#).expect("config");
        let project = tempfile::tempdir().expect("project");
        Self { home, project }
    }

    fn cmd(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_nasaq"));
        c.args(args)
            .current_dir(self.project.path())
            .env("NASAQ_DATA", self.home.path().join("data"))
            .env("NASAQ_NOTIFY", "off")
            .env("NASAQ_SOUND", "off")
            .env("NASAQ_CONFIG", self.home.path().join("config.json"))
            .env_remove("NASAQ_HIRAF");
        c
    }

    fn run(&self, args: &[&str]) -> (bool, String) {
        let out = self.cmd(args).stdin(Stdio::null()).output().expect("run nasaq");
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        (out.status.success(), text)
    }

    fn ok(&self, args: &[&str]) -> String {
        let (ok, out) = self.run(args);
        assert!(ok, "{args:?}: {out}");
        out
    }

    fn json(&self, args: &[&str]) -> Value {
        let out = self.ok(args);
        serde_json::from_str(&out).unwrap_or_else(|e| panic!("{args:?}: {e}: {out}"))
    }

    fn library(&self) -> std::path::PathBuf {
        self.home.path().join("data/warsha/hiraf")
    }
}

fn skill(dir: &Path, version: &str) {
    let s = dir.join("skills/summarise");
    std::fs::create_dir_all(&s).expect("skill dir");
    std::fs::write(
        s.join("SKILL.md"),
        format!("---\nname: summarise\ndescription: Summarise a document.\nversion: {version}\n---\nFive bullets.\n"),
    )
    .expect("skill");
}

fn python() -> Option<String> {
    ["python3", "python"]
        .iter()
        .find(|p| Command::new(p).arg("--version").output().is_ok_and(|o| o.status.success()))
        .map(|p| p.to_string())
}

#[test]
fn hiraf_install_side_by_side_pin_verify_and_switch_off_from_the_terminal() {
    let env = Env::new();
    let src = env.home.path().join("pdf-tools");
    skill(&src, "1.2.0");
    let src_s = src.to_string_lossy().to_string();
    let (ok, out) = env.run(&["hirfa", "install", &src_s]);
    assert!(!ok && out.contains("--yes"), "no terminal, no --yes: refused: {out}");
    assert!(env.ok(&["hirfa", "install", &src_s, "--yes"]).contains("Installed pdf-tools 1.2.0"));
    let (ok, out) = env.run(&["hirfa", "install", &src_s, "--yes"]);
    assert!(!ok && out.contains("--replace"), "the same version twice: {out}");
    skill(&src, "1.10.0");
    env.ok(&["hirfa", "install", &src_s, "--yes"]);

    let list = env.json(&["hirfa", "list", "--json"]);
    let h = &list[0];
    assert_eq!((h["id"].as_str(), h["version"].as_str()), (Some("pdf-tools"), Some("1.10.0")), "newest by number");
    assert_eq!(h["versions"], json!(["1.10.0", "1.2.0"]));
    assert!(h["folder"].as_str().is_some_and(|f| f.ends_with("pdf-tools")), "{h}");
    assert_eq!((h["can_pin"].as_bool(), h["can_remove"].as_bool()), (Some(true), Some(true)));

    env.ok(&["hirfa", "pin", "pdf-tools", "1.2.0"]);
    let lock = std::fs::read_to_string(env.project.path().join(".nasaq/hiraf.lock")).expect("lock");
    assert!(lock.contains("version = \"1.2.0\"") && lock.contains("sha256 = "), "{lock}");
    assert_eq!(env.json(&["hirfa", "list", "--json"])[0]["version"], "1.2.0", "the pin wins");
    assert_eq!(env.json(&["hirfa", "verify", "--json"])[0]["state"], "ok");
    std::fs::write(env.library().join("pdf-tools/1.2.0/skills/summarise/SKILL.md"), "edited").expect("tamper");
    let (ok, out) = env.run(&["hirfa", "verify"]);
    assert!(!ok && out.contains("differs"), "a changed pinned Hirfa is caught: {out}");

    env.ok(&["hirfa", "disable", "pdf-tools"]);
    let h = &env.json(&["hirfa", "list", "--json"])[0];
    assert_eq!((h["enabled"].as_bool(), h["skills"].as_array().map(Vec::len)), (Some(false), Some(0)));
    env.ok(&["hirfa", "enable", "pdf-tools", "--project"]);
    assert_eq!(env.json(&["hirfa", "list", "--json"])[0]["enabled"], true, "the project turns it back on");

    env.ok(&["hirfa", "remove", "pdf-tools", "--version", "1.10.0"]);
    assert_eq!(env.json(&["hirfa", "list", "--json"])[0]["versions"], json!(["1.2.0"]));
    env.ok(&["hirfa", "unpin", "pdf-tools"]);
    let lock = std::fs::read_to_string(env.project.path().join(".nasaq/hiraf.lock")).expect("lock");
    assert!(!lock.contains("version") && lock.contains("enabled = true"), "the project's switch stays: {lock}");
}

#[test]
fn the_engine_installs_imports_and_tests_for_the_desktop_app() {
    let env = Env::new();
    let src = env.home.path().join("kit");
    skill(&src, "2.0.0");
    let mut child = env
        .cmd(&["serve", "--stdio"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("serve");
    let mut stdin = child.stdin.take().expect("stdin");
    let mut lines = BufReader::new(child.stdout.take().expect("stdout")).lines();
    let mut ask = |cmd: Value, want: &str| -> Value {
        writeln!(stdin, "{cmd}").expect("write");
        stdin.flush().expect("flush");
        for line in lines.by_ref() {
            let v: Value = serde_json::from_str(&line.expect("line")).expect("json");
            if v["type"] == want || v["type"] == "error" {
                return v;
            }
        }
        panic!("the engine closed before `{want}`");
    };
    let source = src.to_string_lossy().to_string();
    let pre = ask(json!({ "cmd": "inspect_hirfa", "source": source, "scope": "project" }), "hirfa_preview");
    assert_eq!(pre["hirfa"]["id"], "kit", "{pre}");
    assert_eq!(pre["hirfa"]["exists"], false);
    let r = ask(json!({ "cmd": "install_hirfa", "source": source, "scope": "project" }), "hirfa_installed");
    assert_eq!(r["hirfa"]["version"], "2.0.0", "{r}");
    assert!(env.project.path().join(".nasaq/hiraf/kit/hirfa.toml").is_file(), "into the project");
    let r = ask(json!({ "cmd": "set_hirfa_enabled", "id": "kit", "enabled": false, "scope": "project" }), "ok");
    assert_eq!(r["type"], "ok", "{r}");
    let list = ask(json!({ "cmd": "list_hiraf" }), "hiraf");
    assert_eq!(list["items"][0]["enabled"], false, "{list}");

    let Some(py) = python() else {
        eprintln!("skipped the MCP part: no Python on this machine");
        drop(stdin);
        let _ = child.wait();
        return;
    };
    let script = env.home.path().join("fake_mcp.py");
    std::fs::write(&script, FAKE_MCP).expect("script");
    let config = json!({ "mcpServers": { "Notes": {
        "command": py, "args": [script.to_string_lossy()], "env": { "LOG_LEVEL": "info" } } } });
    let r = ask(json!({ "cmd": "import_mcp", "text": config.to_string() }), "mcp_imported");
    assert_eq!(r["items"][0]["capability"], "mcp.notes", "{r}");
    assert_eq!(r["items"][0]["connected"], true, "nothing missing, so it's set up: {r}");
    let r = ask(json!({ "cmd": "test_connection", "id": "notes", "req": 7 }), "connection_tested");
    assert_eq!(r["req"], 7, "{r}");
    let tools: Vec<&str> =
        r["result"]["tools"].as_array().into_iter().flatten().filter_map(|t| t["name"].as_str()).collect();
    assert_eq!(tools, ["add_note", "list_notes"], "{r}");
    let caps = ask(json!({ "cmd": "list_capabilities" }), "capabilities");
    let notes = caps["items"].as_array().and_then(|a| a.iter().find(|c| c["id"] == "mcp.notes")).expect("mcp.notes");
    assert!(notes["summary"].as_str().is_some_and(|s| s.contains("add_note (Add a note)")), "{notes}");
    drop(stdin);
    let _ = child.wait();
}
