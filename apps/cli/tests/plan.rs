//! End to end for the planner (Al-Mukhattit): the planning commands through `nasaq serve --stdio`
//! against a fake OpenAI-compatible model server, and `nasaq plan` in a terminal. No real model,
//! no keys.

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
    ]});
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

fn brick(title: &str, risk: &str, gate: &str) -> Value {
    json!({
        "key": "b1", "title": title, "kind": "code", "deliverable": "A 429 after 5 tries",
        "acceptance": [{ "text": "6th try gets 429", "check": "cargo test" }], "context": { "files": ["src/main.rs"] },
        "touches": ["src/main.rs"], "risk": risk, "human_gate": [gate],
        "estimate": { "ai_turns": 15, "review_min": 10, "human_hours": 0, "confidence": "high" }
    })
}

fn plan(risk: &str, gate: &str) -> Value {
    json!({ "title": "Login limits", "vision": "No brute force", "assumptions": ["Per IP"],
        "outcomes": [{ "id": "O1", "text": "Brute force stopped", "metric": "429 after 5 tries" }],
        "pillars": [{ "title": "Login safety", "outcomes": ["O1"], "features": [{ "title": "Rate limits", "priority": "must",
            "value": "Stops brute force", "stories": [{ "title": "Limited login", "statement": "As a user, I want…",
            "acceptance": ["Given 5 tries, when a 6th comes, then 429"], "bricks": [brick("Login rate-limit middleware", risk, gate)] }] }] }] })
}

fn add_brick(parent: &str, title: &str) -> Value {
    json!({ "op": "add", "parent": parent, "node": { "type": "brick", "title": title, "kind": "test",
        "deliverable": "Tests", "acceptance": [{ "text": "pass", "check": "cargo test" }], "touches": ["tests/login.rs"],
        "risk": "low", "human_gate": "none", "estimate": { "ai_turns": 8, "review_min": 5, "human_hours": 0, "confidence": "high" } } })
}

fn submit(e: &mut Engine, req: &str, text: &str, mode: &str, clarification: &str) -> String {
    let t = e.ask(
        req,
        json!({ "cmd": "submit_task", "text": text,
        "preferences": { "planning_mode": mode, "clarification": clarification, "sources_cloud": "never" } }),
    );
    assert_eq!(t["type"], "task", "{t}");
    t["task"]["id"].as_str().unwrap().to_string()
}

#[test]
fn the_planner_plans_edits_proposes_and_gates_over_stdio() {
    let url = fake(vec![
        plan("low", "none"),
        json!({ "summary": "Add login tests", "rationale": "Nothing tests the limit", "ops": [add_brick("1.1.1", "Login limit tests")] }),
        // The second request's type is one no rule decides on a planned project: the istilam role.
        json!({ "type": "new_feature", "reason": "Account lockout isn't in the plan" }),
        json!({ "questions": [{ "text": "Lock accounts too?", "why": "adds a brick", "default": "No lockout" }] }),
        json!({ "summary": "Add a lockout story", "rationale": "r", "ops": [{ "op": "add", "parent": "1.1", "ref": "s",
            "node": { "type": "story", "title": "Account lockout", "statement": "As an owner…", "acceptance": [{ "text": "Given…" }] } },
            add_brick("@s", "Lockout after 10 tries")] }),
    ]);
    let home = home(&url);
    let project = tempfile::tempdir().expect("project");
    std::fs::write(project.path().join("NASAQ.md"), "# rules\n").unwrap();
    std::fs::write(project.path().join("main.rs"), "fn main() {}\n").unwrap();
    let mut e = Engine::start(project.path(), home.path());

    let stages = e.ask("st", json!({ "cmd": "list_stages" }));
    let plan_stage = stages["items"].as_array().unwrap().iter().find(|s| s["id"] == "plan").unwrap().clone();
    assert_eq!((plan_stage["available"].as_bool(), plan_stage["gate"]["id"].as_str()), (Some(true), Some("G1")));
    let modes = e.ask("m", json!({ "cmd": "list_planning_modes" }));
    let ids: Vec<&str> = modes["items"].as_array().unwrap().iter().filter_map(|m| m["id"].as_str()).collect();
    assert_eq!(ids, ["lamha", "mujaz", "mufassal", "shamil"]);
    assert_eq!(modes["items"][0]["source"], "builtin");

    // Lamha, low risk: one call, a live plan, G1 approved by policy.
    let req1 = submit(&mut e, "t1", "Rate-limit the login endpoint", "lamha", "skip");
    let msgs = e.until("p1", json!({ "cmd": "plan_request", "request": req1 }), "plan_gate");
    let ok = &msgs.iter().find(|m| m["req"] == "p1").unwrap();
    assert!(ok["run"].as_str().unwrap().starts_with("run-"), "{ok}");
    let finished = msgs.iter().find(|m| m["type"] == "stage_finished").expect("stage_finished");
    assert_eq!((finished["stage"].as_str(), finished["outcome"].as_str()), (Some("plan"), Some("done")), "{msgs:#?}");
    let plan_msg = msgs.iter().find(|m| m["type"] == "plan").expect("plan");
    assert_eq!((plan_msg["rev"].as_u64(), plan_msg["state"].as_str()), (Some(1), Some("valid")));
    assert_eq!(plan_msg["plan"]["tree"][0]["children"][0]["children"][0]["children"][0]["id"], "1.1.1.1");
    assert_eq!(plan_msg["plan"]["meta"]["planner"]["model"], "local:fake-model");
    let gate = msgs.last().unwrap();
    assert_eq!((gate["status"].as_str(), gate["auto"].as_bool()), (Some("approved"), Some(true)), "{gate}");
    assert!(project.path().join(".nasaq/plans/mimar.yaml").is_file());
    assert!(project.path().join(".nasaq/plans/MIMAR.md").is_file());
    assert!(project.path().join(".nasaq/plans/revisions/rev-0001.yaml").is_file());

    let md = e.ask("g", json!({ "cmd": "get_plan", "format": "markdown" }));
    assert!(md["markdown"].as_str().unwrap().contains("# Login limits"), "{md}");
    let tree = e.ask("g2", json!({ "cmd": "get_plan", "format": "tree" }));
    assert!(tree["tree"].as_str().unwrap().contains("1.1.1.1 [code] Login rate-limit middleware"), "{tree}");
    let v = e.ask("v", json!({ "cmd": "validate_plan" }));
    assert_eq!((v["type"].as_str(), v["validation"]["errors"].as_u64()), (Some("plan_validation"), Some(0)));
    let bad = e.ask("v2", json!({ "cmd": "validate_plan", "plan": { "mimar": 1 } }));
    assert_eq!(bad["validation"]["findings"][0]["rule"], "E01");

    // A manual edit, a stale one, and the diff.
    let edited = e.ask(
        "e1",
        json!({ "cmd": "edit_plan", "patch": { "base_rev": 1, "summary": "Docs",
        "ops": [{ "op": "update", "code": "1.1.1.1", "set": { "title": "Login rate-limit middleware (429)" } }] } }),
    );
    assert_eq!(
        (edited["type"].as_str(), edited["rev"].as_u64(), edited["live_rev"].as_u64()),
        (Some("plan_edited"), Some(2), Some(2))
    );
    assert_eq!(edited["diff"]["changed"][0]["fields"][0]["field"], "title");
    let stale = e.ask("e2", json!({ "cmd": "edit_plan", "patch": { "base_rev": 1, "ops": [] } }));
    assert_eq!((stale["type"].as_str(), stale["code"].as_str()), (Some("error"), Some("conflict")));
    let unknown = e.ask(
        "e3",
        json!({ "cmd": "edit_plan", "patch": { "ops": [{ "op": "supersede", "code": "9.9", "reason": "x" }] } }),
    );
    assert_eq!(unknown["code"], "failed");
    let d = e.ask("d", json!({ "cmd": "diff_plan", "from": 1, "to": 2 }));
    assert_eq!((d["type"].as_str(), d["changed"][0]["code"].as_str()), (Some("plan_diff"), Some("1.1.1.1")));

    // An AI proposal waits until it is accepted.
    let msgs =
        e.until("pr", json!({ "cmd": "propose_plan_edit", "instruction": "add tests for the limit" }), "plan_proposal");
    let prop = &msgs.last().unwrap()["proposal"];
    assert_eq!(
        (prop["id"].as_str(), prop["status"].as_str(), prop["base_rev"].as_u64()),
        (Some("P-0001"), Some("open"), Some(2))
    );
    assert_eq!(prop["diff"]["added"][0]["code"], "1.1.1.2");
    let list = e.ask("lp", json!({ "cmd": "list_plan_proposals", "status": "open" }));
    assert_eq!(list["items"].as_array().unwrap().len(), 1);
    let acc = e.ask("ac", json!({ "cmd": "accept_plan_proposal", "id": "P-0001" }));
    assert_eq!((acc["type"].as_str(), acc["rev"].as_u64()), (Some("plan_edited"), Some(3)));
    let rej = e.ask("rj", json!({ "cmd": "reject_plan_proposal", "id": "P-0001" }));
    assert_eq!(rej["type"], "error", "only open proposals can be rejected");
    let revs = e.ask("lr", json!({ "cmd": "list_plan_revisions" }));
    let causes: Vec<&str> =
        revs["items"].as_array().unwrap().iter().filter_map(|r| r["cause"]["kind"].as_str()).collect();
    assert_eq!(causes, ["proposal", "edit", "planner"]);

    // G1 reopens for the edited plan; send-back needs a comment.
    let g = e.ask("gg", json!({ "cmd": "get_plan_gate" }));
    assert_eq!((g["status"].as_str(), g["rev"].as_u64()), (Some("awaiting"), Some(3)), "{g}");
    let no = e.ask("sb", json!({ "cmd": "decide_plan_gate", "decision": "send_back" }));
    assert_eq!(no["type"], "error");
    let yes = e.ask("ap", json!({ "cmd": "decide_plan_gate", "decision": "approve", "comment": "Looks right" }));
    assert_eq!((yes["type"].as_str(), yes["status"].as_str()), (Some("plan_gate"), Some("approved")));

    // A second request: a question, skipped, then a delta revision.
    let req2 = submit(&mut e, "t2", "Lock accounts after repeated failures", "mujaz", "ask");
    let task = e.ask("tk2", json!({ "cmd": "get_task", "id": req2 }));
    let c = &task["task"]["classification"];
    assert_eq!(
        (c["type"].as_str(), c["decided_by"].as_str()),
        (Some("new_feature"), Some("model:local:fake-model")),
        "{c}"
    );
    let msgs = e.until("p2", json!({ "cmd": "plan_request", "request": req2 }), "plan_questions");
    let q = msgs.last().unwrap();
    assert_eq!(
        (q["type"].as_str(), q["limit"].as_u64(), q["questions"][0]["id"].as_str()),
        (Some("plan_questions"), Some(2), Some("Q1")),
        "{q}"
    );
    assert!(!msgs.iter().any(|m| m["type"] == "stage_finished"), "the questions come first");
    let fin = e.wait(&mut Vec::new(), |m| m["type"] == "stage_finished");
    assert_eq!(fin["outcome"], "needs_input");
    let msgs = e.until("a2", json!({ "cmd": "answer_plan_questions", "request": req2, "skip": true }), "plan_gate");
    let plan_msg = msgs.iter().find(|m| m["type"] == "plan").expect("plan");
    assert_eq!((plan_msg["rev"].as_u64(), plan_msg["request"].as_str()), (Some(4), Some(req2.as_str())), "{msgs:#?}");
    let assumptions = plan_msg["plan"]["project"]["assumptions"].as_array().unwrap();
    assert!(assumptions.iter().any(|a| a.as_str().unwrap().starts_with("No lockout (assumed")), "{assumptions:?}");
    assert_eq!(plan_msg["plan"]["tree"][0]["children"][0]["children"][1]["id"], "1.1.2");
    assert_eq!(msgs.last().unwrap()["status"], "awaiting");

    let events = e.ask("ev", json!({ "cmd": "events", "limit": 2000 }));
    let kinds: Vec<&str> = events["items"].as_array().unwrap().iter().filter_map(|x| x["kind"].as_str()).collect();
    for k in [
        "plan.revision_created",
        "plan.node.added",
        "plan.node.changed",
        "plan.proposal_created",
        "plan.proposal_accepted",
        "plan.questions_asked",
        "plan.questions_answered",
        "gate.opened",
        "gate.decided",
        "role.finished",
    ] {
        assert!(kinds.contains(&k), "no {k} in {kinds:?}");
    }
    drop(e);

    // The same plan in a terminal.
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
    let (ok, out, err) = run(&["plan", "show", "--tree"]);
    assert!(ok && out.contains("rev 4") && out.contains("1.1.2 Account lockout"), "{out}{err}");
    let (ok, out, _) = run(&["plan", "show", "REQ-0001", "--md"]);
    assert!(ok && out.contains("Revision 3"), "{out}");
    let (ok, out, _) = run(&["plan", "revisions"]);
    assert!(ok && out.contains("rev 4") && out.contains("proposal by user:local"), "{out}");
    let (ok, out, _) = run(&["plan", "diff", "3", "4", "--json"]);
    let d: Value = serde_json::from_str(&out).unwrap();
    assert!(ok && d["added"].as_array().unwrap().len() == 2, "{out}");
    let (ok, out, _) = run(&["plan", "validate"]);
    assert!(ok && out.contains("0 errors"), "{out}");
    let (ok, out, _) = run(&["plan", "modes"]);
    assert!(ok && out.contains("mufassal") && out.contains("مفصّل"), "{out}");
    let patch = project.path().join("p.yaml");
    std::fs::write(&patch, "ops:\n  - op: supersede\n    code: 1.1.2\n    reason: Not now\n").unwrap();
    let (ok, out, err) = run(&["plan", "edit", "p.yaml"]);
    assert!(ok && out.contains("rev 5") && out.contains("1.1.2 Not now"), "{out}{err}");
    let (ok, out, err) = run(&["plan", "gate", "cancel", "--request", "REQ-0002", "--comment", "Later"]);
    assert!(ok && out.contains("cancelled"), "{out}{err}");
}
