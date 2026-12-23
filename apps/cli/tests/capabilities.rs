//! End to end: capabilities from a project's own Hirfa, `nasaq capabilities`, `nasaq connect`,
//! the capability settings in two layers, and the same through the engine (`nasaq serve --stdio`).
//! A throwaway config; connections here have only plain fields, so the keychain isn't touched.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

const MANIFEST: &str = r#"[hirfa]
id = "kit"

[[provides.capability]]
id = "image.create"
summary = "Make an image."
  [[provides.capability.method]]
  id = "draw"
  kind = "tool"
  entry = "draw.py"
  [[provides.capability.method]]
  id = "model"
  kind = "model"
  run = "cloud"
  needs = "image"

[[provides.capability]]
id = "web.search"
summary = "Search the web."
effect = "read"
  [[provides.capability.method]]
  id = "searxng"
  kind = "service"
  run = "self"
  entry = "search.py"
  connection = "searxng"

[[connections]]
id = "searxng"
name = "SearXNG"
docs = "Your own SearXNG server."
fields = [{ name = "url", label = "Server URL", default = "http://localhost:8888" }]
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
        let kit = project.path().join(".nasaq/hiraf/kit");
        std::fs::create_dir_all(&kit).expect("kit");
        std::fs::write(kit.join("hirfa.toml"), MANIFEST).expect("manifest");
        std::fs::write(kit.join("draw.py"), "print('{\"ok\": true}')\n").expect("draw");
        std::fs::write(kit.join("search.py"), "print('{\"ok\": true}')\n").expect("search");
        std::fs::write(project.path().join(".nasaq/project.toml"), "schema_version = 1\nname = \"t\"\n")
            .expect("project");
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
            .env("NASAQ_HIRAF", self.home.path().join("no-library"));
        c
    }

    fn run(&self, args: &[&str]) -> (bool, String) {
        let out = self.cmd(args).stdin(Stdio::null()).output().expect("run nasaq");
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        (out.status.success(), text)
    }

    fn json(&self, args: &[&str]) -> Value {
        let (ok, out) = self.run(args);
        assert!(ok, "{args:?}: {out}");
        serde_json::from_str(&out).unwrap_or_else(|e| panic!("{args:?}: {e}: {out}"))
    }
}

fn python_here() -> bool {
    ["python3", "python"].iter().any(|p| Command::new(p).arg("--version").output().is_ok_and(|o| o.status.success()))
}

fn find<'a>(items: &'a Value, key: &str, id: &str) -> &'a Value {
    items.as_array().and_then(|a| a.iter().find(|i| i[key] == id)).unwrap_or_else(|| panic!("no {id} in {items}"))
}

#[test]
fn capabilities_connections_and_their_settings_from_the_terminal() {
    let env = Env::new();
    let caps = env.json(&["capabilities", "--json"]);
    let search = find(&caps, "id", "web.search");
    assert_eq!(search["tool"], "web_search");
    assert!(search["picked"].is_null(), "not connected yet: {search}");
    let why = search["skipped"][0]["reason"].as_str().unwrap_or("");
    assert!(why.contains("nasaq connect add searxng"), "{why}");

    let list = env.json(&["connect", "list", "--json"]);
    assert_eq!(find(&list, "id", "searxng")["connected"], false);
    let (ok, out) = env.run(&["connect", "add", "searxng"]);
    assert!(ok, "a plain field takes its default: {out}");
    let list = env.json(&["connect", "list", "--json"]);
    let sx = find(&list, "id", "searxng");
    assert_eq!(
        (sx["connected"].clone(), sx["fields"][0]["value"].clone()),
        (json!(true), json!("http://localhost:8888"))
    );
    assert!(env.run(&["connect", "add", "searxng", "--set", "url=http://127.0.0.1:9"]).0);
    assert!(env.run(&["connect", "add", "searxng"]).0, "a field left out keeps its saved value");
    let sx = find(&env.json(&["connect", "list", "--json"]), "id", "searxng").clone();
    assert_eq!(sx["fields"][0]["value"], "http://127.0.0.1:9");
    let (ok, out) = env.run(&["connect", "add", "searxng", "--set", "nope=1"]);
    assert!(!ok && out.contains("no field `nope`"), "{out}");

    if python_here() {
        let caps = env.json(&["capabilities", "--json"]);
        assert_eq!(find(&caps, "id", "web.search")["picked"]["method"], "searxng");
        assert_eq!(find(&caps, "id", "image.create")["picked"]["method"], "draw");
    }

    // Privacy and pins: a default for every project, then this project's own.
    let (ok, out) = env.run(&["settings", "set", "cloud", "sometimes"]);
    assert!(!ok && out.contains("never, ask or allow"), "{out}");
    assert!(env.run(&["settings", "set", "cloud", "never"]).0);
    assert!(env.run(&["settings", "set", "cloud", "allow", "--project"]).0);
    let (ok, out) = env.run(&["settings", "set", "pin.image.create", "paint", "--project"]);
    assert!(!ok && out.contains("no method `paint`"), "{out}");
    assert!(env.run(&["settings", "set", "pin.image.create", "model", "--project"]).0);
    let s = env.json(&["settings", "show", "--json"]);
    let cloud = find(&s["items"], "key", "cloud");
    assert_eq!(
        (cloud["default"].clone(), cloud["project"].clone(), cloud["effective"].clone()),
        (json!("never"), json!("allow"), json!("allow"))
    );
    assert_eq!(find(&s["items"], "key", "pin.image.create")["project"], "model");
    let toml = std::fs::read_to_string(env.project.path().join(".nasaq/project.toml")).expect("project.toml");
    assert!(toml.contains("[capabilities]") && toml.contains("\"image.create\" = \"model\""), "{toml}");
    assert!(env.run(&["settings", "reset", "cloud"]).0);
    let s = env.json(&["settings", "show", "--json"]);
    assert_eq!(find(&s["items"], "key", "cloud")["effective"], "never", "the project inherits again");

    assert!(env.run(&["connect", "remove", "searxng"]).0);
    assert_eq!(find(&env.json(&["connect", "list", "--json"]), "id", "searxng")["connected"], false);
}

#[test]
fn the_engine_lists_and_connects_for_the_desktop_app() {
    let env = Env::new();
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
    let caps = ask(json!({ "cmd": "list_capabilities" }), "capabilities");
    assert_eq!(caps["type"], "capabilities", "{caps}");
    assert!(find(&caps["items"], "id", "image.create")["methods"].as_array().is_some_and(|m| m.len() == 2));
    let r = ask(json!({ "cmd": "add_connection", "id": "searxng", "values": { "url": "http://127.0.0.1:9" } }), "ok");
    assert_eq!(r["type"], "ok", "{r}");
    let list = ask(json!({ "cmd": "list_connections" }), "connections");
    assert_eq!(find(&list["items"], "id", "searxng")["fields"][0]["value"], "http://127.0.0.1:9");
    let r = ask(json!({ "cmd": "set_setting", "key": "cloud", "value": "never", "scope": "project" }), "ok");
    assert_eq!(r["type"], "ok", "{r}");
    let r = ask(json!({ "cmd": "remove_connection", "id": "searxng" }), "ok");
    assert_eq!(r["type"], "ok", "{r}");
    drop(stdin);
    let _ = child.wait();
}
