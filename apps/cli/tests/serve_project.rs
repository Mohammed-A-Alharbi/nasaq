//! End to end through `nasaq serve --stdio`: the project commands a front end uses (rules, canvas
//! layout, stages, live events). No model is needed: these work before a provider is connected.
//! Whatever passes here works the same in the desktop app, which only draws these messages.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

struct Engine {
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<Value>,
    /// Messages read while waiting for another one, kept in order so a later `wait` still finds
    /// them (on a slow machine a run's messages can arrive before the reply being waited for).
    backlog: Vec<Value>,
    _home: tempfile::TempDir,
}

impl Engine {
    fn start(project: &std::path::Path) -> Self {
        let home = tempfile::tempdir().expect("home");
        let mut child = Command::new(env!("CARGO_BIN_EXE_nasaq"))
            .args(["serve", "--stdio", "-C"])
            .arg(project)
            .env("NASAQ_DATA", home.path().join("data"))
            .env("NASAQ_NOTIFY", "off")
            .env("NASAQ_SOUND", "off")
            .env("NASAQ_CONFIG", home.path().join("config.json"))
            .env("NASAQ_HIRAF", home.path().join("hiraf"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("start nasaq serve");
        let stdin = child.stdin.take().expect("stdin");
        let stdout = child.stdout.take().expect("stdout");
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Ok(v) = serde_json::from_str::<Value>(&line)
                    && tx.send(v).is_err()
                {
                    break;
                }
            }
        });
        let mut e = Self { child, stdin, rx, backlog: Vec::new(), _home: home };
        e.wait(|m| m["type"] == "ready");
        e
    }

    fn send(&mut self, cmd: Value) {
        writeln!(self.stdin, "{cmd}").expect("write");
        self.stdin.flush().expect("flush");
    }

    /// The earliest message matching `want`, within 15 s. Others stay in the backlog for later waits.
    fn wait(&mut self, want: impl Fn(&Value) -> bool) -> Value {
        if let Some(i) = self.backlog.iter().position(&want) {
            return self.backlog.remove(i);
        }
        let end = Instant::now() + Duration::from_secs(15);
        loop {
            let left = end.saturating_duration_since(Instant::now());
            match self.rx.recv_timeout(left) {
                Ok(m) if want(&m) => return m,
                Ok(m) => self.backlog.push(m),
                Err(_) => panic!("timed out waiting for a message"),
            }
        }
    }

    /// Sends `cmd` with a `req` id and returns the reply to it.
    fn ask(&mut self, req: &str, mut cmd: Value) -> Value {
        cmd["req"] = json!(req);
        self.send(cmd);
        self.wait(|m| m["req"] == req)
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn stages_run_live_and_their_events_stream_to_subscribers() {
    let project = tempfile::tempdir().expect("project");
    let mut e = Engine::start(project.path());

    let stages = e.ask("s", json!({ "cmd": "list_stages" }));
    assert_eq!(stages["type"], "stages");
    let ids: Vec<_> = stages["items"].as_array().unwrap().iter().map(|s| s["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["istilam", "plan", "assign", "init", "build", "dummy"]);
    assert_eq!(stages["items"][0]["available"], true, "intake is built");
    assert_eq!(stages["items"][1]["gate"]["id"], "G1");

    assert_eq!(e.ask("sub", json!({ "cmd": "subscribe_events" }))["type"], "ok");
    e.send(json!({ "cmd": "run_stage", "req": "run", "stage": "dummy", "input": { "delay_ms": 50, "steps": 2 } }));
    let ok = e.wait(|m| m["req"] == "run" || m["type"] == "stage_started");
    assert_eq!(ok["type"], "ok", "the reply comes before the run's messages");
    let run = ok["run"].as_str().expect("run id").to_string();

    let busy = e.ask("again", json!({ "cmd": "run_stage", "stage": "dummy" }));
    assert_eq!(
        (busy["type"].as_str(), busy["code"].as_str()),
        (Some("error"), Some("busy")),
        "one stage run at a time"
    );

    let started = e.wait(|m| m["type"] == "stage_started");
    assert_eq!(started["run"], run.as_str());
    let progress = e.wait(|m| m["type"] == "stage_progress");
    assert_eq!((progress["step"].as_u64(), progress["total"].as_u64()), (Some(1), Some(2)));
    let finished = e.wait(|m| m["type"] == "stage_finished");
    assert_eq!(finished["outcome"], "done");
    let artifact = finished["artifacts"][0].as_str().expect("artifact path");
    assert!(project.path().join(artifact).is_file(), "{artifact} was written");

    // The same run arrives as events from the folder's log, for any subscriber.
    let ev = e.wait(|m| m["type"] == "event" && m["item"]["kind"] == "stage.finished");
    assert_eq!(ev["item"]["payload"]["run"], run.as_str());
    assert_eq!(ev["item"]["stage"], "dummy");

    let refused = e.ask("exec", json!({ "cmd": "run_stage", "stage": "execute" }));
    assert_eq!(refused["type"], "error", "no such stage yet: {refused}");
}

#[test]
fn events_written_by_another_process_reach_a_subscriber() {
    let project = tempfile::tempdir().expect("project");
    let mut e = Engine::start(project.path());
    assert_eq!(e.ask("sub", json!({ "cmd": "subscribe_events" }))["type"], "ok");
    // A terminal session in the same folder: `nasaq stage run`, a separate process.
    let status = Command::new(env!("CARGO_BIN_EXE_nasaq"))
        .args(["stage", "run", "dummy", "--json", "--input", r#"{"delay_ms":0,"steps":1}"#])
        .current_dir(project.path())
        .env("NASAQ_DATA", e._home.path().join("data"))
        .env("NASAQ_NOTIFY", "off")
        .env("NASAQ_SOUND", "off")
        .env("NASAQ_CONFIG", e._home.path().join("config.json"))
        .stdout(Stdio::null())
        .status()
        .expect("run nasaq stage run");
    assert!(status.success());
    let ev = e.wait(|m| m["type"] == "event" && m["item"]["kind"] == "stage.finished");
    assert_eq!(ev["item"]["payload"]["outcome"], "done");

    assert_eq!(e.ask("unsub", json!({ "cmd": "unsubscribe_events" }))["type"], "ok");
}

#[test]
fn rules_and_layout_are_read_and_written_through_the_engine() {
    let project = tempfile::tempdir().expect("project");
    let mut e = Engine::start(project.path());

    let empty = e.ask("r1", json!({ "cmd": "read_rule", "name": "NASAQ.md" }));
    assert_eq!((empty["type"].as_str(), empty["text"].as_str()), (Some("rule"), Some("")));
    assert_eq!(e.ask("c", json!({ "cmd": "write_rule", "name": "NASAQ.md", "create": true }))["type"], "ok");
    let made = e.ask("r2", json!({ "cmd": "read_rule", "name": "NASAQ.md" }));
    assert!(made["text"].as_str().unwrap().starts_with("# Rules for NASAQ"));

    let bad =
        e.ask("p", json!({ "cmd": "write_rule", "name": ".nasaq/policy.toml", "text": "[defaults]\nmode = 3\n" }));
    assert_eq!(bad["type"], "error", "permission rules are checked before saving");
    assert!(!project.path().join(".nasaq/policy.toml").exists());
    let outside = e.ask("o", json!({ "cmd": "write_rule", "name": "../evil.md", "text": "x" }));
    assert_eq!(outside["type"], "error");

    let rules = e.ask("l", json!({ "cmd": "list_rules" }));
    let project_md = rules["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["scope"] == "project" && r["name"] == "NASAQ.md")
        .expect("listed");
    assert_eq!(project_md["exists"], true);

    let layout = json!({ "nodes": { "dummy": { "x": 120, "y": 40 } }, "viewport": { "x": 0, "y": 0, "zoom": 1.5 } });
    assert_eq!(e.ask("save", json!({ "cmd": "save_layout", "layout": layout }))["type"], "ok");
    let back = e.ask("get", json!({ "cmd": "get_layout" }));
    assert_eq!(back["layout"]["nodes"]["dummy"]["x"], 120);
    assert_eq!(back["layout"]["viewport"]["zoom"], 1.5);
    assert!(project.path().join(".nasaq/canvas/layout.json").is_file());
}

#[test]
fn defaults_apply_to_every_project_until_a_project_sets_its_own() {
    let project = tempfile::tempdir().expect("project");
    std::fs::create_dir_all(project.path().join(".nasaq")).unwrap();
    std::fs::write(project.path().join(".nasaq/project.toml"), "# NASAQ project\nid = \"p1\"\n").unwrap();
    let mut e = Engine::start(project.path());
    let home = e._home.path().to_path_buf();
    let setting = |v: &Value, key: &str| -> Value {
        v["items"].as_array().unwrap().iter().find(|i| i["key"] == key).expect("setting listed").clone()
    };

    // Default rules: created from the starter beside config.json, listed with scope default.
    let made = e.ask("d1", json!({ "cmd": "write_rule", "scope": "default", "name": "NASAQ.md", "create": true }));
    assert_eq!(made["type"], "ok");
    assert!(std::fs::read_to_string(home.join("NASAQ.md")).unwrap().starts_with("# My rules for every project"));
    let rules = e.ask("d2", json!({ "cmd": "list_rules" }));
    assert_eq!(
        (rules["items"][0]["scope"].as_str(), rules["items"][0]["exists"].as_bool()),
        (Some("default"), Some(true))
    );

    // The project starts from a copy of the defaults, then goes back to inheriting.
    let copy = e.ask("d3", json!({ "cmd": "write_rule", "name": "NASAQ.md", "create": true, "from": "default" }));
    assert_eq!(copy["type"], "ok");
    assert!(std::fs::read_to_string(project.path().join("NASAQ.md")).unwrap().starts_with("# My rules"));
    assert_eq!(e.ask("d4", json!({ "cmd": "delete_rule", "name": "NASAQ.md" }))["type"], "ok");
    assert!(!project.path().join("NASAQ.md").exists());

    // Mode: the default applies until the project sets its own; removing it inherits again.
    let set = e.ask("m1", json!({ "cmd": "set_setting", "key": "mode", "scope": "default", "value": "auto" }));
    assert_eq!(set["type"], "ok");
    let s = e.ask("m2", json!({ "cmd": "get_settings" }));
    let mode = setting(&s, "mode");
    assert_eq!(
        (mode["default"].as_str(), mode["project"].as_str(), mode["effective"].as_str()),
        (Some("auto"), None, Some("auto"))
    );
    e.ask("m3", json!({ "cmd": "set_setting", "key": "mode", "scope": "project", "value": "plan" }));
    let mode = setting(&e.ask("m4", json!({ "cmd": "get_settings" })), "mode");
    assert_eq!((mode["project"].as_str(), mode["effective"].as_str()), (Some("plan"), Some("plan")));
    let back = e.ask("m5", json!({ "cmd": "set_setting", "key": "mode", "scope": "project", "value": null }));
    assert_eq!(back["from"], "plan");
    assert_eq!(setting(&e.ask("m6", json!({ "cmd": "get_settings" })), "mode")["effective"], "auto");
    let bad = e.ask("m7", json!({ "cmd": "set_setting", "key": "mode", "scope": "default", "value": "sometimes" }));
    assert_eq!(bad["type"], "error");

    // A project can opt out of the default rules.
    e.ask("i1", json!({ "cmd": "set_setting", "key": "inherit_rules", "scope": "project", "value": "false" }));
    let s = e.ask("i2", json!({ "cmd": "get_settings" }));
    assert_eq!(setting(&s, "inherit_rules")["project"], false);
    assert_eq!(setting(&s, "mode")["effective"], "ask", "the default mode no longer applies");

    // The project's own model; a provider that isn't connected is refused.
    let m = e.ask("p1", json!({ "cmd": "set_setting", "key": "model", "scope": "project", "value": "fast-model" }));
    assert_eq!(m["type"], "ok");
    assert_eq!(setting(&e.ask("p2", json!({ "cmd": "get_settings" })), "model")["project"], "fast-model");
    let toml = std::fs::read_to_string(project.path().join(".nasaq/project.toml")).unwrap();
    assert!(toml.starts_with("# NASAQ project\nid = \"p1\"") && toml.contains("model = \"fast-model\""), "{toml}");
    let p = e.ask("p3", json!({ "cmd": "set_setting", "key": "provider", "scope": "project", "value": "nope" }));
    assert_eq!(p["type"], "error");
    let gone = e.ask("p4", json!({ "cmd": "remove_provider", "name": "nope" }));
    assert_eq!(gone["type"], "error");
}

#[test]
fn the_sound_command_says_what_happened_and_refuses_unknown_ids() {
    let project = tempfile::tempdir().expect("project");
    let mut e = Engine::start(project.path());
    // NASAQ_SOUND=off: nothing plays, and the reply says why.
    let r = e.ask("s1", json!({ "cmd": "sound", "name": "approval_needed" }));
    assert_eq!(
        (r["type"].as_str(), r["name"].as_str(), r["result"].as_str()),
        (Some("sound"), Some("approval_needed"), Some("off")),
        "{r}"
    );
    assert_eq!(r["reason"], "NASAQ_SOUND=off");
    let r = e.ask("s2", json!({ "cmd": "sound", "name": "beep" }));
    assert_eq!((r["type"].as_str(), r["code"].as_str()), (Some("error"), Some("failed")), "{r}");
    assert!(r["message"].as_str().unwrap_or("").contains("unknown sound"), "{r}");
    let s = e.ask("s3", json!({ "cmd": "get_settings" }));
    let item =
        s["items"].as_array().and_then(|i| i.iter().find(|i| i["key"] == "sound").cloned()).expect("a sound item");
    assert_eq!(
        (item["default"].as_str(), item["effective"].as_str(), item["os"].as_str()),
        (Some("on"), Some("on"), Some("off")),
        "{item}"
    );
}

#[test]
fn project_files_are_listed_and_previewed_inside_the_project_only() {
    let project = tempfile::tempdir().expect("project");
    let root = project.path();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/app.py"), "print('hi')\n").unwrap();
    std::fs::write(root.join("notes.md"), "# Notes\n").unwrap();
    std::fs::write(root.join(".env"), "KEY=x\n").unwrap();
    let mut e = Engine::start(root);

    let top = e.ask("f1", json!({ "cmd": "list_dir", "path": "" }));
    assert_eq!(top["type"], "dir");
    let names: Vec<&str> = top["items"].as_array().unwrap().iter().map(|i| i["name"].as_str().unwrap()).collect();
    assert_eq!(names[0], "src", "folders first: {names:?}");
    let src = e.ask("f2", json!({ "cmd": "list_dir", "path": "src" }));
    assert_eq!(src["items"][0]["path"], "src/app.py");

    let py = e.ask("f3", json!({ "cmd": "read_file", "path": "src/app.py" }));
    assert_eq!(
        (py["kind"].as_str(), py["language"].as_str(), py["text"].as_str()),
        (Some("text"), Some("python"), Some("print('hi')\n"))
    );
    let env = e.ask("f4", json!({ "cmd": "read_file", "path": ".env" }));
    assert_eq!(env["kind"], "secret");
    assert!(env.get("text").is_none());
    let out = e.ask("f5", json!({ "cmd": "read_file", "path": "../x" }));
    assert_eq!(out["type"], "error");
    assert_eq!(e.ask("f6", json!({ "cmd": "open_path", "path": "missing.txt" }))["type"], "error");
}

#[test]
fn the_engine_service_runs_an_engine_per_connection_on_a_local_socket() {
    let home = tempfile::tempdir().expect("home");
    let project = tempfile::tempdir().expect("project");
    let name = format!("nasaq-test-{}", std::process::id());
    let env = |c: &mut Command| {
        c.env("NASAQ_DATA", home.path().join("data"))
            .env("NASAQ_NOTIFY", "off")
            .env("NASAQ_SOUND", "off")
            .env("NASAQ_CONFIG", home.path().join("config.json"))
            .env("NASAQ_HIRAF", home.path().join("hiraf"));
    };
    let mut svc = Command::new(env!("CARGO_BIN_EXE_nasaq"));
    svc.args(["serve", "--socket", "--socket-name", &name]).stdout(Stdio::null()).stderr(Stdio::null());
    env(&mut svc);
    let mut svc = svc.spawn().expect("start the service");

    let status = || {
        let mut c = Command::new(env!("CARGO_BIN_EXE_nasaq"));
        c.args(["serve", "--socket", "--status", "--socket-name", &name]);
        env(&mut c);
        c.output().expect("status")
    };
    let end = Instant::now() + Duration::from_secs(15);
    while !status().status.success() {
        assert!(Instant::now() < end, "the service never answered");
        std::thread::sleep(Duration::from_millis(100));
    }
    let out: Value = serde_json::from_slice(&status().stdout).expect("status JSON");
    assert_eq!(out["running"], true);

    // A front end: open the folder, then speak the protocol.
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("runtime");
    let lines: Vec<Value> = rt.block_on(async {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
        let ep = nasaq_platform::ipc::Endpoint::named(&name).expect("endpoint");
        let conn = nasaq_platform::ipc::connect(&ep).await.expect("connect");
        let (r, mut w) = tokio::io::split(conn);
        let open = json!({ "cmd": "open", "dir": project.path() });
        w.write_all(format!("{open}\n").as_bytes()).await.unwrap();
        let mut r = tokio::io::BufReader::new(r).lines();
        let mut seen = Vec::new();
        while let Ok(Ok(Some(line))) = tokio::time::timeout(Duration::from_secs(15), r.next_line()).await {
            let v: Value = serde_json::from_str(&line).expect("JSON line");
            let ty = v["type"].as_str().unwrap_or("").to_string();
            seen.push(v);
            match ty.as_str() {
                "ready" => {
                    w.write_all(
                        b"{\"cmd\":\"run_stage\",\"stage\":\"dummy\",\"input\":{\"delay_ms\":0,\"steps\":1}}\n",
                    )
                    .await
                    .unwrap();
                }
                "stage_finished" => break,
                _ => {}
            }
        }
        seen
    });
    let types: Vec<_> = lines.iter().map(|m| m["type"].as_str().unwrap_or("")).collect();
    assert_eq!(types.first(), Some(&"ready"), "{types:?}");
    assert!(types.contains(&"stage_started") && types.last() == Some(&"stage_finished"), "{types:?}");
    let artifact = lines.last().unwrap()["artifacts"][0].as_str().expect("artifact");
    assert!(project.path().join(artifact).is_file());

    let _ = svc.kill();
    let _ = svc.wait();
}
