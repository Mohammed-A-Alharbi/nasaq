//! Headless `-p` mode and the interactive session, both driving the agent loop.

use std::io::{self, BufRead, IsTerminal, Write};

use anyhow::{Context, Result, anyhow};
use futures_util::future::BoxFuture;
use nasaq_agent_runtime::{
    Agent, AgentConfig, AgentEvent, AgentIo, Approval, ApprovalRequest, GatewayModel, StopReason, system_prompt,
};
use nasaq_domain::Subject;
use nasaq_policy::{Mode, Policy};
use nasaq_secrets::redact;
use nasaq_tools::{ToolContext, render_todos};

use crate::config::Config;
use crate::provider::connect;

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum OutputFormat {
    Text,
    StreamJson,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum CliMode {
    Plan,
    Ask,
    Auto,
}

impl From<CliMode> for Mode {
    fn from(m: CliMode) -> Self {
        match m {
            CliMode::Plan => Mode::Plan,
            CliMode::Ask => Mode::Ask,
            CliMode::Auto => Mode::Auto,
        }
    }
}

pub struct ChatOpts {
    pub provider: Option<String>,
    pub model: Option<String>,
    pub max_tokens: u32,
    pub max_turns: u32,
    pub format: OutputFormat,
    pub system: Option<String>,
    pub mode: Option<CliMode>,
    pub no_tools: bool,
}

struct Session {
    agent: Agent<GatewayModel>,
    provider_name: String,
    key: Option<String>,
}

fn open(http: &reqwest::Client, opts: &ChatOpts) -> Result<Session> {
    let cfg = Config::load()?;
    let p = cfg.resolve(opts.provider.as_deref())?;
    let conn = connect(p)?;
    let model = opts.model.clone().or_else(|| p.default_model.clone()).with_context(|| {
        format!("no model chosen; pass --model or run `nasaq provider default {} --model …`", p.name)
    })?;
    let root = std::env::current_dir()?;
    let policy = Policy::load(&root, opts.mode.map(Mode::from))?;
    let mut system = system_prompt(&root, policy.mode, nasaq_tools_shell());
    if let Some(extra) = &opts.system {
        system.push_str("\n\n");
        system.push_str(extra);
    }
    let key = conn.api_key.clone();
    let cfg = AgentConfig {
        model,
        max_tokens: opts.max_tokens,
        max_turns: opts.max_turns,
        system,
        tools_enabled: !opts.no_tools,
    };
    let agent = Agent::new(GatewayModel { http: http.clone(), conn }, cfg, policy, ToolContext::new(&root)?);
    Ok(Session { agent, provider_name: p.name.clone(), key })
}

fn nasaq_tools_shell() -> &'static str {
    if cfg!(windows) { "PowerShell" } else { "bash" }
}

/// Terminal (or JSON) rendering of agent events, plus approval prompts.
struct CliIo {
    format: OutputFormat,
    interactive: bool,
    mid_line: bool,
}

impl CliIo {
    fn new(format: OutputFormat) -> Self {
        Self { format, interactive: io::stdin().is_terminal(), mid_line: false }
    }

    fn end_line(&mut self) {
        if self.mid_line {
            println!();
            self.mid_line = false;
        }
    }
}

fn one_line(s: &str, max: usize) -> String {
    let first = s.lines().next().unwrap_or("").trim();
    let mut out: String = first.chars().take(max).collect();
    if first.chars().count() > max {
        out.push('…');
    }
    out
}

fn describe(subject: &Subject) -> String {
    match subject {
        Subject::None => String::new(),
        Subject::Path(p) => p.clone(),
        Subject::Command(c) => one_line(c, 120),
    }
}

impl AgentIo for CliIo {
    fn event(&mut self, ev: &AgentEvent) {
        if self.format == OutputFormat::StreamJson {
            if let Ok(line) = serde_json::to_string(ev) {
                println!("{line}");
            }
            return;
        }
        match ev {
            AgentEvent::TextDelta { text } => {
                print!("{text}");
                io::stdout().flush().ok();
                self.mid_line = !text.ends_with('\n');
            }
            AgentEvent::ToolStart { name, subject, .. } => {
                if name == "todo_write" {
                    return;
                }
                self.end_line();
                eprintln!("● {name} {}", describe(subject));
            }
            AgentEvent::ToolEnd { name, is_error, output, .. } => {
                if name == "todo_write" && !is_error {
                    return;
                }
                let lines = output.lines().count();
                let summary = match (name.as_str(), is_error) {
                    ("fs_read", false) => format!("{lines} lines"),
                    _ => {
                        // Skip our own section markers like `[stderr]`.
                        let first = output.lines().find(|l| !l.trim().is_empty() && l.trim() != "[stderr]").unwrap_or("");
                        let mut s = one_line(first, 140);
                        if lines > 1 {
                            s.push_str(&format!("  (+{} lines)", lines - 1));
                        }
                        s
                    }
                };
                let mark = if *is_error { "✗" } else { "⎿" };
                eprintln!("  {mark} {summary}");
            }
            AgentEvent::Todos { todos } => {
                self.end_line();
                eprintln!("● plan");
                for line in render_todos(todos).lines() {
                    eprintln!("  {line}");
                }
            }
            AgentEvent::Retry { attempt, wait_secs, error } => {
                self.end_line();
                eprintln!("  … {error}; retrying in {wait_secs}s (attempt {attempt})");
            }
            AgentEvent::Finished { reason } => {
                self.end_line();
                match reason {
                    StopReason::Completed => {}
                    StopReason::MaxTurns => eprintln!("(stopped: turn limit reached; raise --max-turns)"),
                    StopReason::RepeatedFailure => eprintln!("(stopped: the same failing action repeated)"),
                }
            }
            AgentEvent::Usage { .. } => {}
        }
    }

    fn approve<'a>(&'a mut self, req: &'a ApprovalRequest) -> BoxFuture<'a, Approval> {
        Box::pin(async move {
            self.end_line();
            if !self.interactive {
                eprintln!(
                    "  ✗ needs approval ({}); denied because input is not interactive. \
                     Use --mode auto or an allow rule in .nasaq/policy.toml",
                    req.reason
                );
                return Approval::Deny { feedback: None };
            }
            eprintln!("  ? {} — {}", req.tool, req.reason);
            if let Subject::Command(c) = &req.subject {
                for line in c.lines() {
                    eprintln!("    │ {line}");
                }
            }
            eprint!("    Allow? [y]es / [a]lways this session / [n]o (or type what to do instead): ");
            io::stderr().flush().ok();
            let line = tokio::task::block_in_place(|| {
                let mut s = String::new();
                io::stdin().lock().read_line(&mut s).map(|_| s)
            })
            .unwrap_or_default();
            match line.trim() {
                "y" | "Y" | "yes" | "نعم" => Approval::Once,
                "a" | "A" | "always" => Approval::Always,
                "" | "n" | "N" | "no" | "لا" => Approval::Deny { feedback: None },
                other => Approval::Deny { feedback: Some(other.to_string()) },
            }
        })
    }
}

async fn run_turn(s: &mut Session, input: &str, io: &mut CliIo) -> Result<()> {
    s.agent.run(input, io).await.map(|_| ()).map_err(|e| match &s.key {
        Some(k) => anyhow!(redact(&e.to_string(), k)),
        None => anyhow!(e.to_string()),
    })
}

pub async fn headless(http: &reqwest::Client, prompt: String, opts: ChatOpts) -> Result<()> {
    let mut s = open(http, &opts)?;
    let mut io = CliIo::new(opts.format);
    run_turn(&mut s, &prompt, &mut io).await
}

pub async fn interactive(http: &reqwest::Client, opts: ChatOpts) -> Result<()> {
    let mut s = open(http, &opts)?;
    let mut io = CliIo::new(opts.format);
    let mode_name = |m: Mode| format!("{m:?}").to_lowercase();
    eprintln!(
        "نَسَق NASAQ · {} · {} · mode: {}",
        s.provider_name,
        s.agent.cfg.model,
        mode_name(s.agent.mode())
    );
    eprintln!("Workspace: {}", std::env::current_dir()?.display());
    eprintln!("Commands: /mode plan|ask|auto, /model <id>, /clear, /usage, /exit");
    loop {
        eprint!("\n› ");
        io::stderr().flush().ok();
        let mut line = String::new();
        if io::stdin().lock().read_line(&mut line)? == 0 {
            break;
        }
        let line = line.trim();
        let (cmd, arg) = line.split_once(' ').map_or((line, ""), |(a, b)| (a, b.trim()));
        match (cmd, arg) {
            ("", _) => continue,
            ("/exit" | "/quit", _) => break,
            ("/clear", _) => {
                s.agent.clear();
                eprintln!("(conversation cleared)");
            }
            ("/model", "") => eprintln!("model: {}", s.agent.cfg.model),
            ("/model", m) => {
                s.agent.cfg.model = m.to_string();
                eprintln!("model: {m}");
            }
            ("/mode", m) => {
                let mode = match m {
                    "plan" => Some(Mode::Plan),
                    "ask" => Some(Mode::Ask),
                    "auto" => Some(Mode::Auto),
                    _ => None,
                };
                match mode {
                    Some(mode) => {
                        s.agent.set_mode(mode);
                        let root = std::env::current_dir()?;
                        let mut system = system_prompt(&root, mode, nasaq_tools_shell());
                        if let Some(extra) = &opts.system {
                            system.push_str("\n\n");
                            system.push_str(extra);
                        }
                        s.agent.cfg.system = system;
                        eprintln!("mode: {}", mode_name(mode));
                    }
                    None => eprintln!("mode: {} (choose plan, ask or auto)", mode_name(s.agent.mode())),
                }
            }
            ("/usage", _) => {
                let u = s.agent.usage;
                eprintln!(
                    "tokens: {} in ({} cached), {} out",
                    u.input_tokens, u.cached_input_tokens, u.output_tokens
                );
            }
            _ if cmd.starts_with('/') => eprintln!("unknown command {cmd}"),
            _ => {
                if let Err(e) = run_turn(&mut s, line, &mut io).await {
                    io.end_line();
                    eprintln!("error: {e:#}");
                }
            }
        }
    }
    Ok(())
}
