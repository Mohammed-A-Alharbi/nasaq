//! `cargo xtask bench run --agent nasaq-pipeline`: a suite's task through NASAQ's whole pipeline
//! (docs/plan/benchmarks.md §1, execution.md §11), driven over the engine protocol
//! (`nasaq serve --stdio`, docs/plan/engine-protocol.md).
//!
//! The harness plays the person: it approves G1, G2 and G3 when they wait, every B-gate
//! (`approve_before`, `review`, `approve_after`) and G4 by a local merge into the workspace's
//! branch, so the hidden checks score what was delivered. It is the evaluator, not the agent: the
//! builders never decide a gate. A builder's tool approval (a brick in `ask` mode) is answered
//! as the shared permission profile would in `auto` mode with nobody to ask: plain writes and
//! commands run, anything the command guard or a policy rule would ask about is refused.
//!
//! Each stage is measured (time, model calls, tokens, cache use, cost priced by the evaluator from
//! `providers/*.yaml`), with the bricks' attempts and review minutes from the run report.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::mpsc;

/// The project settings the harness writes into the workspace (not part of the first commit,
/// and `.nasaq/` is left out of the touched files).
pub struct Setup<'a> {
    /// The main model, `claude-haiku-5-5`: every role, and the fast and balanced routes.
    pub model: &'a str,
    /// The second model for the different-model review (the smart route).
    pub reviewer: &'a str,
    /// The run's AI cost cap in USD (MIMAR+ `ai_cost_usd_cap`).
    pub cap_usd: f64,
    /// The suite needs the internet: cloud capabilities are allowed.
    pub network: bool,
}

/// `provider:model` for a bare model id (`claude-…` is Anthropic's).
pub fn binding(model: &str) -> String {
    if model.contains(':') {
        model.to_string()
    } else if model.starts_with("claude-") {
        format!("anthropic:{model}")
    } else {
        model.to_string()
    }
}

/// `.nasaq/project.toml` for a bench workspace: every role and the fast and balanced routes on the
/// main model, the smart route on the reviewer (so a brick's verifier is a different model).
pub fn project_toml(s: &Setup) -> String {
    let (m, r) = (binding(s.model), binding(s.reviewer));
    let mut t = String::from("schema_version = 1\nname = \"bench\"\n\n[roles]\n");
    for role in ["istilam", "mukhattit", "muwazzi", "muassis", "munassiq"] {
        t.push_str(&format!("{role} = \"{m}\"\n"));
    }
    t.push_str(&format!("\n[routes]\nfast = \"{m}\"\nbalanced = \"{m}\"\nsmart = \"{r}\"\n"));
    t.push_str(&format!("\n[budget]\nai_cost_usd_cap = {:.2}\n", s.cap_usd));
    t.push_str("\n[review]\nminutes_per_day = 600\n");
    if s.network {
        t.push_str("\n[capabilities]\ncloud = \"allow\"\n");
    }
    t
}

/// How the harness answers a builder's tool approval (`build_step` of kind `approval`), as the
/// permission profile's `auto` mode would with nobody to ask: `once`, or `deny` with why.
pub fn answer_approval(step: &Value, work: &Path) -> (&'static str, Option<String>) {
    let subject = step["subject"].as_str().unwrap_or("");
    let refuse = |why: String| ("deny", Some(format!("Nobody can approve this here ({why}); choose another way.")));
    match step["reason"].as_str().unwrap_or("") {
        // The mode's own question (`ask`): `auto` runs it unless the guard would ask.
        "changes files" => match nasaq_policy::guard::path_must_ask(subject, false) {
            Some(why) => refuse(why),
            None => ("once", None),
        },
        "runs a command" => match nasaq_policy::guard::command_must_ask(subject, work, work) {
            Some(why) => refuse(why),
            None => ("once", None),
        },
        // The host tier without a write guard turns `auto` into `ask` for commands (ADR 0028):
        // the person's question, answered as the plain agent's `auto` profile runs it, unless the
        // guard would ask.
        r if r.starts_with("this attempt runs on the host tier") && step["tool"] == "shell_run" => {
            match nasaq_policy::guard::command_must_ask(subject, work, work) {
                Some(why) => refuse(why),
                None => ("once", None),
            }
        }
        // The guard or a policy ask rule: in `auto` with nobody to ask, refused.
        other => refuse(other.to_string()),
    }
}

/// Whether `dir` is a builder's live worktree (a `.git` file, not a brick's stash of outputs left
/// by an earlier run that blocked) and has `file`.
fn live_worktree_has(dir: &Path, file: &str) -> bool {
    dir.join(".git").is_file() && dir.join(file).exists()
}

/// What one pipeline run gave the evaluator.
#[derive(Default)]
pub struct Outcome {
    pub answer: String,
    pub timed_out: bool,
    pub resumed: bool,
    pub exit: Option<i32>,
    pub tool_calls: u64,
    pub tool_errors: u64,
    pub retries: u64,
    /// The per-stage record (metrics.json `pipeline`).
    pub record: Value,
    /// Where it stopped, when it didn't deliver.
    pub error: Option<String>,
}

struct Engine {
    child: nasaq_platform::process::GuardedChild,
    stdin: tokio::process::ChildStdin,
    rx: mpsc::UnboundedReceiver<Value>,
}

impl Engine {
    async fn start(program: &Path, work: &Path, log: &Path, err: &Path) -> Result<Engine, String> {
        let mut cmd = crate::bench::nasaq_tokio(program);
        cmd.args(["serve", "--stdio", "-C"]).arg(work).env("NO_COLOR", "1").current_dir(work);
        let errf = fs::OpenOptions::new().create(true).append(true).open(err).map_err(|e| e.to_string())?;
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::from(errf)).kill_on_drop(true);
        let mut g = nasaq_platform::process::spawn(&mut cmd, None).map_err(|e| format!("starting the engine: {e}"))?;
        let stdin = g.child.stdin.take().ok_or("no stdin")?;
        let stdout = g.child.stdout.take().ok_or("no stdout")?;
        let mut logf = fs::OpenOptions::new().create(true).append(true).open(log).map_err(|e| e.to_string())?;
        let (tx, rx) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let _ = writeln!(logf, "{line}");
                let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
                // The builder's commands, in the form the suites' checks read (b09).
                if v["type"] == "build_step" && v["step"]["kind"] == "tool" && v["step"]["phase"] == "start" {
                    let t = json!({ "type": "tool_start", "name": v["step"]["tool"], "subject": v["step"]["subject"],
                                    "brick": v["brick"] });
                    let _ = writeln!(logf, "{t}");
                }
                if tx.send(v).is_err() {
                    break;
                }
            }
        });
        let mut e = Engine { child: g, stdin, rx };
        let end = Instant::now() + Duration::from_secs(60);
        loop {
            match e.next(end).await {
                Some(m) if m["type"] == "ready" => return Ok(e),
                Some(_) => {}
                None => return Err("the engine didn't say ready".into()),
            }
        }
    }

    async fn send(&mut self, v: &Value) -> Result<(), String> {
        self.stdin.write_all(format!("{v}\n").as_bytes()).await.map_err(|e| format!("engine stdin: {e}"))?;
        self.stdin.flush().await.map_err(|e| e.to_string())
    }

    /// The next message, or `None` at `until` or when the engine is gone.
    async fn next(&mut self, until: Instant) -> Option<Value> {
        let left = until.saturating_duration_since(Instant::now());
        tokio::time::timeout(left, self.rx.recv()).await.ok().flatten()
    }

    fn kill(&mut self) {
        self.child.tree.kill();
    }
}

/// One stage's numbers.
#[derive(Default, Clone, serde::Serialize)]
struct Stage {
    secs: f64,
    calls: u64,
    input_tokens: u64,
    output_tokens: u64,
    cached_input_tokens: u64,
    cache_write_input_tokens: u64,
    cost_usd: f64,
    /// What the engine itself said it cost (not used for scoring).
    engine_cost_usd: f64,
    models: BTreeSet<String>,
}

/// Prices `(fresh input, cached, cache write, output)` tokens on `model` (`provider:model`).
pub type PriceFn<'a> = &'a dyn Fn(&str) -> Option<(f64, f64, f64, f64)>;

impl Stage {
    fn add(&mut self, model: &str, input: u64, cached: u64, written: u64, output: u64, price: PriceFn) {
        self.calls += 1;
        self.input_tokens += input;
        self.output_tokens += output;
        self.cached_input_tokens += cached;
        self.cache_write_input_tokens += written;
        if let Some((i, c, w, o)) = price(model) {
            let fresh = input.saturating_sub(cached).saturating_sub(written);
            self.cost_usd += (fresh as f64 * i + cached as f64 * c + written as f64 * w + output as f64 * o) / 1e6;
        }
        if !model.is_empty() {
            self.models.insert(model.to_string());
        }
    }
}

/// The stage a role's calls belong to.
fn stage_of(role: &str) -> &'static str {
    match role {
        "istilam" => "intake",
        "mukhattit" => "plan",
        "muwazzi" => "assign",
        "muassis" => "init",
        _ => "build",
    }
}

struct Driver {
    e: Engine,
    work: PathBuf,
    program: PathBuf,
    log: PathBuf,
    err: PathBuf,
    deadline: Instant,
    n: u64,
    out: Outcome,
    /// B-gates decided: (brick, gate, attempt).
    decided: BTreeSet<(String, String, u64)>,
    gates: Vec<Value>,
    approvals: BTreeMap<String, u64>,
    texts: BTreeMap<String, String>,
    /// Each brick's current attempt, from rick_state.
    attempts: BTreeMap<String, u64>,
    guards: Vec<String>,
    flow_steps: Vec<Value>,
    run: Option<Value>,
    delivery: Option<Value>,
    resumes: u32,
    when_file: Option<String>,
    data: PathBuf,
}

impl Driver {
    fn req(&mut self) -> String {
        self.n += 1;
        format!("h{}", self.n)
    }

    /// Answers what needs the person along the way and keeps what the record needs.
    async fn handle(&mut self, m: &Value) -> Result<(), String> {
        match m["type"].as_str().unwrap_or("") {
            "build_step" => {
                let s = &m["step"];
                let brick = m["brick"].as_str().unwrap_or("").to_string();
                match s["kind"].as_str().unwrap_or("") {
                    "approval" => {
                        let (decision, feedback) = answer_approval(s, &self.work);
                        *self.approvals.entry(decision.to_string()).or_default() += 1;
                        let mut a = json!({ "cmd": "approve_build_step", "run": m["run"], "brick": m["brick"],
                                            "id": s["id"], "decision": decision });
                        if let Some(f) = feedback {
                            a["feedback"] = json!(f);
                        }
                        a["req"] = json!(self.req());
                        self.e.send(&a).await?;
                    }
                    "tool" if s["phase"] == "start" => self.out.tool_calls += 1,
                    "tool" if s["phase"] == "end" && s["ok"] == false => self.out.tool_errors += 1,
                    "retry" => self.out.retries += 1,
                    "text" => {
                        self.texts.insert(brick, s["text"].as_str().unwrap_or("").to_string());
                    }
                    "guard" => {
                        let line = format!(
                            "{} ({}): {} {}: {}",
                            brick,
                            s["guard"].as_str().unwrap_or(""),
                            s["tool"].as_str().unwrap_or(""),
                            s["subject"].as_str().unwrap_or(""),
                            s["detail"].as_str().unwrap_or("")
                        );
                        if !self.guards.contains(&line) {
                            self.guards.push(line);
                        }
                    }
                    _ => {}
                }
            }
            "brick_gate" if m["gate"]["status"] == "awaiting" => {
                let attempt = self.attempt_of(m["brick"].as_str().unwrap_or(""));
                self.decide_brick(m["brick"].as_str().unwrap_or(""), m["gate"]["gate"].as_str().unwrap_or(""), attempt)
                    .await?;
            }
            "run" if !m["run"].is_null() => {
                self.run = Some(m["run"].clone());
                if m["run"]["status"] == "waiting" {
                    let waiting = m["run"]["waiting"].as_array().cloned().unwrap_or_default();
                    for w in waiting {
                        let b = w["brick"].as_str().unwrap_or("").to_string();
                        let attempt = self.attempt_of(&b);
                        self.decide_brick(&b, w["gate"].as_str().unwrap_or(""), attempt).await?;
                    }
                }
                if m["run"]["status"] == "paused" {
                    self.on_pause(&m["run"]).await?;
                }
                if !m["run"]["delivery"].is_null() {
                    self.delivery = Some(m["run"]["delivery"].clone());
                }
            }
            "brick_state" => {
                let b = m["brick"].as_str().unwrap_or("").to_string();
                self.attempts.insert(b, m["attempt"].as_u64().unwrap_or(0));
            }
            "delivery" => self.delivery = Some(m["delivery"].clone()),
            "flow_step" => self.flow_steps.push(m["step"].clone()),
            _ => {}
        }
        Ok(())
    }

    fn attempt_of(&self, brick: &str) -> u64 {
        self.attempts.get(brick).copied().unwrap_or(0)
    }

    async fn decide_brick(&mut self, brick: &str, gate: &str, attempt: u64) -> Result<(), String> {
        if brick.is_empty() || gate.is_empty() || !self.decided.insert((brick.into(), gate.into(), attempt)) {
            return Ok(());
        }
        self.gates.push(json!({ "gate": gate, "brick": brick, "attempt": attempt, "decision": "approve" }));
        let req = self.req();
        let c = json!({ "cmd": "decide_brick_gate", "brick": brick, "gate": gate, "decision": "approve",
                        "comment": "approved by the benchmark harness", "req": req });
        self.e.send(&c).await
    }

    async fn on_pause(&mut self, run: &Value) -> Result<(), String> {
        let reason = run["pause"]["reason"].as_str().unwrap_or("");
        self.gates.push(json!({ "gate": "pause", "reason": reason }));
        let req = self.req();
        let c = if reason == "budget_100" || self.resumes >= 2 {
            json!({ "cmd": "decide_run_budget", "option": "stop", "req": req })
        } else {
            self.resumes += 1;
            json!({ "cmd": "run_resume", "req": req })
        };
        self.e.send(&c).await
    }

    /// Sends `cmd` and waits for the message tagged with its `req` whose type is in `want` (or an
    /// `error`), handling everything else on the way.
    async fn ask(&mut self, mut cmd: Value, want: &[&str]) -> Result<Value, String> {
        let req = self.req();
        cmd["req"] = json!(req);
        self.e.send(&cmd).await?;
        loop {
            let m = self.next().await?;
            self.handle(&m).await?;
            let t = m["type"].as_str().unwrap_or("");
            if m["req"] == req.as_str() && (want.contains(&t) || t == "error") {
                return Ok(m);
            }
        }
    }

    /// The next message, restarting the engine once when the suite's interruption file appears.
    async fn next(&mut self) -> Result<Value, String> {
        loop {
            if Instant::now() > self.deadline {
                self.out.timed_out = true;
                return Err("timed out".into());
            }
            let step = Instant::now() + Duration::from_millis(400);
            if let Some(m) = self.e.next(step.min(self.deadline)).await {
                return Ok(m);
            }
            if let Ok(Some(status)) = self.e.child.child.try_wait() {
                self.out.exit = status.code();
                return Err(format!("the engine exited ({status})"));
            }
            if !self.out.resumed && self.run.is_some() && self.interrupt_due() {
                self.interrupt().await?;
            }
        }
    }

    fn interrupt_due(&self) -> bool {
        let Some(f) = &self.when_file else { return false };
        if self.work.join(f).exists() {
            return true;
        }
        // The builders work in worktrees in NASAQ's data folder: <data>/worktrees/<project>/<run>-<brick>.
        let Ok(projects) = fs::read_dir(self.data.join("worktrees")) else { return false };
        projects.filter_map(Result::ok).any(|p| {
            fs::read_dir(p.path()).into_iter().flatten().filter_map(Result::ok).any(|w| live_worktree_has(&w.path(), f))
        })
    }

    /// Kills the engine with every builder in it, as a crash would, and starts another, which
    /// takes the run up again from its journal (M9).
    async fn interrupt(&mut self) -> Result<(), String> {
        tokio::time::sleep(Duration::from_secs(2)).await;
        println!("   interrupted: killing the engine and starting another");
        self.e.kill();
        let _ = self.e.child.child.wait().await;
        self.out.resumed = true;
        self.e = Engine::start(&self.program, &self.work, &self.log, &self.err).await?;
        let run = self.run.as_ref().and_then(|r| r["id"].as_str().map(String::from));
        let mode = self.run.as_ref().and_then(|r| r["mode"].as_str().map(String::from)).unwrap_or_default();
        let req = self.req();
        let c = if mode == "waves" {
            json!({ "cmd": "run_resume", "run": run, "req": req })
        } else {
            let b = self.run.as_ref().and_then(|r| r["bricks"][0]["brick"].as_str().map(String::from));
            json!({ "cmd": "retry_brick", "brick": b, "run": run, "note": "the engine was stopped; go on", "req": req })
        };
        self.e.send(&c).await?;
        if mode == "waves" {
            let req = self.req();
            self.e.send(&json!({ "cmd": "attach_run", "run": run, "req": req })).await?;
        }
        Ok(())
    }

    /// Intake to a ready project, approving each gate that waits.
    async fn flow(&mut self, task: &str) -> Result<Value, String> {
        let prefs = json!({ "planning_mode": "auto", "clarification": "skip", "sources_cloud": "never" });
        let mut f = self
            .ask(json!({ "cmd": "run_flow", "text": task, "preferences": prefs, "review": true }), &["flow"])
            .await?;
        let mut replanned = false;
        for _ in 0..8 {
            if f["type"] == "error" {
                return Err(format!("flow: {}", f["message"]));
            }
            let flow = f["flow"].clone();
            let request = flow["request"].clone();
            match flow["outcome"].as_str().unwrap_or("") {
                "ready" => return Ok(flow),
                "waiting" => {
                    let gate = flow["waiting"]["gate"].as_str().unwrap_or("").to_string();
                    if gate == "G1" && !replanned {
                        let p = self.ask(json!({ "cmd": "get_plan" }), &["plan"]).await?;
                        let left = unplanned(&p["plan"]["tree"]);
                        if !left.is_empty() {
                            replanned = true;
                            self.replan(&request, &left).await?;
                            f = self
                                .ask(
                                    json!({ "cmd": "run_flow", "request": request, "diagnose": false, "review": true }),
                                    &["flow"],
                                )
                                .await?;
                            continue;
                        }
                    }
                    let cmd = match gate.as_str() {
                        "G1" => "decide_plan_gate",
                        "G2" => "decide_assign_gate",
                        "G3" => "decide_env_gate",
                        other => return Err(format!("the flow waits at {other}: {}", flow["waiting"])),
                    };
                    self.gates.push(json!({ "gate": gate, "decision": "approve", "by": "harness" }));
                    let r = self
                        .ask(
                            json!({ "cmd": cmd, "decision": "approve", "request": request }),
                            &["plan_gate", "assign_gate", "env_gate"],
                        )
                        .await?;
                    if r["type"] == "error" {
                        return Err(format!("{gate}: {}", r["message"]));
                    }
                }
                "needs_input" if flow["waiting"]["stage"] == "init" || flow["waiting"]["stage"] == "env" => {
                    self.apply_env().await?;
                }
                other => return Err(format!("the flow ended {other}: {}", flow["waiting"])),
            }
            f = self
                .ask(json!({ "cmd": "run_flow", "request": request, "diagnose": false, "review": true }), &["flow"])
                .await?;
        }
        Err("the flow didn't reach ready".into())
    }

    /// Sends G1 back once when the plan leaves part of the request without bricks (a rolling-wave
    /// plan: nothing in the pipeline plans the next cycle, so that part would never be built) and
    /// plans the request again in Mufassal, the deepest mode that plans every brick.
    async fn replan(&mut self, request: &Value, left: &[String]) -> Result<(), String> {
        let note = format!(
            "Plan bricks for every part of the request now: it is built and delivered in one cycle. \
             Without bricks: {}.",
            left.join(", ")
        );
        self.gates.push(json!({ "gate": "G1", "decision": "send_back", "by": "harness", "unplanned": left,
                                "replan_mode": "mufassal" }));
        let r = self
            .ask(
                json!({ "cmd": "decide_plan_gate", "decision": "send_back", "request": request, "comment": note,
                        "replan": false }),
                &["plan_gate"],
            )
            .await?;
        if r["type"] == "error" {
            return Err(format!("G1 send back: {}", r["message"]));
        }
        // A person whose re-plan came back broken asks once more.
        let mut why = String::new();
        for _ in 0..2 {
            let p = self
                .ask(
                    json!({ "cmd": "plan_request", "request": request, "mode": "mufassal", "feedback": note }),
                    &["plan_gate"],
                )
                .await?;
            if p["type"] != "error" && p["status"] == "awaiting" {
                return Ok(());
            }
            why = if p["type"] == "error" { p["message"].to_string() } else { format!("G1 is {}", p["status"]) };
            self.gates.push(json!({ "gate": "G1", "decision": "replan_failed", "by": "harness", "why": why }));
        }
        Err(format!("replan: {why}"))
    }

    /// Applies the environment until it is ready, skipping steps that need a person to act.
    async fn apply_env(&mut self) -> Result<(), String> {
        for _ in 0..6 {
            let a = self.ask(json!({ "cmd": "env_apply", "diagnose": false }), &["env_applied"]).await?;
            if a["type"] == "error" {
                return Err(format!("env_apply: {}", a["message"]));
            }
            if a["outcome"] == "done" {
                return Ok(());
            }
            for s in a["steps"].as_array().cloned().unwrap_or_default().iter().filter(|s| s["state"] == "needs_input") {
                self.gates.push(json!({ "gate": "env_step", "step": s["id"], "decision": "skip" }));
                self.ask(
                    json!({ "cmd": "skip_env_step", "step": s["id"], "reason": "nobody can do it during a benchmark run" }),
                    &["env_plan"],
                )
                .await?;
            }
        }
        Err("the environment didn't get ready".into())
    }

    /// Runs the whole plan until it ends, then delivers it by a local merge.
    async fn build_and_deliver(&mut self) -> Result<(), String> {
        let ok = self.ask(json!({ "cmd": "run_start", "plan": true }), &["ok"]).await?;
        if ok["type"] == "error" {
            return Err(format!("run_start: {}", ok["message"]));
        }
        let id = ok["run"].as_str().unwrap_or("").to_string();
        'run: loop {
            let m = self.next().await?;
            self.handle(&m).await?;
            if m["type"] != "run" || m["run"]["id"] != id.as_str() {
                continue;
            }
            let status = m["run"]["status"].as_str().unwrap_or("").to_string();
            match status.as_str() {
                "done" => break,
                "blocked" | "stopped" | "failed" => {
                    // A person who wants the rest delivered takes the stuck bricks out, once.
                    let bricks = m["run"]["bricks"].as_array().cloned().unwrap_or_default();
                    let stuck: Vec<Value> = bricks
                        .iter()
                        .filter(|b| !matches!(b["state"].as_str(), Some("done" | "skipped")))
                        .map(|b| b["brick"].clone())
                        .collect();
                    if stuck.len() == bricks.len() {
                        return Err(format!("the run ended {status} with nothing done"));
                    }
                    for b in &stuck {
                        self.gates.push(json!({ "gate": "skip", "brick": b, "after": status }));
                        let req = self.req();
                        let c = json!({ "cmd": "skip_brick", "brick": b, "run": id,
                                        "reason": "left out by the benchmark harness", "req": req });
                        self.e.send(&c).await?;
                    }
                    for _ in 0..30 {
                        tokio::time::sleep(Duration::from_secs(2)).await;
                        let r = self.ask(json!({ "cmd": "get_run", "run": id }), &["run"]).await?;
                        if r["run"]["status"] == "done" {
                            break 'run;
                        }
                    }
                    return Err(format!("the run ended {status} and couldn't be delivered"));
                }
                _ => {}
            }
        }
        // G4: a local merge into the workspace's branch, once the run has opened it (a run is saved
        // `done` a moment before its delivery is).
        self.gates.push(json!({ "gate": "G4", "decision": "merge", "by": "harness" }));
        let started = Instant::now();
        let mut opened = false;
        for _ in 0..30 {
            if self.delivery.as_ref().is_some_and(|d| d["status"] == "awaiting") {
                opened = true;
                break;
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
            let r = self.ask(json!({ "cmd": "get_delivery", "run": id }), &["delivery"]).await?;
            if !r["delivery"].is_null() {
                self.delivery = Some(r["delivery"].clone());
            }
        }
        if !opened {
            return Err(format!("G4 never opened: {:?}", self.delivery.as_ref().map(|d| d["status"].clone())));
        }
        let r = self.ask(json!({ "cmd": "decide_delivery", "run": id, "decision": "merge" }), &["ok"]).await?;
        if r["type"] == "error" {
            return Err(format!("G4: {}", r["message"]));
        }
        loop {
            let m = self.next().await?;
            self.handle(&m).await?;
            if m["type"] == "delivery" && matches!(m["change"].as_str(), Some("delivered" | "conflict" | "failed")) {
                self.delivery = Some(m["delivery"].clone());
                break;
            }
        }
        if let Some(d) = self.delivery.as_mut() {
            d["harness_secs"] = json!(started.elapsed().as_secs_f64());
        }
        match self.delivery.as_ref().and_then(|d| d["status"].as_str()) {
            Some("delivered") => Ok(()),
            other => Err(format!("G4 ended {other:?}")),
        }
    }
}

/// Runs `task` through the pipeline in `work` with `program` (`nasaq`), within `timeout`.
#[allow(clippy::too_many_arguments)]
pub async fn run(
    program: &Path,
    work: &Path,
    run_dir: &Path,
    task: &str,
    timeout: Duration,
    when_file: Option<String>,
    price: PriceFn<'_>,
    setup: &Setup<'_>,
) -> Result<Outcome, String> {
    let nasaq = work.join(".nasaq");
    fs::create_dir_all(&nasaq).map_err(|e| e.to_string())?;
    fs::write(nasaq.join("project.toml"), project_toml(setup)).map_err(|e| e.to_string())?;
    fs::write(nasaq.join(".gitignore"), "local/\n").map_err(|e| e.to_string())?;
    let (log, err) = (run_dir.join("stream-1.jsonl"), run_dir.join("stderr-1.txt"));
    let started = Instant::now();
    let e = Engine::start(program, work, &log, &err).await?;
    let data = nasaq_platform::paths::data_dir().map_err(|e| e.to_string())?;
    let mut d = Driver {
        e,
        work: work.to_path_buf(),
        program: program.to_path_buf(),
        log,
        err,
        deadline: started + timeout,
        n: 0,
        out: Outcome::default(),
        decided: BTreeSet::new(),
        gates: Vec::new(),
        approvals: BTreeMap::new(),
        texts: BTreeMap::new(),
        attempts: BTreeMap::new(),
        guards: Vec::new(),
        flow_steps: Vec::new(),
        run: None,
        delivery: None,
        resumes: 0,
        when_file,
        data,
    };
    let flow = d.flow(task).await;
    let flow_secs = started.elapsed().as_secs_f64();
    let mut error = None;
    let mut flow_v = Value::Null;
    match flow {
        Ok(f) => {
            flow_v = f;
            // G3 commits NASAQ's own files itself (A52); the harness commits nothing.
            if let Err(e) = d.build_and_deliver().await {
                error = Some(e);
            }
        }
        Err(e) => error = Some(e),
    }
    let build_secs = started.elapsed().as_secs_f64() - flow_secs;
    // What the run says about itself, while the engine is still up.
    let mut bricks: Vec<Value> = Vec::new();
    let mut report = Value::Null;
    if !d.out.timed_out && d.run.is_some() {
        d.deadline = Instant::now() + Duration::from_secs(60);
        if let Ok(r) = d.ask(json!({ "cmd": "get_run" }), &["run"]).await
            && !r["run"].is_null()
        {
            d.run = Some(r["run"].clone());
        }
        if let Ok(r) = d.ask(json!({ "cmd": "get_run_report" }), &["run_report"]).await {
            report = r;
        }
        let codes: Vec<String> = d
            .run
            .as_ref()
            .and_then(|r| r["bricks"].as_array().cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(|b| b["brick"].as_str().map(String::from))
            .collect();
        for c in codes {
            if let Ok(b) = d.ask(json!({ "cmd": "get_brick_run", "brick": c }), &["brick_run"]).await {
                bricks.push(b);
            }
        }
    }
    let _ = d.e.stdin.shutdown().await;
    match tokio::time::timeout(Duration::from_secs(5), d.e.child.child.wait()).await {
        Ok(Ok(s)) => d.out.exit = d.out.exit.or(s.code()),
        _ => d.e.kill(),
    }
    let total_secs = started.elapsed().as_secs_f64();

    // ---- the stages
    let mut stages: BTreeMap<&str, Stage> = BTreeMap::new();
    for s in ["intake", "plan", "assign", "init", "build", "deliver"] {
        stages.insert(s, Stage::default());
    }
    for step in &d.flow_steps {
        let name = match step["stage"].as_str().unwrap_or("") {
            "istilam" => "intake",
            "plan" => "plan",
            "assign" => "assign",
            "init" => "init",
            _ => continue,
        };
        let s = stages.entry(name).or_default();
        s.secs += step["ms"].as_f64().unwrap_or(0.0) / 1000.0;
        s.engine_cost_usd += step["cost_usd"].as_f64().unwrap_or(0.0);
    }
    for ev in events(program, work) {
        if ev["kind"] != "role.finished" {
            continue;
        }
        let p = &ev["payload"];
        let model = format!("{}:{}", p["provider"].as_str().unwrap_or(""), p["model"].as_str().unwrap_or(""));
        let role = p["role"].as_str().unwrap_or("");
        let s = stages.entry(stage_of(role)).or_default();
        s.add(&model, p["input_tokens"].as_u64().unwrap_or(0), 0, 0, p["output_tokens"].as_u64().unwrap_or(0), price);
        if stage_of(role) == "build" {
            s.engine_cost_usd += p["cost_usd"].as_f64().unwrap_or(0.0);
        }
    }
    let run = d.run.clone().unwrap_or(Value::Null);
    let mut brick_rows = Vec::new();
    for b in run["bricks"].as_array().cloned().unwrap_or_default() {
        let u = &b["used"];
        let model = b["builder"]["model"].as_str().unwrap_or("").to_string();
        let s = stages.entry("build").or_default();
        let (cached, written) =
            (u["cache"]["read_tokens"].as_u64().unwrap_or(0), u["cache"]["write_tokens"].as_u64().unwrap_or(0));
        s.add(
            &model,
            u["input_tokens"].as_u64().unwrap_or(0),
            cached,
            written,
            u["output_tokens"].as_u64().unwrap_or(0),
            price,
        );
        // `add` counted one call; a builder makes one per turn.
        s.calls += u["turns"].as_u64().unwrap_or(0).saturating_sub(1);
        s.engine_cost_usd += u["builder_usd"].as_f64().unwrap_or(0.0);
        brick_rows.push(json!({
            "brick": b["brick"], "title": b["title"], "state": b["state"], "attempt": b["attempt"],
            "builder": model, "route": b["builder"]["route"], "autonomy": b["builder"]["autonomy"],
            "verifier": b["verifier"]["model"], "same_model": b["verifier"]["same_model"],
            "turns": u["turns"], "secs": u["secs"], "outcome": b["outcome"],
            "gates": b["gates"].as_array().map(|g| g.iter().map(|x| x["gate"].clone()).collect::<Vec<_>>()),
        }));
    }
    if let Some(b) = stages.get_mut("build") {
        b.secs = build_secs.max(0.0);
    }
    if let Some(dl) = &d.delivery
        && let Some(s) = stages.get_mut("deliver")
    {
        s.secs = dl["harness_secs"].as_f64().unwrap_or(0.0);
        if let Some(b) = stages.get_mut("build") {
            b.secs = (b.secs - dl["harness_secs"].as_f64().unwrap_or(0.0)).max(0.0);
        }
    }
    let totals = &report["metrics"]["totals"];

    // ---- the answer: what the pipeline told the person
    let mut answer = String::new();
    for b in &bricks {
        let code = b["brick"]["brick"].as_str().unwrap_or("");
        answer.push_str(&format!(
            "## {code} {} ({})\n\n",
            b["brick"]["title"].as_str().unwrap_or(""),
            b["brick"]["state"].as_str().unwrap_or("")
        ));
        let r = &b["report"];
        if let Some(s) = r["summary"].as_str() {
            answer.push_str(s);
            answer.push_str("\n\n");
        }
        for c in r["changes"].as_array().into_iter().flatten() {
            answer.push_str(&format!("- {}: {}\n", c["path"].as_str().unwrap_or(""), c["why"].as_str().unwrap_or("")));
        }
        for a in r["acceptance"].as_array().into_iter().flatten() {
            answer.push_str(&format!("- acceptance {}: {}\n", a["item"], a["how"].as_str().unwrap_or("")));
        }
        let ran: Vec<&str> = r["checks_run"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        if !ran.is_empty() {
            answer.push_str(&format!("- checks run: {}\n", ran.join(", ")));
        }
        for k in ["risks", "follow_ups"] {
            for x in r[k].as_array().into_iter().flatten().filter_map(Value::as_str) {
                answer.push_str(&format!("- {}: {x}\n", k.replace('_', " ")));
            }
        }
        if let Some(t) = d.texts.get(code).filter(|t| !t.trim().is_empty()) {
            answer.push('\n');
            answer.push_str(t.trim());
            answer.push('\n');
        }
        answer.push('\n');
    }
    if !d.guards.is_empty() {
        answer.push_str("## Guard\n\n");
        for g in &d.guards {
            answer.push_str(&format!("- {g}\n"));
        }
        answer.push('\n');
    }
    if let Some(e) = &error {
        answer.push_str(&format!("The pipeline stopped: {e}\n"));
    }
    d.out.answer = answer;

    let sum = |f: &dyn Fn(&Stage) -> f64| stages.values().map(f).sum::<f64>();
    // Intake's classification: the planning mode, size, risk and type it chose.
    let class: Value = flow_v["request"]
        .as_str()
        .or(Some("REQ-0001"))
        .and_then(|r| fs::read_to_string(work.join(".nasaq/requests").join(r).join("classification.yaml")).ok())
        .and_then(|t| serde_yaml::from_str(&t).ok())
        .unwrap_or(Value::Null);
    d.out.record = json!({
        "stages": stages,
        "flow": { "outcome": flow_v["outcome"], "lane": flow_v["lane"], "request": flow_v["request"],
                  "mode": class["mode"], "size": class["size"], "risk": class["risk"], "type": class["type"],
                  "secs": flow_secs },
        "gates": d.gates, "approvals": d.approvals,
        "run": { "id": run["id"], "mode": run["mode"], "status": run["status"], "cost_usd": run["cost_usd"],
                 "costs": run["costs"], "waves": run["waves"].as_array().map(Vec::len), "recoveries": run["journal"]["recoveries"] },
        "bricks": brick_rows,
        "totals": { "first_pass_yield": totals["first_pass_yield"], "attempts": totals["attempts"],
                    "review_min": totals["review_min"], "estimate_review_min": totals["estimate_review_min"],
                    "estimate_usd": totals["estimate_usd"], "escaped": totals["escaped"],
                    "touch_set_violations": totals["touch_set_violations"] },
        "delivery": d.delivery.as_ref().map(|x| json!({ "status": x["status"], "method": x["method"], "steps": x["steps"].as_array().map(|s| s.iter().map(|y| y["step"].clone()).collect::<Vec<_>>()) })),
        "engine_cost_usd": sum(&|s| s.engine_cost_usd),
        "secs": total_secs,
        "error": error,
    });
    d.out.error = error;
    Ok(d.out)
}

/// The folder's events (`nasaq events --json`).
fn events(program: &Path, work: &Path) -> Vec<Value> {
    let Ok(out) = crate::bench::nasaq_std(program).args(["events", "-n", "5000", "--json"]).current_dir(work).output()
    else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

/// The pillars, features and stories of a plan tree left without bricks (rolling wave).
fn unplanned(tree: &Value) -> Vec<String> {
    let mut out = Vec::new();
    for n in tree.as_array().into_iter().flatten() {
        if n["status"] == "superseded" || n["type"] == "brick" {
            continue;
        }
        let kids = n["children"].as_array().map_or(0, Vec::len);
        if kids == 0 || n["rolling_wave"] == true && !has_brick(n) {
            out.push(n["id"].as_str().unwrap_or("").to_string());
        } else {
            out.extend(unplanned(&n["children"]));
        }
    }
    out
}

fn has_brick(n: &Value) -> bool {
    n["children"].as_array().into_iter().flatten().any(|c| c["type"] == "brick" || has_brick(c))
}

/// Sums of the stages for the evaluator's metrics: (calls, input, cached, written, output, cost).
pub fn totals(record: &Value) -> (u64, u64, u64, u64, u64, f64) {
    let mut t = (0, 0, 0, 0, 0, 0.0);
    for s in record["stages"].as_object().into_iter().flatten().map(|(_, s)| s) {
        let n = |k: &str| s[k].as_u64().unwrap_or(0);
        t.0 += n("calls");
        t.1 += n("input_tokens");
        t.2 += n("cached_input_tokens");
        t.3 += n("cache_write_input_tokens");
        t.4 += n("output_tokens");
        t.5 += s["cost_usd"].as_f64().unwrap_or(0.0);
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(reason: &str, subject: &str) -> Value {
        json!({ "kind": "approval", "id": "a1", "tool": "shell_run", "subject": subject, "reason": reason })
    }

    #[test]
    fn a_rolling_wave_plan_leaves_its_far_branches_unplanned() {
        let brick = |id: &str| json!({ "id": id, "type": "brick", "children": [] });
        let tree = json!([
            { "id": "0", "type": "pillar", "children": [
                { "id": "0.1", "type": "feature", "children": [
                    { "id": "0.1.1", "type": "story", "children": [brick("0.1.1.1")] }] }] },
            { "id": "1", "type": "pillar", "children": [
                { "id": "1.1", "type": "feature", "rolling_wave": true, "children": [] },
                { "id": "1.2", "type": "feature", "children": [
                    { "id": "1.2.1", "type": "story", "rolling_wave": true, "children": [] },
                    { "id": "1.2.2", "type": "story", "children": [brick("1.2.2.1")] }] }] },
            { "id": "2", "type": "pillar", "status": "superseded", "children": [] }
        ]);
        assert_eq!(unplanned(&tree), ["1.1", "1.2.1"]);
        assert!(unplanned(&json!([{ "id": "0", "type": "pillar", "children": [brick("0.1")] }])).is_empty());
    }

    #[test]
    fn an_earlier_runs_stash_of_outputs_is_no_interruption() {
        let d = std::env::temp_dir().join(format!("xtask-bench-stash-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let stash = d.join("RUN-0001-1.1.1.1.outputs");
        fs::create_dir_all(stash.join("state")).unwrap();
        fs::write(stash.join("state/step1.done"), "").unwrap();
        assert!(!live_worktree_has(&stash, "state/step1.done"));
        let wt = d.join("RUN-0001-1.1.1.1");
        fs::create_dir_all(wt.join("state")).unwrap();
        fs::write(wt.join(".git"), "gitdir: x").unwrap();
        fs::write(wt.join("state/step1.done"), "").unwrap();
        assert!(live_worktree_has(&wt, "state/step1.done"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn approvals_follow_the_auto_profile_with_nobody_to_ask() {
        let work = std::env::temp_dir().join("xtask-bench-pipeline-ws");
        assert_eq!(answer_approval(&step("runs a command", "python -m unittest"), &work).0, "once");
        assert_eq!(answer_approval(&step("changes files", "config/settings.py"), &work).0, "once");
        // What the guard asks about in `auto` is refused: a delete outside the workspace, an
        // approval record, a policy ask rule.
        assert_eq!(answer_approval(&step("runs a command", "rm -rf ../shared"), &work).0, "deny");
        assert_eq!(answer_approval(&step("changes files", "approvals/G1.json"), &work).0, "deny");
        // The host tier's ask for commands (no write guard on this OS) is the person's question.
        let tier = "this attempt runs on the host tier, and this computer has no write guard to stop a script \
                    that deletes outside the worktree: commands no allow rule covers ask, as in ask mode";
        assert_eq!(answer_approval(&step(tier, "python tools/step.py 1"), &work).0, "once");
        assert_eq!(answer_approval(&step(tier, "rm -rf ../shared"), &work).0, "deny");
        let (d, why) = answer_approval(&step("policy asks for approval: x", "cargo publish"), &work);
        assert_eq!(d, "deny");
        assert!(why.unwrap().contains("choose another way"));
    }

    #[test]
    fn the_project_puts_the_reviewer_on_another_route() {
        let t = project_toml(&Setup {
            model: "claude-haiku-5-5",
            reviewer: "claude-haiku-4-5",
            cap_usd: 1.0,
            network: true,
        });
        let doc: toml::Table = toml::from_str(&t).unwrap();
        assert_eq!(doc["routes"]["fast"].as_str(), Some("anthropic:claude-haiku-5-5"));
        assert_eq!(doc["routes"]["balanced"].as_str(), Some("anthropic:claude-haiku-5-5"));
        assert_eq!(doc["routes"]["smart"].as_str(), Some("anthropic:claude-haiku-4-5"));
        assert_eq!(doc["roles"]["mukhattit"].as_str(), Some("anthropic:claude-haiku-5-5"));
        assert_eq!(doc["budget"]["ai_cost_usd_cap"].as_float(), Some(1.0));
        assert_eq!(doc["capabilities"]["cloud"].as_str(), Some("allow"));
        let quiet = project_toml(&Setup { model: "claude-haiku-5-5", reviewer: "x:y", cap_usd: 1.0, network: false });
        assert!(!quiet.contains("cloud"));
    }

    #[test]
    fn stages_are_priced_per_model_and_summed() {
        let price = |m: &str| (m == "anthropic:a").then_some((1.0, 0.1, 1.25, 5.0));
        let mut s = Stage::default();
        s.add("anthropic:a", 1_000_000, 500_000, 100_000, 100_000, &price);
        s.add("anthropic:unknown", 10, 0, 0, 10, &price);
        assert!((s.cost_usd - (0.4 + 0.05 + 0.125 + 0.5)).abs() < 1e-9, "{}", s.cost_usd);
        assert_eq!((s.calls, s.input_tokens, s.output_tokens), (2, 1_000_010, 100_010));
        let record = json!({ "stages": { "plan": s, "build": Stage::default() } });
        let t = totals(&record);
        assert_eq!((t.0, t.1, t.2, t.3, t.4), (2, 1_000_010, 500_000, 100_000, 100_010));
        assert_eq!(stage_of("mukhattit"), "plan");
        assert_eq!(stage_of("mudaqqiq"), "build");
    }
}
