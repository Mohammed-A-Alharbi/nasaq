//! End to end for existing projects (pipeline.md §9) through `nasaq serve --stdio` against a fake
//! OpenAI-compatible model server: reconcile, classification, impact, the request flow with its
//! delta plan and environment diff, the hotfix fast lane, history, and adopting a repository
//! (nothing in it changes before approval). No real model, no keys.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

type Calls = Arc<Mutex<Vec<String>>>;

/// Answers each POST with the first unused answer whose tool (`"name":"<tool>"`) the request
/// offers; GETs (model lists) get an empty list. `calls` records the tools asked for, in order.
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
            let pick = answers.iter().position(|(tool, _)| text.contains(&format!("\"name\":\"{tool}\"")));
            let Some(i) = pick else {
                seen.lock().unwrap().push("unexpected".into());
                let _ = sock
                    .write_all(b"HTTP/1.1 500 Internal Server Error\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
                continue;
            };
            let (tool, args) = answers.remove(i);
            seen.lock().unwrap().push(tool.into());
            let call = json!({ "choices": [{ "index": 0, "delta": { "tool_calls": [{ "index": 0, "id": "c1", "type": "function",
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

    fn wait(&mut self, seen: &mut Vec<Value>, want: impl Fn(&Value) -> bool) -> Value {
        let end = Instant::now() + Duration::from_secs(90);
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

fn hotfix_patch() -> Value {
    json!({ "summary": "Fix the crash on a missing IP header", "rationale": "The smallest fix, under the story it fixes",
        "ops": [{ "op": "add", "parent": "1.1.1", "node": { "type": "brick", "title": "Handle a missing IP header",
            "kind": "code", "deliverable": "No crash without an IP header",
            "acceptance": [{ "text": "A request without the header gets 400", "check": "cargo test" }],
            "touches": ["src/ip.rs"], "risk": "low", "human_gate": "none",
            "estimate": { "ai_turns": 4, "review_min": 5, "human_hours": 0, "confidence": "high" } } }] })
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

/// A hash of every file under `root`, `.git` included: path, size and content.
fn tree_hash(root: &Path) -> (String, usize) {
    fn walk(dir: &Path, root: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        let mut entries: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let p = e.path();
            let t = e.file_type().unwrap();
            if t.is_dir() {
                walk(&p, root, out);
            } else {
                let rel = p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
                out.push((rel, std::fs::read(&p).unwrap_or_default()));
            }
        }
    }
    let mut files = Vec::new();
    walk(root, root, &mut files);
    // FNV-1a over every path and its bytes: enough to tell any change apart in a test.
    let mut h: u64 = 0xcbf29ce484222325;
    for (path, bytes) in &files {
        for b in path.as_bytes().iter().chain(&(bytes.len() as u64).to_le_bytes()).chain(bytes) {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x100000001b3);
        }
    }
    (format!("{h:016x}"), files.len())
}

/// Applies the environment until it is ready, skipping the steps that need a person (this
/// computer has no Hiraf library or connections set up).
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

fn run(dir: &Path, home: &Path, args: &[&str]) -> (bool, String, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_nasaq"));
    cmd.args(args).current_dir(dir);
    home_env(&mut cmd, home);
    let out = cmd.output().expect("run nasaq");
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

#[test]
fn an_existing_project_reconciles_classifies_flows_and_takes_the_hotfix_fast_lane_over_stdio() {
    let (url, calls) = fake(vec![
        ("mimar_plan", plan()),
        ("plan_patch", hotfix_patch()),
        ("difficulty_review", json!({ "reviews": [] })),
        ("difficulty_review", json!({ "reviews": [] })),
    ]);
    let home = home(&url);
    let project = tempfile::tempdir().expect("project");
    let root = project.path();
    std::fs::write(root.join("NASAQ.md"), "# rules\n").unwrap();
    std::fs::write(root.join("Cargo.toml"), "[package]\nname = \"x\"\n").unwrap();
    let mut e = Engine::start(root, home.path());

    // Before any plan: reconcile reads, the rules classify, nothing takes the fast lane.
    let r = e.ask("r0", json!({ "cmd": "reconcile" }));
    assert_eq!((r["type"].as_str(), r["state"]["ready"].as_bool()), (Some("reconcile"), Some(false)), "{r}");
    assert_eq!(r["state"]["git"]["repo"], false);
    let c = e.ask("c0", json!({ "cmd": "classify_task", "text": "Fix the crash on login" }));
    let cl = &c["classification"];
    assert_eq!(
        (cl["type"].as_str(), cl["lane"].as_str(), c["saved"].as_bool()),
        (Some("hotfix"), Some("normal"), Some(false)),
        "{c}"
    );
    assert_eq!(cl["decided_by"], "rules");

    // A first request through the flow: intake → plan (G1 by policy, lamha) → assign (G2 waits).
    let msgs = e.until(
        "f1",
        json!({ "cmd": "run_flow", "text": "Add rate limits to the login endpoint",
                "preferences": { "planning_mode": "lamha", "clarification": "skip", "sources_cloud": "never" } }),
        "flow",
    );
    let f = msgs.last().unwrap();
    assert_eq!(f["type"], "flow", "{msgs:#?}");
    let flow = &f["flow"];
    assert_eq!((flow["outcome"].as_str(), flow["lane"].as_str()), (Some("waiting"), Some("normal")), "{flow:#}");
    let stages: Vec<&str> = flow["steps"].as_array().unwrap().iter().filter_map(|s| s["stage"].as_str()).collect();
    assert_eq!(stages, ["istilam", "plan", "assign"], "{flow:#}");
    assert_eq!(flow["steps"][1]["gate"]["status"], "approved");
    assert_eq!(
        (flow["waiting"]["gate"].as_str(), flow["steps"][2]["gate"]["status"].as_str()),
        (Some("G2"), Some("awaiting"))
    );
    assert!(msgs.iter().filter(|m| m["type"] == "flow_step").count() == 3, "{msgs:#?}");
    let req1 = flow["request"].as_str().unwrap().to_string();
    assert!(root.join(format!(".nasaq/requests/{req1}/state.yaml")).is_file(), "intake reconciled first");
    let ok = e.ask("g2", json!({ "cmd": "decide_assign_gate", "decision": "approve" }));
    assert_eq!(ok["status"], "approved", "{ok}");

    // The same request again: plan and assign are skipped, init plans and applies the environment.
    let msgs = e.until("f2", json!({ "cmd": "run_flow", "request": req1, "diagnose": false }), "flow");
    let flow = &msgs.last().unwrap()["flow"];
    let outcomes: Vec<&str> = flow["steps"].as_array().unwrap().iter().filter_map(|s| s["outcome"].as_str()).collect();
    assert_eq!(&outcomes[..2], ["skipped", "skipped"], "{flow:#}");
    if flow["outcome"] != "ready" {
        apply_until_ready(&mut e, "ap");
    }

    // Now an existing, ready project.
    let r = e.ask("r1", json!({ "cmd": "reconcile" }));
    let st = &r["state"];
    assert_eq!((st["project"].as_str(), st["ready"].as_bool()), (Some("existing"), Some(true)), "{st:#}");
    assert_eq!(st["git"]["repo"], true, "the environment set up Git");
    assert_eq!(st["plan"]["live_rev"], 1);
    let c = e.ask(
        "c1",
        json!({ "cmd": "classify_task", "text": "Fix the crash in login rate limits when the IP header is missing" }),
    );
    let cl = &c["classification"];
    assert_eq!(
        (cl["type"].as_str(), cl["lane"].as_str(), cl["mode"].as_str()),
        (Some("hotfix"), Some("fast"), Some("lamha")),
        "{c}"
    );
    assert!(cl["matches"].as_array().unwrap().iter().any(|m| m["code"] == "1.1.1"), "{cl}");

    // The hotfix fast lane: policy approves G1, G2 and G3; the project is ready again.
    let started = Instant::now();
    let msgs = e.until(
        "f3",
        json!({ "cmd": "run_flow", "text": "Fix the crash in login rate limits when the IP header is missing",
                "preferences": { "clarification": "skip", "sources_cloud": "never" } }),
        "flow",
    );
    let took = started.elapsed();
    let flow = msgs.last().unwrap()["flow"].clone();
    assert_eq!((flow["outcome"].as_str(), flow["lane"].as_str()), (Some("ready"), Some("fast")), "{flow:#}\n{msgs:#?}");
    for (i, g) in [(1, "G1"), (2, "G2"), (3, "G3")] {
        let gate = &flow["steps"][i]["gate"];
        assert_eq!(
            (gate["id"].as_str(), gate["status"].as_str(), gate["auto"].as_bool()),
            (Some(g), Some("approved"), Some(true)),
            "{flow:#}"
        );
    }
    assert!(took < Duration::from_secs(60), "the fast lane took {took:?}");
    assert!(flow["model_ms"].as_u64().unwrap() <= flow["ms"].as_u64().unwrap());
    let req3 = flow["request"].as_str().unwrap().to_string();
    let pg = msgs.iter().find(|m| m["type"] == "plan_gate").expect("plan_gate");
    assert_eq!(pg["delta"]["from"], 1, "{pg:#}");
    assert!(pg["delta"]["fast_lane"]["eligible"].as_bool().unwrap(), "{pg:#}");
    assert_eq!(pg["delta"]["diff"]["added"][0]["code"], "1.1.1.2", "{pg:#}");
    let ag = msgs.iter().find(|m| m["type"] == "assign_gate").expect("assign_gate");
    assert_eq!(ag["delta"]["bricks"]["new"][0], "1.1.1.2", "{ag:#}");
    assert!(ag["delta"]["added_usd"].as_f64().unwrap() > 0.0, "{ag:#}");
    assert!(root.join(format!(".nasaq/requests/{req3}/flow.yaml")).is_file());

    // Impact of the hotfix: the brick it adds is under the story the request named.
    let i = e.ask("i", json!({ "cmd": "get_impact", "request": req3 }));
    assert_eq!((i["type"].as_str(), i["saved"].as_bool()), (Some("impact"), Some(true)), "{i}");
    assert!(i["impact"]["stories"].as_array().unwrap().iter().any(|h| h["code"] == "1.1.1"), "{i:#}");

    // History for the canvas: the timeline, a moment, any two revisions, facets.
    let h = e.ask("h", json!({ "cmd": "timeline" }));
    let kinds: Vec<&str> = h["items"].as_array().unwrap().iter().filter_map(|x| x["kind"].as_str()).collect();
    for k in ["request", "plan", "gate", "assign", "env", "readiness", "flow"] {
        assert!(kinds.contains(&k), "no {k} in {kinds:?}");
    }
    let plans: Vec<u64> = h["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|x| x["kind"] == "plan")
        .filter_map(|x| x["rev"].as_u64())
        .collect();
    assert_eq!(plans, [1, 2]);
    let only = e.ask("hp", json!({ "cmd": "timeline", "kinds": ["gate"], "request": req3 }));
    assert!(only["items"].as_array().unwrap().iter().all(|x| x["kind"] == "gate"), "{only}");
    let at = e.ask("ha", json!({ "cmd": "timeline_at", "at": h["first"] }));
    assert_eq!(at["type"], "timeline_state", "{at}");
    let cmp = e.ask("cmp", json!({ "cmd": "compare_revisions", "kind": "plan", "from": 1, "to": 2 }));
    assert_eq!(
        (cmp["type"].as_str(), cmp["diff"]["added"][0]["code"].as_str()),
        (Some("revision_compare"), Some("1.1.1.2")),
        "{cmp}"
    );
    let fc = e.ask("fc", json!({ "cmd": "plan_facets" }));
    assert_eq!((fc["type"].as_str(), fc["rev"].as_u64()), (Some("plan_facets"), Some(2)), "{fc}");
    assert_eq!(
        (fc["facets"]["wave"]["W1"].as_u64(), fc["facets"]["status"]["draft"].as_u64()),
        (Some(2), Some(2)),
        "{fc:#}"
    );

    let events = e.ask("ev", json!({ "cmd": "events", "limit": 4000 }));
    let kinds: Vec<&str> = events["items"].as_array().unwrap().iter().filter_map(|x| x["kind"].as_str()).collect();
    for k in ["intake.reconciled", "intake.classified", "plan.impact", "flow.started", "flow.stage", "flow.finished"] {
        assert!(kinds.contains(&k), "no {k} in {kinds:?}");
    }
    drop(e);
    let calls = calls.lock().unwrap().clone();
    assert!(!calls.contains(&"change_type".to_string()) && !calls.contains(&"unexpected".to_string()), "{calls:?}");

    // The same in a terminal.
    let (ok, out, err) = run(root, home.path(), &["reconcile"]);
    assert!(ok && out.contains("existing project") && out.contains("rev 2"), "{out}{err}");
    let (ok, out, err) = run(root, home.path(), &["task", "classify", "Fix the crash on login", "--json"]);
    let v: Value = serde_json::from_str(&out).unwrap_or_default();
    assert!(ok && v["type"] == "hotfix" && v["lane"] == "fast", "{out}{err}");
    let (ok, out, err) = run(root, home.path(), &["task", "show", &req3]);
    assert!(ok && out.contains("fast lane"), "{out}{err}");
    let (ok, out, err) = run(root, home.path(), &["impact", &req3]);
    assert!(ok && out.contains("1.1.1"), "{out}{err}");
    let (ok, out, err) = run(root, home.path(), &["history", "--kind", "plan"]);
    assert!(ok && out.lines().count() == 2, "{out}{err}");
    let (ok, out, err) = run(root, home.path(), &["history", "compare", "plan", "1", "2"]);
    assert!(ok && out.contains("1.1.1.2"), "{out}{err}");
    let (ok, out, err) = run(root, home.path(), &["history", "facets"]);
    assert!(ok && out.contains("\"status\""), "{out}{err}");
}

#[test]
fn adopting_a_repository_changes_nothing_before_approval_and_writes_only_nasaqs_files_after() {
    let (url, _) = fake(vec![]);
    let home = home(&url);
    let repo = tempfile::tempdir().expect("repo");
    let root = repo.path();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir_all(root.join("docs")).unwrap();
    std::fs::create_dir_all(root.join(".github/workflows")).unwrap();
    let files: BTreeMap<&str, &str> = BTreeMap::from([
        ("README.md", "# Tiny\n\nA tiny web service.\n"),
        ("AGENTS.md", "# Agents\n\nRun `npm test` before you commit.\n"),
        ("package.json", r#"{ "name": "tiny", "scripts": { "test": "node --test" } }"#),
        ("src/index.js", "console.log('hi');\n"),
        ("docs/guide.md", "# Guide\n"),
        (".env.example", "API_KEY=sk-not-a-real-value\nDATABASE_URL=postgres://x\n"),
        (".github/workflows/ci.yml", "name: ci\non: push\njobs:\n  test:\n    runs-on: ubuntu-latest\n"),
    ]);
    for (p, text) in &files {
        std::fs::write(root.join(p), text).unwrap();
    }
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["add", "."]);
    git(root, &["commit", "-q", "-m", "init"]);
    std::fs::write(root.join("notes.txt"), "the owner's own uncommitted work\n").unwrap();
    let before = tree_hash(root);

    let mut e = Engine::start(root, home.path());
    let r = e.ask("r", json!({ "cmd": "reconcile" }));
    assert_eq!(r["state"]["project"], "unknown", "{r}");
    assert!(r["state"]["issues"][0]["message"].as_str().unwrap().contains("adopt"), "{r}");
    let none = e.ask("g0", json!({ "cmd": "get_adopt_proposal" }));
    assert_eq!((none["type"].as_str(), none["proposal"].is_null()), (Some("adopt_proposal"), true));
    let msgs = e.until("d", json!({ "cmd": "adopt_discover" }), "adopt_proposal");
    let p = msgs.last().unwrap()["proposal"].clone();
    assert_eq!(p["status"], "proposed", "{msgs:#?}");
    let d = &p["discovery"];
    assert_eq!(d["languages"][0]["id"], "javascript", "{d:#}");
    assert!(d["test_commands"].as_array().unwrap().iter().any(|t| t["command"] == "npm test"), "{d:#}");
    assert_eq!(d["instructions"][0]["file"], "AGENTS.md");
    assert_eq!(d["env_names"][0]["names"], json!(["API_KEY", "DATABASE_URL"]));
    assert!(!p.to_string().contains("sk-not-a-real-value"), "only names from .env.example, never values");
    assert_eq!(d["ci"][0]["system"], "github_actions");
    let pillars = p["plan"]["tree"].as_array().unwrap();
    assert!(!pillars.is_empty() && pillars.iter().all(|n| n["rolling_wave"] == true), "{:#}", p["plan"]);
    assert!(p["nasaq_md"].as_str().unwrap().contains("npm test"), "{}", p["nasaq_md"]);

    // Discovery and reconcile changed nothing in the repository, .git included.
    assert_eq!(tree_hash(root), before, "nothing in the repository changes before approval");
    let again = e.ask("g1", json!({ "cmd": "get_adopt_proposal" }));
    assert_eq!(again["proposal"]["tree_hash"], p["tree_hash"]);

    // Policy can't approve an adoption; a person does.
    let no = e.ask("x", json!({ "cmd": "decide_adopt", "decision": "approve", "by": "policy:auto" }));
    assert_eq!(no["code"], "not_allowed", "{no}");
    assert_eq!(tree_hash(root), before);
    let msgs = e.until("a", json!({ "cmd": "decide_adopt", "decision": "approve", "comment": "Go" }), "adopted");
    let a = msgs.last().unwrap();
    assert_eq!(a["type"], "adopted", "{msgs:#?}");
    assert_eq!((a["plan_rev"].as_u64(), a["gate"]["status"].as_str()), (Some(1), Some("approved")), "{a:#}");
    assert!(a["env"]["plan"].as_u64().is_some(), "the environment is planned: {a:#}");
    assert!(a["baseline"].as_str().is_some_and(|h| h.len() >= 7), "{a:#}");
    for w in ["NASAQ.md", ".nasaq/project.toml", ".nasaq/adopt/discovery.yaml"] {
        assert!(root.join(w).is_file(), "{w}");
    }
    for (p, text) in &files {
        assert_eq!(std::fs::read_to_string(root.join(p)).unwrap(), *text, "{p} is the repository's own");
    }
    let status = git(root, &["status", "--porcelain", "--untracked-files=all"]);
    assert!(status.lines().all(|l| l.ends_with("notes.txt") || l.contains(".nasaq/env/")), "{status}");
    assert!(status.contains("notes.txt"), "the owner's own change is never committed: {status}");
    let shown = git(root, &["show", "--name-only", "--format=%s", "HEAD"]);
    assert!(shown.starts_with("chore(nasaq): adopt") && !shown.contains("notes.txt"), "{shown}");

    // Adopted: the project is existing now, with an approved empty plan.
    let r = e.ask("r2", json!({ "cmd": "reconcile" }));
    assert_eq!(r["state"]["project"], "existing", "{r}");
    let again = e.ask("d2", json!({ "cmd": "adopt_discover" }));
    assert_eq!(again["type"], "error", "a NASAQ project isn't adopted twice: {again}");
    drop(e);

    // In a terminal: another repository, discovered and cancelled.
    let other = tempfile::tempdir().expect("other");
    std::fs::write(other.path().join("pyproject.toml"), "[project]\nname = \"p\"\n").unwrap();
    std::fs::write(other.path().join("main.py"), "print('hi')\n").unwrap();
    let before = tree_hash(other.path());
    let (ok, out, err) = run(other.path(), home.path(), &["adopt"]);
    assert!(ok && out.contains("Adoption proposal") && out.contains("python"), "{out}{err}");
    assert_eq!(tree_hash(other.path()), before);
    let (ok, out, err) = run(other.path(), home.path(), &["adopt", "cancel"]);
    assert!(ok && out.contains("cancelled"), "{out}{err}");
    assert_eq!(tree_hash(other.path()), before);
}
