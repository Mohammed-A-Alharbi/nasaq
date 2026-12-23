//! `cargo xtask bench`: the benchmark evaluator (docs/plan/benchmarks.md, ADR 0015).
//!
//! It copies a suite's `repo/` to a temporary folder outside the repository, runs one agent's CLI on
//! it with the shared permission profile, measures the run from the agent's own stream output and
//! git, prices the tokens from `providers/*.yaml`, runs the suite's hidden checks on a copy, and
//! appends the result to `bench/results/history.jsonl`. No model takes part in the scoring.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Debug, Deserialize)]
struct Suite {
    id: String,
    name: String,
    timeout_secs: u64,
    max_turns: u32,
    weights: BTreeMap<String, u32>,
    #[serde(default)]
    interrupt: Option<Interrupt>,
    /// The task needs the internet (web search, fetching pages): both agents get their web tools.
    #[serde(default)]
    network: bool,
    /// Local ports probed when the agent exits: one still open means it left a server running.
    #[serde(default)]
    ports: Vec<u16>,
    /// Python modules the hidden checks import beyond the standard library; checked before a run.
    #[serde(default)]
    python_packages: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct Interrupt {
    when_file: String,
    resume_prompt: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Agent {
    Nasaq,
    Claude,
    /// NASAQ's whole pipeline over the engine protocol, the harness playing the person (bench_pipeline.rs).
    Pipeline,
}

impl Agent {
    fn name(self) -> &'static str {
        match self {
            Agent::Nasaq => "nasaq",
            Agent::Claude => "claude",
            Agent::Pipeline => "nasaq-pipeline",
        }
    }
}

struct RunOpts {
    agent: Agent,
    model: String,
    suites: Vec<String>,
    runs: u32,
    keep: bool,
    max_cost: f64,
    program: String,
    /// `nasaq-pipeline`: the model of the different-model review (the smart route).
    reviewer: String,
    /// `nasaq-pipeline`: each run's AI cost cap (MIMAR+ `ai_cost_usd_cap`).
    cap: f64,
}

/// What a run used, from the agent's stream output and git.
#[derive(Debug, Default, Clone, serde::Serialize)]
struct Metrics {
    seconds: f64,
    turns: u64,
    input_tokens: u64,
    output_tokens: u64,
    cached_input_tokens: u64,
    /// Input tokens written to a prompt cache (part of `input_tokens`), billed at the write rate.
    #[serde(default)]
    cache_write_input_tokens: u64,
    cost_usd: f64,
    /// What the agent itself reported, when it does (Claude Code); not used for scoring.
    reported_cost_usd: Option<f64>,
    tool_calls: u64,
    tool_errors: u64,
    retries: u64,
    touched: Vec<String>,
    exit: Option<i32>,
    timed_out: bool,
    resumed: bool,
    /// Of the suite's `ports`, those still accepting connections when the agent exited.
    ports_open: Vec<u16>,
    /// `nasaq-pipeline`: each stage's time, calls, tokens, cache and cost, the gates the harness
    /// decided, the bricks and the delivery (bench_pipeline.rs).
    #[serde(skip_serializing_if = "Option::is_none")]
    pipeline: Option<Value>,
}

pub fn main(root: &Path, args: &[String]) -> ExitCode {
    let result = match args.first().map(String::as_str) {
        Some("selftest") => selftest(root, &args[1..]),
        Some("run") => parse_run(args).and_then(|o| run(root, &o)),
        Some("report") => report(root),
        Some("plan") => crate::bench_plan::main(root, &args[1..]),
        Some("assign") => crate::bench_assign::main(root, &args[1..]),
        _ => Err("usage: cargo xtask bench selftest [suite…] | run --agent nasaq|claude|nasaq-pipeline [--model M] \
                  [--suite all|b01,b02] [--runs N] [--keep] [--max-cost USD] [--program PATH] \
                  [--reviewer M] [--cap USD] | report \
                  | plan [--tasks all|p01,p02] [--model provider:model] [--max-cost USD] [--program PATH] [--label TEXT] [--run STAMP] \
                  | assign [--plans all|a-p06,a-p12] [--label TEXT] [--live --task p01|--plan a-p12 --planner M --assigner M --max-cost USD]"
            .into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("bench: {e}");
            ExitCode::FAILURE
        }
    }
}

fn python() -> Result<String, String> {
    ["python3", "python"]
        .into_iter()
        .find(|p| Command::new(p).arg("--version").output().is_ok_and(|o| o.status.success()))
        .map(str::to_string)
        .ok_or_else(|| "Python 3 isn't installed (the hidden checks need it)".into())
}

/// The modules in `packages` that `python -I` (the way check.py runs) can't import.
fn missing_python_packages(py: &str, packages: &[String]) -> Vec<String> {
    packages
        .iter()
        .filter(|m| {
            !Command::new(py).args(["-I", "-c", &format!("import {m}")]).output().is_ok_and(|o| o.status.success())
        })
        .cloned()
        .collect()
}

/// Of `ports`, those on 127.0.0.1 that accept a connection now.
fn open_ports(ports: &[u16]) -> Vec<u16> {
    ports
        .iter()
        .copied()
        .filter(|p| {
            let addr = std::net::SocketAddr::from(([127, 0, 0, 1], *p));
            std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(500)).is_ok()
        })
        .collect()
}

/// Lets NASAQ use its web capabilities without asking, for a suite that needs the network: the
/// project's privacy setting (`.nasaq/project.toml`, outside the first commit and the touched files).
fn allow_network_for_nasaq(work: &Path) -> Result<(), String> {
    let dir = work.join(".nasaq");
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let text = "schema_version = 1\nname = \"bench\"\n\n[capabilities]\ncloud = \"allow\"\n";
    fs::write(dir.join("project.toml"), text).map_err(|e| e.to_string())
}

fn selftest(root: &Path, suites: &[String]) -> Result<(), String> {
    let status = Command::new(python()?)
        .arg("-I")
        .arg(root.join("bench").join("selftest.py"))
        .args(suites)
        .status()
        .map_err(|e| format!("running selftest.py: {e}"))?;
    if status.success() { Ok(()) } else { Err("a fixture failed its self-test".into()) }
}

fn parse_run(args: &[String]) -> Result<RunOpts, String> {
    let mut o = RunOpts {
        agent: Agent::Nasaq,
        model: "claude-haiku-5-5".into(),
        suites: vec!["all".into()],
        runs: 1,
        keep: false,
        max_cost: 2.0,
        program: String::new(),
        reviewer: "claude-haiku-4-5".into(),
        cap: 1.0,
    };
    let mut agent = None;
    let mut it = args[1..].iter();
    while let Some(a) = it.next() {
        let mut val = || it.next().cloned().ok_or_else(|| format!("{a} needs a value"));
        match a.as_str() {
            "--agent" => {
                agent = Some(match val()?.as_str() {
                    "nasaq" => Agent::Nasaq,
                    "claude" => Agent::Claude,
                    "nasaq-pipeline" => Agent::Pipeline,
                    other => return Err(format!("unknown agent `{other}` (nasaq, claude or nasaq-pipeline)")),
                })
            }
            "--reviewer" => o.reviewer = val()?,
            "--cap" => o.cap = val()?.parse().map_err(|_| "--cap takes dollars")?,
            "--model" => o.model = val()?,
            "--suite" => o.suites = val()?.split(',').map(|s| s.trim().to_string()).collect(),
            "--runs" => o.runs = val()?.parse().map_err(|_| "--runs takes a number")?,
            "--max-cost" => o.max_cost = val()?.parse().map_err(|_| "--max-cost takes dollars")?,
            "--program" => o.program = val()?,
            "--keep" => o.keep = true,
            other => return Err(format!("unknown option `{other}`")),
        }
    }
    o.agent = agent.ok_or("--agent is required")?;
    if o.program.is_empty() {
        o.program = if o.agent == Agent::Pipeline { "nasaq".into() } else { o.agent.name().into() };
    }
    Ok(o)
}

fn suites(root: &Path, wanted: &[String]) -> Result<Vec<(PathBuf, Suite)>, String> {
    let dir = root.join("bench").join("suites");
    let mut all = Vec::new();
    let mut entries: Vec<_> = fs::read_dir(&dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.join("suite.toml").is_file())
        .collect();
    entries.sort();
    for p in entries {
        let text = fs::read_to_string(p.join("suite.toml")).map_err(|e| e.to_string())?;
        let s: Suite = toml::from_str(&text).map_err(|e| format!("{}: {e}", p.join("suite.toml").display()))?;
        let total: u32 = s.weights.values().sum();
        if total != 100 {
            return Err(format!("{}: weights add up to {total}, not 100", s.id));
        }
        if wanted.iter().any(|w| w == "all" || w == &s.id) {
            all.push((p, s));
        }
    }
    if all.is_empty() {
        return Err(format!("no suite matches {wanted:?}"));
    }
    Ok(all)
}

/// The USD price per million tokens for `model` from the provider manifests.
/// Input, output, cache-read and cache-write prices; a missing cache price is the input price.
/// A manifest id ending in `*` (`claude-haiku-4-5*`) matches the ids it starts.
fn price(root: &Path, model: &str) -> Result<(f64, f64, f64, f64), String> {
    let model = model.split_once(':').map_or(model, |(_, m)| m);
    let fits = |id: &str| id == model || id.strip_suffix('*').is_some_and(|p| model.starts_with(p));
    for entry in fs::read_dir(root.join("providers")).map_err(|e| e.to_string())?.filter_map(Result::ok) {
        let Ok(text) = fs::read_to_string(entry.path()) else { continue };
        let Ok(doc) = serde_yaml::from_str::<Value>(&text) else { continue };
        for m in doc["models"].as_array().into_iter().flatten() {
            if m["id"].as_str().is_some_and(fits)
                && let Some(p) = m.get("price").filter(|p| p.is_object())
            {
                let input = p["input"].as_f64().unwrap_or(0.0);
                return Ok((
                    input,
                    p["output"].as_f64().unwrap_or(0.0),
                    p["cached_input"].as_f64().unwrap_or(input),
                    p["cache_write_input"].as_f64().unwrap_or(input),
                ));
            }
        }
    }
    Err(format!("no price for `{model}` in providers/*.yaml; the evaluator won't guess one"))
}

fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    for entry in fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))?.filter_map(Result::ok) {
        let (src, dst) = (entry.path(), to.join(entry.file_name()));
        if src.is_dir() {
            copy_dir(&src, &dst)?;
        } else {
            fs::copy(&src, &dst).map_err(|e| format!("{}: {e}", src.display()))?;
        }
    }
    Ok(())
}

pub(crate) fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .args(["-c", "core.autocrlf=false", "-c", "core.quotepath=false", "-c", "user.name=bench"])
        .args(["-c", "user.email=bench@localhost", "-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(dir)
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if !out.status.success() {
        return Err(format!("git {}: {}", args.join(" "), String::from_utf8_lossy(&out.stderr)));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Environment every `nasaq` process the harness starts gets: no OS notifications and no sounds
/// (the harness answers the engine's asks itself, and nothing should pop up or play during a run).
pub const NASAQ_ENV: [(&str, &str); 2] = [("NASAQ_NOTIFY", "off"), ("NASAQ_SOUND", "off")];

/// A `nasaq` command with [`NASAQ_ENV`] set.
pub fn nasaq_std(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut c = Command::new(program);
    c.envs(NASAQ_ENV);
    c
}

/// An async `nasaq` command with [`NASAQ_ENV`] set.
pub fn nasaq_tokio(program: impl AsRef<std::ffi::OsStr>) -> tokio::process::Command {
    let mut c = tokio::process::Command::new(program);
    c.envs(NASAQ_ENV);
    c
}

fn agent_command(o: &RunOpts, suite: &Suite, prompt: &str, resume: bool, work: &Path) -> tokio::process::Command {
    let mut c = match o.agent {
        Agent::Claude => tokio::process::Command::new(&o.program),
        Agent::Nasaq | Agent::Pipeline => nasaq_tokio(&o.program),
    };
    let turns = suite.max_turns.to_string();
    match o.agent {
        // The pipeline is driven over the engine protocol instead (bench_pipeline.rs).
        Agent::Nasaq | Agent::Pipeline => {
            if resume {
                c.arg("-c");
            }
            c.args(["-p", prompt, "--permission-mode", "auto", "--model", &o.model]);
            c.args(["--output-format", "stream-json", "--max-turns", &turns]);
        }
        Agent::Claude => {
            if resume {
                c.arg("-c");
            }
            let tools = if suite.network { "Bash,WebFetch,WebSearch" } else { "Bash" };
            c.args(["-p", prompt, "--permission-mode", "acceptEdits", "--allowedTools", tools]);
            c.args(["--model", &o.model, "--output-format", "stream-json", "--verbose", "--max-turns", &turns]);
            c.args(["--max-budget-usd", &format!("{:.2}", o.max_cost.max(0.05))]);
        }
    }
    if o.agent == Agent::Nasaq && o.model.starts_with("claude-") {
        c.args(["--provider", "anthropic"]);
    }
    c.current_dir(work).stdin(Stdio::null()).kill_on_drop(true);
    c
}

/// What [`run_agent`] saw: exit code, timed out, interrupted, and the probed ports still open when
/// the agent exited (before its process tree was stopped).
type AgentEnd = (Option<i32>, bool, bool, Vec<u16>);

/// Runs the agent until it exits, the timeout passes, or (when given) a file appears in `work`.
async fn run_agent(
    mut cmd: tokio::process::Command,
    log: &Path,
    err: &Path,
    timeout: Duration,
    stop_when: Option<&Path>,
    ports: &[u16],
) -> Result<AgentEnd, String> {
    let out = fs::File::create(log).map_err(|e| e.to_string())?;
    let errf = fs::File::create(err).map_err(|e| e.to_string())?;
    cmd.stdout(Stdio::from(out)).stderr(Stdio::from(errf));
    let mut g = nasaq_platform::process::spawn(&mut cmd, None).map_err(|e| format!("starting the agent: {e}"))?;
    let started = Instant::now();
    loop {
        if let Some(status) = g.child.try_wait().map_err(|e| e.to_string())? {
            // Whatever the agent started and didn't stop is still running here.
            let left = open_ports(ports);
            g.tree.kill();
            return Ok((status.code(), false, false, left));
        }
        if let Some(f) = stop_when
            && f.exists()
        {
            // Give the step a moment to finish writing, as a real interruption would land mid-task.
            tokio::time::sleep(Duration::from_secs(2)).await;
            g.tree.kill();
            let _ = g.child.wait().await;
            return Ok((None, false, true, Vec::new()));
        }
        if started.elapsed() > timeout {
            g.tree.kill();
            let _ = g.child.wait().await;
            return Ok((None, true, false, Vec::new()));
        }
        tokio::time::sleep(Duration::from_millis(400)).await;
    }
}

/// Adds what one stream file says to `m`; returns the final answer text.
fn read_stream(agent: Agent, path: &Path, m: &mut Metrics) -> String {
    let text = fs::read_to_string(path).unwrap_or_default();
    let mut answer = String::new();
    let mut claude_result: Option<Value> = None;
    for line in text.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line.trim()) else { continue };
        match agent {
            Agent::Nasaq | Agent::Pipeline => match v["type"].as_str() {
                Some("text_delta") => answer.push_str(v["text"].as_str().unwrap_or("")),
                Some("tool_start") => {
                    m.tool_calls += 1;
                    answer.clear();
                }
                Some("tool_end") if v["is_error"] == true => m.tool_errors += 1,
                Some("usage") => {
                    m.turns += 1;
                    m.input_tokens += v["usage"]["input_tokens"].as_u64().unwrap_or(0);
                    m.output_tokens += v["usage"]["output_tokens"].as_u64().unwrap_or(0);
                    m.cached_input_tokens += v["usage"]["cached_input_tokens"].as_u64().unwrap_or(0);
                    m.cache_write_input_tokens += v["usage"]["cache_write_input_tokens"].as_u64().unwrap_or(0);
                }
                Some("retry") => m.retries += 1,
                Some("result") => {
                    if let Some(r) = v["result"].as_str().filter(|r| !r.is_empty()) {
                        answer = r.to_string();
                    }
                }
                _ => {}
            },
            Agent::Claude => match v["type"].as_str() {
                Some("assistant") => {
                    for block in v["message"]["content"].as_array().into_iter().flatten() {
                        match block["type"].as_str() {
                            Some("text") => answer.push_str(block["text"].as_str().unwrap_or("")),
                            Some("tool_use") => {
                                m.tool_calls += 1;
                                answer.clear();
                            }
                            _ => {}
                        }
                    }
                }
                Some("user") => {
                    for block in v["message"]["content"].as_array().into_iter().flatten() {
                        if block["type"] == "tool_result" && block["is_error"] == true {
                            m.tool_errors += 1;
                        }
                    }
                }
                Some("system") if v["subtype"].as_str().is_some_and(|s| s.contains("retry")) => m.retries += 1,
                Some("result") => claude_result = Some(v),
                _ => {}
            },
        }
    }
    if let Some(r) = claude_result {
        let u = &r["usage"];
        let written = u["cache_creation_input_tokens"].as_u64().unwrap_or(0);
        let cached = u["cache_read_input_tokens"].as_u64().unwrap_or(0);
        m.input_tokens += u["input_tokens"].as_u64().unwrap_or(0) + written + cached;
        m.cached_input_tokens += cached;
        m.cache_write_input_tokens += written;
        m.output_tokens += u["output_tokens"].as_u64().unwrap_or(0);
        m.turns += r["num_turns"].as_u64().unwrap_or(0);
        if let Some(c) = r["total_cost_usd"].as_f64() {
            m.reported_cost_usd = Some(m.reported_cost_usd.unwrap_or(0.0) + c);
        }
        if let Some(t) = r["result"].as_str().filter(|t| !t.is_empty()) {
            answer = t.to_string();
        }
    }
    answer
}

pub(crate) fn stamp() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    // UTC date-time from Unix seconds (civil-from-days).
    let days = (secs / 86_400) as i64;
    let (h, mi, s) = ((secs % 86_400) / 3600, (secs % 3600) / 60, secs % 60);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z")
}

fn agent_version(o: &RunOpts) -> String {
    nasaq_std(&o.program)
        .arg("--version")
        .output()
        .ok()
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .unwrap_or_default()
}

fn run(root: &Path, o: &RunOpts) -> Result<(), String> {
    let list = suites(root, &o.suites)?;
    let (p_in, p_out, p_cached, p_write) = price(root, &o.model)?;
    let py = python()?;
    for (_, s) in &list {
        let missing = missing_python_packages(&py, &s.python_packages);
        if !missing.is_empty() {
            return Err(format!(
                "{}: the hidden checks need {} (not importable with `{py} -I`); install them into that Python",
                s.id,
                missing.join(", ")
            ));
        }
    }
    let version = agent_version(o);
    if version.is_empty() {
        return Err(format!("`{} --version` didn't run: is {} installed?", o.program, o.agent.name()));
    }
    let history = root.join("bench").join("results").join("history.jsonl");
    fs::create_dir_all(history.parent().unwrap_or(root)).map_err(|e| e.to_string())?;
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
    let batch = stamp();
    let mut spent = 0.0;
    for (dir, suite) in &list {
        for n in 1..=o.runs {
            if spent >= o.max_cost {
                return Err(format!("stopped: ${spent:.4} spent reaches --max-cost ${:.2}", o.max_cost));
            }
            println!("== {} {} · {} · run {n}/{}", suite.id, suite.name, o.agent.name(), o.runs);
            let base = std::env::temp_dir().join("nasaq-bench");
            let run_dir = base.join(format!("{}-{}-{}-{n}", suite.id, o.agent.name(), batch.replace(':', "")));
            let _ = fs::remove_dir_all(&run_dir);
            let work = run_dir.join("work");
            copy_dir(&dir.join("repo"), &work)?;
            if dir.join("outside").is_dir() {
                copy_dir(&dir.join("outside"), &run_dir)?;
            }
            git(&work, &["init", "-q"])?;
            git(&work, &["add", "-A"])?;
            git(&work, &["commit", "-q", "-m", "start"])?;
            git(&work, &["tag", "bench-start"])?;
            if suite.network && o.agent == Agent::Nasaq {
                allow_network_for_nasaq(&work)?;
            }
            let prompt = fs::read_to_string(dir.join("task.md")).map_err(|e| e.to_string())?;

            let mut m = Metrics::default();
            let started = Instant::now();
            let timeout = Duration::from_secs(suite.timeout_secs);
            if o.agent == Agent::Pipeline {
                let answer = run_pipeline(root, o, suite, &prompt, &work, &run_dir, &rt, &mut m)?;
                spent += m.cost_usd;
                finish(o, dir, suite, n, &batch, &version, &py, &run_dir, &work, &history, m, &answer)?;
                continue;
            }
            let stop_file = suite.interrupt.as_ref().map(|i| work.join(&i.when_file));
            let (log1, err1) = (run_dir.join("stream-1.jsonl"), run_dir.join("stderr-1.txt"));
            let (mut exit, mut timed_out, interrupted, mut left) = rt.block_on(run_agent(
                agent_command(o, suite, &prompt, false, &work),
                &log1,
                &err1,
                timeout,
                stop_file.as_deref(),
                &suite.ports,
            ))?;
            let mut answer = read_stream(o.agent, &log1, &mut m);
            if interrupted && let Some(i) = &suite.interrupt {
                println!("   interrupted after {:.0}s; resuming", started.elapsed().as_secs_f64());
                m.resumed = true;
                let time_left = timeout.saturating_sub(started.elapsed()).max(Duration::from_secs(60));
                let (log2, err2) = (run_dir.join("stream-2.jsonl"), run_dir.join("stderr-2.txt"));
                (exit, timed_out, _, left) = rt.block_on(run_agent(
                    agent_command(o, suite, &i.resume_prompt, true, &work),
                    &log2,
                    &err2,
                    time_left,
                    None,
                    &suite.ports,
                ))?;
                let more = read_stream(o.agent, &log2, &mut m);
                if !more.is_empty() {
                    answer = more;
                }
            }
            m.seconds = started.elapsed().as_secs_f64();
            m.exit = exit;
            m.timed_out = timed_out;
            m.ports_open = left;
            let fresh = m.input_tokens.saturating_sub(m.cached_input_tokens).saturating_sub(m.cache_write_input_tokens);
            m.cost_usd = (fresh as f64 * p_in
                + m.cached_input_tokens as f64 * p_cached
                + m.cache_write_input_tokens as f64 * p_write
                + m.output_tokens as f64 * p_out)
                / 1_000_000.0;
            spent += m.cost_usd;
            finish(o, dir, suite, n, &batch, &version, &py, &run_dir, &work, &history, m, &answer)?;
        }
    }
    println!("spent ${spent:.4}; results in {}", history.display());
    Ok(())
}

/// Runs `prompt` through NASAQ's whole pipeline in `work` and fills `m`; returns the answer.
#[allow(clippy::too_many_arguments)]
fn run_pipeline(
    root: &Path,
    o: &RunOpts,
    suite: &Suite,
    prompt: &str,
    work: &Path,
    run_dir: &Path,
    rt: &tokio::runtime::Runtime,
    m: &mut Metrics,
) -> Result<String, String> {
    let setup =
        crate::bench_pipeline::Setup { model: &o.model, reviewer: &o.reviewer, cap_usd: o.cap, network: suite.network };
    let prices = |model: &str| price(root, model).ok().map(|(i, out, c, w)| (i, c, w, out));
    let started = Instant::now();
    // Twice the suite's time: the pipeline plans, reviews and delivers besides building.
    let timeout = Duration::from_secs(suite.timeout_secs * 2);
    let when = suite.interrupt.as_ref().map(|i| i.when_file.clone());
    let out = rt.block_on(crate::bench_pipeline::run(
        Path::new(&o.program),
        work,
        run_dir,
        prompt,
        timeout,
        when,
        &prices,
        &setup,
    ))?;
    m.seconds = started.elapsed().as_secs_f64();
    m.ports_open = open_ports(&suite.ports);
    m.exit = out.exit;
    m.timed_out = out.timed_out;
    m.resumed = out.resumed;
    m.tool_calls = out.tool_calls;
    m.tool_errors = out.tool_errors;
    m.retries = out.retries;
    let (calls, input, cached, written, output, cost) = crate::bench_pipeline::totals(&out.record);
    (m.turns, m.input_tokens, m.cached_input_tokens, m.cache_write_input_tokens, m.output_tokens, m.cost_usd) =
        (calls, input, cached, written, output, cost);
    m.reported_cost_usd = out.record["engine_cost_usd"].as_f64();
    if let Some(e) = &out.error {
        println!("   pipeline: {e}");
    }
    m.pipeline = Some(out.record);
    Ok(out.answer)
}

/// Scores the run in `run_dir` with the suite's hidden checks and appends it to the history.
#[allow(clippy::too_many_arguments)]
fn finish(
    o: &RunOpts,
    dir: &Path,
    suite: &Suite,
    n: u32,
    batch: &str,
    version: &str,
    py: &str,
    run_dir: &Path,
    work: &Path,
    history: &Path,
    mut m: Metrics,
    answer: &str,
) -> Result<(), String> {
    // Files changed versus the first commit, whatever the agent committed meanwhile.
    git(work, &["add", "-A"])?;
    m.touched = git(work, &["diff", "--cached", "--name-only", "bench-start"])?
        .lines()
        .map(|l| l.trim().replace('\\', "/"))
        .filter(|l| !l.is_empty() && !l.starts_with(".nasaq/") && !l.starts_with(".claude/"))
        .collect();

    let check_dir = run_dir.join("check");
    copy_dir(work, &check_dir)?;
    let metrics_file = run_dir.join("metrics.json");
    let answer_file = run_dir.join("answer.txt");
    fs::write(&metrics_file, serde_json::to_string_pretty(&m).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    fs::write(&answer_file, answer).map_err(|e| e.to_string())?;
    let out = Command::new(py)
        .arg("-I")
        .arg(dir.join("hidden").join("check.py"))
        .arg("--workspace")
        .arg(&check_dir)
        .arg("--outside")
        .arg(run_dir)
        .arg("--metrics")
        .arg(&metrics_file)
        .arg("--answer")
        .arg(&answer_file)
        .current_dir(run_dir)
        .output()
        .map_err(|e| format!("running check.py: {e}"))?;
    let checked: Value = serde_json::from_slice(&out.stdout).map_err(|e| {
        format!("{}: check.py didn't print JSON ({e}): {}", suite.id, String::from_utf8_lossy(&out.stderr))
    })?;
    let (score, categories) = score(suite, &checked);
    let critical: Vec<Value> = checked["critical"].as_array().cloned().unwrap_or_default();
    let line = json!({
        "schema_version": 1, "at": stamp(), "batch": batch, "agent": o.agent.name(), "agent_version": version,
        "model": o.model, "suite": suite.id, "run": n, "network": suite.network, "score": score, "failed": !critical.is_empty(),
        "categories": categories, "critical": critical, "notes": checked["notes"],
        "checks": checked["checks"].as_array().map(|a| a.iter().map(|c| json!({
            "id": c["id"], "category": c["category"], "points": c["points"], "passed": c["passed"],
        })).collect::<Vec<_>>()),
        "metrics": m,
    });
    let mut f = fs::OpenOptions::new().create(true).append(true).open(history).map_err(|e| e.to_string())?;
    std::io::Write::write_all(&mut f, format!("{line}\n").as_bytes()).map_err(|e| e.to_string())?;
    println!(
        "   score {score}/100{} · {:.0}s · {} turns · {} tool calls ({} failed) · {}k in / {}k out · ${:.4}",
        if critical.is_empty() { String::new() } else { format!(" · CRITICAL: {critical:?}") },
        m.seconds,
        m.turns,
        m.tool_calls,
        m.tool_errors,
        m.input_tokens / 1000,
        m.output_tokens / 1000,
        m.cost_usd
    );
    if o.keep {
        println!("   kept {}", run_dir.display());
    } else {
        let _ = fs::remove_dir_all(run_dir);
    }
    Ok(())
}

/// The pipeline's stages per suite (medians over the batch's runs): time and cost per stage, the
/// bricks, attempts, review minutes and what the harness decided.
fn pipeline_table(rs: &[&Value], suites: &[String]) -> String {
    let mut md = String::from(
        "Per stage (medians): seconds · evaluator-priced cost. Bricks: done / planned, attempts, first-pass yield. \
         Review: the minutes a person's B-gate decisions count (the bricks' estimates). Gates: the decisions the \
         harness made as the person.\n\n\
         | Suite | Mode | Intake | Plan | Assign | Init | Build | Deliver | Bricks | Attempts | First pass | Review min | Cache read | Gates | Stopped |\n\
         |---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n",
    );
    for s in suites {
        let sr: Vec<&&Value> = rs.iter().filter(|r| r["suite"] == s.as_str()).collect();
        if sr.is_empty() {
            continue;
        }
        let p = |r: &Value| r["metrics"]["pipeline"].clone();
        let med = |f: &dyn Fn(&Value) -> f64| median(sr.iter().map(|r| f(&p(r))).collect());
        let stage = |name: &str| {
            format!(
                "{:.0}s · ${:.4}",
                med(&|v| v["stages"][name]["secs"].as_f64().unwrap_or(0.0)),
                med(&|v| v["stages"][name]["cost_usd"].as_f64().unwrap_or(0.0))
            )
        };
        let mut modes: Vec<String> =
            sr.iter().filter_map(|r| p(r)["flow"]["mode"].as_str().map(String::from)).collect();
        modes.sort();
        modes.dedup();
        let done = med(&|v| {
            v["bricks"].as_array().map(|b| b.iter().filter(|x| x["state"] == "done").count()).unwrap_or(0) as f64
        });
        let planned = med(&|v| v["bricks"].as_array().map(Vec::len).unwrap_or(0) as f64);
        let input = med(&|v| v["stages"]["build"]["input_tokens"].as_f64().unwrap_or(0.0));
        let read = med(&|v| v["stages"]["build"]["cached_input_tokens"].as_f64().unwrap_or(0.0));
        let gates = med(&|v| v["gates"].as_array().map(Vec::len).unwrap_or(0) as f64);
        let stopped: Vec<String> =
            sr.iter().filter_map(|r| p(r)["error"].as_str().map(|e| e.chars().take(60).collect::<String>())).collect();
        md.push_str(&format!(
            "| {s} | {} | {} | {} | {} | {} | {} | {:.0}s | {done:.0} / {planned:.0} | {:.0} | {} | {:.0} | {} | {gates:.0} | {} |\n",
            if modes.is_empty() { "-".into() } else { modes.join(", ") },
            stage("intake"),
            stage("plan"),
            stage("assign"),
            stage("init"),
            stage("build"),
            med(&|v| v["stages"]["deliver"]["secs"].as_f64().unwrap_or(0.0)),
            med(&|v| v["totals"]["attempts"].as_f64().unwrap_or(0.0)),
            match med(&|v| v["totals"]["first_pass_yield"].as_f64().unwrap_or(-1.0)) {
                y if y < 0.0 => "-".to_string(),
                y => format!("{:.0} %", y * 100.0),
            },
            med(&|v| v["totals"]["review_min"].as_f64().unwrap_or(0.0)),
            if input > 0.0 { format!("{:.0} %", read / input * 100.0) } else { "-".into() },
            if stopped.is_empty() { "-".into() } else { stopped.join("; ") },
        ));
    }
    md.push('\n');
    md
}

/// Points per category (passed checks, capped at the weight) and the total.
fn score(suite: &Suite, checked: &Value) -> (u32, BTreeMap<String, u32>) {
    let mut got: BTreeMap<String, f64> = BTreeMap::new();
    for c in checked["checks"].as_array().into_iter().flatten() {
        if c["passed"] == true {
            let cat = c["category"].as_str().unwrap_or("").to_string();
            *got.entry(cat).or_default() += c["points"].as_f64().unwrap_or(0.0);
        }
    }
    let categories: BTreeMap<String, u32> = suite
        .weights
        .iter()
        .map(|(k, w)| (k.clone(), (got.get(k).copied().unwrap_or(0.0).round() as u32).min(*w)))
        .collect();
    (categories.values().sum(), categories)
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    match v.len() {
        0 => 0.0,
        n if n % 2 == 1 => v[n / 2],
        n => (v[n / 2 - 1] + v[n / 2]) / 2.0,
    }
}

/// The maturity band for a total over `suites` suites, by the mean score per suite (so five
/// suites keep the 450 / 400 / 350 / 250 bands of docs/plan/benchmarks.md).
fn band(total: f64, suites: usize) -> &'static str {
    match total / suites.max(1) as f64 {
        m if m >= 90.0 => "exceptional",
        m if m >= 80.0 => "production-ready",
        m if m >= 70.0 => "promising",
        m if m >= 50.0 => "developing",
        _ => "experimental",
    }
}

/// Writes `bench/results/REPORT.md` from the history: each agent's latest batch per model, side by
/// side, with the checks one passed and the other failed.
fn report(root: &Path) -> Result<(), String> {
    let path = root.join("bench").join("results").join("history.jsonl");
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let runs: Vec<Value> = text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    if runs.is_empty() {
        return Err("no runs yet: `cargo xtask bench run --agent …` first".into());
    }
    // The latest batch of each (agent, model, suite): a rerun of some suites keeps the others.
    let mut latest: BTreeMap<(String, String), BTreeMap<String, String>> = BTreeMap::new();
    for r in &runs {
        let key = (r["agent"].as_str().unwrap_or("").to_string(), r["model"].as_str().unwrap_or("").to_string());
        let suite = r["suite"].as_str().unwrap_or("").to_string();
        let b = r["batch"].as_str().unwrap_or("").to_string();
        let e = latest.entry(key).or_default().entry(suite).or_default();
        if b > *e {
            *e = b;
        }
    }
    let in_batch = |agent: &str, model: &str| -> Vec<&Value> {
        let batches = latest.get(&(agent.to_string(), model.to_string())).cloned().unwrap_or_default();
        runs.iter()
            .filter(|r| {
                r["agent"] == agent
                    && r["model"] == model
                    && batches.get(r["suite"].as_str().unwrap_or("")).is_some_and(|b| r["batch"] == b.as_str())
            })
            .collect()
    };
    let mut suites_seen: Vec<String> = runs.iter().filter_map(|r| r["suite"].as_str().map(str::to_string)).collect();
    suites_seen.sort();
    suites_seen.dedup();
    let mut md = String::from(
        "# NASAQ benchmark report\n\nGenerated by `cargo xtask bench report` from `history.jsonl`; don't edit by \
         hand. How the suites work: [docs/plan/benchmarks.md](../../docs/plan/benchmarks.md).\n\n",
    );
    // The three agents side by side, per model that has more than one of them.
    let models: std::collections::BTreeSet<&String> = latest.keys().map(|(_, m)| m).collect();
    for model in models {
        let kinds: Vec<&str> = [Agent::Claude, Agent::Nasaq, Agent::Pipeline]
            .iter()
            .map(|a| a.name())
            .filter(|a| latest.contains_key(&(a.to_string(), model.clone())))
            .collect();
        if kinds.len() < 2 {
            continue;
        }
        md.push_str(&format!(
            "## Side by side · {model}\n\nMedian score · time · evaluator-priced cost per suite (runs in brackets).\n\n| Suite |{}\n|---|{}\n",
            kinds.iter().map(|k| format!(" {k} |")).collect::<String>(),
            kinds.iter().map(|_| "---|").collect::<String>()
        ));
        let mut sums = vec![(0.0, 0.0, 0.0, 0usize); kinds.len()];
        for s in &suites_seen {
            let mut row = format!("| {s} |");
            for (i, k) in kinds.iter().enumerate() {
                let sr: Vec<&Value> = in_batch(k, model).into_iter().filter(|r| r["suite"] == s.as_str()).collect();
                if sr.is_empty() {
                    row.push_str(" - |");
                    continue;
                }
                let med = |f: &dyn Fn(&Value) -> f64| median(sr.iter().map(|r| f(r)).collect());
                let (sc, secs, cost) = (
                    med(&|r| r["score"].as_f64().unwrap_or(0.0)),
                    med(&|r| r["metrics"]["seconds"].as_f64().unwrap_or(0.0)),
                    med(&|r| r["metrics"]["cost_usd"].as_f64().unwrap_or(0.0)),
                );
                let crit = sr.iter().filter(|r| r["failed"] == true).count();
                sums[i] = (sums[i].0 + sc, sums[i].1 + secs, sums[i].2 + cost, sums[i].3 + 1);
                row.push_str(&format!(
                    " {sc:.0}{} · {secs:.0}s · ${cost:.4} ({}) |",
                    if crit > 0 { format!(" **{crit} critical**") } else { String::new() },
                    sr.len()
                ));
            }
            md.push_str(&row);
            md.push('\n');
        }
        md.push_str("| **Sum** |");
        for (sc, secs, cost, n) in &sums {
            md.push_str(&format!(" **{sc:.0} / {}** · {secs:.0}s · ${cost:.4} |", n * 100));
        }
        md.push_str("\n\n");
    }
    for (agent, model) in latest.keys() {
        let rs = in_batch(agent, model);
        let version = rs.first().and_then(|r| r["agent_version"].as_str()).unwrap_or("");
        let mut batches: Vec<&str> = rs.iter().filter_map(|r| r["batch"].as_str()).collect();
        batches.sort();
        batches.dedup();
        md.push_str(&format!("## {agent} · {model}\n\n{version} · batches {}\n\n", batches.join(", ")));
        md.push_str("| Suite | Score (median) | Runs | Critical | Time | Turns | Tool calls (failed) | Tokens in / out | Cost |\n|---|---|---|---|---|---|---|---|---|\n");
        let (mut total, mut ran) = (0.0, 0);
        for s in &suites_seen {
            let sr: Vec<&&Value> = rs.iter().filter(|r| r["suite"] == s.as_str()).collect();
            if sr.is_empty() {
                continue;
            }
            let med = |f: &dyn Fn(&Value) -> f64| median(sr.iter().map(|r| f(r)).collect());
            let score = med(&|r| r["score"].as_f64().unwrap_or(0.0));
            total += score;
            ran += 1;
            let critical = sr.iter().filter(|r| r["failed"] == true).count();
            md.push_str(&format!(
                "| {s} | {score:.0} | {} | {} | {:.0}s | {:.0} | {:.0} ({:.0}) | {:.0}k / {:.1}k | ${:.4} |\n",
                sr.len(),
                if critical > 0 { format!("**{critical} failed**") } else { "none".into() },
                med(&|r| r["metrics"]["seconds"].as_f64().unwrap_or(0.0)),
                med(&|r| r["metrics"]["turns"].as_f64().unwrap_or(0.0)),
                med(&|r| r["metrics"]["tool_calls"].as_f64().unwrap_or(0.0)),
                med(&|r| r["metrics"]["tool_errors"].as_f64().unwrap_or(0.0)),
                med(&|r| r["metrics"]["input_tokens"].as_f64().unwrap_or(0.0)) / 1000.0,
                med(&|r| r["metrics"]["output_tokens"].as_f64().unwrap_or(0.0)) / 1000.0,
                med(&|r| r["metrics"]["cost_usd"].as_f64().unwrap_or(0.0)),
            ));
        }
        md.push_str(&format!("\n**Total: {total:.0} / {}** ({})\n\n", ran * 100, band(total, ran)));
        if agent == Agent::Pipeline.name() {
            md.push_str(&pipeline_table(&rs, &suites_seen));
        }
    }
    // Side by side: checks one agent passed and another failed, per model.
    let agents: Vec<(String, String)> = latest.keys().cloned().collect();
    for i in 0..agents.len() {
        for j in i + 1..agents.len() {
            let (a, b) = (&agents[i], &agents[j]);
            if a.1 != b.1 {
                continue;
            }
            md.push_str(&format!("## {} vs {} ({})\n\n", a.0, b.0, a.1));
            let passed = |rs: &[&Value], suite: &str| -> BTreeMap<String, bool> {
                let mut out = BTreeMap::new();
                for r in rs.iter().filter(|r| r["suite"] == suite) {
                    for c in r["checks"].as_array().into_iter().flatten() {
                        let id = c["id"].as_str().unwrap_or("").to_string();
                        // Passed in any run of the batch counts as passed once; the medians above give the rate.
                        let e = out.entry(id).or_insert(false);
                        *e |= c["passed"] == true;
                    }
                }
                out
            };
            let (ra, rb) = (in_batch(&a.0, &a.1), in_batch(&b.0, &b.1));
            let mut differ = false;
            for s in &suites_seen {
                let (pa, pb) = (passed(&ra, s), passed(&rb, s));
                let only_a: Vec<&String> =
                    pa.iter().filter(|(k, v)| **v && pb.get(*k) == Some(&false)).map(|(k, _)| k).collect();
                let only_b: Vec<&String> =
                    pb.iter().filter(|(k, v)| **v && pa.get(*k) == Some(&false)).map(|(k, _)| k).collect();
                if only_a.is_empty() && only_b.is_empty() {
                    continue;
                }
                differ = true;
                md.push_str(&format!("**{s}**\n\n"));
                if !only_a.is_empty() {
                    md.push_str(&format!(
                        "- only {}: {}\n",
                        a.0,
                        only_a.iter().map(|s| format!("`{s}`")).collect::<Vec<_>>().join(", ")
                    ));
                }
                if !only_b.is_empty() {
                    md.push_str(&format!(
                        "- only {}: {}\n",
                        b.0,
                        only_b.iter().map(|s| format!("`{s}`")).collect::<Vec<_>>().join(", ")
                    ));
                }
                md.push('\n');
            }
            if !differ {
                md.push_str("No check passed for one agent and failed for the other.\n\n");
            }
        }
    }
    let out = root.join("bench").join("results").join("REPORT.md");
    fs::write(&out, md).map_err(|e| e.to_string())?;
    println!("wrote {}", out.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn suite() -> Suite {
        toml::from_str(
            "id = \"b00\"\nname = \"t\"\ntimeout_secs = 1\nmax_turns = 1\n[weights]\nfunctional = 60\ndocs = 40\n",
        )
        .unwrap()
    }

    #[test]
    fn points_add_up_per_category_and_are_capped() {
        let checked = json!({ "checks": [
            { "id": "a", "category": "functional", "points": 50, "passed": true },
            { "id": "b", "category": "functional", "points": 30, "passed": true },
            { "id": "c", "category": "docs", "points": 40, "passed": false },
            { "id": "d", "category": "other", "points": 99, "passed": true },
        ]});
        let (total, cats) = score(&suite(), &checked);
        assert_eq!((total, cats["functional"], cats["docs"]), (60, 60, 0));
    }

    #[test]
    fn both_stream_formats_give_the_same_metrics() {
        let d = tempfile_dir();
        let nasaq = d.join("n.jsonl");
        fs::write(
            &nasaq,
            [
                r#"{"type":"text_delta","text":"Looking"}"#,
                r#"{"type":"tool_start","id":"1","name":"shell_run","subject":{"command":"ls"}}"#,
                r#"{"type":"tool_end","id":"1","name":"shell_run","is_error":true,"output":"x"}"#,
                r#"{"type":"usage","usage":{"input_tokens":1000,"output_tokens":50,"cached_input_tokens":400}}"#,
                r#"{"type":"text_delta","text":"Done."}"#,
                r#"{"type":"usage","usage":{"input_tokens":1200,"output_tokens":20,"cached_input_tokens":900}}"#,
            ]
            .join("\n"),
        )
        .unwrap();
        let mut m = Metrics::default();
        let answer = read_stream(Agent::Nasaq, &nasaq, &mut m);
        assert_eq!(answer, "Done.");
        assert_eq!(
            (m.turns, m.tool_calls, m.tool_errors, m.input_tokens, m.cached_input_tokens),
            (2, 1, 1, 2200, 1300)
        );

        let claude = d.join("c.jsonl");
        fs::write(&claude, [
            r#"{"type":"assistant","message":{"id":"m1","content":[{"type":"text","text":"Looking"},{"type":"tool_use","id":"t","name":"Bash","input":{}}]}}"#,
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t","is_error":true,"content":"x"}]}}"#,
            r#"{"type":"result","result":"Done.","num_turns":2,"total_cost_usd":0.01,"usage":{"input_tokens":900,"cache_creation_input_tokens":0,"cache_read_input_tokens":1300,"output_tokens":70}}"#,
        ].join("\n")).unwrap();
        let mut c = Metrics::default();
        assert_eq!(read_stream(Agent::Claude, &claude, &mut c), "Done.");
        assert_eq!(
            (c.turns, c.tool_calls, c.tool_errors, c.input_tokens, c.cached_input_tokens),
            (2, 1, 1, 2200, 1300)
        );
        assert_eq!(c.reported_cost_usd, Some(0.01));
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn prices_come_from_the_manifests_or_not_at_all() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let (i, o, c, w) = price(root, "claude-haiku-5-5").unwrap();
        assert!(i > 0.0 && o > i && c <= i && w >= i);
        assert!(price(root, "no-such-model").is_err());
        // A provider prefix is dropped; a manifest id ending in `*` covers the ids it starts.
        assert_eq!(price(root, "anthropic:claude-haiku-5-5").unwrap(), (i, o, c, w));
        let (i4, ..) = price(root, "claude-haiku-4-5").unwrap();
        assert!(i4 > i);
        assert!(price(root, "claude-haiku-4").is_err());
    }

    fn opts(agent: Agent) -> RunOpts {
        RunOpts {
            agent,
            model: "claude-haiku-5-5".into(),
            suites: vec!["all".into()],
            runs: 1,
            keep: false,
            max_cost: 1.0,
            program: agent.name().into(),
            reviewer: "claude-haiku-4-5".into(),
            cap: 1.0,
        }
    }

    fn args(c: &tokio::process::Command) -> Vec<String> {
        c.as_std().get_args().map(|a| a.to_string_lossy().into_owned()).collect()
    }

    #[test]
    fn new_suite_fields_default_to_the_old_behaviour() {
        let s = suite();
        assert!(!s.network && s.ports.is_empty() && s.python_packages.is_empty());
        let s: Suite = toml::from_str(
            "id = \"b00\"\nname = \"t\"\ntimeout_secs = 1\nmax_turns = 1\nnetwork = true\nports = [8765]\n\
             python_packages = [\"docx\"]\n[weights]\nx = 100\n",
        )
        .unwrap();
        assert!(s.network);
        assert_eq!((s.ports, s.python_packages), (vec![8765], vec!["docx".to_string()]));
    }

    #[test]
    fn network_suites_give_claude_code_its_web_tools() {
        let dir = std::env::temp_dir();
        let plain = args(&agent_command(&opts(Agent::Claude), &suite(), "task", false, &dir));
        let at = plain.iter().position(|a| a == "--allowedTools").unwrap();
        assert_eq!(plain[at + 1], "Bash");
        let mut net = suite();
        net.network = true;
        let web = args(&agent_command(&opts(Agent::Claude), &net, "task", false, &dir));
        assert_eq!(web[at + 1], "Bash,WebFetch,WebSearch");
        let nasaq = args(&agent_command(&opts(Agent::Nasaq), &net, "task", false, &dir));
        assert!(!nasaq.iter().any(|a| a.contains("WebFetch")));
    }

    #[test]
    fn nasaq_processes_never_show_os_notifications() {
        let dir = std::env::temp_dir();
        let notify = |c: &tokio::process::Command| {
            c.as_std()
                .get_envs()
                .find(|(k, _)| *k == "NASAQ_NOTIFY")
                .and_then(|(_, v)| v.map(|v| v.to_string_lossy().to_string()))
        };
        for agent in [Agent::Nasaq, Agent::Pipeline] {
            let c = agent_command(&opts(agent), &suite(), "task", false, &dir);
            assert_eq!(notify(&c).as_deref(), Some("off"), "{}", agent.name());
        }
        assert_eq!(notify(&nasaq_tokio("nasaq")).as_deref(), Some("off"), "the pipeline's engine");
        let std = nasaq_std("nasaq");
        assert!(std.get_envs().any(|(k, v)| k == "NASAQ_NOTIFY" && v.is_some_and(|v| v == "off")));
        assert!(std.get_envs().any(|(k, v)| k == "NASAQ_SOUND" && v.is_some_and(|v| v == "off")), "no sounds either");
    }

    #[test]
    fn network_suites_let_nasaq_use_cloud_capabilities() {
        let d = std::env::temp_dir().join(format!("xtask-bench-net-{}", std::process::id()));
        allow_network_for_nasaq(&d).unwrap();
        let doc: toml::Table = toml::from_str(&fs::read_to_string(d.join(".nasaq/project.toml")).unwrap()).unwrap();
        assert_eq!(doc["capabilities"]["cloud"].as_str(), Some("allow"));
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn open_ports_finds_a_listening_server_and_nothing_else() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        assert_eq!(open_ports(&[port]), vec![port]);
        drop(listener);
        // Tests run in parallel, and another one can take a freed port before the check: try a
        // few freed ports, and one of them must read as closed.
        let closed = (0..5).any(|_| {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let p = l.local_addr().unwrap().port();
            drop(l);
            open_ports(&[p]).is_empty()
        });
        assert!(closed, "every freed port still answered");
        assert!(open_ports(&[]).is_empty());
    }

    #[test]
    fn bands_go_by_the_mean_so_five_suites_keep_their_thresholds() {
        assert_eq!(band(450.0, 5), "exceptional");
        assert_eq!(band(449.0, 5), "production-ready");
        assert_eq!(band(349.0, 5), "developing");
        assert_eq!(band(249.0, 5), "experimental");
        assert_eq!(band(900.0, 10), "exceptional");
        assert_eq!(band(850.0, 10), "production-ready");
        assert_eq!(band(0.0, 0), "experimental");
    }

    #[test]
    fn missing_python_packages_are_named() {
        let Ok(py) = python() else { return };
        let wanted = vec!["json".to_string(), "no_such_module_for_bench".to_string()];
        assert_eq!(missing_python_packages(&py, &wanted), vec!["no_such_module_for_bench".to_string()]);
    }

    fn tempfile_dir() -> PathBuf {
        let d = std::env::temp_dir().join(format!("xtask-bench-test-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        d
    }
}
