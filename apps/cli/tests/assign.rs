//! End to end for the assigner (Al-Muwazzi): plan a request, then the assignment commands through
//! `nasaq serve --stdio` against a fake OpenAI-compatible model server, and `nasaq assign` in a
//! terminal. No real model, no keys.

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
        let end = Instant::now() + Duration::from_secs(30);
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

#[test]
fn the_assigner_assigns_pins_tracks_stale_bricks_and_gates_over_stdio() {
    let url = fake(vec![
        plan(),
        json!({ "reviews": [{ "brick": "1.1.1.1", "score": 3, "reason": "A small middleware with a test" }] }),
        json!({ "reviews": [] }),
    ]);
    let home = home(&url);
    let project = tempfile::tempdir().expect("project");
    std::fs::write(project.path().join("NASAQ.md"), "# rules\n").unwrap();
    std::fs::write(project.path().join("Cargo.toml"), "[package]\nname = \"x\"\n").unwrap();
    let mut e = Engine::start(project.path(), home.path());
    let stages = e.ask("st", json!({ "cmd": "list_stages" }));
    let st = stages["items"].as_array().unwrap().iter().find(|s| s["id"] == "assign").unwrap().clone();
    assert_eq!((st["available"].as_bool(), st["gate"]["id"].as_str()), (Some(true), Some("G2")), "{st}");

    // Nothing to assign before a plan.
    let none = e.ask("n0", json!({ "cmd": "get_assignment" }));
    assert_eq!((none["type"].as_str(), none["rev"].as_u64()), (Some("assignment"), None), "{none}");
    let early = e.until("a0", json!({ "cmd": "assign_plan" }), "error");
    assert!(early.last().unwrap()["message"].as_str().unwrap().contains("plan"), "{early:#?}");

    // Plan (Lamha, low risk: G1 approved by policy), then assign.
    let t = e.ask(
        "t1",
        json!({ "cmd": "submit_task", "text": "Rate-limit the login endpoint",
        "preferences": { "planning_mode": "lamha", "clarification": "skip", "sources_cloud": "never" } }),
    );
    let req1 = t["task"]["id"].as_str().unwrap().to_string();
    let msgs = e.until("p1", json!({ "cmd": "plan_request", "request": req1 }), "plan_gate");
    assert_eq!(msgs.last().unwrap()["status"], "approved", "{msgs:#?}");
    let msgs = e.until("a1", json!({ "cmd": "assign_plan" }), "assign_gate");
    let fin = msgs.iter().find(|m| m["type"] == "stage_finished").expect("stage_finished");
    assert_eq!((fin["stage"].as_str(), fin["outcome"].as_str()), (Some("assign"), Some("done")), "{msgs:#?}");
    let a = msgs.iter().find(|m| m["type"] == "assignment").expect("assignment");
    assert_eq!((a["rev"].as_u64(), a["plan_rev"].as_u64(), a["state"].as_str()), (Some(1), Some(1), Some("ready")));
    let plus = &a["mimar_plus"];
    let b = &plus["assignments"]["1.1.1.1"];
    assert_eq!(b["difficulty"]["adjusted"]["reason"], "A small middleware with a test", "{b}");
    assert!(b["model"]["resolved"].as_str().unwrap().starts_with("local:fake-"), "{b}");
    assert_eq!(b["agent"], "hirfa:core-agents/implementer@1");
    assert!(b["verifier"]["different_model"].as_bool().unwrap());
    assert!(b["estimate"]["ai_cost_usd"].as_f64().unwrap() > 0.0, "{b}");
    assert_eq!(plus["meta"]["assigner"]["model"], "local:fake-model");
    assert_eq!(plus["waves"][0]["id"], "W1");
    assert_eq!(plus["requirements"]["runtimes"]["rust"], "stable");
    assert_eq!(plus["coordinator"]["route"], Value::Null, "one brick: a single-agent run");
    let g = msgs.last().unwrap();
    assert_eq!((g["gate"].as_str(), g["status"].as_str()), (Some("G2"), Some("awaiting")), "no cap: a person decides");
    assert!(project.path().join(".nasaq/plans/mimar-plus.yaml").is_file());
    assert!(project.path().join(".nasaq/plans/assign-revisions/rev-0001.yaml").is_file());

    let md = e.ask("md", json!({ "cmd": "get_assignment", "format": "markdown" }));
    assert!(md["markdown"].as_str().unwrap().contains("## Waves"), "{md}");
    let one = e.ask("b1", json!({ "cmd": "get_assignment", "brick": "1.1.1.1" }));
    assert_eq!(
        (one["type"].as_str(), one["wave"].as_str(), one["stale"].as_bool()),
        (Some("brick_assignment"), Some("W1"), Some(false))
    );
    let dry = e.ask("dr", json!({ "cmd": "assign_plan", "dry_run": true }));
    assert_eq!(
        (dry["type"].as_str(), dry["dry_run"].as_bool(), dry["rev"].as_u64()),
        (Some("assignment"), Some(true), None)
    );

    // Pins, conflicts, refusals, re-assignment.
    let pin =
        e.ask("pn", json!({ "cmd": "pin_assign_model", "brick": "1.1.1.1", "binding": "route:smart", "base_rev": 1 }));
    assert_eq!(
        (pin["type"].as_str(), pin["rev"].as_u64(), pin["cause"]["kind"].as_str()),
        (Some("assign_edited"), Some(2), Some("pin")),
        "{pin}"
    );
    assert_eq!(pin["diff"]["changed"][0]["brick"], "1.1.1.1");
    let old =
        e.ask("p2", json!({ "cmd": "pin_assign_model", "brick": "1.1.1.1", "binding": "route:fast", "base_rev": 1 }));
    assert_eq!(old["code"], "conflict");
    let far = e.ask("p3", json!({ "cmd": "pin_assign_model", "brick": "1.1.1.1", "binding": "elsewhere:model" }));
    assert_eq!(far["code"], "not_allowed", "{far}");
    let un = e.ask("up", json!({ "cmd": "unpin_assign_model", "brick": "1.1.1.1" }));
    assert_eq!((un["rev"].as_u64(), un["cause"]["kind"].as_str()), (Some(3), Some("unpin")));
    let re = e.ask("re", json!({ "cmd": "reassign_brick", "brick": "1.1.1.1" }));
    assert_eq!(re["cause"]["kind"], "reassign");
    let no = e.ask("op", json!({ "cmd": "choose_assign_option", "option": "O9" }));
    assert_eq!(no["type"], "error");
    let d = e.ask("df", json!({ "cmd": "diff_assignment", "from": 1, "to": 2 }));
    assert_eq!((d["type"].as_str(), d["changed"][0]["brick"].as_str()), (Some("assign_diff"), Some("1.1.1.1")));
    let revs = e.ask("lr", json!({ "cmd": "list_assign_revisions" }));
    let causes: Vec<&str> =
        revs["items"].as_array().unwrap().iter().filter_map(|r| r["cause"]["kind"].as_str()).collect();
    assert_eq!(causes, ["reassign", "unpin", "pin", "assign"]);

    // The plan changes: a new brick. Only it is stale; G2 is blocked until the assigner runs again.
    let edited = e.ask("e1", json!({ "cmd": "edit_plan", "patch": { "summary": "Tests", "ops": [{ "op": "add", "parent": "1.1.1",
        "node": { "type": "brick", "title": "Login limit tests", "kind": "test", "deliverable": "Tests",
            "acceptance": [{ "text": "pass", "check": "cargo test" }], "touches": ["tests/login.rs"], "risk": "low",
            "human_gate": "none", "estimate": { "ai_turns": 8, "review_min": 5, "human_hours": 0, "confidence": "high" } } }] } }));
    assert_eq!(edited["rev"], 2, "{edited}");
    let stale = e.ask("ls", json!({ "cmd": "list_assign_stale" }));
    assert_eq!((stale["type"].as_str(), stale["live_plan_rev"].as_u64()), (Some("assign_stale"), Some(2)));
    assert_eq!(stale["items"][0]["brick"], "1.1.1.2");
    assert_eq!(stale["items"].as_array().unwrap().len(), 1, "{stale}");
    let g = e.ask("g1", json!({ "cmd": "get_assign_gate" }));
    assert!(g["blocked"][0].as_str().unwrap().contains("rev 2"), "{g}");
    let refused = e.ask("ap0", json!({ "cmd": "decide_assign_gate", "decision": "approve" }));
    assert_eq!(refused["type"], "error");
    let before = e.ask("gb", json!({ "cmd": "get_assignment" }))["mimar_plus"]["assignments"]["1.1.1.1"].clone();
    e.ask("g1a", json!({ "cmd": "decide_plan_gate", "decision": "approve" }));

    // A cap the plan is over: the assigner offers cheaper options.
    std::fs::create_dir_all(project.path().join(".nasaq")).unwrap();
    std::fs::write(project.path().join(".nasaq/project.toml"), "[budget]\nai_cost_usd_cap = 0.0001\n").unwrap();
    let msgs = e.until("a2", json!({ "cmd": "assign_plan" }), "assign_gate");
    let a = msgs.iter().find(|m| m["type"] == "assignment").expect("assignment");
    let plus = &a["mimar_plus"];
    assert_eq!((a["rev"].as_u64(), a["plan_rev"].as_u64()), (Some(5), Some(2)), "{:?}", types(&msgs));
    assert_eq!(plus["assignments"]["1.1.1.1"], before, "the unchanged brick keeps its assignment");
    assert!(plus["assignments"]["1.1.1.2"].is_object());
    assert_eq!(plus["meta"]["cause"]["summary"], "Assigned 1 brick again, kept 1");
    let budget = &plus["budget"];
    assert!(budget["over"].as_bool().unwrap(), "{budget}");
    let options = budget["options"].as_array().unwrap();
    let raise = options.iter().find(|o| o["kind"] == "raise_cap").expect("raise_cap");
    assert!(options.iter().all(|o| o["estimated_usd"].as_f64().unwrap() <= budget["estimated_usd"].as_f64().unwrap()));
    let id = raise["id"].as_str().unwrap();
    let chose = e.ask("ch", json!({ "cmd": "choose_assign_option", "option": id }));
    assert_eq!(
        (chose["type"].as_str(), chose["budget"]["over"].as_bool()),
        (Some("assign_edited"), Some(false)),
        "{chose}"
    );
    assert_eq!(chose["budget"]["cap_source"], "option");

    // G2: send-back needs a comment; then approve.
    let no = e.ask("sb", json!({ "cmd": "decide_assign_gate", "decision": "send_back" }));
    assert_eq!(no["type"], "error");
    let ok = e.ask("ap", json!({ "cmd": "decide_assign_gate", "decision": "approve", "comment": "Go" }));
    assert_eq!(
        (ok["type"].as_str(), ok["status"].as_str(), ok["rev"].as_u64()),
        (Some("assign_gate"), Some("approved"), Some(6)),
        "{ok}"
    );

    let events = e.ask("ev", json!({ "cmd": "events", "limit": 2000 }));
    let kinds: Vec<&str> = events["items"].as_array().unwrap().iter().filter_map(|x| x["kind"].as_str()).collect();
    for k in [
        "assign.revision_created",
        "assign.brick.assigned",
        "assign.brick.pinned",
        "assign.brick.unpinned",
        "assign.review",
    ] {
        assert!(kinds.contains(&k), "no {k} in {kinds:?}");
    }
    drop(e);

    // The same MIMAR+ in a terminal.
    let run = |args: &[&str]| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_nasaq"));
        cmd.args(args).current_dir(project.path());
        home_env(&mut cmd, home.path());
        let out = cmd.output().expect("run nasaq");
        (
            out.status.success(),
            String::from_utf8_lossy(&out.stdout).to_string(),
            String::from_utf8_lossy(&out.stderr).to_string(),
        )
    };
    let (ok, out, err) = run(&["assign", "show"]);
    assert!(ok && out.contains("1.1.1.2") && out.contains("MIMAR+ rev 6") && out.contains("G2 approved"), "{out}{err}");
    let (ok, out, _) = run(&["assign", "show", "--md"]);
    assert!(ok && out.contains("# MIMAR+"), "{out}");
    let (ok, out, _) = run(&["assign", "waves"]);
    assert!(ok && out.contains("W1"), "{out}");
    let (ok, out, _) = run(&["assign", "budget"]);
    assert!(ok && out.contains("Estimated"), "{out}");
    let (ok, out, _) = run(&["assign", "stale"]);
    assert!(ok && out.contains("Nothing is stale"), "{out}");
    let (ok, out, _) = run(&["assign", "revisions"]);
    assert!(ok && out.contains("rev 6"), "{out}");
    let (ok, out, err) = run(&["assign", "pin", "1.1.1.2", "route:fast"]);
    assert!(ok && out.contains("rev 7"), "{out}{err}");
    let (ok, out, _) = run(&["assign", "diff", "6", "7", "--json"]);
    let d: Value = serde_json::from_str(&out).unwrap();
    assert!(ok && d["changed"][0]["brick"] == "1.1.1.2", "{out}");
    let (ok, out, err) = run(&["assign", "--dry-run"]);
    assert!(ok && out.contains("Dry run"), "{out}{err}");
    let (ok, out, err) = run(&["assign", "gate", "cancel", "--comment", "Later"]);
    assert!(ok && out.contains("cancelled"), "{out}{err}");
}
