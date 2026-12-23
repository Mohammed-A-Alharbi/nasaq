//! End to end for M10 (execution.md §5, §8, §12; ADR 0026) through `nasaq serve --stdio` against a
//! fake OpenAI-compatible model server: a brick at its `approve_after` gate, its review minutes, the
//! run report and metrics, G4 by a local merge after the target moved (records committed, branches
//! pruned), and auto-delivery by a pull request to a local bare remote through a fake `gh`. No real
//! model, no keys, nothing pushed anywhere but a temporary folder.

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
        Self::spawn(cmd)
    }

    fn spawn(mut cmd: Command) -> Self {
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

fn plan(gate: &str, risk: &str) -> Value {
    let mut b = brick("b1", "The limiter", &["src/limit.rs"], &check("fn limit", "src/limit.rs"), gate);
    b["risk"] = json!(risk);
    json!({ "title": "Login limits", "vision": "No brute force", "assumptions": ["Per IP"],
        "outcomes": [{ "id": "O1", "text": "Brute force stopped", "metric": "429 after 5 tries" }],
        "pillars": [{ "title": "Login safety", "outcomes": ["O1"], "features": [{ "title": "Rate limits", "priority": "must",
            "value": "Stops brute force", "stories": [{ "title": "Limited login", "statement": "As a user, I want…",
            "acceptance": ["Given 5 tries, when a 6th comes, then 429"], "bricks": [b] }] }] }] })
}

/// A planned, assigned, ready project with `extra` in `.nasaq/project.toml`, committed.
fn ready(e: &mut Engine, root: &Path, extra: &str) {
    let msgs = e.until(
        "f1",
        json!({ "cmd": "run_flow", "text": "Add rate limits to the login endpoint",
                "preferences": { "planning_mode": "lamha", "clarification": "skip", "sources_cloud": "never" } }),
        "flow",
    );
    let mut flow = msgs.last().unwrap()["flow"].clone();
    let req = flow["request"].as_str().unwrap().to_string();
    if flow["waiting"]["gate"] == "G1" {
        // A plan with a person's gate in it waits at G1.
        e.ask("g1", json!({ "cmd": "decide_plan_gate", "decision": "approve" }));
        let msgs = e.until("f1b", json!({ "cmd": "run_flow", "request": req, "diagnose": false }), "flow");
        flow = msgs.last().unwrap()["flow"].clone();
    }
    assert_eq!(flow["waiting"]["gate"], "G2", "{flow:#}");
    let ok = e.ask("g2", json!({ "cmd": "decide_assign_gate", "decision": "approve" }));
    assert_eq!(ok["status"], "approved", "{ok}");
    let msgs = e.until("f2", json!({ "cmd": "run_flow", "request": req, "diagnose": false }), "flow");
    if msgs.last().unwrap()["flow"]["outcome"] != "ready" {
        apply_until_ready(e, "ap");
    }
    let toml = root.join(".nasaq/project.toml");
    let mut settings = std::fs::read_to_string(&toml).unwrap_or_default();
    settings.push_str("\n[run]\nmax_attempts = 2\n\n[verify]\nchecks = [\"git --version\"]\ntimeout_secs = 60\n");
    settings.push_str(extra);
    std::fs::write(&toml, settings).unwrap();
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "the project, planned"]);
}

fn project() -> tempfile::TempDir {
    let project = tempfile::tempdir().expect("project");
    let root = project.path();
    std::fs::write(root.join("NASAQ.md"), "# rules\n").unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
    project
}

/// Waits for a `delivery` message whose change is one of `ends`.
fn delivered(e: &mut Engine, ends: &[&str]) -> (Value, Vec<Value>) {
    let mut seen = Vec::new();
    let ends: Vec<String> = ends.iter().map(|s| s.to_string()).collect();
    let m = e.wait(&mut seen, |m| m["type"] == "delivery" && ends.iter().any(|x| m["change"] == x.as_str()));
    (m, seen)
}

#[test]
fn approve_after_review_minutes_report_and_a_local_merge_after_the_target_moved() {
    let (url, _calls) = fake(vec![
        ("mimar_plan", plan("approve_after", "low")),
        ("difficulty_review", json!({ "reviews": [] })),
        ("fs_write", write("src/limit.rs", "pub fn limit() -> u32 {\n    429\n}\n")),
        ("brick_report", report("The limiter answers 429", "src/limit.rs")),
        ("brick_review", pass()),
    ]);
    let home = home(&url);
    let project = project();
    let root = project.path();
    let mut e = Engine::start(root, home.path());
    ready(&mut e, root, "\n[review]\nminutes_per_day = 30\n");
    let target = git(root, &["rev-parse", "--abbrev-ref", "HEAD"]).trim().to_string();

    // Built, verified, merged into the run branch, then waits for a person at approve_after.
    let (run, msgs) = e.build("s1", "1.1.1.1");
    assert_eq!(states(&msgs), ["dispatched", "building", "verifying", "in_review"], "{msgs:#?}");
    let gate = of(&msgs, "brick_gate").into_iter().last().expect("gate");
    assert_eq!(
        (gate["gate"]["gate"].as_str(), gate["gate"]["status"].as_str()),
        (Some("approve_after"), Some("awaiting")),
        "{gate:#}"
    );
    assert!(gate["gate"]["opened_unix"].is_u64(), "{gate:#}");
    assert!(git(root, &["show", "nasaq/run-0001:src/limit.rs"]).contains("429"), "merged before the approval");
    let q = e.ask("q", json!({ "cmd": "list_review_queue" }));
    assert_eq!(
        (q["items"][0]["gate"].as_str(), q["items"][0]["fits_today"].as_bool()),
        (Some("approve_after"), Some(true)),
        "{q:#}"
    );
    assert_eq!(
        (q["capacity"]["minutes_per_day"].as_u64(), q["capacity"]["waiting_min"].as_u64()),
        (Some(30), Some(5)),
        "{q:#}"
    );
    let rv = e.ask("rv", json!({ "cmd": "get_review", "brick": "1.1.1.1" }));
    assert_eq!((rv["type"].as_str(), rv["gate"]["gate"].as_str()), (Some("review"), Some("approve_after")), "{rv:#}");
    assert!(rv["diff"].as_str().unwrap().contains("+    429"), "{rv:#}");
    assert!(rv["opened_unix"].is_u64());

    // Only a person approves; cancelling a merged brick isn't possible.
    let no = e.ask(
        "agent",
        json!({ "cmd": "decide_brick_gate", "brick": "1.1.1.1", "gate": "approve_after", "decision": "approve", "by": "agent:banna" }),
    );
    assert_eq!(no["code"], "not_allowed", "{no}");
    let no = e.ask(
        "cx",
        json!({ "cmd": "decide_brick_gate", "brick": "1.1.1.1", "gate": "approve_after", "decision": "cancel" }),
    );
    assert_eq!(no["code"], "conflict", "{no}");

    // Approved with its minutes: done, the run finishes and waits at G4 (no remote: merge only).
    e.send(json!({ "cmd": "decide_brick_gate", "brick": "1.1.1.1", "gate": "approve_after", "decision": "approve",
                   "minutes": 6, "req": "ap" }));
    let msgs = e.settle(&run);
    let decided = msgs.iter().find(|m| m["type"] == "brick_gate" && m["req"] == "ap").expect("decided");
    assert_eq!(decided["review"], json!({ "minutes": 6, "source": "reported", "estimate_min": 5 }), "{decided:#}");
    assert_eq!(states(&msgs), ["done"], "{msgs:#?}");
    let opened = of(&msgs, "delivery");
    assert_eq!(opened.first().map(|m| m["change"].clone()), Some(json!("opened")), "{msgs:#?}");
    let end = msgs.last().unwrap();
    let d = &end["run"]["delivery"];
    assert_eq!(
        (d["status"].as_str(), d["options"][0]["method"].as_str()),
        (Some("awaiting"), Some("merge")),
        "{end:#}"
    );
    assert_eq!(d["options"][1]["available"], false);
    let ledger = std::fs::read_to_string(root.join(".nasaq/local/reviews.yaml")).unwrap();
    assert!(ledger.contains("minutes: 6") && ledger.contains("approve_after"), "{ledger}");

    // The report: first pass, review minutes against the estimate, the history for routing.
    let rr = e.ask("rr", json!({ "cmd": "get_run_report" }));
    let t = &rr["metrics"]["totals"];
    assert_eq!(
        (t["first_pass_yield"].as_f64(), t["review_min"].as_u64(), t["estimate_review_min"].as_u64()),
        (Some(1.0), Some(6), Some(5)),
        "{rr:#}"
    );
    assert!(rr["markdown"].as_str().unwrap().starts_with("# RUN-0001: Login limits"), "{rr:#}");
    let h = std::fs::read_to_string(root.join(".nasaq/local/history.yaml")).unwrap();
    assert!(h.contains("brick: 1.1.1.1") && h.contains("first_pass: true"), "{h}");

    // The target moves meanwhile.
    std::fs::write(root.join("CHANGES.md"), "a change of yours\n").unwrap();
    git(root, &["add", "CHANGES.md"]);
    git(root, &["commit", "-q", "-m", "yours"]);

    // Only a person delivers.
    let no = e.ask("d0", json!({ "cmd": "decide_delivery", "decision": "merge", "by": "agent:munassiq" }));
    assert_eq!(no["code"], "not_allowed", "{no}");
    let no = e.ask("d1", json!({ "cmd": "decide_delivery", "decision": "pr" }));
    assert_eq!(no["code"], "failed", "a pull request needs a GitHub remote: {no}");

    let ok = e.ask("d2", json!({ "cmd": "decide_delivery", "decision": "merge" }));
    assert_eq!(ok["type"], "ok", "{ok}");
    let (m, seen) = delivered(&mut e, &["delivered", "conflict", "failed"]);
    let d = &m["delivery"];
    assert_eq!(d["status"], "delivered", "{m:#} {seen:#?}");
    let steps: Vec<&str> = d["steps"].as_array().unwrap().iter().map(|s| s["step"].as_str().unwrap()).collect();
    assert_eq!(steps, ["sync", "checks", "records", "merge", "prune"], "{d:#}");
    assert_eq!(d["sync"]["moved"], true, "{d:#}");
    assert_eq!(git(root, &["rev-parse", "--abbrev-ref", "HEAD"]).trim(), target);
    let files = git(root, &["ls-tree", "-r", "--name-only", "HEAD"]);
    for f in [
        "src/limit.rs",
        "CHANGES.md",
        ".nasaq/runs/RUN-0001/report.md",
        ".nasaq/runs/RUN-0001/run.yaml",
        ".nasaq/runs/RUN-0001/reviews.yaml",
        ".nasaq/evidence/1.1.1.1/evidence.yaml",
    ] {
        assert!(files.lines().any(|l| l == f), "{f} not in {target}: {files}");
    }
    assert!(std::fs::read_to_string(root.join("src/limit.rs")).unwrap().contains("429"), "the merge is in your folder");
    let msg = git(root, &["log", "-1", "--format=%B", "HEAD"]);
    assert!(msg.contains("Nasaq-Run: RUN-0001") && msg.contains("Approved-By: user:local"), "{msg}");
    let parents = git(root, &["log", "-1", "--format=%P", "HEAD"]);
    assert_eq!(parents.split_whitespace().count(), 2, "a merge commit");
    let branches = git(root, &["branch", "--list", "nasaq/*"]);
    assert!(branches.trim().is_empty(), "pruned: {branches}");
    assert!(d["pruned"]["branches"].as_array().unwrap().len() >= 2, "{d:#}");
    let again = e.ask("d3", json!({ "cmd": "decide_delivery", "decision": "merge" }));
    assert_eq!(again["code"], "conflict", "{again}");
    let gd = e.ask("gd", json!({ "cmd": "get_delivery" }));
    assert_eq!((gd["type"].as_str(), gd["delivery"]["status"].as_str()), (Some("delivery"), Some("delivered")), "{gd}");
    // Nothing is left as a change: the run's live state is in .nasaq/local/ (regression: run.yaml was
    // left modified after a local merge).
    assert_eq!(git(root, &["status", "--porcelain"]).trim(), "", "a delivered run leaves the folder clean");
    let rr = e.ask("rr2", json!({ "cmd": "get_run" }));
    assert_eq!(rr["run"]["delivery"]["status"], "delivered", "the live run is still read: {rr:#}");
    assert_eq!(git(root, &["status", "--porcelain"]).trim(), "");
    let rs = e.ask("rs", json!({ "cmd": "list_reviews" }));
    assert_eq!(
        (rs["items"][0]["minutes"].as_u64(), rs["capacity"]["reviewed_today_min"].as_u64()),
        (Some(6), Some(6)),
        "{rs:#}"
    );
}

/// A fake `gh`: signed in; `pr create` writes its arguments next to itself and prints a URL.
fn fake_gh(dir: &Path) -> std::path::PathBuf {
    if std::env::consts::OS == "windows" {
        let p = dir.join("gh.cmd");
        std::fs::write(
            &p,
            "@echo off\r\nif \"%1\"==\"auth\" exit /b 0\r\nif \"%1\"==\"pr\" (\r\n  echo %* > \"%~dp0gh-args.txt\"\r\n  echo https://github.com/test/repo/pull/7\r\n  exit /b 0\r\n)\r\nexit /b 1\r\n",
        )
        .unwrap();
        p
    } else {
        let p = dir.join("gh");
        std::fs::write(
            &p,
            "#!/bin/sh\nif [ \"$1\" = auth ]; then exit 0; fi\nif [ \"$1\" = pr ]; then echo \"$@\" > \"$(dirname \"$0\")/gh-args.txt\"; echo https://github.com/test/repo/pull/7; exit 0; fi\nexit 1\n",
        )
        .unwrap();
        let ok = Command::new("chmod").arg("+x").arg(&p).status().unwrap();
        assert!(ok.success());
        p
    }
}

#[test]
fn a_low_risk_run_that_passed_everything_is_delivered_by_a_pull_request_when_auto_delivery_is_on() {
    let (url, _calls) = fake(vec![
        ("mimar_plan", plan("none", "low")),
        ("difficulty_review", json!({ "reviews": [] })),
        ("fs_write", write("src/limit.rs", "pub fn limit() -> u32 {\n    429\n}\n")),
        ("brick_report", report("The limiter answers 429", "src/limit.rs")),
        ("brick_review", pass()),
    ]);
    let home = home(&url);
    let project = project();
    let root = project.path();
    let tools = tempfile::tempdir().unwrap();
    let gh = fake_gh(tools.path());
    let bare = tempfile::tempdir().unwrap();
    let bare_path = bare.path().join("repo.git");
    let out = Command::new("git").args(["init", "-q", "--bare"]).arg(&bare_path).status().unwrap();
    assert!(out.success());

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_nasaq"));
    cmd.args(["serve", "--stdio", "-C"]).arg(root);
    home_env(&mut cmd, home.path());
    cmd.env("NASAQ_GH", &gh);
    let mut e = Engine::spawn(cmd);
    ready(&mut e, root, "\n[delivery]\nauto = true\nmethod = \"pr\"\n");
    let target = git(root, &["rev-parse", "--abbrev-ref", "HEAD"]).trim().to_string();
    // A GitHub remote that is a local bare repository underneath.
    let gh_url = "https://github.com/test/repo.git";
    git(root, &["remote", "add", "origin", gh_url]);
    let bare_url = bare_path.to_string_lossy().replace('\\', "/");
    git(root, &["config", &format!("url.{bare_url}.insteadOf"), gh_url]);
    git(root, &["push", "-q", "origin", &target]);
    let before = git(root, &["rev-parse", "HEAD"]).trim().to_string();

    let ok = e.ask("s1", json!({ "cmd": "run_start", "brick": "1.1.1.1" }));
    assert_eq!(ok["type"], "ok", "{ok:#}");
    let (m, seen) = delivered(&mut e, &["delivered", "conflict", "failed"]);
    let d = &m["delivery"];
    assert_eq!(d["status"], "delivered", "{m:#} {seen:#?}");
    assert_eq!((d["by"].as_str(), d["method"].as_str()), (Some("policy:auto-delivery"), Some("pr")), "{d:#}");
    assert_eq!(d["automatic"], true, "{d:#}");
    let started: Vec<&str> = seen
        .iter()
        .filter(|m| m["type"] == "delivery" && m["change"] == "step_started")
        .map(|m| m["step"]["step"].as_str().unwrap())
        .collect();
    assert_eq!(started, ["sync", "checks", "records", "push", "pr", "prune"], "{seen:#?}");
    assert!(
        seen.iter()
            .filter(|m| m["type"] == "delivery" && m["change"] == "step_started")
            .all(|m| m["delivery"]["status"] == "delivering"),
        "step_started carries the full delivery: {seen:#?}"
    );
    assert_eq!((d["auto"]["enabled"].as_bool(), d["auto"]["eligible"].as_bool()), (Some(true), Some(true)), "{d:#}");
    assert_eq!(d["options"][0]["method"], "pr", "{d:#}");
    assert_eq!(d["hosting"]["gh"], "signed_in");
    assert_eq!(
        (d["pr"]["number"].as_u64(), d["pr"]["url"].as_str()),
        (Some(7), Some("https://github.com/test/repo/pull/7")),
        "{d:#}"
    );
    let steps: Vec<&str> = d["steps"].as_array().unwrap().iter().map(|s| s["step"].as_str().unwrap()).collect();
    assert_eq!(steps, ["sync", "checks", "records", "push", "pr", "prune"], "{d:#}");
    // Pushed to the remote, not merged here; the run branch stays for the pull request.
    let remote = git(&bare_path, &["branch", "--list"]);
    assert!(remote.contains("nasaq/run-0001"), "{remote}");
    let pushed = git(&bare_path, &["ls-tree", "-r", "--name-only", "nasaq/run-0001"]);
    assert!(pushed.contains("src/limit.rs") && pushed.contains(".nasaq/runs/RUN-0001/report.md"), "{pushed}");
    assert_eq!(git(root, &["rev-parse", "HEAD"]).trim(), before, "your branch didn't move");
    assert!(git(root, &["branch", "--list", "nasaq/run-0001"]).contains("nasaq/run-0001"));
    assert!(git(root, &["branch", "--list", "nasaq/run-0001-*"]).trim().is_empty(), "brick branch pruned");
    let args = std::fs::read_to_string(tools.path().join("gh-args.txt")).unwrap();
    assert!(
        args.contains("pr create")
            && args.contains(&format!("--base {target}"))
            && args.contains("--head nasaq/run-0001"),
        "{args}"
    );
    assert!(args.contains("--body-file") && args.contains("report.md"), "{args}");
    assert_eq!(git(root, &["status", "--porcelain"]).trim(), "", "nothing untracked shadows the records");
    let ev = e.ask("ev", json!({ "cmd": "get_evidence", "brick": "1.1.1.1" }));
    assert_eq!(ev["evidence"]["outcome"], "passed", "evidence is still read before the pull: {ev:#}");

    // The pull request is merged on GitHub (here: in a clone of the bare remote), then pulled here.
    // Regression: untracked copies of the records stopped `git pull`.
    let other = tempfile::tempdir().unwrap();
    let clone = other.path().join("c");
    let out = Command::new("git").args(["clone", "-q"]).arg(&bare_path).arg(&clone).status().unwrap();
    assert!(out.success());
    git(&clone, &["checkout", "-q", &target]);
    git(&clone, &["merge", "-q", "--no-ff", "-m", "Merge pull request #7", "origin/nasaq/run-0001"]);
    git(&clone, &["push", "-q", "origin", &target]);
    git(root, &["pull", "-q", "--ff-only", "origin", &target]);
    assert_eq!(git(root, &["status", "--porcelain"]).trim(), "", "clean after the pull");
    assert!(root.join(".nasaq/runs/RUN-0001/report.md").is_file() && root.join("src/limit.rs").is_file());
    let gd = e.ask("gd", json!({ "cmd": "get_delivery" }));
    assert_eq!(gd["delivery"]["status"], "delivered", "{gd:#}");
    assert_eq!(git(root, &["status", "--porcelain"]).trim(), "");
}
