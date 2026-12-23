//! End to end: `nasaq role` and `nasaq route` with a throwaway config, and `nasaq role run`
//! against a fake OpenAI-compatible server (no real model, no keys).

use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::Command;

use serde_json::{Value, json};

/// Serves one scripted tool call per request, in order.
fn fake(answers: Vec<&'static str>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let url = format!("http://{}", listener.local_addr().expect("addr"));
    std::thread::spawn(move || {
        let mut answers = answers.into_iter();
        let mut next = answers.next();
        while let Some(args) = next {
            let Ok((mut sock, _)) = listener.accept() else { return };
            let mut buf = Vec::new();
            loop {
                let mut chunk = [0u8; 8192];
                let n = sock.read(&mut chunk).unwrap_or(0);
                buf.extend_from_slice(&chunk[..n]);
                let text = String::from_utf8_lossy(&buf).to_string();
                if let Some(i) = text.find("\r\n\r\n") {
                    let len: usize = text[..i]
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .map(|v| v.trim().parse().unwrap_or(0))
                        })
                        .unwrap_or(0);
                    if buf.len() >= i + 4 + len || n == 0 {
                        break;
                    }
                }
            }
            if buf.starts_with(b"GET") {
                // A model list (NASAQ looks up prices): an empty one, without using up an answer.
                let body = r#"{"data":[]}"#;
                let head = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    body.len()
                );
                let _ = sock.write_all(head.as_bytes());
                let _ = sock.write_all(body.as_bytes());
                continue;
            }
            next = answers.next();
            let call = json!({ "choices": [{ "index": 0, "delta": { "tool_calls": [{ "index": 0, "id": "c1", "type": "function",
                "function": { "name": "summary", "arguments": args } }] } }] });
            let end = json!({ "choices": [{ "index": 0, "delta": {}, "finish_reason": "tool_calls" }],
                "usage": { "prompt_tokens": 50, "completion_tokens": 10 } });
            let body = format!("data: {call}\n\ndata: {end}\n\ndata: [DONE]\n\n");
            let _ = sock.write_all(b"HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n");
            let _ = sock.write_all(body.as_bytes());
        }
    });
    url
}

struct Env {
    home: tempfile::TempDir,
}

impl Env {
    fn new(base_url: &str) -> Self {
        let home = tempfile::tempdir().expect("home");
        let cfg = json!({ "schema_version": 1, "default_provider": "local", "providers": [
            { "name": "local", "manifest_id": "openai", "base_url": base_url, "default_model": "fake-model" }
        ]});
        std::fs::write(home.path().join("config.json"), cfg.to_string()).expect("config");
        Self { home }
    }

    fn nasaq(&self, dir: &std::path::Path, args: &[&str]) -> (bool, String, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_nasaq"))
            .args(args)
            .current_dir(dir)
            .env("NASAQ_DATA", self.home.path().join("data"))
            .env("NASAQ_NOTIFY", "off")
            .env("NASAQ_SOUND", "off")
            .env("NASAQ_CONFIG", self.home.path().join("config.json"))
            .output()
            .expect("run nasaq");
        (out.status.success(), String::from_utf8_lossy(&out.stdout).into(), String::from_utf8_lossy(&out.stderr).into())
    }
}

#[test]
fn a_role_runs_retries_on_a_bad_answer_and_records_what_it_used() {
    let url = fake(vec![r#"{"summary":"Hi"}"#, r#"{"summary":"A greeting.","language":"en","words":2}"#]);
    let env = Env::new(&url);
    // Your own price for a local model: $1 in, $2 out per million tokens.
    let cfg_path = env.home.path().join("config.json");
    let mut cfg: Value = serde_json::from_str(&std::fs::read_to_string(&cfg_path).expect("config")).expect("json");
    cfg["prices"] = json!({ "local:fake-model": { "input": 1.0, "output": 2.0 } });
    std::fs::write(&cfg_path, cfg.to_string()).expect("config");
    let dir = tempfile::tempdir().expect("dir");
    let (ok, out, err) = env.nasaq(dir.path(), &["role", "run", "test", "Hello there", "--json"]);
    assert!(ok, "{err}");
    let v: Value = serde_json::from_str(out.trim()).expect("json");
    assert_eq!(v["output"]["language"], "en");
    assert_eq!(v["attempts"], 2, "the first answer missed fields");
    assert_eq!((v["provider"].as_str(), v["model"].as_str()), (Some("local"), Some("fake-model")));
    assert_eq!(v["source"], "default", "test's route:fast, filled from the only connected model");
    assert_eq!(v["input_tokens"], 100);
    let cost = v["cost_usd"].as_f64().expect("a cost, from the price override");
    assert!((cost - (100.0 * 1.0 + 20.0 * 2.0) / 1e6).abs() < 1e-12, "{cost}");

    let (_, events, _) = env.nasaq(dir.path(), &["events", "--json"]);
    let kinds: Vec<String> = events
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .map(|e| e["kind"].as_str().unwrap_or("").to_string())
        .collect();
    assert_eq!(kinds, ["role.started", "role.finished"]);
}

#[test]
fn bindings_are_set_per_scope_and_unreachable_models_are_skipped() {
    let env = Env::new("http://127.0.0.1:9");
    let dir = tempfile::tempdir().expect("dir");
    assert!(env.nasaq(dir.path(), &["route", "set", "fast", "local:small-model"]).0);
    assert!(env.nasaq(dir.path(), &["role", "set", "muwazzi", "anthropic:claude-opus-5-5"]).0);
    let (ok, _, err) = env.nasaq(dir.path(), &["role", "set", "muwazzi", "route:smart", "--project"]);
    assert!(!ok && err.contains("isn't a project yet"), "{err}");

    let (_, out, _) = env.nasaq(dir.path(), &["role", "list", "--json"]);
    let roles: Value = serde_json::from_str(out.trim()).expect("json");
    let find = |id: &str| roles["roles"].as_array().unwrap().iter().find(|r| r["id"] == id).unwrap().clone();
    let test = find("test");
    assert_eq!(test["resolved"]["model"], "small-model", "test's default route:fast now resolves");
    assert_eq!(test["resolved"]["route"], "fast");
    let muwazzi = find("muwazzi");
    assert_eq!(muwazzi["source"], "global");
    assert_eq!(muwazzi["resolved"]["source"], "default", "its fallback route, filled from the connected model");
    assert!(muwazzi["resolved"]["skipped"][0].as_str().unwrap().contains("anthropic isn't connected"));

    assert!(env.nasaq(dir.path(), &["project", "add", "."]).0);
    let (ok, _, err) = env.nasaq(dir.path(), &["role", "set", "muwazzi", "local:big-model", "--project"]);
    assert!(ok, "{err}");
    let (_, out, _) = env.nasaq(dir.path(), &["role", "list", "--json"]);
    let roles: Value = serde_json::from_str(out.trim()).expect("json");
    let m = roles["roles"].as_array().unwrap().iter().find(|r| r["id"] == "muwazzi").unwrap();
    assert_eq!((m["source"].as_str(), m["resolved"]["model"].as_str()), (Some("project"), Some("big-model")));
    let file = std::fs::read_to_string(dir.path().join(".nasaq/project.toml")).expect("project file");
    assert!(file.contains("muwazzi = \"local:big-model\"") && file.contains("schema_version"), "{file}");

    assert!(env.nasaq(dir.path(), &["role", "reset", "muwazzi", "--project"]).0);
    let file = std::fs::read_to_string(dir.path().join(".nasaq/project.toml")).expect("project file");
    assert!(!file.contains("muwazzi"), "{file}");
}

#[test]
fn settings_have_defaults_and_project_overrides_from_the_terminal() {
    let env = Env::new("http://127.0.0.1:9");
    let dir = tempfile::tempdir().expect("dir");
    let show = |env: &Env| -> Value {
        let (ok, out, err) = env.nasaq(dir.path(), &["settings", "show", "--json"]);
        assert!(ok, "{err}");
        serde_json::from_str(out.trim()).expect("json")
    };
    let mode = |v: &Value| v["items"][0].clone();
    assert!(env.nasaq(dir.path(), &["settings", "set", "mode", "auto"]).0);
    assert_eq!(mode(&show(&env))["effective"], "auto");
    assert!(env.home.path().join("policy.toml").is_file(), "the default lives beside config.json");
    assert!(env.nasaq(dir.path(), &["settings", "set", "mode", "plan", "--project"]).0);
    assert_eq!(
        (mode(&show(&env))["project"].as_str(), mode(&show(&env))["effective"].as_str()),
        (Some("plan"), Some("plan"))
    );
    assert!(env.nasaq(dir.path(), &["settings", "reset", "mode"]).0);
    assert_eq!(mode(&show(&env))["effective"], "auto", "inherits again");
    let (ok, _, err) = env.nasaq(dir.path(), &["settings", "set", "model", "x", "--project"]);
    assert!(!ok && err.contains("isn't a project"), "{err}");
    let (ok, out, _) = env.nasaq(dir.path(), &["settings", "show"]);
    assert!(ok && out.contains("mode") && out.contains("auto"), "{out}");
}

#[test]
fn front_ends_list_set_and_run_roles_through_the_engine() {
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;
    let url = fake(vec![r#"{"summary":"Hello.","language":"en","words":1}"#]);
    let env = Env::new(&url);
    let dir = tempfile::tempdir().expect("dir");
    let mut child = Command::new(env!("CARGO_BIN_EXE_nasaq"))
        .args(["serve", "--stdio", "-C"])
        .arg(dir.path())
        .env("NASAQ_DATA", env.home.path().join("data"))
        .env("NASAQ_NOTIFY", "off")
        .env("NASAQ_SOUND", "off")
        .env("NASAQ_CONFIG", env.home.path().join("config.json"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("serve");
    let mut stdin = child.stdin.take().expect("stdin");
    let mut lines = BufReader::new(child.stdout.take().expect("stdout")).lines();
    let mut next = |want: &dyn Fn(&Value) -> bool| loop {
        let line = lines.next().expect("a line").expect("read");
        let v: Value = serde_json::from_str(&line).expect("json");
        if want(&v) {
            return v;
        }
    };
    next(&|m| m["type"] == "ready");
    let mut send = |v: Value| writeln!(stdin, "{v}").expect("write");

    send(json!({ "cmd": "set_route", "req": "r1", "route": "fast", "binding": "local:fake-model" }));
    assert_eq!(next(&|m| m["req"] == "r1")["type"], "ok");
    send(json!({ "cmd": "list_roles", "req": "r2" }));
    let roles = next(&|m| m["req"] == "r2");
    let test = roles["items"].as_array().unwrap().iter().find(|r| r["id"] == "test").unwrap().clone();
    assert_eq!(test["resolved"]["route"], "fast");

    send(json!({ "cmd": "run_role", "req": "r3", "role": "test", "input": "Hello" }));
    assert_eq!(next(&|m| m["req"] == "r3")["type"], "ok");
    let done = next(&|m| m["type"] == "role_finished");
    assert_eq!(done["outcome"], "done");
    assert_eq!(done["output"]["summary"], "Hello.");
    assert_eq!(done["source"], "default", "test's default route:fast");
    assert!(done["cost_usd"].is_null(), "no price known for a fake model");

    send(json!({ "cmd": "run_role", "req": "r4", "role": "nope", "input": "x" }));
    assert_eq!(next(&|m| m["req"] == "r4")["type"], "error", "no such role");
    let _ = child.kill();
    let _ = child.wait();
}

#[test]
fn unset_routes_are_filled_from_the_connected_models_unless_the_strategy_is_off() {
    let env = Env::new("http://127.0.0.1:9");
    let dir = tempfile::tempdir().expect("dir");
    let routes = |env: &Env| -> Vec<Value> {
        let (ok, out, err) = env.nasaq(dir.path(), &["route", "list", "--json"]);
        assert!(ok, "{err}");
        let v: Value = serde_json::from_str(out.trim()).expect("json");
        v["routes"].as_array().expect("routes").clone()
    };
    // A connection to its own server with no model list: only its default model can fill routes.
    let r = routes(&env);
    assert!(r.iter().all(|x| x["source"] == "auto" && x["model"] == "local:fake-model"), "{r:?}");
    assert!(r[0]["reason"].as_str().unwrap_or("").contains("fast"), "{r:?}");
    let (_, text, _) = env.nasaq(dir.path(), &["route", "list"]);
    assert!(text.contains("Only one model is known"), "{text}");

    // A route you set wins over the filled one.
    assert!(env.nasaq(dir.path(), &["route", "set", "smart", "local:big-model"]).0);
    let r = routes(&env);
    let smart = r.iter().find(|x| x["route"] == "smart").expect("smart");
    assert_eq!((smart["source"].as_str(), smart["model"].as_str()), (Some("global"), Some("local:big-model")));

    // Off: unset routes stay unset, and a role falls back to the default provider's model.
    assert!(env.nasaq(dir.path(), &["route", "strategy", "off"]).0);
    let r = routes(&env);
    assert!(r.iter().filter(|x| x["route"] != "smart").all(|x| x["source"] == "unset"), "{r:?}");
    assert_eq!(r[0]["strategy"], "off");
    let (_, out, _) = env.nasaq(dir.path(), &["role", "list", "--json"]);
    let roles: Value = serde_json::from_str(out.trim()).expect("json");
    let test = roles["roles"].as_array().unwrap().iter().find(|r| r["id"] == "test").unwrap().clone();
    assert_eq!(test["resolved"]["source"], "fallback");
    let (ok, _, err) = env.nasaq(dir.path(), &["route", "strategy", "fastest"]);
    assert!(!ok && err.contains("quality, cost, local, off"), "{err}");

    // Per project: back to quality there, and local_only keeps cloud models out.
    assert!(env.nasaq(dir.path(), &["project", "add", "."]).0);
    assert!(env.nasaq(dir.path(), &["route", "strategy", "quality", "--project"]).0);
    let file = std::fs::read_to_string(dir.path().join(".nasaq/project.toml")).expect("project file");
    assert!(file.contains("route_strategy = \"quality\""), "{file}");
    assert_eq!(routes(&env)[0]["source"], "auto");
    let mut file = file;
    file.push_str("local_only = true\n");
    std::fs::write(dir.path().join(".nasaq/project.toml"), file).expect("write");
    // 127.0.0.1 counts as local, so its model still fills them, and the reason says why.
    let r = routes(&env);
    assert!(r[0]["reason"].as_str().unwrap_or("").ends_with("this project is local only"), "{r:?}");
    assert!(env.nasaq(dir.path(), &["route", "strategy", "default"]).0);
}

#[test]
fn the_budget_cap_has_a_default_for_every_project_and_a_project_value() {
    let env = Env::new("http://127.0.0.1:9");
    let dir = tempfile::tempdir().expect("dir");
    let cap = |env: &Env| -> Value {
        let (ok, out, err) = env.nasaq(dir.path(), &["settings", "show", "--json"]);
        assert!(ok, "{err}");
        let v: Value = serde_json::from_str(out.trim()).expect("json");
        v["items"].as_array().unwrap().iter().find(|i| i["key"] == "budget_cap").expect("budget_cap").clone()
    };
    assert!(cap(&env)["effective"].is_null(), "no cap unless you set one");
    assert!(env.nasaq(dir.path(), &["settings", "set", "budget_cap", "$20"]).0);
    assert_eq!(cap(&env)["effective"], 20.0);
    let (ok, _, err) = env.nasaq(dir.path(), &["settings", "set", "budget_cap", "lots"]);
    assert!(!ok && err.contains("amount in USD"), "{err}");
    let (ok, _, err) = env.nasaq(dir.path(), &["settings", "set", "budget_cap", "5", "--project"]);
    assert!(!ok && err.contains("isn't a project"), "{err}");
    assert!(env.nasaq(dir.path(), &["project", "add", "."]).0);
    assert!(env.nasaq(dir.path(), &["settings", "set", "budget_cap", "5", "--project"]).0);
    let c = cap(&env);
    assert_eq!(
        (c["default"].as_f64(), c["project"].as_f64(), c["effective"].as_f64()),
        (Some(20.0), Some(5.0), Some(5.0))
    );
    let file = std::fs::read_to_string(dir.path().join(".nasaq/project.toml")).expect("project file");
    assert!(file.contains("[budget]") && file.contains("ai_cost_usd_cap = 5"), "{file}");
    assert!(env.nasaq(dir.path(), &["settings", "reset", "budget_cap"]).0, "a reset is for this project");
    assert_eq!(cap(&env)["effective"], 20.0, "inherits your default again");
}

/// `nasaq stage list` lists every pipeline stage as built, `build` (Al-Banna) included.
#[test]
fn stage_list_shows_every_stage_built() {
    let home = tempfile::tempdir().expect("home");
    std::fs::write(home.path().join("config.json"), r#"{"schema_version":1}"#).expect("config");
    let project = tempfile::tempdir().expect("project");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_nasaq"))
        .args(["stage", "list", "--json"])
        .current_dir(project.path())
        .env("NASAQ_DATA", home.path().join("data"))
        .env("NASAQ_NOTIFY", "off")
        .env("NASAQ_SOUND", "off")
        .env("NASAQ_CONFIG", home.path().join("config.json"))
        .stdin(std::process::Stdio::null())
        .output()
        .expect("run nasaq");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).expect("json");
    for id in ["istilam", "plan", "assign", "init", "build"] {
        let st = v["stages"].as_array().expect("stages").iter().find(|s| s["id"] == id).expect(id);
        assert_eq!(st["available"], true, "{id}: {st}");
    }
}
