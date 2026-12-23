//! End to end for Al-Muassis (stage `init`): plan and assign a request, then detect, plan the
//! environment, decide G3, apply it step by step and read the readiness report, all through
//! `nasaq serve --stdio` in a temp project; then `nasaq env` in a terminal. No real model, no keys,
//! nothing installed: the project asks only for tools this computer has (Git, Rust).

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// Serves one scripted tool call per POST, in order; GETs (model lists) get an empty list.
fn fake(answers: Vec<Value>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let url = format!("http://{}", listener.local_addr().expect("addr"));
    std::thread::spawn(move || {
        let mut answers = answers.into_iter();
        let mut next = answers.next();
        while let Some(args) = next.clone() {
            let Ok((mut sock, _)) = listener.accept() else { return };
            let mut buf = Vec::new();
            loop {
                let mut chunk = [0u8; 65536];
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
                "function": { "name": "answer", "arguments": args.to_string() } }] } }] });
            let end = json!({ "choices": [{ "index": 0, "delta": {}, "finish_reason": "tool_calls" }],
                "usage": { "prompt_tokens": 500, "completion_tokens": 200 } });
            let body = format!("data: {call}\n\ndata: {end}\n\ndata: [DONE]\n\n");
            let _ = sock.write_all(b"HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n");
            let _ = sock.write_all(body.as_bytes());
        }
    });
    url
}

fn home(url: &str) -> tempfile::TempDir {
    let home = tempfile::tempdir().expect("home");
    let cfg = json!({ "schema_version": 1, "default_provider": "local", "providers": [
        { "name": "local", "manifest_id": "openai", "base_url": url, "default_model": "fake-model" }
    ], "routes": { "fast": "local:fake-small", "balanced": "local:fake-model", "smart": "local:fake-big" },
       "prices": { "local:fake-small": { "input": 0.1, "output": 0.5 }, "local:fake-model": { "input": 1.0, "output": 5.0 },
                   "local:fake-big": { "input": 4.0, "output": 20.0 } } });
    std::fs::write(home.path().join("config.json"), cfg.to_string()).expect("config");
    home
}

fn home_env(cmd: &mut Command, home: &Path) {
    cmd.env("NASAQ_DATA", home.join("data"))
        .env("NASAQ_NOTIFY", "off")
        .env("NASAQ_SOUND", "off")
        .env("NASAQ_CONFIG", home.join("config.json"))
        .env("NASAQ_HIRAF", home.join("hiraf"));
}

struct Engine {
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<Value>,
}

impl Engine {
    fn start(project: &Path, home: &Path) -> Self {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_nasaq"));
        cmd.args(["serve", "--stdio", "-C"]).arg(project);
        home_env(&mut cmd, home);
        let mut child =
            cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().expect("start nasaq serve");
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
        let mut e = Self { child, stdin, rx };
        e.wait(&mut Vec::new(), |m| m["type"] == "ready");
        e
    }

    fn send(&mut self, cmd: Value) {
        writeln!(self.stdin, "{cmd}").expect("write");
        self.stdin.flush().expect("flush");
    }

    fn wait(&mut self, seen: &mut Vec<Value>, want: impl Fn(&Value) -> bool) -> Value {
        let end = Instant::now() + Duration::from_secs(240);
        loop {
            let left = end.saturating_duration_since(Instant::now());
            match self.rx.recv_timeout(left) {
                Ok(m) if want(&m) => return m,
                Ok(m) => seen.push(m),
                Err(_) => panic!("timed out; saw {seen:#?}"),
            }
        }
    }

    fn ask(&mut self, req: &str, mut cmd: Value) -> Value {
        cmd["req"] = json!(req);
        self.send(cmd);
        self.wait(&mut Vec::new(), |m| m["req"] == req)
    }

    /// Sends `cmd` and collects the messages up to the one of type `last` tagged `req`.
    fn until(&mut self, req: &str, mut cmd: Value, last: &str) -> Vec<Value> {
        cmd["req"] = json!(req);
        self.send(cmd);
        let mut seen = Vec::new();
        let m = self.wait(&mut seen, |m| m["req"] == req && (m["type"] == last || m["type"] == "error"));
        seen.push(m);
        seen
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn plan() -> Value {
    json!({ "title": "Login limits", "vision": "No brute force", "assumptions": ["Per IP"],
        "outcomes": [{ "id": "O1", "text": "Brute force stopped", "metric": "429 after 5 tries" }],
        "pillars": [{ "title": "Login safety", "outcomes": ["O1"], "features": [{ "title": "Rate limits", "priority": "must",
            "value": "Stops brute force", "stories": [{ "title": "Limited login", "statement": "As a user, I want…",
            "acceptance": ["Given 5 tries, when a 6th comes, then 429"], "bricks": [{
                "key": "b1", "title": "Login rate-limit middleware", "kind": "code", "deliverable": "A 429 after 5 tries",
                "acceptance": [{ "text": "6th try gets 429", "check": "cargo test" }], "context": { "files": ["src/main.rs"] },
                "touches": ["src/main.rs"], "risk": "low", "human_gate": ["none"],
                "estimate": { "ai_turns": 15, "review_min": 10, "human_hours": 0, "confidence": "high" } }] }] }] }] })
}

fn types(msgs: &[Value]) -> Vec<&str> {
    msgs.iter().filter_map(|m| m["type"].as_str()).collect()
}

/// Applies until the stage stops on something other than a step that needs a person; those are
/// skipped with a reason (this computer has no Hiraf library or connections set up).
fn apply_skipping(e: &mut Engine, tag: &str) -> (Vec<Value>, Value) {
    let mut all = Vec::new();
    for i in 0..8 {
        let msgs = e.until(&format!("{tag}{i}"), json!({ "cmd": "env_apply", "diagnose": false }), "env_applied");
        let applied = msgs.last().unwrap().clone();
        assert_eq!(applied["type"], "env_applied", "{msgs:#?}");
        all.extend(msgs);
        if applied["outcome"] != "needs_input" {
            if applied["outcome"] == "done" {
                all.push(e.wait(&mut Vec::new(), |m| m["type"] == "readiness"));
            }
            return (all, applied);
        }
        let waiting: Vec<String> = applied["steps"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|s| s["state"] == "needs_input")
            .map(|s| s["id"].as_str().unwrap().to_string())
            .collect();
        assert!(!waiting.is_empty(), "{applied}");
        for s in waiting {
            assert!(
                !s.starts_with("runtime:") && !s.starts_with("tool:git"),
                "{s} should be on this computer: {applied:#}"
            );
            let r =
                e.ask(&format!("sk{i}{s}"), json!({ "cmd": "skip_env_step", "step": s, "reason": "not in this test" }));
            assert_eq!(r["type"], "env_plan", "{r}");
        }
    }
    panic!("apply didn't finish");
}

#[test]
fn the_environment_is_detected_planned_gated_applied_and_reported_over_stdio() {
    let url = fake(vec![plan(), json!({ "reviews": [] })]);
    let home = home(&url);
    let project = tempfile::tempdir().expect("project");
    std::fs::write(project.path().join("Cargo.toml"), "[package]\nname = \"x\"\n").unwrap();
    let mut e = Engine::start(project.path(), home.path());
    let stages = e.ask("st", json!({ "cmd": "list_stages" }));
    let st = stages["items"].as_array().unwrap().iter().find(|s| s["id"] == "init").unwrap().clone();
    assert_eq!((st["available"].as_bool(), st["gate"]["id"].as_str()), (Some(true), Some("G3")), "{st}");

    // Detection works before anything else.
    let d = e.ask("d", json!({ "cmd": "env_detect" }));
    assert_eq!(d["type"], "env_detection", "{d}");
    let git = d["detection"]["tools"].as_array().unwrap().iter().find(|t| t["id"] == "git").unwrap().clone();
    assert!(git["found"].as_bool().unwrap() && git["version"].is_string(), "{git}");
    assert!(d["detection"]["os"]["family"].is_string());

    // Before MIMAR+ a folder can still be planned (from the defaults), here as a dry run.
    let early = e.ask("p0", json!({ "cmd": "env_plan", "dry_run": true }));
    assert_eq!((early["type"].as_str(), early["plan"]["request"].as_str()), (Some("env_plan"), None), "{early}");
    assert!(!project.path().join(".nasaq/env").exists(), "a dry run writes nothing");

    // Plan and assign (G1 approved by policy), approve G2.
    let t = e.ask(
        "t1",
        json!({ "cmd": "submit_task", "text": "Rate-limit the login endpoint",
        "preferences": { "planning_mode": "lamha", "clarification": "skip", "sources_cloud": "never" } }),
    );
    let req1 = t["task"]["id"].as_str().unwrap().to_string();
    let msgs = e.until("p1", json!({ "cmd": "plan_request", "request": req1 }), "plan_gate");
    assert_eq!(msgs.last().unwrap()["status"], "approved", "{msgs:#?}");
    let msgs = e.until("a1", json!({ "cmd": "assign_plan" }), "assign_gate");
    assert_eq!(msgs.last().unwrap()["gate"], "G2", "{:?}", types(&msgs));
    let ok = e.ask("g2", json!({ "cmd": "decide_assign_gate", "decision": "approve" }));
    assert_eq!(ok["status"], "approved", "{ok}");

    // A dry run saves nothing.
    let dry = e.ask("dr", json!({ "cmd": "env_plan", "dry_run": true }));
    assert_eq!((dry["type"].as_str(), dry["dry_run"].as_bool()), (Some("env_plan"), Some(true)), "{dry}");
    assert!(!project.path().join(".nasaq/env/env.toml").exists());

    // This plan's steps are all low-risk, which policy would approve; this project asks a person.
    std::fs::write(project.path().join(".nasaq/project.toml"), "[env]\nauto_approve = false\n").unwrap();

    // The plan: the folder needs Git, the scaffold, Asas; Rust is already here (checked only).
    let msgs = e.until("p2", json!({ "cmd": "env_plan" }), "env_gate");
    let p = msgs.iter().find(|m| m["type"] == "env_plan").expect("env_plan");
    let plan = &p["plan"];
    assert_eq!((plan["id"].as_u64(), p["gate"].as_str()), (Some(1), Some("awaiting")), "{p:#}");
    let ids: Vec<&str> = plan["steps"].as_array().unwrap().iter().filter_map(|s| s["id"].as_str()).collect();
    for want in ["workspace", "git", "scaffold", "isolation", "asas", "readiness", "lock"] {
        assert!(ids.contains(&want), "{want} in {ids:?}");
    }
    assert!(!ids.contains(&"runtime:rust"), "rust is here already: {ids:?}");
    assert_eq!(plan["request"], req1);
    assert!(project.path().join(".nasaq/env/env.toml").is_file());
    assert!(project.path().join(".nasaq/env/plans/plan-0001.yaml").is_file());
    let g = msgs.last().unwrap();
    assert_eq!((g["gate"].as_str(), g["status"].as_str()), (Some("G3"), Some("awaiting")), "{g}");

    // Nothing runs before G3: the stage asks.
    let msgs = e.until("ap0", json!({ "cmd": "env_apply" }), "env_applied");
    assert_eq!(msgs.last().unwrap()["outcome"], "needs_input", "{msgs:#?}");
    assert!(!project.path().join(".git").exists());

    // Wrong decisions, then approve.
    let bad = e.ask("x1", json!({ "cmd": "decide_env_gate", "decision": "send_back" }));
    assert_eq!(bad["type"], "error");
    let stale = e.ask("x2", json!({ "cmd": "decide_env_gate", "decision": "approve", "plan": 9 }));
    assert_eq!(stale["code"], "conflict", "{stale}");
    let lock_out = e.ask(
        "x3",
        json!({ "cmd": "decide_env_gate", "decision": "approve_with_edits", "edits": { "remove": ["lock"] } }),
    );
    assert_eq!(lock_out["code"], "not_allowed", "{lock_out}");
    let ok = e.ask("g3", json!({ "cmd": "decide_env_gate", "decision": "approve", "comment": "Go" }));
    assert_eq!((ok["type"].as_str(), ok["status"].as_str()), (Some("env_gate"), Some("approved")), "{ok}");

    // Apply: every step reports, the folder is set up, a readiness report comes back.
    let (msgs, applied) = apply_skipping(&mut e, "ap");
    assert_eq!((applied["outcome"].as_str(), applied["ready"].as_bool()), (Some("done"), Some(true)), "{applied:#}");
    let steps: Vec<&Value> = msgs.iter().filter(|m| m["type"] == "env_step").collect();
    assert!(steps.iter().any(|m| m["step"] == "git" && m["state"] == "running"));
    assert!(steps.iter().any(|m| m["step"] == "git" && m["state"] == "done"));
    assert!(msgs.iter().any(|m| m["type"] == "stage_finished" && m["stage"] == "init" && m["outcome"] == "done"));
    let r = msgs.last().unwrap();
    assert_eq!(r["type"], "readiness");
    assert!(r["report"]["ready"].as_bool().unwrap(), "{r:#}");
    assert!(r["markdown"].as_str().unwrap().contains("Readiness"), "{r}");
    let root = project.path();
    assert!(root.join(".git").is_dir() && root.join(".gitattributes").is_file() && root.join("NASAQ.md").is_file());
    assert!(std::fs::read_to_string(root.join(".gitignore")).unwrap().contains(".nasaq/local/"));
    assert!(root.join(".nasaq/env/env.lock").is_file());
    assert!(root.join(".nasaq/env/reports/readiness-0001.md").is_file());
    assert!(root.join(".nasaq/local/env/journal-0001.json").is_file());
    let log = Command::new("git").args(["log", "--oneline"]).current_dir(root).output().unwrap();
    assert!(String::from_utf8_lossy(&log.stdout).contains("NASAQ"), "a baseline commit");

    // The files, the report again, drift, and a re-plan that policy approves.
    let f = e.ask("f", json!({ "cmd": "get_env" }));
    assert_eq!(f["type"], "env_files");
    assert!(f["env_lock"]["text"].as_str().unwrap().contains("[readiness]"), "{f}");
    assert!(f["lock"]["runtimes"]["rust"]["version"].is_string(), "{f}");
    let rr = e.ask("r", json!({ "cmd": "get_readiness", "n": 1 }));
    assert_eq!(rr["report"]["n"], 1);
    // A stop with nothing running is accepted and cleared by the next apply.
    let st = e.ask("stop", json!({ "cmd": "env_stop" }));
    assert_eq!((st["type"].as_str(), st["stopping"].as_bool()), (Some("ok"), Some(false)), "{st}");
    let dr = e.ask("dft", json!({ "cmd": "env_drift" }));
    assert_eq!((dr["type"].as_str(), dr["ok"].as_bool()), (Some("env_drift"), Some(true)), "{dr}");
    std::fs::write(project.path().join(".nasaq/project.toml"), "").unwrap();
    let msgs = e.until("p3", json!({ "cmd": "env_plan" }), "env_gate");
    let g = msgs.last().unwrap();
    assert_eq!((g["status"].as_str(), g["auto"].as_bool()), (Some("approved"), Some(true)), "{g}");
    let iso = e.ask("iso", json!({ "cmd": "set_isolation", "tier": "sideways" }));
    assert_eq!(iso["type"], "error");

    let events = e.ask("ev", json!({ "cmd": "events", "limit": 2000 }));
    let kinds: Vec<&str> = events["items"].as_array().unwrap().iter().filter_map(|x| x["kind"].as_str()).collect();
    for k in
        ["env.detected", "env.plan_created", "env.step.started", "env.step.done", "env.readiness", "env.lock_written"]
    {
        assert!(kinds.contains(&k), "no {k} in {kinds:?}");
    }
    drop(e);

    // The same environment in a terminal.
    let run = |args: &[&str]| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_nasaq"));
        cmd.args(args).current_dir(root).env("NO_COLOR", "1");
        home_env(&mut cmd, home.path());
        let out = cmd.output().expect("run nasaq");
        (
            out.status.success(),
            String::from_utf8_lossy(&out.stdout).to_string(),
            String::from_utf8_lossy(&out.stderr).to_string(),
        )
    };
    let (ok, out, err) = run(&["env", "status"]);
    assert!(ok, "{err}");
    assert!(
        out.contains("Environment plan 2") && out.contains("Gate G3: approved") && out.contains("Readiness 1: ready"),
        "{out}"
    );
    let (ok, out, err) = run(&["env", "readiness", "--json"]);
    assert!(ok, "{err}");
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["report"]["ready"], true);
    let (ok, out, _) = run(&["env", "isolation"]);
    assert!(ok && out.starts_with("host"), "{out}");
    let (ok, _, err) = run(&["env", "skip", "lock", "--reason", "x"]);
    assert!(!ok && err.contains("lock"), "{err}");
}
