//! Headless `-p` mode and the interactive session, both driving the agent loop.

use std::io::{self, BufRead, IsTerminal, Write};
use std::path::Path;

use anstream::{eprint, eprintln, print, println};
use anyhow::{Context, Result, anyhow, bail};
use futures_util::future::BoxFuture;
use nasaq_agent_runtime::{
    Agent, AgentConfig, AgentEvent, AgentIo, Approval, ApprovalRequest, GatewayModel, StopReason, system_prompt,
};
use nasaq_domain::{Subject, Usage};
use nasaq_policy::{Mode, Policy, RuleKind};
use nasaq_secrets::redact;
use nasaq_tools::{ToolContext, render_todos, shell_name, skills_prompt};

use crate::config::{Config, ProviderConnection};
use crate::pricing::{CostTally, Costing, RequestCost};
use crate::provider::connect;
use crate::record::{Recorder, Recording};
use crate::style::{p, paint};
use crate::transcript::{self, Transcript};

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum OutputFormat {
    Text,
    Json,
    StreamJson,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum CliMode {
    Plan,
    Ask,
    Auto,
    Bypass,
}

impl From<CliMode> for Mode {
    fn from(m: CliMode) -> Self {
        match m {
            CliMode::Plan => Mode::Plan,
            CliMode::Ask => Mode::Ask,
            CliMode::Auto => Mode::Auto,
            CliMode::Bypass => Mode::Bypass,
        }
    }
}

/// Tool rules given on the command line, on top of `.nasaq/policy.toml`.
#[derive(Default)]
pub struct Rules {
    pub allow: Vec<String>,
    pub ask: Vec<String>,
    pub deny: Vec<String>,
}

/// Which conversation a session starts with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Resume {
    /// A new conversation.
    #[default]
    New,
    /// The most recent one in this folder (`--continue`).
    Latest,
    /// A saved one by id (`--resume <id>`).
    Id(String),
    /// Choose from a list (`--resume` with no id; interactive only).
    Pick,
}

pub struct ChatOpts {
    pub provider: Option<String>,
    pub model: Option<String>,
    pub max_tokens: u32,
    pub max_turns: u32,
    pub format: OutputFormat,
    pub system_prompt: Option<String>,
    pub append_system: Option<String>,
    pub mode: Option<CliMode>,
    pub no_tools: bool,
    /// Run shell commands without the Linux write guard (`--no-command-guard`).
    pub no_command_guard: bool,
    pub rules: Rules,
    pub verbose: bool,
    pub resume: Resume,
    /// Save the conversation after each request.
    pub persist: bool,
}

pub(crate) struct Session {
    pub(crate) agent: Agent<GatewayModel>,
    pub(crate) provider_name: String,
    key: Option<String>,
    /// The saved form of this conversation.
    pub(crate) transcript: Transcript,
    persist: bool,
    /// A save already failed once; don't repeat the warning every request.
    save_warned: bool,
    /// The last save worked, so the conversation can be resumed.
    pub(crate) saved: bool,
    /// Writes this session's events to the folder's event log.
    rec: Recorder,
    http: reqwest::Client,
    /// The connection in use and a live handle to it, for the model list behind prices.
    prov: ProviderConnection,
    conn: nasaq_providers::Connection<'static>,
    /// Limits and price of the current model, looked up before its first request.
    model_info: Option<nasaq_providers::ModelInfo>,
    /// What this conversation has cost so far.
    pub(crate) cost: CostTally,
    /// This session's requests, for `/usage`.
    pub(crate) requests: Vec<RequestCost>,
}

impl Session {
    /// Continue a saved conversation in this session.
    pub(crate) fn attach(&mut self, t: Transcript) {
        self.agent.messages = t.messages.clone();
        self.agent.usage = t.usage;
        self.cost = CostTally::of_saved(t.cost, &t.usage);
        self.requests.clear();
        self.transcript = t;
    }

    /// Start a new conversation (the previous one stays saved).
    pub(crate) fn start_fresh(&mut self) {
        self.agent.clear();
        self.agent.usage = Default::default();
        self.cost = CostTally::default();
        self.requests.clear();
        let cwd = std::env::current_dir().unwrap_or_default();
        self.transcript = Transcript::new(&cwd, &self.provider_name, &self.agent.cfg.model);
    }

    /// Record an event for the current conversation.
    pub(crate) fn record(&self, kind: &str, payload: serde_json::Value) {
        self.rec.record(kind, &self.transcript.id, payload);
    }

    /// Save the conversation. Returns a warning the first time saving or recording fails.
    pub(crate) fn persist(&mut self) -> Option<String> {
        if !self.persist {
            return None;
        }
        if let Some(warning) = self.rec.take_warning() {
            return Some(warning);
        }
        let t = &mut self.transcript;
        t.messages = self.agent.messages.clone();
        t.usage = self.agent.usage;
        t.cost = Some(self.cost);
        t.provider = self.provider_name.clone();
        t.model = self.agent.cfg.model.clone();
        let result = t.save();
        self.saved = result.is_ok();
        match result {
            Ok(()) => None,
            Err(_) if self.save_warned => None,
            Err(e) => {
                self.save_warned = true;
                Some(format!("Couldn't save this conversation, so it can't be resumed: {e:#}"))
            }
        }
    }
}

/// The saved conversation `opts.resume` asks for, if any. `Pick` is left to the caller.
pub(crate) fn wanted_transcript(opts: &ChatOpts) -> Result<Option<Transcript>> {
    let cwd = std::env::current_dir()?;
    Ok(match &opts.resume {
        Resume::New | Resume::Pick => None,
        Resume::Latest => Some(transcript::latest(&cwd)?),
        Resume::Id(id) => Some(transcript::load(&cwd, id)?),
    })
}

/// Open a session for `t`: its own provider and model unless the command line chose others.
pub(crate) fn open_for(
    http: &reqwest::Client,
    opts: &ChatOpts,
    t: Option<Transcript>,
    mode: Option<Mode>,
) -> Result<Session> {
    let flags_chose = opts.provider.is_some() || opts.model.is_some();
    let saved = t
        .as_ref()
        .filter(|_| !flags_chose)
        .filter(|t| Config::load().map(|c| c.find(&t.provider).is_some()).unwrap_or(false));
    let mut s = match saved {
        Some(t) => open_with(http, opts, Some(&t.provider.clone()), Some(t.model.clone()), mode)?,
        None => open_with(http, opts, opts.provider.as_deref(), opts.model.clone(), mode)?,
    };
    if let Some(t) = t {
        s.attach(t);
    }
    Ok(s)
}

pub(crate) fn build_system(root: &Path, mode: Mode, opts: &ChatOpts) -> String {
    let mut system = match &opts.system_prompt {
        Some(own) => own.clone(),
        None => system_prompt(root, mode, shell_name(), crate::config::defaults_file("NASAQ.md").ok().as_deref()),
    };
    if !opts.no_tools {
        system.push_str(&skills_prompt(root));
    }
    if let Some(extra) = &opts.append_system {
        system.push_str("\n\n");
        system.push_str(extra);
    }
    system
}

/// Open the session the command line asks for, in a mode where nothing can be chosen from a list.
fn open(http: &reqwest::Client, opts: &ChatOpts) -> Result<Session> {
    if opts.resume == Resume::Pick {
        bail!("`--resume` without an ID needs an interactive terminal; `nasaq sessions` lists the IDs");
    }
    open_for(http, opts, wanted_transcript(opts)?, None)
}

/// Open a session on a given provider and model (defaults from config), in `mode` if given.
pub(crate) fn open_with(
    http: &reqwest::Client,
    opts: &ChatOpts,
    provider: Option<&str>,
    model: Option<String>,
    mode: Option<Mode>,
) -> Result<Session> {
    let cfg = Config::load()?;
    let root = std::env::current_dir()?;
    let (provider, model) = crate::settings_api::pick(provider, model, crate::settings_api::project_defaults(&root));
    let prov = cfg.resolve(provider.as_deref())?;
    let conn = connect(prov)?;
    let model = model.or_else(|| prov.default_model.clone()).with_context(|| {
        format!("no model chosen; pass --model or run `nasaq provider default {} --model …`", prov.name)
    })?;
    let user_policy = crate::config::defaults_file("policy.toml").ok();
    let mut policy = Policy::load_layered(user_policy.as_deref(), &root, mode.or(opts.mode.map(Mode::from)))?;
    for (kind, list) in
        [(RuleKind::Allow, &opts.rules.allow), (RuleKind::Ask, &opts.rules.ask), (RuleKind::Deny, &opts.rules.deny)]
    {
        for text in list {
            policy.add_cli_rules(kind, text)?;
        }
    }
    let system = build_system(&root, policy.mode, opts);
    let key = conn.api_key.clone();
    let live = conn.clone();
    let cfg = AgentConfig {
        model,
        max_tokens: opts.max_tokens,
        max_turns: opts.max_turns,
        system,
        tools_enabled: !opts.no_tools,
        finish_tool: None,
        limits: Default::default(),
    };
    let transcript = Transcript::new(&root, &prov.name, &cfg.model);
    let session_model = cfg.model.clone();
    let rec = Recorder::open(&root, opts.persist);
    let agent = Agent::new(
        GatewayModel { http: http.clone(), conn },
        cfg,
        policy,
        ToolContext::new(&root)?
            .with_write_guard(!opts.no_command_guard)
            .with_broker(crate::capabilities::AppBroker::new(&root, http, Some((prov.clone(), session_model)))),
    );
    Ok(Session {
        agent,
        provider_name: prov.name.clone(),
        key,
        transcript,
        persist: opts.persist,
        save_warned: false,
        saved: false,
        rec,
        http: http.clone(),
        prov: prov.clone(),
        conn: live,
        model_info: None,
        cost: CostTally::default(),
        requests: Vec::new(),
    })
}

/// Terminal (or JSON) rendering of agent events, plus approval prompts.
struct CliIo {
    format: OutputFormat,
    interactive: bool,
    verbose: bool,
    mid_line: bool,
    /// The answer text, kept for `--output-format json`.
    answer: String,
    stop: Option<StopReason>,
}

impl CliIo {
    fn new(opts: &ChatOpts) -> Self {
        Self {
            format: opts.format,
            interactive: io::stdin().is_terminal(),
            verbose: opts.verbose,
            mid_line: false,
            answer: String::new(),
            stop: None,
        }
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
        match self.format {
            OutputFormat::StreamJson => {
                if let Ok(line) = serde_json::to_string(ev) {
                    println!("{line}");
                }
                return;
            }
            OutputFormat::Json => {
                match ev {
                    AgentEvent::TextDelta { text } => self.answer.push_str(text),
                    AgentEvent::Finished { reason } => self.stop = Some(*reason),
                    _ => {}
                }
                return;
            }
            OutputFormat::Text => {}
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
                eprintln!(
                    "{} {} {}",
                    paint(p().primary, "●"),
                    paint(p().bold, name),
                    paint(p().muted, describe(subject))
                );
            }
            AgentEvent::ToolEnd { name, is_error, output, .. } => {
                if name == "todo_write" && !is_error {
                    return;
                }
                let lines = output.lines().count();
                if self.verbose {
                    let st = if *is_error { p().danger } else { p().subtle };
                    for line in output.lines() {
                        eprintln!("  {} {line}", paint(st, "│"));
                    }
                    return;
                }
                let summary = match (name.as_str(), is_error) {
                    ("fs_read", false) => format!("{lines} lines"),
                    _ => {
                        // Skip our own section markers like `[stderr]`.
                        let first =
                            output.lines().find(|l| !l.trim().is_empty() && l.trim() != "[stderr]").unwrap_or("");
                        let mut s = one_line(first, 140);
                        if lines > 1 {
                            s.push_str(&format!("  (+{} lines)", lines - 1));
                        }
                        s
                    }
                };
                if *is_error {
                    eprintln!("  {} {}", paint(p().danger, "✗"), paint(p().danger, summary));
                } else {
                    eprintln!("  {} {}", paint(p().subtle, "↳"), paint(p().muted, summary));
                }
            }
            AgentEvent::Todos { todos } => {
                self.end_line();
                eprintln!("{} {}", paint(p().primary, "●"), paint(p().bold, "plan"));
                for line in render_todos(todos).lines() {
                    eprintln!("  {}", paint(p().muted, line));
                }
            }
            AgentEvent::Retry { attempt, wait_secs, error } => {
                self.end_line();
                eprintln!(
                    "  {}",
                    paint(p().warning, format!("… {error}; retrying in {wait_secs}s (attempt {attempt})"))
                );
            }
            AgentEvent::Finished { reason } => {
                self.end_line();
                match reason {
                    StopReason::Completed => {}
                    StopReason::MaxTurns => {
                        eprintln!("{}", paint(p().warning, "(stopped: turn limit reached; raise --max-turns)"))
                    }
                    StopReason::RepeatedFailure => {
                        eprintln!("{}", paint(p().warning, "(stopped: the same failing action repeated)"))
                    }
                    // A chat sets no finish tool, cost cap or deadline.
                    StopReason::Handover | StopReason::CostCap | StopReason::TimeLimit => {}
                }
            }
            AgentEvent::Notice { notice } => {
                // Denials and approvals show in the tool's own result; these don't.
                if let Some(what) = notice_line(notice) {
                    self.end_line();
                    eprintln!("  {}", paint(p().muted, what));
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
                    "  {}",
                    paint(
                        p().danger,
                        format!(
                            "✗ needs approval ({}); denied because input is not interactive. Use \
                             --allowed-tools, --permission-mode auto, --skip-permissions, or an allow \
                             rule in .nasaq/policy.toml",
                            req.reason
                        )
                    )
                );
                return Approval::Deny { feedback: None };
            }
            eprintln!(
                "  {} {} {}",
                paint(p().warning, "?"),
                paint(p().bold, &req.tool),
                paint(p().muted, format!("— {}", req.reason))
            );
            match &req.subject {
                Subject::Command(c) => {
                    for line in c.lines() {
                        eprintln!("    {} {line}", paint(p().subtle, "│"));
                    }
                }
                Subject::Path(path) => eprintln!("    {} {path}", paint(p().subtle, "│")),
                Subject::None => {}
            }
            eprint!(
                "    {} {} / {} / {} {}: ",
                paint(p().warning, "Allow?"),
                paint(p().primary, "[y]es"),
                paint(p().primary, "[a]lways this session"),
                paint(p().primary, "[n]o"),
                paint(p().muted, "(or type what to do instead)")
            );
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

pub(crate) async fn run_turn(s: &mut Session, input: &str, io: &mut dyn AgentIo) -> Result<()> {
    if s.model_info.as_ref().is_none_or(|i| i.id != s.agent.cfg.model) {
        s.model_info = Some(crate::pricing::resolve(&s.http, &s.prov, &s.conn, &s.agent.cfg.model).await);
    }
    let before = s.agent.usage;
    let cost_before = s.cost;
    let started = std::time::Instant::now();
    s.record(
        "request.started",
        serde_json::json!({
            "provider": s.provider_name,
            "model": s.agent.cfg.model,
            "mode": s.agent.mode().name(),
            "chars": input.chars().count(),
        }),
    );
    let saver = s.persist.then(|| {
        let mut t = s.transcript.clone();
        t.provider = s.provider_name.clone();
        t.model = s.agent.cfg.model.clone();
        t
    });
    let mut recording = Recording { inner: io, rec: &s.rec, conversation: s.transcript.id.clone(), saver };
    let mut costing = Costing { inner: &mut recording, info: s.model_info.as_ref(), tally: &mut s.cost };
    let result = s.agent.run(input, &mut costing).await.map_err(|e| match &s.key {
        Some(k) => anyhow!(redact(&e.to_string(), k)),
        None => anyhow!(e.to_string()),
    });
    let after = s.agent.usage;
    let turn = Usage {
        input_tokens: after.input_tokens.saturating_sub(before.input_tokens),
        output_tokens: after.output_tokens.saturating_sub(before.output_tokens),
        cached_input_tokens: after.cached_input_tokens.saturating_sub(before.cached_input_tokens),
        cache_write_input_tokens: after.cache_write_input_tokens.saturating_sub(before.cache_write_input_tokens),
        cache_reported: after.cache_reported,
    };
    let cost = s.cost.since(&cost_before).total();
    s.requests.push(RequestCost { model: s.agent.cfg.model.clone(), usage: turn, cost });
    let mut payload = serde_json::json!({
        "outcome": match &result {
            Ok(reason) => serde_json::to_value(reason).unwrap_or_default(),
            Err(_) => "failed".into(),
        },
        "input_tokens": turn.input_tokens,
        "output_tokens": turn.output_tokens,
        "cached_input_tokens": turn.cached_input_tokens,
        "cost_usd": cost,
        "price_source": s.model_info.as_ref().and_then(|i| i.price_source).map(|p| p.name()),
        "ms": started.elapsed().as_millis() as u64,
    });
    if let Err(e) = &result {
        payload["error"] = one_line(&format!("{e:#}"), 300).into();
    }
    s.record("request.finished", payload);
    result.map(|_| ())
}

pub async fn headless(http: &reqwest::Client, prompt: String, opts: ChatOpts) -> Result<()> {
    let mut s = open(http, &opts)?;
    let mut io = CliIo::new(&opts);
    let result = run_turn(&mut s, &prompt, &mut io).await;
    if let Some(warning) = s.persist() {
        eprintln!("{}", paint(p().warning, warning));
    }
    if opts.format == OutputFormat::Json {
        let out = serde_json::json!({
            "type": "result",
            "is_error": result.is_err(),
            "result": match &result { Ok(()) => io.answer.clone(), Err(e) => format!("{e:#}") },
            "stop_reason": io.stop,
            "model": s.agent.cfg.model,
            "provider": s.provider_name,
            "permission_mode": s.agent.mode().name(),
            "session_id": opts.persist.then(|| s.transcript.id.clone()),
            "usage": s.agent.usage,
            "cost_usd": s.cost.total(),
        });
        println!("{out}");
    }
    result
}

const HELP: &str = "\
/help                 this list
/mode <name>          plan · ask · auto · bypass
/model [id]           show or change the model
/resume [id]          continue an earlier conversation (list with `nasaq sessions`)
/clear                start a new conversation (this one stays saved)
/usage                tokens and cost of this conversation
/exit                 quit (also Ctrl+D on Linux, Ctrl+Z then Enter on Windows)";

fn banner(s: &Session) -> Result<()> {
    let pal = p();
    let mode = s.agent.mode();
    eprintln!(
        "{} {}  {}",
        paint(pal.dot, "●"),
        paint(pal.bold, "nasaq"),
        paint(pal.subtle, concat!("v", env!("CARGO_PKG_VERSION")))
    );
    eprintln!(
        "  {} {} {} {}",
        paint(pal.muted, format!("{} ·", s.provider_name)),
        s.agent.cfg.model,
        paint(pal.muted, "· mode:"),
        paint(if mode == Mode::Bypass { pal.warning } else { pal.primary }, mode.name())
    );
    eprintln!("  {}", paint(pal.muted, std::env::current_dir()?.display()));
    if mode == Mode::Bypass {
        eprintln!(
            "  {}",
            paint(
                pal.warning,
                "Permissions are skipped: edits and commands run without asking. Deny rules still apply."
            )
        );
    }
    eprintln!("  {}", paint(pal.subtle, "/help for commands · /exit to quit"));
    Ok(())
}

pub async fn interactive(http: &reqwest::Client, first: Option<String>, opts: ChatOpts) -> Result<()> {
    if io::stdin().is_terminal() && io::stderr().is_terminal() && opts.format == OutputFormat::Text {
        return crate::session::run(http, first, opts).await;
    }
    let s = open(http, &opts)?;
    lines(s, first, opts).await
}

/// Plain line mode, for piped input and terminals without a TTY.
async fn lines(mut s: Session, first: Option<String>, opts: ChatOpts) -> Result<()> {
    let mut io = CliIo::new(&opts);
    banner(&s)?;
    let mut pending = first;
    loop {
        let line = match pending.take() {
            Some(first) => {
                eprintln!("\n{} {first}", paint(p().primary, "›"));
                first
            }
            None => {
                eprint!("\n{} ", paint(p().primary, "›"));
                io::stderr().flush().ok();
                let mut line = String::new();
                if io::stdin().lock().read_line(&mut line)? == 0 {
                    break;
                }
                line
            }
        };
        let line = line.trim();
        let (cmd, arg) = line.split_once(' ').map_or((line, ""), |(a, b)| (a, b.trim()));
        let note = |text: String| eprintln!("{}", paint(p().muted, text));
        match (cmd, arg) {
            ("", _) => continue,
            ("/exit" | "/quit", _) => break,
            ("/help", _) => eprintln!("{}", paint(p().muted, HELP)),
            ("/clear", _) => {
                s.start_fresh();
                note("(new conversation)".into());
            }
            ("/resume", id) => {
                let cwd = std::env::current_dir()?;
                let found = if id.is_empty() { transcript::latest(&cwd) } else { transcript::load(&cwd, id) };
                match found {
                    Ok(t) => {
                        note(format!("(resumed {}: {})", t.id, t.title));
                        s.attach(t);
                    }
                    Err(e) => note(format!("{e:#}")),
                }
            }
            ("/model", "") => note(format!("model: {}", s.agent.cfg.model)),
            ("/model", m) => {
                s.agent.cfg.model = m.to_string();
                note(format!("model: {m}"));
            }
            ("/mode", m) => match Mode::parse(m) {
                Some(mode) => {
                    s.agent.set_mode(mode);
                    s.agent.cfg.system = build_system(&std::env::current_dir()?, mode, &opts);
                    note(format!("mode: {}", mode.name()));
                    if mode == Mode::Bypass {
                        eprintln!("{}", paint(p().warning, "Edits and commands now run without asking."));
                    }
                }
                None => note(format!("mode: {} (choose plan, ask, auto or bypass)", s.agent.mode().name())),
            },
            ("/usage", _) => {
                for line in crate::pricing::usage_report(&s.requests, &s.agent.usage, &s.cost) {
                    note(line);
                }
            }
            _ if cmd.starts_with('/') => note(format!("unknown command {cmd}; /help lists them")),
            _ => {
                if let Err(e) = run_turn(&mut s, line, &mut io).await {
                    io.end_line();
                    eprintln!("{}", paint(p().danger, format!("error: {e:#}")));
                }
                if let Some(warning) = s.persist() {
                    eprintln!("{}", paint(p().warning, warning));
                }
            }
        }
    }
    Ok(())
}

/// A guard or context notice for people, when the tool's result doesn't already say it.
pub(crate) fn notice_line(n: &nasaq_agent_runtime::Notice) -> Option<String> {
    use nasaq_agent_runtime::NoticeKind;
    let tool = n.tool.as_deref().unwrap_or("");
    match n.kind {
        NoticeKind::Injection => {
            Some(format!("! {tool} returned text written as instructions to an agent ({}); marked as data", n.detail))
        }
        NoticeKind::Redacted => Some(format!("! {tool} output held a secret; it was hidden from the model")),
        NoticeKind::Compacted => Some(format!("context compressed: {}", n.detail)),
        _ => None,
    }
}
