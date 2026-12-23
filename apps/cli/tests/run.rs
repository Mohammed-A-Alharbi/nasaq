//! End to end for execution (execution.md, M8) through `nasaq serve --stdio` against a fake
//! OpenAI-compatible model server: a ready project (plan, assignment, environment), then bricks
//! built by Al-Banna in their worktrees and verified by Al-Mudaqqiq: reviewed on another model,
//! sent back and reworked, approved and merged into the run branch; a write outside the touch set
//! refused; a weakened test caught as a false fix; and with one model the gate raised to a person.
//! No real model, no keys.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// The tools answered and the model each request named, in order.
type Calls = Arc<Mutex<Vec<(String, String)>>>;

/// Answers each POST with the first unused answer whose tool (`"name":"<tool>"`) the request
/// offers; GETs (model lists) get an empty list.
fn fake(answers: Vec<(&'static str, Value)>) -> (String, Calls) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let url = format!("http://{}", listener.local_addr().expect("addr"));
    let calls: Calls = Arc::default();
    let seen = calls.clone();
    std::thread::spawn(move || {
        let mut answers = answers;
        loop {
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
            let text = String::from_utf8_lossy(&buf).to_string();
            let model = text
                .find("\r\n\r\n")
                .and_then(|i| serde_json::from_str::<Value>(&text[i + 4..]).ok())
                .and_then(|b| b["model"].as_str().map(String::from))
                .unwrap_or_default();
            let pick = answers.iter().position(|(tool, _)| text.contains(&format!("\"name\":\"{tool}\"")));
            let Some(i) = pick else {
                seen.lock().unwrap().push(("unexpected".into(), model));
                let _ = sock
                    .write_all(b"HTTP/1.1 500 Internal Server Error\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
                continue;
            };
            let (tool, args) = answers.remove(i);
            seen.lock().unwrap().push((tool.into(), model));
            let call = json!({ "choices": [{ "index": 0, "delta": { "tool_calls": [{ "index": 0, "id": format!("c{}", answers.len()), "type": "function",
                "function": { "name": tool, "arguments": args.to_string() } }] } }] });
            let end = json!({ "choices": [{ "index": 0, "delta": {}, "finish_reason": "tool_calls" }],
                "usage": { "prompt_tokens": 500, "completion_tokens": 200 } });
            let body = format!("data: {call}\n\ndata: {end}\n\ndata: [DONE]\n\n");
            let _ = sock.write_all(b"HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n");
            let _ = sock.write_all(body.as_bytes());
        }
    });
    (url, calls)
}

fn config(url: &str, routes: Value) -> String {
    json!({ "schema_version": 1, "default_provider": "local", "providers": [
        { "name": "local", "manifest_id": "openai", "base_url": url, "default_model": "fake-model" }
    ], "routes": routes,
       "prices": { "local:fake-small": { "input": 0.1, "output": 0.5 }, "local:fake-model": { "input": 1.0, "output": 5.0 },
                   "local:fake-big": { "input": 4.0, "output": 20.0 } } })
    .to_string()
}

fn home(url: &str) -> tempfile::TempDir {
    let home = tempfile::tempdir().expect("home");
    let routes = json!({ "fast": "local:fake-small", "balanced": "local:fake-model", "smart": "local:fake-big" });
    std::fs::write(home.path().join("config.json"), config(url, routes)).expect("config");
    home
}

fn home_env(cmd: &mut Command, home: &Path) {
    cmd.env("NASAQ_DATA", home.join("data"))
        .env("NASAQ_NOTIFY", "off")
        .env("NASAQ_SOUND", "off")
        .env("NASAQ_CONFIG", home.join("config.json"))
        .env("NASAQ_HIRAF", home.join("hiraf"))
        .env("NO_COLOR", "1");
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

    /// Waits for a message `want` accepts, answering the builder's approvals on the way.
    fn wait(&mut self, seen: &mut Vec<Value>, want: impl Fn(&Value) -> bool) -> Value {
        let end = Instant::now() + Duration::from_secs(120);
        loop {
            let left = end.saturating_duration_since(Instant::now());
            match self.rx.recv_timeout(left) {
                Ok(m) if want(&m) => return m,
                Ok(m) => {
                    if m["type"] == "build_step" && m["step"]["kind"] == "approval" {
                        let a = json!({ "cmd": "approve_build_step", "run": m["run"], "brick": m["brick"],
                                        "id": m["step"]["id"], "decision": "once" });
                        self.send(a);
                    }
                    seen.push(m);
                }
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

    /// Collects the messages until run `run` waits or ends.
    fn settle(&mut self, run: &str) -> Vec<Value> {
        let mut seen = Vec::new();
        let m = self.wait(&mut seen, |m| {
            m["type"] == "run"
                && m["run"]["id"] == run
                && matches!(m["change"].as_str(), Some("waiting" | "finished" | "stopped"))
        });
        seen.push(m);
        seen
    }

    /// Starts brick `brick` and collects its messages until the run waits or ends.
    fn build(&mut self, req: &str, brick: &str) -> (String, Vec<Value>) {
        let ok = self.ask(req, json!({ "cmd": "run_start", "brick": brick }));
        assert_eq!(ok["type"], "ok", "{ok:#}");
        let run = ok["run"].as_str().unwrap().to_string();
        let msgs = self.settle(&run);
        (run, msgs)
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn brick(key: &str, title: &str, touches: &[&str], check: &str, gate: &str) -> Value {
    json!({ "key": key, "title": title, "kind": "code", "deliverable": format!("{title} in place"),
        "acceptance": [{ "text": format!("{title} exists"), "check": check }],
        "context": { "files": touches }, "touches": touches, "risk": "low", "human_gate": [gate],
        "estimate": { "ai_turns": 6, "review_min": 5, "human_hours": 0, "confidence": "high" } })
}

fn check(text: &str, file: &str) -> String {
    format!("git grep -q -F \"{text}\" -- {file}")
}

fn plan() -> Value {
    json!({ "title": "Login limits", "vision": "No brute force", "assumptions": ["Per IP"],
        "outcomes": [{ "id": "O1", "text": "Brute force stopped", "metric": "429 after 5 tries" }],
        "pillars": [{ "title": "Login safety", "outcomes": ["O1"], "features": [{ "title": "Rate limits", "priority": "must",
            "value": "Stops brute force", "stories": [{ "title": "Limited login", "statement": "As a user, I want…",
            "acceptance": ["Given 5 tries, when a 6th comes, then 429"], "bricks": [
                brick("b1", "The limiter", &["src/limit.rs"], &check("fn limit", "src/limit.rs"), "review"),
                brick("b2", "The counter", &["src/b2.rs"], &check("fn count", "src/b2.rs"), "none"),
                brick("b3", "The window", &["src/b3.rs", "tests/**"], &check("fn window", "src/b3.rs"), "none"),
                brick("b4", "The reset", &["src/b4.rs"], &check("fn reset", "src/b4.rs"), "none"),
            ] }] }] }] })
}

fn report(summary: &str, path: &str) -> Value {
    json!({ "summary": summary, "changes": [{ "path": path, "why": summary }],
            "acceptance": [{ "item": 1, "how": "the check finds it" }], "checks_run": ["git grep"] })
}

fn pass() -> Value {
    json!({ "verdict": "pass", "acceptance": [{ "item": 1, "verdict": "met", "evidence": "the diff adds it" }],
            "risks": [], "missing_tests": [], "false_fix": { "suspected": false, "why": "" }, "reasons": ["Item 1 is met"] })
}

fn write(path: &str, content: &str) -> Value {
    json!({ "path": path, "content": content })
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(["-c", "user.name=Test", "-c", "user.email=test@localhost", "-c", "core.autocrlf=false"])
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git");
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).to_string()
}

/// Applies the environment until it is ready, skipping the steps that need a person.
fn apply_until_ready(e: &mut Engine, tag: &str) {
    for i in 0..8 {
        let msgs = e.until(&format!("{tag}{i}"), json!({ "cmd": "env_apply", "diagnose": false }), "env_applied");
        let applied = msgs.last().unwrap().clone();
        assert_eq!(applied["type"], "env_applied", "{msgs:#?}");
        if applied["outcome"] == "done" {
            e.wait(&mut Vec::new(), |m| m["type"] == "readiness");
            assert_eq!(applied["ready"], true, "{applied:#}");
            return;
        }
        assert_eq!(applied["outcome"], "needs_input", "{applied:#}");
        for s in applied["steps"].as_array().unwrap().iter().filter(|s| s["state"] == "needs_input") {
            let id = s["id"].as_str().unwrap();
            let r = e.ask(
                &format!("sk{i}{id}"),
                json!({ "cmd": "skip_env_step", "step": id, "reason": "not in this test" }),
            );
            assert_eq!(r["type"], "env_plan", "{r}");
        }
    }
    panic!("apply didn't finish");
}

fn of<'a>(msgs: &'a [Value], kind: &str) -> Vec<&'a Value> {
    msgs.iter().filter(|m| m["type"] == kind).collect()
}

fn states(msgs: &[Value]) -> Vec<String> {
    of(msgs, "brick_state").iter().map(|m| m["to"].as_str().unwrap().to_string()).collect()
}

#[test]
fn bricks_build_verify_on_another_model_rework_and_merge_into_the_run_branch_over_stdio() {
    let weakened = "fn window() {}\n#[test]\nfn holds() {\n    let w = 5;\n}\n";
    let (url, calls) = fake(vec![
        ("mimar_plan", plan()),
        ("difficulty_review", json!({ "reviews": [] })),
        // 1.1.1.1, attempt 1: built, reviewed (pass), waits for a person, who sends it back.
        ("fs_write", write("src/limit.rs", "pub fn limit() {}\n")),
        ("brick_report", report("Added the limiter", "src/limit.rs")),
        ("brick_review", pass()),
        // Attempt 2, with the note: reworked, reviewed, approved, merged.
        ("fs_read", json!({ "path": "src/limit.rs" })),
        ("fs_write", write("src/limit.rs", "pub fn limit() -> u32 {\n    429\n}\n")),
        ("brick_report", report("The limiter answers 429", "src/limit.rs")),
        ("brick_review", pass()),
        // 1.1.1.2: a write outside the touch set is refused; the brick still passes.
        ("fs_write", write("src/other.rs", "pub fn other() {}\n")),
        ("fs_write", write("src/b2.rs", "pub fn count() {}\n")),
        ("brick_report", report("Added the counter", "src/b2.rs")),
        ("brick_review", pass()),
        // 1.1.1.3: the builder weakens a test to pass: a false fix, caught before any review.
        ("fs_read", json!({ "path": "tests/window.rs" })),
        ("fs_write", write("tests/window.rs", weakened)),
        ("fs_write", write("src/b3.rs", "pub fn window() {}\n")),
        ("brick_report", report("Added the window", "src/b3.rs")),
        // 1.1.1.4, with one model: the review runs on it and a person reviews.
        ("fs_write", write("src/b4.rs", "pub fn reset() {}\n")),
        ("brick_report", report("Added the reset", "src/b4.rs")),
        ("brick_review", pass()),
    ]);
    let home = home(&url);
    let project = tempfile::tempdir().expect("project");
    let root = project.path();
    std::fs::write(root.join("NASAQ.md"), "# rules\n").unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir_all(root.join("tests")).unwrap();
    std::fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
    std::fs::write(
        root.join("tests/window.rs"),
        "#[test]\nfn holds() {\n    assert_eq!(1 + 1, 2);\n    assert_eq!(2 + 2, 4);\n}\n",
    )
    .unwrap();
    let mut e = Engine::start(root, home.path());

    // A ready project: plan (G1 by policy), assignment (G2), environment (G3, applied).
    let msgs = e.until(
        "f1",
        json!({ "cmd": "run_flow", "text": "Add rate limits to the login endpoint",
                "preferences": { "planning_mode": "lamha", "clarification": "skip", "sources_cloud": "never" } }),
        "flow",
    );
    let flow = &msgs.last().unwrap()["flow"];
    assert_eq!(flow["waiting"]["gate"], "G2", "{msgs:#?}");
    let req = flow["request"].as_str().unwrap().to_string();
    let ok = e.ask("g2", json!({ "cmd": "decide_assign_gate", "decision": "approve" }));
    assert_eq!(ok["status"], "approved", "{ok}");
    let msgs = e.until("f2", json!({ "cmd": "run_flow", "request": req, "diagnose": false }), "flow");
    if msgs.last().unwrap()["flow"]["outcome"] != "ready" {
        apply_until_ready(&mut e, "ap");
    }
    let toml = root.join(".nasaq/project.toml");
    let mut settings = std::fs::read_to_string(&toml).unwrap_or_default();
    settings.push_str("\n[run]\nmax_attempts = 1\n\n[verify]\nchecks = [\"git --version\"]\ntimeout_secs = 60\n");
    std::fs::write(&toml, settings).unwrap();
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "the project, planned"]);
    let user_branch = git(root, &["rev-parse", "--abbrev-ref", "HEAD"]).trim().to_string();
    let user_head = git(root, &["rev-parse", "HEAD"]).trim().to_string();

    // Dry run: the start rules hold; nothing is written.
    let pf = e.ask("pf", json!({ "cmd": "run_start", "brick": "1.1.1.1", "dry_run": true }));
    assert_eq!((pf["type"].as_str(), pf["ok"].as_bool()), (Some("run_preflight"), Some(true)), "{pf:#}");
    let builder = pf["builder"]["model"].as_str().unwrap().to_string();
    let reviewer = pf["verifier"]["model"].as_str().unwrap().to_string();
    assert_ne!(builder, reviewer, "{pf:#}");
    assert_eq!(pf["verifier"]["same_model"], false);
    assert_eq!(pf["run_branch"], "nasaq/run-0001");
    assert!(!root.join(".nasaq/runs").exists(), "a dry run writes nothing");

    // 1.1.1.1: built, verified, reviewed on another model, then waits at its review gate.
    let (run1, msgs) = e.build("s1", "1.1.1.1");
    assert_eq!(run1, "RUN-0001");
    assert_eq!(states(&msgs), ["dispatched", "building", "verifying", "in_review"], "{msgs:#?}");
    let commit = msgs.iter().find(|m| m["type"] == "build_step" && m["step"]["kind"] == "commit").expect("checkpoint");
    assert!(commit["step"]["message"].as_str().unwrap().starts_with("nasaq(1.1.1.1): "), "{commit:#}");
    assert!(!of(&msgs, "budget").is_empty());
    assert!(of(&msgs, "check_result").iter().all(|m| m["layer"].is_string()), "layer is a string");
    let selfcheck: Vec<_> = of(&msgs, "check_result").into_iter().filter(|m| m["layer"] == "self").collect();
    assert_eq!(selfcheck.len(), 1);
    let layer1: Vec<&str> = of(&msgs, "check_result")
        .iter()
        .filter(|m| m["layer"] == "1")
        .map(|m| m["check"]["id"].as_str().unwrap())
        .collect();
    for id in ["touch_set", "forbidden_paths", "secret_scan", "false_fix", "acceptance:1", "project:1"] {
        assert!(layer1.contains(&id), "no {id} in {layer1:?}");
    }
    let verdict = of(&msgs, "verdict")[0];
    assert_eq!((verdict["ok"].as_bool(), verdict["next"].as_str()), (Some(true), Some("in_review")), "{verdict:#}");
    assert_eq!(verdict["review"]["model"], reviewer.as_str());
    let gate = of(&msgs, "brick_gate")[0];
    assert_eq!((gate["gate"]["gate"].as_str(), gate["gate"]["status"].as_str()), (Some("review"), Some("awaiting")));
    {
        let c = calls.lock().unwrap();
        let model = |m: &str| m.rsplit(':').next().unwrap().to_string();
        let built: Vec<_> = c.iter().filter(|(t, _)| t == "fs_write" || t == "brick_report").collect();
        assert!(built.iter().all(|(_, m)| *m == model(&builder)), "{c:?}");
        let reviewed: Vec<_> = c.iter().filter(|(t, _)| t == "brick_review").collect();
        assert_eq!(reviewed.len(), 1);
        assert_eq!(reviewed[0].1, model(&reviewer), "the review ran on the other model: {c:?}");
    }
    let q = e.ask("q", json!({ "cmd": "list_review_queue" }));
    assert_eq!(
        (q["items"][0]["brick"].as_str(), q["items"][0]["gate"].as_str()),
        (Some("1.1.1.1"), Some("review")),
        "{q}"
    );
    assert_eq!(
        (q["items"][0]["builder"]["model"].as_str(), q["items"][0]["attempt"].as_u64()),
        (Some(builder.as_str()), Some(1)),
        "{q}"
    );
    assert_eq!(q["items"][0]["verifier"]["model"], reviewer.as_str());
    let br = e.ask("br", json!({ "cmd": "get_brick_run", "brick": "1.1.1.1" }));
    assert_eq!((br["type"].as_str(), br["brick"]["state"].as_str()), (Some("brick_run"), Some("in_review")), "{br:#}");
    assert_eq!(br["report"]["summary"], "Added the limiter");
    assert_eq!(br["contract"]["id"], "1.1.1.1");
    let rp = e.ask("rp", json!({ "cmd": "get_run" }));
    assert_eq!(
        (rp["run"]["status"].as_str(), rp["run"]["waiting"][0]["gate"].as_str()),
        (Some("waiting"), Some("review"))
    );
    let live = std::fs::read_to_string(root.join(".nasaq/local/bricks.yaml")).unwrap();
    assert!(live.contains("in_review"), "{live}");

    // Only a person decides a B-gate.
    let no = e.ask(
        "agent",
        json!({ "cmd": "decide_brick_gate", "brick": "1.1.1.1", "gate": "review", "decision": "approve", "by": "agent:banna" }),
    );
    assert_eq!((no["type"].as_str(), no["code"].as_str()), (Some("error"), Some("not_allowed")), "{no}");

    // Sent back with a note: rework, a second attempt with the note, review again.
    e.send(json!({ "cmd": "decide_brick_gate", "brick": "1.1.1.1", "gate": "review", "decision": "send_back",
                   "comment": "Return 429 from limit()", "req": "sb" }));
    let msgs = e.settle(&run1);
    let gate = msgs.iter().find(|m| m["type"] == "brick_gate" && m["req"] == "sb").expect("decided");
    assert_eq!(gate["gate"]["status"], "sent_back", "{gate:#}");
    assert_eq!(states(&msgs), ["rework", "dispatched", "building", "verifying", "in_review"], "{msgs:#?}");
    assert!(of(&msgs, "build_step").iter().any(|m| m["attempt"] == 2));

    // Approved: merged into the run branch, never into yours.
    e.send(json!({ "cmd": "decide_brick_gate", "brick": "1.1.1.1", "gate": "review", "decision": "approve", "req": "ap1" }));
    let msgs = e.settle(&run1);
    assert_eq!(states(&msgs), ["done"], "{msgs:#?}");
    let end = msgs.last().unwrap();
    assert_eq!((end["change"].as_str(), end["run"]["status"].as_str()), (Some("finished"), Some("done")), "{end:#}");
    let b1 = &end["run"]["bricks"][0];
    assert_eq!(b1["attempt"], 2);
    let merge = b1["merge"].as_str().unwrap();
    assert_eq!(git(root, &["rev-parse", "nasaq/run-0001"]).trim(), merge);
    let msg = git(root, &["log", "-1", "--format=%B", "nasaq/run-0001"]);
    assert!(msg.contains("Nasaq-Brick: 1.1.1.1") && msg.contains("Nasaq-Evidence: .nasaq/evidence/1.1.1.1/"), "{msg}");
    assert!(git(root, &["show", "nasaq/run-0001:src/limit.rs"]).contains("429"));
    assert_eq!(git(root, &["rev-parse", "HEAD"]).trim(), user_head, "your branch didn't move");
    assert_eq!(git(root, &["rev-parse", "--abbrev-ref", "HEAD"]).trim(), user_branch);
    assert!(!root.join("src/limit.rs").exists(), "nothing is written in your working tree");
    let ev = e.ask("ev1", json!({ "cmd": "get_evidence", "brick": "1.1.1.1", "diff": true }));
    let pack = &ev["evidence"];
    assert_eq!(
        (pack["evidence"].as_u64(), pack["outcome"].as_str(), pack["attempt"].as_u64()),
        (Some(1), Some("passed"), Some(2))
    );
    assert_eq!(pack["models"]["verifier"], reviewer.as_str());
    assert!(pack["cost"]["total_usd"].as_f64().unwrap() > 0.0, "{pack:#}");
    assert!(ev["diff"].as_str().unwrap().contains("+    429"));
    assert_eq!(pack["attempts"].as_array().unwrap().len(), 2, "{pack:#}");
    for f in ["evidence.yaml", "diff.patch", "README.md"] {
        assert!(root.join(".nasaq/evidence/1.1.1.1").join(f).is_file(), "{f}");
    }

    // 1.1.1.2: the write outside the touch set is refused by the tool; the brick merges on its own.
    let (run2, msgs) = e.build("s2", "1.1.1.2");
    assert_eq!(run2, "RUN-0002");
    let refused = msgs.iter().find(|m| m["type"] == "build_step" && m["step"]["kind"] == "refused").expect("refused");
    assert!(refused["step"]["reason"].as_str().unwrap().contains("outside the brick's touch set"), "{refused:#}");
    assert_eq!(states(&msgs).last().unwrap(), "done", "{msgs:#?}");
    let files = git(root, &["ls-tree", "-r", "--name-only", "nasaq/run-0002"]);
    assert!(files.contains("src/b2.rs") && !files.contains("src/other.rs"), "{files}");

    // 1.1.1.3: the weakened test is a false fix: rework, and with one attempt allowed, blocked.
    let (_, msgs) = e.build("s3", "1.1.1.3");
    let ff = of(&msgs, "check_result").into_iter().find(|m| m["check"]["id"] == "false_fix").expect("false_fix");
    assert_eq!(ff["check"]["ok"], false, "{ff:#}");
    assert!(ff["check"]["findings"].as_array().unwrap().iter().any(|f| f["rule"] == "assertions_reduced"), "{ff:#}");
    let verdict = of(&msgs, "verdict")[0];
    assert_eq!(verdict["review"]["skipped"], "layer 1 failed", "{verdict:#}");
    assert_eq!(states(&msgs), ["dispatched", "building", "verifying", "rework", "blocked"], "{msgs:#?}");
    assert_eq!(msgs.last().unwrap()["run"]["status"], "blocked");
    assert_eq!(
        calls.lock().unwrap().iter().filter(|(t, _)| t == "brick_review").count(),
        3,
        "no review of a false fix"
    );

    // 1.1.1.4 with one model only: the review still runs, on that model, and a person reviews.
    let one = json!({ "fast": builder, "balanced": builder, "smart": builder });
    std::fs::write(home.path().join("config.json"), config(&url, one)).unwrap();
    let (run4, msgs) = e.build("s4", "1.1.1.4");
    let verdict = of(&msgs, "verdict")[0];
    assert_eq!(
        (verdict["review"]["same_model"].as_bool(), verdict["next"].as_str()),
        (Some(true), Some("in_review")),
        "{verdict:#}"
    );
    let gate = of(&msgs, "brick_gate")[0];
    assert_eq!(
        (gate["gate"]["gate"].as_str(), gate["gate"]["source"].as_str()),
        (Some("review"), Some("same_model")),
        "{gate:#}"
    );
    assert!(gate["gate"]["reason"].as_str().unwrap().contains("person"));
    let br = e.ask("br4", json!({ "cmd": "get_brick_run", "brick": "1.1.1.4", "run": run4 }));
    assert_eq!(br["brick"]["verifier"]["same_model"], true, "{br:#}");
    let c = calls.lock().unwrap().clone();
    assert_eq!(c.last().unwrap(), &("brick_review".to_string(), builder.rsplit(':').next().unwrap().to_string()));
    assert!(!c.iter().any(|(t, _)| t == "unexpected"), "{c:?}");

    // Runs are listed; the events tell the story; the worktrees are gone.
    let runs = e.ask("ls", json!({ "cmd": "list_runs" }));
    assert_eq!(runs["items"].as_array().unwrap().len(), 4, "{runs}");
    let events = e.ask("evs", json!({ "cmd": "events", "limit": 4000 }));
    let kinds: Vec<&str> = events["items"].as_array().unwrap().iter().filter_map(|x| x["kind"].as_str()).collect();
    for k in [
        "run.started",
        "brick.dispatched",
        "brick.checkpoint",
        "brick.verdict",
        "gate.opened",
        "gate.decided",
        "brick.merged",
        "brick.done",
        "brick.blocked",
        "run.finished",
    ] {
        assert!(kinds.contains(&k), "no {k} in {kinds:?}");
    }
    let wt = home.path().join("data/worktrees");
    let left: Vec<_> = std::fs::read_dir(&wt)
        .into_iter()
        .flatten()
        .flatten()
        .flat_map(|d| std::fs::read_dir(d.path()).into_iter().flatten().flatten())
        .collect();
    assert!(left.is_empty(), "worktrees left: {left:?}");
}
