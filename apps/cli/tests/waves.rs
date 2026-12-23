//! End to end for the coordinator (execution.md §12 M9; ADR 0025) through `nasaq serve --stdio`
//! against a fake OpenAI-compatible model server that answers several builders at once: a plan of
//! seven bricks in waves with two builders in parallel, touch-set overlap forcing two bricks apart,
//! a merge conflict resolved by rebasing, a provider failure moved to another model, the budget's
//! 80 % pause and resume, the engine killed mid-run and resumed from the journal without redoing
//! finished bricks or merging twice, and a brick sent back to the planner. Then a scale run: 18
//! bricks, sequential against parallel. And M11: a run that waits for the next UTC day when the
//! day's review minutes are used and is resumed by the engine service then, with its notices. No
//! real model, no keys, no OS notification (`NASAQ_NOTIFY=off`).

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// A scripted answer: for brick `brick` (`None`: a request about no brick), the tool to call.
type Answer = (Option<String>, &'static str, Value);

/// A builder that needs no script: its next step comes from the request (how many tools it has
/// called so far in this attempt), so an attempt cut off by a crash simply starts again.
#[derive(Clone)]
struct Smart {
    read: bool,
    path: String,
    content: String,
    /// The content after a merge conflict (the rework input names it).
    resolved: Option<String>,
    review: Value,
}

#[derive(Default)]
struct Script {
    answers: Mutex<Vec<Answer>>,
    smart: HashMap<String, Smart>,
    /// `(brick, model)`: that brick's builder requests to that model fail with HTTP 404.
    down: HashSet<(String, String)>,
    /// `(brick, tool, model)` of each request, in order.
    calls: Mutex<Vec<(Option<String>, String, String)>>,
    latency: Duration,
}

/// The brick a request is about: the `code:` line of the contract it carries.
fn brick_of(body: &str) -> Option<String> {
    let mut rest = body;
    while let Some(i) = rest.find("code: ") {
        let after = &rest[i + 6..];
        if let Some(end) = after.find("\\n") {
            let code = &after[..end];
            if after[end..].starts_with("\\ntitle: ") && !code.is_empty() && code.len() < 30 {
                return Some(code.to_string());
            }
        }
        rest = &rest[i + 6..];
    }
    None
}

fn respond(mut sock: std::net::TcpStream, script: Arc<Script>) {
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
                    l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse().unwrap_or(0))
                })
                .unwrap_or(0);
            if buf.len() >= i + 4 + len {
                break;
            }
        }
        if n == 0 {
            // The client went before its request was whole (an engine killed mid-request): no
            // request to answer, and not an unexpected one.
            return;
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
        return;
    }
    let text = String::from_utf8_lossy(&buf).to_string();
    let body = text.find("\r\n\r\n").map(|i| text[i + 4..].to_string()).unwrap_or_default();
    let model = serde_json::from_str::<Value>(&body)
        .ok()
        .and_then(|b| b["model"].as_str().map(String::from))
        .unwrap_or_default();
    let brick = brick_of(&body);
    std::thread::sleep(script.latency);
    let offers = |tool: &str| body.contains(&format!("\"name\":\"{tool}\""));
    if let Some(b) = &brick
        && offers("brick_report")
        && script.down.contains(&(b.clone(), model.clone()))
    {
        script.calls.lock().unwrap().push((brick.clone(), "404".into(), model));
        let err = r#"{"error":{"message":"The model does not exist","type":"invalid_request_error","code":"model_not_found"}}"#;
        let head = format!(
            "HTTP/1.1 404 Not Found\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
            err.len()
        );
        let _ = sock.write_all(head.as_bytes());
        let _ = sock.write_all(err.as_bytes());
        return;
    }
    let smart = brick.as_ref().and_then(|b| script.smart.get(b));
    let picked = if let Some(sm) = smart {
        let called = |tool: &str| body.matches(&format!("\"name\":\"{tool}\"")).count().saturating_sub(1);
        let content = match &sm.resolved {
            Some(r) if body.contains("merge conflict") => r.clone(),
            _ => sm.content.clone(),
        };
        Some(if offers("brick_review") {
            (None, "brick_review", sm.review.clone())
        } else if sm.read && called("fs_read") == 0 {
            (None, "fs_read", json!({ "path": sm.path }))
        } else if called("fs_write") == 0 {
            (None, "fs_write", json!({ "path": sm.path, "content": content }))
        } else {
            (None, "brick_report", report(&sm.path))
        })
    } else {
        let mut a = script.answers.lock().unwrap();
        let i = a.iter().position(|(b, tool, _)| *b == brick && offers(tool));
        i.map(|i| a.remove(i))
    };
    let Some((_, tool, args)) = picked else {
        script.calls.lock().unwrap().push((brick, "unexpected".into(), model));
        let _ = sock.write_all(b"HTTP/1.1 400 Bad Request\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
        return;
    };
    script.calls.lock().unwrap().push((brick, tool.into(), model));
    let call = json!({ "choices": [{ "index": 0, "delta": { "tool_calls": [{ "index": 0, "id": "c1", "type": "function",
        "function": { "name": tool, "arguments": args.to_string() } }] } }] });
    let end = json!({ "choices": [{ "index": 0, "delta": {}, "finish_reason": "tool_calls" }],
        "usage": { "prompt_tokens": 500, "completion_tokens": 200 } });
    let out = format!("data: {call}\n\ndata: {end}\n\ndata: [DONE]\n\n");
    let _ = sock.write_all(b"HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n");
    let _ = sock.write_all(out.as_bytes());
}

/// A fake model server answering each connection on its own thread, so builders run in parallel.
fn fake(
    answers: Vec<Answer>,
    smart: Vec<(&str, Smart)>,
    down: &[(&str, &str)],
    latency_ms: u64,
) -> (String, Arc<Script>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let url = format!("http://{}", listener.local_addr().expect("addr"));
    let script = Arc::new(Script {
        answers: Mutex::new(answers),
        smart: smart.into_iter().map(|(b, s)| (b.to_string(), s)).collect(),
        down: down.iter().map(|(b, m)| (b.to_string(), m.to_string())).collect(),
        latency: Duration::from_millis(latency_ms),
        ..Script::default()
    });
    let s = script.clone();
    std::thread::spawn(move || {
        for sock in listener.incoming() {
            let Ok(sock) = sock else { return };
            let s = s.clone();
            std::thread::spawn(move || respond(sock, s));
        }
    });
    (url, script)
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

/// A socket name no service listens on, so runs stay in the test's own engines.
fn socket_name() -> String {
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("nasaq-test-{}-{n}", std::process::id())
}

struct Engine {
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<Value>,
}

impl Engine {
    fn start(project: &Path, home: &Path, socket: &str) -> Self {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_nasaq"));
        cmd.args(["serve", "--stdio", "-C"]).arg(project);
        cmd.env("NASAQ_DATA", home.join("data"))
            .env("NASAQ_NOTIFY", "off")
            .env("NASAQ_SOUND", "off")
            .env("NASAQ_CONFIG", home.join("config.json"))
            .env("NASAQ_HIRAF", home.join("hiraf"))
            .env("NASAQ_SOCKET", socket)
            .env("NO_COLOR", "1");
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

    fn next(&mut self, within: Duration) -> Option<Value> {
        self.rx.recv_timeout(within).ok()
    }

    fn wait(&mut self, seen: &mut Vec<Value>, want: impl Fn(&Value) -> bool) -> Value {
        let end = Instant::now() + Duration::from_secs(180);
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

fn brick(key: &str, title: &str, file: &str, needle: &str, gate: &str, deps: &[&str]) -> Value {
    json!({ "key": key, "title": title, "kind": "code", "deliverable": format!("{title} in place"),
        "acceptance": [{ "text": format!("{title} exists"), "check": format!("git grep -q -F \"{needle}\" -- {file}") }],
        "context": { "files": [file] }, "touches": [file], "risk": "low", "human_gate": [gate], "depends_on": deps,
        "estimate": { "ai_turns": 6, "review_min": 5, "human_hours": 0, "confidence": "high" } })
}

fn plan(bricks: Vec<Value>) -> Value {
    json!({ "title": "Login limits", "vision": "No brute force", "assumptions": ["Per IP"],
        "outcomes": [{ "id": "O1", "text": "Brute force stopped", "metric": "429 after 5 tries" }],
        "pillars": [{ "title": "Login safety", "outcomes": ["O1"], "features": [{ "title": "Rate limits", "priority": "must",
            "value": "Stops brute force", "stories": [{ "title": "Limited login", "statement": "As a user, I want…",
            "acceptance": ["Given 5 tries, when a 6th comes, then 429"], "bricks": bricks }] }] }] })
}

fn report(path: &str) -> Value {
    json!({ "summary": format!("Changed {path}"), "changes": [{ "path": path, "why": "the brick" }],
            "acceptance": [{ "item": 1, "how": "the check finds it" }], "checks_run": ["git grep"] })
}

fn pass() -> Value {
    json!({ "verdict": "pass", "acceptance": [{ "item": 1, "verdict": "met", "evidence": "the diff adds it" }],
            "risks": [], "missing_tests": [], "false_fix": { "suspected": false, "why": "" }, "reasons": ["Item 1 is met"] })
}

fn rework() -> Value {
    json!({ "verdict": "rework", "acceptance": [{ "item": 1, "verdict": "not_met", "evidence": "no timestamp" }],
            "risks": [], "missing_tests": [], "false_fix": { "suspected": false, "why": "" },
            "reasons": ["The audit line has no timestamp"] })
}

/// A brick that writes `file` and passes its review.
fn simple(file: &str, content: &str) -> Smart {
    Smart { read: false, path: file.into(), content: content.into(), resolved: None, review: pass() }
}

/// A project planned (G1), assigned (G2) and with its environment ready (G3), committed.
fn ready_project(e: &mut Engine, root: &Path, extra_toml: &str) {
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
        for i in 0..8 {
            let msgs = e.until(&format!("ap{i}"), json!({ "cmd": "env_apply", "diagnose": false }), "env_applied");
            let applied = msgs.last().unwrap().clone();
            if applied["outcome"] == "done" {
                e.wait(&mut Vec::new(), |m| m["type"] == "readiness");
                break;
            }
            for s in applied["steps"].as_array().unwrap().iter().filter(|s| s["state"] == "needs_input") {
                let id = s["id"].as_str().unwrap();
                e.ask(
                    &format!("sk{i}{id}"),
                    json!({ "cmd": "skip_env_step", "step": id, "reason": "not in this test" }),
                );
            }
        }
    }
    let toml = root.join(".nasaq/project.toml");
    let mut settings = std::fs::read_to_string(&toml).unwrap_or_default();
    settings.push_str(extra_toml);
    std::fs::write(&toml, settings).unwrap();
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "the project, planned"]);
}

fn new_project() -> tempfile::TempDir {
    let project = tempfile::tempdir().expect("project");
    let root = project.path();
    std::fs::write(root.join("NASAQ.md"), "# rules\n").unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
    std::fs::write(root.join("src/a.rs"), "// shared\n").unwrap();
    project
}

fn assign_toml(root: &Path, cap: Option<f64>, parallel: u32) {
    std::fs::create_dir_all(root.join(".nasaq")).unwrap();
    let mut t = format!("[assign]\nmax_parallel_agents = {parallel}\n");
    if let Some(c) = cap {
        t.push_str(&format!("\n[budget]\nai_cost_usd_cap = {c}\n"));
    }
    std::fs::write(root.join(".nasaq/project.toml"), t).unwrap();
}

/// The end-to-end runs here start engines, a service and git in many processes and wait on
/// timeouts; one at a time, so one test's load never starves the other's (they flaked in parallel).
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner())
}

#[test]
fn a_plan_runs_in_waves_with_parallel_builders_conflicts_fallback_budget_and_recovery_over_stdio() {
    let _one = one_at_a_time();
    let answers: Vec<Answer> = vec![
        (
            None,
            "mimar_plan",
            plan(vec![
                brick("b1", "The limiter", "src/a.rs", "fn limit", "review", &[]),
                brick("b2", "The counter", "src/b.rs", "fn count", "none", &[]),
                brick("b3", "The window", "src/a.rs", "fn window", "none", &[]),
                brick("b4", "The store", "src/d.rs", "fn store", "none", &["b2"]),
                brick("b5", "The header", "src/e.rs", "fn header", "none", &[]),
                brick("b6", "The reset", "src/f.rs", "fn reset", "none", &["b4"]),
                brick("b7", "The audit", "src/g.rs", "fn audit", "none", &[]),
            ]),
        ),
        (None, "difficulty_review", json!({ "reviews": [] })),
        // 1.1.1.7 is sent back to the planner, which proposes a revision.
        (
            None,
            "plan_patch",
            json!({ "summary": "Say what the audit line holds", "rationale": "Every review asked for a timestamp",
            "ops": [{ "op": "update", "code": "1.1.1.7", "set": { "deliverable": "An audit line with a timestamp in src/g.rs" } }] }),
        ),
    ];
    let smart = vec![
        // 1.1.1.1 waits for a person; once 1.1.1.3 has merged into the same file its merge
        // conflicts: it rebases, resolves and is reviewed again.
        (
            "1.1.1.1",
            Smart {
                read: true,
                path: "src/a.rs".into(),
                content: "// shared\npub fn limit() {}\n".into(),
                resolved: Some("// shared\npub fn window() {}\npub fn limit() {}\n".into()),
                review: pass(),
            },
        ),
        ("1.1.1.3", Smart { read: true, ..simple("src/a.rs", "// shared\npub fn window() {}\n") }),
        ("1.1.1.2", simple("src/b.rs", "pub fn count() {}\n")),
        ("1.1.1.4", simple("src/d.rs", "pub fn store() {}\n")),
        // 1.1.1.5's builder model is down (HTTP 404): the brick moves to another model.
        ("1.1.1.5", simple("src/e.rs", "pub fn header() {}\n")),
        // 1.1.1.6 is building when the engine dies.
        ("1.1.1.6", simple("src/f.rs", "pub fn reset() {}\n")),
        // 1.1.1.7: every review asks for rework.
        ("1.1.1.7", Smart { review: rework(), ..simple("src/g.rs", "pub fn audit() {}\n") }),
    ];
    let (url, script) = fake(answers, smart, &[("1.1.1.5", "fake-small")], 250);
    let home = home(&url);
    let socket = socket_name();
    let project = new_project();
    let root = project.path();
    assign_toml(root, Some(0.02), 2);
    let mut e = Engine::start(root, home.path(), &socket);
    ready_project(
        &mut e,
        root,
        "\n[run]\nmax_attempts = 2\nsingle_agent = \"off\"\n\n[verify]\nchecks = [\"git --version\"]\ntimeout_secs = 60\n",
    );

    // Dry run: a waves run in two waves or more, two builders; nothing is written.
    let pf = e.ask("pf", json!({ "cmd": "run_start", "plan": true, "dry_run": true }));
    assert_eq!(
        (pf["type"].as_str(), pf["mode"].as_str(), pf["ok"].as_bool()),
        (Some("run_preflight"), Some("waves"), Some(true)),
        "{pf:#}"
    );
    assert!(pf["waves"].as_array().unwrap().len() >= 2, "{pf:#}");
    assert_eq!(pf["bricks"].as_array().unwrap().len(), 7);
    assert_eq!(pf["max_parallel"], 2);
    assert!(pf["coordinator"]["model"].is_null(), "no coordinator model for an S plan: {pf:#}");
    assert!(!root.join(".nasaq/runs").exists());

    let ok = e.ask("go", json!({ "cmd": "run_start", "plan": true }));
    assert_eq!((ok["type"].as_str(), ok["mode"].as_str()), (Some("ok"), Some("waves")), "{ok:#}");
    assert_eq!(ok["host"]["kind"], "engine");
    assert_eq!(ok["host"]["alive"], true);
    let run = ok["run"].as_str().unwrap().to_string();

    // Drive the run as a person would, collecting every message.
    let mut seen: Vec<Value> = Vec::new();
    let (mut killed, mut resumed80, mut approvals) = (false, false, 0);
    let mut b1_waiting = false;
    let mut done: HashSet<String> = HashSet::new();
    let mut done_at_kill: HashSet<String> = HashSet::new();
    let mut after_kill = 0;
    // As a front end does: the newest live_seq seen, to reattach from it, and every seq seen, to
    // drop repeats (a replay can arrive after newer messages).
    let mut last_seq = 0u64;
    let mut seqs: HashSet<u64> = HashSet::new();
    // Commands sent and not answered yet: a command the killed engine never read is lost, so a
    // front end sends it again to the new engine (a repeat is refused, harmlessly).
    let mut unanswered: Vec<Value> = Vec::new();
    let mut sends = 0;
    let mut send = |e: &mut Engine, unanswered: &mut Vec<Value>, mut cmd: Value| {
        sends += 1;
        cmd["req"] = json!(format!("c{sends}"));
        unanswered.push(cmd.clone());
        e.send(cmd);
    };
    let end = Instant::now() + Duration::from_secs(300);
    let finished = loop {
        assert!(Instant::now() < end, "the run didn't finish; saw {seen:#?}");
        let Some(m) = e.next(Duration::from_secs(60)) else { panic!("no message for a minute; saw {seen:#?}") };
        if m["run"] == run.as_str()
            && let Some(n) = m["live_seq"].as_u64()
        {
            if !seqs.insert(n) {
                continue;
            }
            last_seq = last_seq.max(n);
        }
        if let Some(req) = m["req"].as_str() {
            unanswered.retain(|c| c["req"] != req);
        }
        seen.push(m.clone());
        let ty = m["type"].as_str().unwrap_or("");
        if ty == "brick_state" {
            let (b, to) = (m["brick"].as_str().unwrap().to_string(), m["to"].as_str().unwrap());
            if to == "done" {
                done.insert(b.clone());
            }
            if b == "1.1.1.6" && to == "building" && !killed {
                // The engine dies in the middle of a build.
                killed = true;
                done_at_kill = done.clone();
                drop(e);
                after_kill = seen.len();
                e = Engine::start(root, home.path(), &socket);
                // What the old host wrote that the killed engine never passed on.
                e.send(json!({ "cmd": "attach_run", "run": run, "after": last_seq, "req": "reattach" }));
                for c in unanswered.clone() {
                    e.send(c);
                }
                continue;
            }
        }
        if ty == "brick_gate" && m["brick"] == "1.1.1.1" && m["gate"]["status"] == "awaiting" {
            b1_waiting = true;
        }
        // Approve 1.1.1.1 once 1.1.1.3 has merged into the same file (so the merge conflicts).
        if ty == "brick_gate" && m["brick"] == "1.1.1.1" && m["gate"]["status"] == "approved" {
            approvals += 1;
        }
        if b1_waiting && (done.contains("1.1.1.3") || approvals > 0) {
            b1_waiting = false;
            let approve =
                json!({ "cmd": "decide_brick_gate", "brick": "1.1.1.1", "gate": "review", "decision": "approve" });
            send(&mut e, &mut unanswered, approve);
        }
        if ty == "run" && m["change"] == "paused" {
            match m["run"]["pause"]["reason"].as_str() {
                Some("budget_80") => {
                    resumed80 = true;
                    send(&mut e, &mut unanswered, json!({ "cmd": "run_resume" }));
                }
                Some("budget_100") => {
                    let cap = m["run"]["budget"]["cap_usd"].as_f64().unwrap();
                    send(
                        &mut e,
                        &mut unanswered,
                        json!({ "cmd": "decide_run_budget", "option": "raise_cap", "cap_usd": cap * 3.0 }),
                    );
                }
                // Nothing in this script pauses for another reason: say what happened instead of
                // waiting a minute for a message that can't come.
                other => panic!("the run paused unexpectedly ({other:?}): {:#}", m["run"]["pause"]),
            }
        }
        if ty == "run" && m["run"]["id"] == run.as_str() && matches!(m["change"].as_str(), Some("finished" | "stopped"))
        {
            break m;
        }
    };

    let msgs = &seen;
    let of = |kind: &str| msgs.iter().filter(|m| m["type"] == kind).collect::<Vec<_>>();
    let calls = script.calls.lock().unwrap().clone();
    assert!(!calls.iter().any(|(_, t, _)| t == "unexpected"), "{calls:#?}");
    // Waves and two builders at once.
    assert!(!of("run_wave").is_empty());
    let mut inflight: HashSet<String> = HashSet::new();
    let mut most = 0;
    for m in of("brick_state") {
        let b = m["brick"].as_str().unwrap().to_string();
        if matches!(m["to"].as_str(), Some("dispatched" | "building" | "verifying")) {
            inflight.insert(b);
        } else {
            inflight.remove(&b);
        }
        most = most.max(inflight.len());
        assert!(inflight.len() <= 2, "never more than max_parallel: {inflight:?}");
        // Touch sets: 1.1.1.1 and 1.1.1.3 (both src/a.rs) are never in flight together.
        assert!(!(inflight.contains("1.1.1.1") && inflight.contains("1.1.1.3")), "overlapping touch sets ran together");
    }
    assert_eq!(most, 2, "two builders ran in parallel");
    assert!(!of("run_lanes").is_empty());

    // The conflict: rebased and resolved by 1.1.1.1's builder, then merged.
    let steps: Vec<(&str, &str)> =
        of("run_integration").iter().map(|m| (m["brick"].as_str().unwrap(), m["step"].as_str().unwrap())).collect();
    assert!(steps.contains(&("1.1.1.1", "conflict")) && steps.contains(&("1.1.1.1", "rebase")), "{steps:?}");
    let trail: Vec<String> = msgs
        .iter()
        .filter(|m| {
            m["brick"] == "1.1.1.1" && !matches!(m["type"].as_str(), Some("build_step" | "check_result" | "budget"))
        })
        .map(|m| m.to_string())
        .collect();
    assert!(steps.contains(&("1.1.1.1", "merged")), "{steps:?} {trail:#?}");
    let a_rs = git(root, &["show", &format!("nasaq/run-{}:src/a.rs", &run[4..])]);
    assert!(a_rs.contains("fn limit") && a_rs.contains("fn window") && !a_rs.contains("<<<<<<<"), "{a_rs}");
    assert_eq!(approvals, 2, "reviewed again after the rebase");

    // The provider failure moved 1.1.1.5 to another model.
    let trail5: Vec<String> = msgs
        .iter()
        .filter(|m| m["brick"] == "1.1.1.5" && !matches!(m["type"].as_str(), Some("build_step" | "budget")))
        .map(|m| m.to_string())
        .collect();
    let calls5: Vec<_> = calls.iter().filter(|(b, _, _)| b.as_deref() == Some("1.1.1.5")).collect();
    let Some(f5) = of("run_failure").into_iter().find(|m| m["brick"] == "1.1.1.5") else {
        panic!("1.1.1.5 failed once: killed after {after_kill}; {trail5:#?} {calls5:#?}")
    };
    assert_eq!(f5["kind"], "provider", "{f5:#}");
    assert!(matches!(f5["action"].as_str(), Some("fallback" | "escalate")), "{f5:#}");
    assert_ne!(f5["from_model"], f5["to_model"]);
    assert!(f5["unix"].as_u64().is_some());
    assert!(done.contains("1.1.1.5"));

    // The budget: paused at 80 %, resumed.
    let b80 = of("run_budget").into_iter().find(|m| m["threshold"] == "pause_80").expect("an 80 % pause");
    assert_eq!(b80["budget"]["pause_at"], 0.8, "the full budget object: {b80:#}");
    assert!(resumed80);
    assert!(msgs.iter().any(|m| m["type"] == "run" && m["change"] == "resumed"));

    // The engine died: the run was recovered from the journal; nothing done was built again.
    assert!(killed);
    let rec = msgs[after_kill..].iter().find(|m| m["type"] == "run_recovered").expect("recovered");
    assert!(rec["interrupted"].as_array().unwrap().iter().any(|i| i["brick"] == "1.1.1.6"), "{rec:#}");
    assert_eq!(rec["host"]["alive"], true);
    for m in &msgs[after_kill..] {
        if m["type"] == "brick_state" && m["to"] == "dispatched" {
            assert!(!done_at_kill.contains(m["brick"].as_str().unwrap()), "a finished brick was built again: {m:#}");
        }
    }
    let merges = git(
        root,
        &["log", "--merges", "--format=%(trailers:key=Nasaq-Brick,valueonly)", &format!("nasaq/run-{}", &run[4..])],
    );
    let mut count: HashMap<String, u32> = HashMap::new();
    for l in merges.lines().map(str::trim).filter(|l| !l.is_empty()) {
        *count.entry(l.to_string()).or_default() += 1;
    }
    assert!(count.values().all(|n| *n == 1), "merged once each: {count:?}");
    let states: Vec<String> = finished["run"]["bricks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| format!("{} {} {}", b["brick"], b["state"], b["reason"]))
        .collect();
    let trail: Vec<String> = msgs
        .iter()
        .filter(|m| m["brick"] == "1.1.1.6")
        .map(|m| format!("{} {} {} {}", m["type"], m["to"], m["step"], m["reason"]))
        .collect();
    assert_eq!(count.len(), 6, "every brick but the sent-back one: {count:?} {states:#?} {trail:#?} {calls:#?}");

    // 1.1.1.7: blocked, sent back to the planner: an open proposal a person approves at G1.
    let sb = of("run_send_back").into_iter().next().expect("sent back");
    assert_eq!((sb["brick"].as_str(), sb["gate"].as_str()), (Some("1.1.1.7"), Some("G1")), "{sb:#}");
    let proposal = sb["proposal"].as_str().expect("a proposal").to_string();
    assert!(sb["plan_rev"].as_u64().is_some());
    let props = e.ask("props", json!({ "cmd": "list_plan_proposals", "status": "open" }));
    assert!(props["items"].as_array().unwrap().iter().any(|p| p["id"] == proposal.as_str()), "{props:#}");

    let fin = &finished["run"];
    assert_eq!(fin["status"], "blocked", "one brick sent back: {fin:#}");
    assert_eq!(fin["mode"], "waves");
    assert!(fin["journal"]["recoveries"].as_u64().unwrap() >= 1);
    assert!(fin["coordinator"]["reason"].as_str().unwrap().contains("S-size"));
    // A30: the planner's send-back call is metered against the run.
    let planner = &fin["planner"];
    assert_eq!(planner["calls"], 1, "{planner:#}");
    let planner_usd = planner["cost_usd"].as_f64().unwrap();
    assert!(planner_usd > 0.0 && sb["cost_usd"].as_f64() == Some(planner_usd), "{planner:#} {sb:#}");
    let parts: f64 =
        fin["bricks"].as_array().unwrap().iter().map(|b| b["used"]["cost_usd"].as_f64().unwrap()).sum::<f64>()
            + fin["coordinator"]["cost_usd"].as_f64().unwrap()
            + planner_usd;
    assert!(
        (fin["cost_usd"].as_f64().unwrap() - parts).abs() < 1e-9,
        "the run's cost has the planner's in it: {fin:#}"
    );
    // A blocked run isn't delivered; its report is written.
    assert!(fin["delivery"].is_null(), "{fin:#}");
    let rr = e.ask("rr", json!({ "cmd": "get_run_report", "run": run }));
    assert_eq!(rr["metrics"]["totals"]["blocked"], 1, "{rr:#}");
    assert!((rr["metrics"]["totals"]["planner_usd"].as_f64().unwrap() - planner_usd).abs() < 1e-9);

    // Reads: runs, the journal, the graph; attach and detach.
    let runs = e.ask("ls", json!({ "cmd": "list_runs" }));
    assert_eq!(runs["items"][0]["mode"], "waves", "{runs}");
    let j = e.ask("j", json!({ "cmd": "get_run_journal", "run": run, "limit": 5 }));
    assert_eq!((j["type"].as_str(), j["items"][0]["n"].as_u64()), (Some("run_journal"), Some(1)), "{j:#}");
    assert!(j["total"].as_u64().unwrap() > 20);
    let g = e.ask("g", json!({ "cmd": "get_run_graph", "run": run }));
    assert_eq!(g["type"], "run_graph");
    assert_eq!(g["merges"].as_array().unwrap().len(), 6, "{g:#}");
    let at = e.ask("at", json!({ "cmd": "attach_run", "run": run, "after": 0 }));
    assert_eq!(at["type"], "run_attached");
    assert!(
        at["replayed"].as_u64().unwrap() > 10 && at["live_seq"].as_u64().unwrap() >= at["replayed"].as_u64().unwrap()
    );
    let d = e.ask("d", json!({ "cmd": "detach_run" }));
    assert_eq!(d["type"], "ok");
}

/// A host that dies after an attempt recorded a provider failure and before the coordinator
/// decided it: the next host decides it on recovery, so the brick moves to another model and the
/// front end is told (`run_failure`), rather than building again on the model that failed.
#[test]
fn a_failure_the_host_died_before_deciding_is_decided_on_recovery() {
    let _one = one_at_a_time();
    let answers: Vec<Answer> = vec![
        (None, "mimar_plan", plan(vec![brick("b1", "The limiter", "src/a.rs", "fn limit", "approve_before", &[])])),
        (None, "difficulty_review", json!({ "reviews": [] })),
    ];
    let smart = vec![("1.1.1.1", Smart { read: true, ..simple("src/a.rs", "// shared\npub fn limit() {}\n") })];
    let (url, script) = fake(answers, smart, &[], 0);
    let home = home(&url);
    let socket = socket_name();
    let project = new_project();
    let root = project.path();
    assign_toml(root, None, 2);
    let mut e = Engine::start(root, home.path(), &socket);
    let extra = "\n[run]\nsingle_agent = \"off\"\n\n[verify]\nchecks = [\"git --version\"]\ntimeout_secs = 60\n";
    ready_project(&mut e, root, extra);
    let ok = e.ask("go", json!({ "cmd": "run_start", "plan": true }));
    assert_eq!(ok["type"], "ok", "{ok:#}");
    let run = ok["run"].as_str().unwrap().to_string();
    let mut seen = Vec::new();
    e.wait(&mut seen, |m| m["type"] == "brick_gate" && m["brick"] == "1.1.1.1" && m["gate"]["status"] == "awaiting");
    let pid = e.child.id();
    let _ = e.child.kill();
    let _ = e.child.wait();
    drop(e);

    // What the dead host left: attempt 1 ended in a provider failure, recorded and not decided
    // (approved, at autonomy 3, so the attempt runs without a person).
    let path = root.join(format!(".nasaq/runs/{run}/run.yaml"));
    let mut doc: serde_yaml::Value = serde_yaml::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    // A host that dies leaves itself in the run, which is how the next one knows to recover it.
    // Written here, not taken from the run: a host waiting for a person lets go of the run and
    // clears it, sooner or later than `run_start` answers.
    doc["status"] = "running".into();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let host = json!({ "kind": "engine", "pid": pid, "since_unix": now - 10, "alive": false });
    doc["host"] = serde_yaml::to_value(&host).unwrap();
    let bricks = doc["bricks"].as_sequence_mut().unwrap();
    let b = bricks.iter_mut().find(|b| b["brick"].as_str() == Some("1.1.1.1")).unwrap();
    let model = b["builder"]["model"].as_str().unwrap().to_string();
    for g in b["gates"].as_sequence_mut().unwrap() {
        g["status"] = "approved".into();
    }
    b["state"] = "rework".into();
    b["builder"]["autonomy"] = 3.into();
    b["builder"]["mode"] = "auto".into();
    b["attempt"] = 1.into();
    b["max_attempts"] = 3.into();
    b["models_tried"] = serde_yaml::to_value([&model]).unwrap();
    let failure = json!([{ "attempt": 1, "kind": "provider", "model": model, "unix": 1,
                           "error": "provider error (HTTP 404): The model does not exist" }]);
    b["failures"] = serde_yaml::to_value(&failure).unwrap();
    std::fs::write(&path, serde_yaml::to_string(&doc).unwrap()).unwrap();

    let mut e = Engine::start(root, home.path(), &socket);
    e.send(json!({ "cmd": "attach_run", "run": run, "after": 0, "req": "at" }));
    let mut seen = Vec::new();
    let fin = e.wait(&mut seen, |m| m["type"] == "run" && m["change"] == "finished");
    let steps: Vec<String> = seen
        .iter()
        .filter(|m| m["type"] == "build_step" || m["type"] == "check_result")
        .map(|m| m.to_string())
        .collect();
    assert_eq!(fin["run"]["status"], "done", "{steps:#?}");
    let f = seen.iter().find(|m| m["type"] == "run_failure" && m["brick"] == "1.1.1.1");
    let f = f.unwrap_or_else(|| panic!("the failure was decided: {seen:#?}"));
    assert_eq!((f["kind"].as_str(), f["from_model"].as_str()), (Some("provider"), Some(model.as_str())), "{f:#}");
    assert!(matches!(f["action"].as_str(), Some("fallback" | "escalate")), "{f:#}");
    // The fake server sees the model without its provider (`local:`).
    let bare = |b: &str| b.rsplit(':').next().unwrap_or(b).to_string();
    let to = bare(f["to_model"].as_str().unwrap());
    assert_ne!(to, bare(&model), "{f:#}");
    let calls = script.calls.lock().unwrap().clone();
    let built: Vec<&String> = calls
        .iter()
        .filter(|(b, t, _)| b.as_deref() == Some("1.1.1.1") && t == "fs_write")
        .map(|(_, _, m)| m)
        .collect();
    assert!(!built.is_empty() && built.iter().all(|m| **m == to), "built on the model it moved to: {built:?} {f:#}");
}

/// The exit-shaped scale run: 18 independent bricks with the fake model's latency (1 s a call),
/// once with one builder and once with three; prints the speed-up and the cost. It takes minutes
/// and measures wall-clock time, so it runs on request:
/// `cargo test -p nasaq-cli --test waves -- --ignored --nocapture`.
#[test]
#[ignore = "a scale run of several minutes; run with --ignored"]
fn eighteen_bricks_run_faster_in_parallel() {
    let _one = one_at_a_time();
    let run_once = |parallel: u32| -> (f64, f64, usize) {
        let n = 18;
        let bricks: Vec<Value> = (1..=n)
            .map(|i| {
                brick(
                    &format!("b{i}"),
                    &format!("Part {i}"),
                    &format!("src/p{i}.rs"),
                    &format!("fn part{i}"),
                    "none",
                    &[],
                )
            })
            .collect();
        let answers: Vec<Answer> =
            vec![(None, "mimar_plan", plan(bricks)), (None, "difficulty_review", json!({ "reviews": [] }))];
        let codes: Vec<String> = (1..=n).map(|i| format!("1.1.1.{i}")).collect();
        let smart = codes
            .iter()
            .enumerate()
            .map(|(i, c)| {
                (c.as_str(), simple(&format!("src/p{}.rs", i + 1), &format!("pub fn part{}() {{}}\n", i + 1)))
            })
            .collect();
        let (url, script) = fake(answers, smart, &[], 1000);
        let home = home(&url);
        let socket = socket_name();
        let project = new_project();
        let root = project.path();
        assign_toml(root, None, parallel);
        let mut e = Engine::start(root, home.path(), &socket);
        ready_project(
            &mut e,
            root,
            "\n[run]\nsingle_agent = \"off\"\n\n[verify]\nchecks = [\"git --version\"]\ntimeout_secs = 60\n",
        );
        let t = Instant::now();
        let ok = e.ask("go", json!({ "cmd": "run_start", "plan": true, "max_parallel": parallel }));
        assert_eq!(ok["type"], "ok", "{ok:#}");
        let mut seen = Vec::new();
        let fin = e.wait(&mut seen, |m| m["type"] == "run" && m["change"] == "finished");
        let secs = t.elapsed().as_secs_f64();
        assert_eq!(fin["run"]["status"], "done", "{fin:#}");
        assert!(!script.calls.lock().unwrap().iter().any(|(_, t, _)| t == "unexpected"));
        (secs, fin["run"]["cost_usd"].as_f64().unwrap_or(0.0), fin["run"]["bricks"].as_array().unwrap().len())
    };
    let (seq, seq_cost, n) = run_once(1);
    let (par, par_cost, _) = run_once(3);
    println!(
        "scale: {n} bricks · sequential {seq:.1} s · 3 builders {par:.1} s · speed-up {:.2}× · cost ${seq_cost:.4} / ${par_cost:.4}",
        seq / par
    );
    assert!(seq / par > 1.5, "parallel builders are faster: {seq:.1} s against {par:.1} s");
    assert!((seq_cost - par_cost).abs() < 1e-6, "the same work costs the same");
}

/// Single-agent mode (execution.md §8): a small request's bricks are built by one builder in one
/// attempt against their merged contract and verified once, with no coordinator and one lane;
/// every brick it covers is done.
#[test]
fn a_small_request_runs_as_one_builder() {
    let _one = one_at_a_time();
    let unit = Some("1.1.1.1".to_string());
    let answers: Vec<Answer> = vec![
        (
            None,
            "mimar_plan",
            plan(vec![
                brick("b1", "The limiter", "src/a.rs", "fn limit", "none", &[]),
                brick("b2", "The counter", "src/b.rs", "fn count", "none", &["b1"]),
            ]),
        ),
        (None, "difficulty_review", json!({ "reviews": [] })),
        (unit.clone(), "fs_read", json!({ "path": "src/a.rs" })),
        (unit.clone(), "fs_write", json!({ "path": "src/a.rs", "content": "// shared\npub fn limit() {}\n" })),
        (unit.clone(), "fs_write", json!({ "path": "src/b.rs", "content": "pub fn count() {}\n" })),
        (
            unit.clone(),
            "brick_report",
            json!({ "summary": "Changed src/a.rs and src/b.rs",
                    "changes": [{ "path": "src/a.rs", "why": "1.1.1.1" }, { "path": "src/b.rs", "why": "1.1.1.2" }],
                    "acceptance": [{ "item": 1, "how": "the check finds it" }, { "item": 2, "how": "the check finds it" }],
                    "checks_run": ["git grep"] }),
        ),
        (
            unit.clone(),
            "brick_review",
            json!({ "verdict": "pass", "acceptance": [{ "item": 1, "verdict": "met", "evidence": "the diff adds it" },
                        { "item": 2, "verdict": "met", "evidence": "the diff adds it" }],
                    "risks": [], "missing_tests": [], "false_fix": { "suspected": false, "why": "" },
                    "reasons": ["Both items are met"] }),
        ),
    ];
    let (url, script) = fake(answers, vec![], &[], 0);
    let home = home(&url);
    let socket = socket_name();
    let project = new_project();
    let root = project.path();
    assign_toml(root, None, 2);
    let mut e = Engine::start(root, home.path(), &socket);
    ready_project(&mut e, root, "\n[verify]\nchecks = [\"git --version\"]\ntimeout_secs = 60\n");
    let pre = e.ask("pf", json!({ "cmd": "run_start", "plan": true, "dry_run": true }));
    assert_eq!(pre["single_agent"]["covers"], json!(["1.1.1.1", "1.1.1.2"]), "{pre:#}");
    assert_eq!((pre["max_parallel"].as_u64(), pre["waves"].as_array().map(Vec::len)), (Some(1), Some(1)), "{pre:#}");
    let ok = e.ask("go", json!({ "cmd": "run_start", "plan": true }));
    assert_eq!(ok["type"], "ok", "{ok:#}");
    let mut seen = Vec::new();
    let fin = e.wait(&mut seen, |m| m["type"] == "run" && m["change"] == "finished");
    assert_eq!(fin["run"]["status"], "done", "{fin:#}");
    let bricks = fin["run"]["bricks"].as_array().unwrap();
    assert_eq!(bricks.len(), 1, "{fin:#}");
    assert_eq!(bricks[0]["covers"], json!(["1.1.1.1", "1.1.1.2"]));
    let calls = script.calls.lock().unwrap();
    assert!(!calls.iter().any(|(_, t, _)| t == "unexpected"), "{calls:?}");
    assert_eq!(calls.iter().filter(|(_, t, _)| t == "brick_report").count(), 1, "one attempt: {calls:?}");
    let states = std::fs::read_to_string(root.join(".nasaq/runs/bricks.yaml"))
        .or_else(|_| std::fs::read_to_string(root.join(".nasaq/local/bricks.yaml")))
        .unwrap_or_default();
    assert!(states.contains("1.1.1.2") && !states.contains("building"), "both bricks are done: {states}");
    let run_branch = fin["run"]["snapshot"]["branch"].as_str().unwrap().to_string();
    let files = git(root, &["ls-tree", "-r", "--name-only", &run_branch]);
    assert!(files.contains("src/a.rs") && files.contains("src/b.rs"), "{files}");
}

/// Runs across days (ADR 0028): today's review minutes are used, so a run whose bricks wait for a
/// review waits for the next UTC day, says so (`next_day`, a `review_day` notice), and the engine
/// service hosts it again once that day has begun, with nobody restarting it.
#[test]
fn a_run_waits_for_the_next_day_and_the_service_resumes_it() {
    let _one = one_at_a_time();
    let answers: Vec<Answer> = vec![
        (
            None,
            "mimar_plan",
            plan(vec![
                brick("b1", "The limiter", "src/a.rs", "fn limit", "review", &[]),
                brick("b2", "The counter", "src/b.rs", "fn count", "review", &[]),
            ]),
        ),
        (None, "difficulty_review", json!({ "reviews": [] })),
    ];
    let smart = vec![
        ("1.1.1.1", simple("src/a.rs", "// shared\npub fn limit() {}\n")),
        ("1.1.1.2", simple("src/b.rs", "pub fn count() {}\n")),
    ];
    let (url, script) = fake(answers, smart, &[], 50);
    let home = home(&url);
    let socket = socket_name();
    let project = new_project();
    let root = project.path();
    assign_toml(root, None, 2);
    let mut e = Engine::start(root, home.path(), &socket);
    ready_project(
        &mut e,
        root,
        "\n[review]\nminutes_per_day = 10\n\n[run]\nsingle_agent = \"off\"\n\n[verify]\nchecks = [\"git --version\"]\ntimeout_secs = 60\n",
    );
    // Another run's reviews used today's ten minutes.
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let ledger = |decided: u64| {
        format!(
            "reviews: 1\nitems:\n- run: RUN-0099\n  brick: 9.9.9.9\n  gate: review\n  decision: approve\n  by: user:local\n  \
             minutes: 10\n  source: reported\n  estimate_min: 10\n  decided_unix: {decided}\n"
        )
    };
    std::fs::create_dir_all(root.join(".nasaq/local")).unwrap();
    std::fs::write(root.join(".nasaq/local/reviews.yaml"), ledger(now)).unwrap();

    let ok = e.ask("go", json!({ "cmd": "run_start", "plan": true }));
    assert_eq!(ok["type"], "ok", "{ok:#}");
    let run = ok["run"].as_str().unwrap().to_string();
    let mut seen = Vec::new();
    let waiting = e.wait(&mut seen, |m| m["type"] == "run" && m["change"] == "next_day");
    let cycle = &waiting["run"]["cycle"];
    assert_eq!(
        (waiting["run"]["status"].as_str(), cycle["state"].as_str()),
        (Some("waiting"), Some("next_day")),
        "{waiting:#}"
    );
    assert_eq!(waiting["run"]["wait"], "next_day", "not a person's gate");
    let resume = cycle["resume_unix"].as_u64().unwrap();
    assert!(resume > now && resume.is_multiple_of(86_400), "the next 00:00 UTC: {cycle:#}");
    assert_eq!(cycle["held"], json!(["1.1.1.1", "1.1.1.2"]));
    let notice = e.wait(&mut seen, |m| m["type"] == "run_notice");
    assert_eq!((notice["kind"].as_str(), notice["os"].as_str()), (Some("review_day"), Some("off")), "{notice:#}");
    assert!(notice["live_seq"].as_u64().is_some(), "in the live log");
    assert!(!script.calls.lock().unwrap().iter().any(|(b, _, _)| b.is_some()), "no builder started today");

    // The host lets go of the waiting run and saves it a last time after `next_day`: the run is
    // changed only once it has, or that save puts tomorrow back.
    let claim = root.join(".nasaq/local/runs").join(&run).join("host.json");
    let gone = Instant::now() + Duration::from_secs(60);
    while claim.exists() {
        assert!(Instant::now() < gone, "the host let go of the waiting run");
        std::thread::sleep(Duration::from_millis(50));
    }
    // The next day: yesterday's reviews, and the wait is over.
    std::fs::write(root.join(".nasaq/local/reviews.yaml"), ledger(now - 2 * 86_400)).unwrap();
    let path = root.join(format!(".nasaq/runs/{run}/run.yaml"));
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(&format!("resume_unix: {resume}")), "{text}");
    let text = text.replace(&format!("resume_unix: {resume}"), &format!("resume_unix: {}", now - 5));
    std::fs::write(&path, text).unwrap();

    // The engine service, looking every 300 ms instead of every minute.
    let svc_env = |c: &mut Command| {
        c.env("NASAQ_DATA", home.path().join("data"))
            .env("NASAQ_NOTIFY", "off")
            .env("NASAQ_SOUND", "off")
            .env("NASAQ_CONFIG", home.path().join("config.json"))
            .env("NASAQ_HIRAF", home.path().join("hiraf"))
            .env("NASAQ_SOCKET", &socket)
            .env("NO_COLOR", "1");
    };
    let mut add = Command::new(env!("CARGO_BIN_EXE_nasaq"));
    add.args(["project", "add"]).arg(root).arg("--json").stdout(Stdio::null()).stderr(Stdio::null());
    svc_env(&mut add);
    let _ = add.status();
    let attach = e.ask("at", json!({ "cmd": "attach_run", "run": run }));
    assert_eq!(attach["type"], "run_attached", "{attach:#}");
    let mut svc = Command::new(env!("CARGO_BIN_EXE_nasaq"));
    svc.args(["serve", "--socket"]).env("NASAQ_CYCLE_TICK_MS", "300").stdout(Stdio::null()).stderr(Stdio::null());
    svc_env(&mut svc);
    struct Kill(Child);
    impl Drop for Kill {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let _svc = Kill(svc.spawn().expect("start the service"));

    let mut seen = Vec::new();
    let day = e.wait(&mut seen, |m| m["type"] == "run" && m["change"] == "new_day");
    assert_eq!(day["run"]["cycle"]["state"], "active", "{day:#}");
    assert_eq!(day["run"]["host"]["kind"], "service", "the service hosts it: {day:#}");
    let review = e.wait(&mut seen, |m| m["type"] == "run_notice" && m["kind"] == "review");
    assert_eq!(review["os"], "off");
    assert!(review["id"].as_str().is_some_and(|i| i.starts_with(&format!("{run}:review:"))), "{review:#}");
    assert!(review["brick"].as_str().is_some_and(|b| b.starts_with("1.1.1.")), "{review:#}");
    assert!(seen.iter().any(|m| m["type"] == "brick_isolation" && m["isolation"]["tier"] == "host"), "{seen:#?}");
    let events =
        std::fs::read_to_string(root.join(".nasaq/local/runs").join(&run).join("journal.jsonl")).unwrap_or_default();
    assert!(events.contains("\"cycle\""), "the journal has the cycle");
}
