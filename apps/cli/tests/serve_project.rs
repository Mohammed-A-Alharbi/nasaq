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
    _home: tempfile::TempDir,
}

impl Engine {
    fn start(project: &std::path::Path) -> Self {
        let home = tempfile::tempdir().expect("home");
        let mut child = Command::new(env!("CARGO_BIN_EXE_nasaq"))
            .args(["serve", "--stdio", "-C"])
            .arg(project)
            .env("NASAQ_DATA", home.path().join("data"))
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
        let mut e = Self { child, stdin, rx, _home: home };
        e.wait(|m| m["type"] == "ready");
        e
    }

    fn send(&mut self, cmd: Value) {
        writeln!(self.stdin, "{cmd}").expect("write");
        self.stdin.flush().expect("flush");
    }

    /// The next message matching `want`, within 15 s; others are skipped.
    fn wait(&mut self, want: impl Fn(&Value) -> bool) -> Value {
        let end = Instant::now() + Duration::from_secs(15);
        loop {
            let left = end.saturating_duration_since(Instant::now());
            match self.rx.recv_timeout(left) {
                Ok(m) if want(&m) => return m,
                Ok(_) => {}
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
    assert_eq!(ids, ["intake", "plan", "assign", "init", "dummy"]);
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

    let refused = e.ask("plan", json!({ "cmd": "run_stage", "stage": "plan" }));
    assert_eq!(refused["type"], "error");
    assert!(refused["message"].as_str().unwrap().contains("isn't built yet"));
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
    assert_eq!(rules["items"][0]["exists"], true);

    let layout = json!({ "nodes": { "dummy": { "x": 120, "y": 40 } }, "viewport": { "x": 0, "y": 0, "zoom": 1.5 } });
    assert_eq!(e.ask("save", json!({ "cmd": "save_layout", "layout": layout }))["type"], "ok");
    let back = e.ask("get", json!({ "cmd": "get_layout" }));
    assert_eq!(back["layout"]["nodes"]["dummy"]["x"], 120);
    assert_eq!(back["layout"]["viewport"]["zoom"], 1.5);
    assert!(project.path().join(".nasaq/canvas/layout.json").is_file());
}

#[test]
fn the_engine_service_runs_an_engine_per_connection_on_a_local_socket() {
    let home = tempfile::tempdir().expect("home");
    let project = tempfile::tempdir().expect("project");
    let name = format!("nasaq-test-{}", std::process::id());
    let env = |c: &mut Command| {
        c.env("NASAQ_DATA", home.path().join("data"))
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
