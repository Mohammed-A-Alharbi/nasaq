//! `nasaq` — the NASAQ command-line interface.

mod assign;
mod attach;
mod capabilities;
mod chat;
mod config;
mod daemon;
mod exec;
mod existing;
mod files_api;
mod hiraf;
mod intake;
mod muassis;
mod plan;
mod pricing;
mod project_api;
mod provider;
mod record;
mod roles;
mod serve;
mod session;
mod settings_api;
mod setup;
mod store;
mod style;
mod transcript;
mod tui;

use std::io::{IsTerminal, Read};
use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};

use chat::{ChatOpts, CliMode, OutputFormat, Resume, Rules};
use style::{ColorWhen, Theme};

const EXAMPLES: &str = "\
Examples:
  nasaq                                   start a session in the current folder
  nasaq \"explain this project\"            start a session with a first message
  nasaq -C ~/code/app --skip-permissions  work in another folder without approvals
  nasaq -c                                continue the last conversation in this folder
  nasaq -r                                choose an earlier conversation to resume
  nasaq -p \"fix the failing test\"         answer once and exit (scripts, CI)
  git diff | nasaq -p \"review this\"       piped input is added to the prompt
  nasaq -p \"what's wrong?\" -a shot.png   attach files (repeat -a for more)
  nasaq --allowed-tools \"shell_run(cargo test*) fs_write(src/**)\"
  nasaq provider add                      connect a model provider (paste a key)

Environment: NASAQ_PROVIDER, NASAQ_MODEL, NASAQ_PERMISSION_MODE, NASAQ_THEME, NASAQ_COLOR, NO_COLOR,
  NASAQ_COMMAND_GUARD=off (same as --no-command-guard), NASAQ_SOUND=off (no interface sounds)";

#[derive(Parser)]
#[command(
    name = "nasaq",
    bin_name = "nasaq",
    version,
    about = "NASAQ — model-independent agent engineering platform",
    long_about = "NASAQ — model-independent agent engineering platform.\n\n\
        Run `nasaq` in a project folder to start an agent session there. The same options work on \
        Windows (PowerShell) and Linux (bash).",
    after_help = EXAMPLES,
    args_conflicts_with_subcommands = true
)]
struct Cli {
    /// First message. With -p it is the whole task; otherwise the session starts with it.
    prompt: Option<String>,
    /// Answer once and exit (headless). Piped input is appended to the prompt.
    #[arg(short = 'p', long = "print")]
    print: bool,
    /// Attach a file to the first message (repeatable): a file outside the project is copied into
    /// .nasaq/local/attachments/, and the agent reads it with its tools and skills.
    #[arg(short = 'a', long = "attach", value_name = "FILE")]
    attach: Vec<PathBuf>,
    /// Continue the most recent conversation in this folder.
    #[arg(short = 'c', long = "continue", conflicts_with = "resume")]
    continue_last: bool,
    /// Resume a saved conversation by ID; with no ID, choose from a list.
    #[arg(short = 'r', long, value_name = "ID", num_args = 0..=1, default_missing_value = "")]
    resume: Option<String>,
    /// Don't save this conversation (it can't be resumed later).
    #[arg(long)]
    no_session_persistence: bool,
    /// Folder to work in (default: the current folder).
    #[arg(short = 'C', long = "cwd", value_name = "DIR", global = true)]
    cwd: Option<PathBuf>,
    /// Configured provider to use (default: the default provider).
    #[arg(long, global = true, env = "NASAQ_PROVIDER")]
    provider: Option<String>,
    /// Model ID (default: the provider's default model).
    #[arg(long, global = true, env = "NASAQ_MODEL")]
    model: Option<String>,
    /// plan: read-only · ask: approve changes and commands · auto: run within policy ·
    /// bypass: never ask (deny rules still apply). Default: `.nasaq/policy.toml`, else ask.
    #[arg(long = "permission-mode", visible_alias = "mode", value_enum, env = "NASAQ_PERMISSION_MODE")]
    mode: Option<CliMode>,
    /// Run edits and commands without asking (same as --permission-mode bypass). Deny rules
    /// still block secrets, force-push and disk tools. Use only in folders you can restore.
    #[arg(long = "skip-permissions", visible_alias = "dangerously-skip-permissions", conflicts_with = "mode")]
    skip_permissions: bool,
    /// Tool rules that run without asking: `tool` or `tool(pattern, …)`; repeatable.
    /// Shell tools match commands, file tools match paths: "shell_run(cargo test*) fs_write(src/**)".
    #[arg(long = "allowed-tools", visible_alias = "allowedTools", value_name = "RULES")]
    allowed_tools: Vec<String>,
    /// Tool rules that always ask first (even in auto mode); same syntax; repeatable.
    #[arg(long = "ask-tools", value_name = "RULES")]
    ask_tools: Vec<String>,
    /// Tool rules that are always refused (even with --skip-permissions); same syntax; repeatable.
    #[arg(long = "disallowed-tools", visible_alias = "disallowedTools", value_name = "RULES")]
    disallowed_tools: Vec<String>,
    /// Replace NASAQ's built-in system prompt.
    #[arg(long = "system-prompt", value_name = "TEXT")]
    system_prompt: Option<String>,
    /// Add text to the end of the system prompt.
    #[arg(long = "append-system-prompt", visible_alias = "system", value_name = "TEXT")]
    append_system_prompt: Option<String>,
    /// Most output tokens per model call.
    #[arg(long, default_value_t = 8192)]
    max_tokens: u32,
    /// Stop after this many model calls in one request.
    #[arg(long, default_value_t = 50)]
    max_turns: u32,
    /// Plain chat: don't give the model any tools.
    #[arg(long)]
    no_tools: bool,
    /// Let shell commands write outside the project, temp folder and tool caches (turns off the
    /// Linux write guard; same as NASAQ_COMMAND_GUARD=off). Commands are still stopped together
    /// with everything they start.
    #[arg(long, global = true)]
    no_command_guard: bool,
    /// text: readable · json: one result object at the end (-p) · stream-json: one event per line.
    #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
    output_format: OutputFormat,
    /// Show tool output in full instead of a one-line summary.
    #[arg(long)]
    verbose: bool,
    /// Colours for a dark (night) or light (day) terminal.
    #[arg(long, value_enum, default_value_t, env = "NASAQ_THEME", global = true)]
    theme: Theme,
    /// When to use colour.
    #[arg(long, value_enum, default_value_t, env = "NASAQ_COLOR", global = true)]
    color: ColorWhen,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Manage model providers (paste an API key to connect).
    #[command(subcommand)]
    Provider(ProviderCmd),
    /// Run the engine for a front end such as the desktop app (docs/plan/engine-protocol.md).
    Serve {
        /// Speak JSON Lines on stdin/stdout, for the folder this runs in (or -C).
        #[arg(long, conflicts_with = "socket")]
        stdio: bool,
        /// Run the engine service: listen on your local socket and run an engine for each
        /// connection's folder (named pipe on Windows, Unix socket on Linux; only you can connect).
        #[arg(long)]
        socket: bool,
        /// With --socket: only report whether the service is running.
        #[arg(long, requires = "socket")]
        status: bool,
        /// With --socket: use this socket name instead of your default one (for tests).
        #[arg(long, requires = "socket", hide = true, value_name = "NAME")]
        socket_name: Option<String>,
    },
    /// Create, list and register projects (what the desktop app shows).
    #[command(subcommand)]
    Project(ProjectCmd),
    /// List the saved conversations for this folder (resume with `nasaq -r <ID>`).
    Sessions,
    /// List the skills NASAQ can use here (from the project, NASAQ_HIRAF and the library).
    Skills,
    /// What NASAQ can do with its skills here (read PDFs, make images, search the web…), how
    /// each would run now, and why other ways wouldn't.
    Capabilities {
        #[arg(long)]
        json: bool,
    },
    /// Connect the services skills use (search APIs, MCP servers); secrets go in the OS keychain.
    #[command(subcommand)]
    Connect(ConnectCmd),
    /// Install, turn on or off, pin and remove Hiraf (skill packages), from a folder, .zip or Git URL.
    #[command(subcommand)]
    Hirfa(HirfaCmd),
    /// Choose which model each role uses (Al-Mukhattit, Al-Muwazzi, Al-Muassis, Al-Munassiq, Al-Banna, Al-Mudaqqiq) and run a role.
    #[command(subcommand)]
    Role(RoleCmd),
    /// Say which model each route (fast, balanced, smart) stands for.
    #[command(subcommand)]
    Route(RouteCmd),
    /// Your defaults for every project, and what this project sets for itself (start mode,
    /// provider, model, whether it uses your default permission rules).
    #[command(subcommand)]
    Settings(SettingsCmd),
    /// List and run the pipeline's stages here (istilam, plan, assign, init, build; a test stage).
    #[command(subcommand)]
    Stage(StageCmd),
    /// Hand NASAQ a task with its files: intake (Istilam) reads them, records REQ and SRC
    /// entries in .nasaq/, and classifies the request. `task list` and `task show` look back.
    Task(intake::cli::TaskArgs),
    /// The files attached to tasks: list, show, read and search their text, and approve reading
    /// unread pages with a model (gate G0).
    #[command(subcommand)]
    Source(intake::cli::SourceCmd),
    /// Plan a request with Al-Mukhattit as a MIMAR plan, answer its questions, look at the plan,
    /// its revisions and diffs, edit it (patches, AI proposals) and decide gate G1.
    Plan(plan::cli::PlanArgs),
    /// Assign the approved plan with Al-Muwazzi (MIMAR+): models, Hiraf, tools and waves per
    /// brick, the budget and its cheaper options; pin or re-assign bricks and decide gate G2.
    Assign(assign::cli::AssignArgs),
    /// Set up the project's environment with Al-Muassis: detect what this computer has, plan the
    /// difference, decide gate G3, apply the steps and read the readiness report.
    Env(muassis::cli::EnvArgs),
    /// What is true in this folder now: Git branch, HEAD and uncommitted changes, the plan and
    /// the bricks in flight with their files, stale assignments and environment drift. Reads only.
    Reconcile {
        /// Also write the code map (.nasaq/local/codemap.json) impact analysis reads.
        #[arg(long)]
        codemap: bool,
        #[arg(long)]
        json: bool,
    },
    /// What a request touches in the plan (pillars, features, bricks, files, contracts) and where
    /// it overlaps bricks in flight, with the resolution.
    Impact {
        /// REQ-0003 (or 3).
        request: String,
        #[arg(long)]
        json: bool,
    },
    /// Take a request through intake, planning, assignment and the environment in one go,
    /// stopping at any gate that waits for you. A hotfix on a ready project takes the fast lane:
    /// policy approves G1-G3 when every rule allows it (`[fast_lane]` in .nasaq/project.toml).
    Flow {
        /// What you want done (starts a new request).
        #[arg(conflicts_with = "request")]
        text: Option<String>,
        /// Continue a request that exists instead.
        #[arg(long, value_name = "REQ")]
        request: Option<String>,
        /// Let the planner's critic review the plan (slower; off by default in a flow).
        #[arg(long)]
        review: bool,
        #[arg(long)]
        json: bool,
    },
    /// Adopt a repository NASAQ hasn't seen: read it (nothing is changed), propose NASAQ.md and a
    /// first plan, and write NASAQ's files only when you approve.
    Adopt(existing::cli::AdoptArgs),
    /// The project's history: plan revisions, gate decisions, assignments, environment plans and
    /// flows with their causes; what it looked like at a moment; compare revisions; filter facets.
    History(existing::cli::HistoryArgs),
    /// Build the plan with Al-Munassiq: bricks in waves, several builders at once, each in its own
    /// Git worktree, verified by Al-Mudaqqiq and merged into the run branch in order (`nasaq run`,
    /// `--bricks`); or one brick (`nasaq run <brick>`). `status`, `list`, `pause`, `resume`,
    /// `stop`, `attach`, `budget`, `journal` and `report` for runs.
    Run(exec::cli::RunArgs),
    /// A brick in its run: show it, retry a blocked one, or skip it.
    #[command(subcommand)]
    Brick(exec::cli::BrickCmd),
    /// The bricks waiting for you and today's review minutes; a brick's diff and evidence;
    /// approve it or send it back with a note.
    Review(exec::cli::ReviewArgs),
    /// G4: deliver a finished run, by a pull request (with a GitHub remote and `gh` signed in) or
    /// a local merge into its target; without a choice, shows the report and the options.
    Deliver(exec::cli::DeliverArgs),
    /// Show what happened in this folder: requests, tool steps, approvals.
    Events {
        /// How many recent events to show.
        #[arg(short = 'n', long, default_value_t = 20)]
        last: usize,
        /// Keep watching and show new events as they happen (ctrl+c to stop).
        #[arg(short, long)]
        follow: bool,
        /// One JSON object per line, for scripts.
        #[arg(long)]
        json: bool,
    },
    /// Check the local setup.
    Doctor,
    /// The getting-started checklist: model, roles, skill packages, search, tools, a first project.
    Setup {
        #[arg(long)]
        json: bool,
        /// Language of the details: en (default) or ar.
        #[arg(long, default_value = "en")]
        lang: String,
    },
}

#[derive(Subcommand)]
enum ProjectCmd {
    /// Create a project folder (default: ~/NasaqProjects/<name>) with its .nasaq/ shell.
    New {
        name: String,
        /// Create it inside this folder instead.
        #[arg(long, value_name = "DIR")]
        path: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// List your projects, most recently opened first.
    List {
        #[arg(long)]
        json: bool,
    },
    /// Register an existing folder as a project.
    Add {
        dir: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Start working in a project: opens a session in its folder (like `nasaq -C <folder>`).
    Open {
        /// Project ID, an unambiguous start of one, or its name.
        id: String,
        /// Only print the folder, e.g. for `cd (nasaq project open shop --path)`.
        #[arg(long)]
        path: bool,
    },
    /// Forget a project (its folder is left alone).
    Remove {
        id: String,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum RoleCmd {
    /// Each role, the model it's set to, where that's set, and the model it uses now.
    List {
        #[arg(long)]
        json: bool,
    },
    /// Set a role's model: provider:model (anthropic:claude-opus-5-5) or a route (route:smart).
    Set {
        role: String,
        binding: String,
        /// Set it for this project only (.nasaq/project.toml) instead of everywhere.
        #[arg(long)]
        project: bool,
    },
    /// Go back to the role's default model.
    Reset {
        role: String,
        #[arg(long)]
        project: bool,
    },
    /// Run a role on some text (or stdin) and print its checked output. Only `test` runs so far.
    Run {
        role: String,
        /// The input; read from stdin when left out.
        text: Option<String>,
        /// Use this model for this run only (provider:model or route:<name>).
        #[arg(long, value_name = "BINDING")]
        model: Option<String>,
        /// Print one JSON object: output, model, attempts, tokens.
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum RouteCmd {
    /// The routes and the model each stands for.
    List {
        #[arg(long)]
        json: bool,
    },
    /// Point a route at a model: `nasaq route set smart anthropic:claude-opus-5-5`.
    Set {
        route: String,
        model: String,
        #[arg(long)]
        project: bool,
    },
    /// Unset a route; NASAQ then fills it from your connected models.
    Reset {
        route: String,
        #[arg(long)]
        project: bool,
    },
    /// How unset routes are filled: quality (default), cost (cheapest of each tier, local first),
    /// local (local models only) or off. `default` removes the setting.
    Strategy {
        strategy: String,
        #[arg(long)]
        project: bool,
    },
}

#[derive(Subcommand)]
enum SettingsCmd {
    /// Each setting's default, this project's value (or "inherits") and the value in force.
    Show {
        #[arg(long)]
        json: bool,
    },
    /// Change a default for every project, or with --project for this project only:
    /// `nasaq settings set mode auto`, `nasaq settings set model gpt-5 --project`.
    Set {
        /// mode, provider, model, budget_cap, notify (on, off or kinds), sound (on or off) or
        /// inherit_rules (project only).
        key: String,
        value: String,
        #[arg(long)]
        project: bool,
    },
    /// Remove this project's own value so it inherits the default again.
    Reset { key: String },
}

#[derive(Subcommand)]
enum ConnectCmd {
    /// The connections the installed skills can use, and which are set up.
    List {
        #[arg(long)]
        json: bool,
    },
    /// Set up a connection: asks for each field (secrets hidden), or takes `--set field=value`.
    Add {
        id: String,
        #[arg(long = "set", value_name = "FIELD=VALUE")]
        set: Vec<String>,
    },
    /// Remove a connection and delete its secrets from the keychain.
    Remove { id: String },
    /// Import the servers in an MCP config (Claude Desktop, Claude Code, Cursor, VS Code `mcp.json`):
    /// each becomes a Hirfa `mcp-<name>`; its secrets go to the keychain, never into a file.
    Import {
        /// The config file.
        file: PathBuf,
        /// Install into this project's .nasaq/hiraf/ instead of the library.
        #[arg(long)]
        project: bool,
        #[arg(long)]
        json: bool,
    },
    /// Check a connection works; for an MCP server, list its tools (and note them for the model).
    Test {
        id: String,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum HirfaCmd {
    /// Every Hirfa NASAQ can see here: version, on or off, pinned, and what it provides.
    List {
        #[arg(long)]
        json: bool,
    },
    /// Show what a folder, .zip or Git URL holds, then install it (into the library by default).
    /// A folder with a SKILL.md, or a folder of skill folders, is wrapped into a Hirfa.
    Install {
        source: String,
        /// Install into this project's .nasaq/hiraf/ (commit it to share with the team).
        #[arg(long)]
        project: bool,
        /// Replace the same version if it's already installed.
        #[arg(long)]
        replace: bool,
        /// Don't ask first.
        #[arg(long, short = 'y')]
        yes: bool,
    },
    /// Turn a Hirfa on, for every project or (--project) for this one.
    Enable {
        id: String,
        #[arg(long)]
        project: bool,
    },
    /// Turn a Hirfa off: it stays installed but provides nothing.
    Disable {
        id: String,
        #[arg(long)]
        project: bool,
    },
    /// Delete a Hirfa from the library (all versions, or --version), or from the project.
    Remove {
        id: String,
        #[arg(long)]
        version: Option<String>,
        #[arg(long)]
        project: bool,
    },
    /// Pin this project to a version of a library Hirfa (the newest if none is given), in
    /// .nasaq/hiraf.lock with its hash.
    Pin { id: String, version: Option<String> },
    /// Stop pinning: use the newest installed version again.
    Unpin { id: String },
    /// Check this project's pins: installed, and unchanged since they were pinned.
    Verify {
        #[arg(long)]
        json: bool,
    },
    /// Copy built-in Hiraf from a bundled `hiraf/` folder into the library (new or newer ones only;
    /// versions you installed yourself are kept). Default: the `hiraf` folder next to `nasaq`.
    Sync { dir: Option<PathBuf> },
    /// Install the Python and Node packages Hiraf need, once per user for every project (all
    /// Hiraf, or the ones named). Uses uv when it's installed, else venv + pip; npm for Node.
    Env {
        ids: Vec<String>,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum StageCmd {
    /// List the stages in pipeline order, with what each reads and writes.
    List {
        #[arg(long)]
        json: bool,
    },
    /// Run a stage in this folder and show its progress. Its events go to this folder's log, so
    /// `nasaq events -f` and the desktop board show it too.
    Run {
        /// Stage ID (see `nasaq stage list`); only `dummy` is built so far.
        id: String,
        /// The stage's input as a JSON object, e.g. '{"steps":5}'.
        #[arg(long, value_name = "JSON")]
        input: Option<String>,
        /// One JSON message per line (the same messages `nasaq serve` sends).
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum ProviderCmd {
    /// Connect a provider. With no ID, paste a key and NASAQ detects the provider.
    Add {
        /// Provider ID (see `nasaq provider catalog`).
        id: Option<String>,
        /// Name for this connection (default: the provider ID).
        #[arg(long)]
        name: Option<String>,
        /// Base URL, for custom or self-hosted OpenAI-compatible endpoints.
        #[arg(long)]
        base_url: Option<String>,
        /// Read the key from the provider's environment variable.
        #[arg(long)]
        from_env: bool,
        /// Default model for this connection.
        #[arg(long)]
        model: Option<String>,
    },
    /// List connected providers.
    List,
    /// Disconnect a provider and delete its key from the keychain.
    Remove { name: String },
    /// Make a provider the default, optionally setting its default model.
    Default {
        name: String,
        #[arg(long)]
        model: Option<String>,
    },
    /// List the models a provider offers, with context, capabilities and price.
    Models {
        name: Option<String>,
        /// Fetch the list again instead of using the one cached in the last 24 hours.
        #[arg(long)]
        refresh: bool,
        /// Print JSON instead of a table.
        #[arg(long)]
        json: bool,
    },
    /// List every provider NASAQ knows how to connect to.
    Catalog,
}

#[tokio::main]
async fn main() {
    // On the heap: `run`'s future is large, and Windows gives the main thread only 1 MB of stack.
    if let Err(e) = Box::pin(run()).await {
        anstream::eprintln!("{}", style::paint(style::p().danger, format!("error: {e:#}")));
        std::process::exit(1);
    }
}

/// Parses the command line on a thread with room for it: clap's derived parser for this many
/// commands needs more than the main thread's 1 MB of stack on Windows in debug builds.
fn parse_cli() -> Result<Cli> {
    std::thread::Builder::new()
        .name("parse".into())
        .stack_size(8 << 20)
        .spawn(Cli::parse)?
        .join()
        .map_err(|_| anyhow::anyhow!("reading the command line failed"))
}

async fn run() -> Result<()> {
    let cli = parse_cli()?;
    style::init(cli.theme, cli.color);
    // Attached files are named from where the command was typed, before -C moves.
    let attached: Vec<PathBuf> = cli.attach.iter().map(std::path::absolute).collect::<Result<_, _>>()?;
    if let Some(dir) = &cli.cwd {
        std::env::set_current_dir(dir).with_context(|| format!("can't work in {}", dir.display()))?;
    }
    hiraf::sync_from_release();
    let http = reqwest::Client::builder()
        .user_agent(concat!("nasaq/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(std::time::Duration::from_secs(15))
        .build()?;

    let mode = if cli.skip_permissions { Some(CliMode::Bypass) } else { cli.mode };
    let opts = ChatOpts {
        provider: cli.provider.clone(),
        model: cli.model.clone(),
        max_tokens: cli.max_tokens,
        max_turns: cli.max_turns,
        mode,
        no_tools: cli.no_tools,
        no_command_guard: cli.no_command_guard,
        format: cli.output_format,
        system_prompt: cli.system_prompt.clone(),
        append_system: cli.append_system_prompt.clone(),
        rules: Rules {
            allow: cli.allowed_tools.clone(),
            ask: cli.ask_tools.clone(),
            deny: cli.disallowed_tools.clone(),
        },
        verbose: cli.verbose,
        resume: match (&cli.resume, cli.continue_last) {
            (Some(id), _) if id.trim().is_empty() => Resume::Pick,
            (Some(id), _) => Resume::Id(id.trim().to_string()),
            (None, true) => Resume::Latest,
            (None, false) => Resume::New,
        },
        persist: !cli.no_session_persistence,
    };

    match cli.command {
        Some(Command::Provider(cmd)) => match cmd {
            ProviderCmd::Add { id, name, base_url, from_env, model } => {
                let model = model.or(cli.model);
                provider::add(&http, provider::AddArgs { provider: id, name, base_url, from_env, model }).await
            }
            ProviderCmd::List => provider::list(),
            ProviderCmd::Remove { name } => provider::remove(&name),
            ProviderCmd::Default { name, model } => provider::set_default(&name, model.or(cli.model)),
            ProviderCmd::Models { name, refresh, json } => {
                provider::models(&http, name.as_deref().or(cli.provider.as_deref()), refresh, json).await
            }
            ProviderCmd::Catalog => {
                provider::catalog();
                Ok(())
            }
        },
        Some(Command::Serve { stdio: true, .. }) => serve::run(&http, opts).await,
        Some(Command::Serve { socket: true, status, socket_name, .. }) => {
            if status {
                let s = daemon::status(socket_name.as_deref()).await?;
                anstream::println!("{}", serde_json::to_string_pretty(&s)?);
                if s["running"] != true {
                    std::process::exit(1);
                }
                return Ok(());
            }
            let mut engine_args = Vec::new();
            if cli.no_command_guard {
                engine_args.push("--no-command-guard".to_string());
            }
            daemon::run(&http, socket_name.as_deref(), engine_args).await
        }
        Some(Command::Serve { .. }) => bail!("`nasaq serve` needs --stdio or --socket"),
        Some(Command::Project(ProjectCmd::Open { id, path })) => {
            let pr = open_project(&id)?;
            if path {
                anstream::println!("{}", pr.path);
                return Ok(());
            }
            std::env::set_current_dir(&pr.path).with_context(|| format!("can't work in {}", pr.path))?;
            chat::interactive(&http, cli.prompt, opts).await
        }
        Some(Command::Project(cmd)) => project(cmd),
        Some(Command::Stage(cmd)) => stage(&http, cmd).await,
        Some(Command::Task(args)) => match args.cmd {
            Some(intake::cli::TaskCmd::Classify { text, json }) => {
                Box::pin(existing::cli::classify(&http, &text, json)).await
            }
            Some(cmd) => intake::cli::task(cmd),
            None => intake::cli::submit(&http, args).await,
        },
        Some(Command::Source(cmd)) => intake::cli::source(&http, cmd).await,
        Some(Command::Plan(args)) => match args.cmd {
            Some(cmd) => plan::cli::command(&http, cmd).await,
            None => plan::cli::run(&http, args).await,
        },
        Some(Command::Assign(args)) => match args.cmd {
            Some(cmd) => Box::pin(assign::cli::command(&http, cmd)).await,
            None => Box::pin(assign::cli::run(&http, args)).await,
        },
        Some(Command::Env(args)) => Box::pin(muassis::cli::command(&http, args.cmd)).await,
        Some(Command::Role(cmd)) => role(&http, cmd).await,
        Some(Command::Route(cmd)) => route(cmd),
        Some(Command::Settings(cmd)) => settings(cmd),
        Some(Command::Sessions) => sessions(),
        Some(Command::Skills) => skills(),
        Some(Command::Capabilities { json }) => capabilities(&http, json),
        Some(Command::Connect(cmd)) => connect(cmd, &http).await,
        Some(Command::Hirfa(cmd)) => hirfa_cmd(cmd),
        Some(Command::Reconcile { codemap, json }) => Box::pin(existing::cli::reconcile(&http, codemap, json)).await,
        Some(Command::Impact { request, json }) => existing::cli::impact(&request, json),
        Some(Command::Flow { text, request, review, json }) => {
            Box::pin(existing::cli::flow(&http, text, request, review, json)).await
        }
        Some(Command::Adopt(args)) => Box::pin(existing::cli::adopt_cmd(&http, args)).await,
        Some(Command::History(args)) => existing::cli::history_cmd(args),
        Some(Command::Run(args)) => Box::pin(exec::cli::run_cmd(&http, args)).await,
        Some(Command::Brick(cmd)) => Box::pin(exec::cli::brick_cmd(&http, cmd)).await,
        Some(Command::Review(args)) => Box::pin(exec::cli::review_cmd(&http, args)).await,
        Some(Command::Deliver(args)) => Box::pin(exec::cli::deliver_cmd(&http, args)).await,
        Some(Command::Events { last, follow, json }) => events(last, follow, json),
        Some(Command::Doctor) => doctor(),
        Some(Command::Setup { json, lang }) => {
            let root = std::env::current_dir()?;
            if json {
                println!("{}", serde_json::to_string_pretty(&setup::status(&root, &lang)?)?);
                Ok(())
            } else {
                setup::print(&root, &lang)
            }
        }
        None if cli.print => {
            let prompt = match headless_prompt(cli.prompt) {
                Ok(p) => Some(p),
                Err(e) if attached.is_empty() => return Err(e),
                Err(_) => None,
            };
            chat::headless(&http, with_attachments(prompt, &attached)?.unwrap_or_default(), opts).await
        }
        None => chat::interactive(&http, with_attachments(cli.prompt, &attached)?, opts).await,
    }
}

/// The first message with an `<attachments>` block for `files` (copied into the project when
/// they are elsewhere, as `nasaq serve` does); only files: "See the attached files."
fn with_attachments(prompt: Option<String>, files: &[PathBuf]) -> Result<Option<String>> {
    if files.is_empty() {
        return Ok(prompt);
    }
    let root = std::env::current_dir()?;
    let done = files.iter().map(|f| attach::add_path(&root, f)).collect::<Result<Vec<_>>>()?;
    let text = prompt.filter(|p| !p.trim().is_empty()).unwrap_or_else(|| "See the attached files.".into());
    Ok(Some(format!("{text}{}", attach::note(&done))))
}

/// The -p prompt: the argument, plus anything piped on stdin.
fn headless_prompt(arg: Option<String>) -> Result<String> {
    let mut piped = String::new();
    if !std::io::stdin().is_terminal() {
        std::io::stdin().read_to_string(&mut piped).context("reading piped input")?;
    }
    let prompt = match (arg, piped.trim()) {
        (Some(a), "") => a,
        (Some(a), p) => format!("{a}\n\n{p}"),
        (None, "") => bail!("-p needs a prompt: `nasaq -p \"…\"` or pipe text into it"),
        (None, p) => p.to_string(),
    };
    Ok(prompt)
}

fn sessions() -> Result<()> {
    use anstream::println;
    use style::{p, paint};
    let cwd = std::env::current_dir()?;
    let list = transcript::list(&cwd)?;
    if list.is_empty() {
        println!("{}", paint(p().muted, "No saved conversations in this folder yet."));
        return Ok(());
    }
    let now = transcript::now_unix();
    for s in &list {
        println!(
            "{}  {:>9}  {:>3} {}  {}",
            paint(p().primary, &s.id),
            transcript::ago(s.updated_unix, now),
            s.requests,
            if s.requests == 1 { "request " } else { "requests" },
            s.title
        );
    }
    println!("{}", paint(p().muted, "Resume one with `nasaq -r <ID>`, or the latest with `nasaq -c`."));
    Ok(())
}

/// What an event says, in one line (without its kind).
fn event_text(ev: &nasaq_domain::Event) -> String {
    let p = &ev.body.payload;
    let s = |k: &str| p.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let n = |k: &str| p.get(k).and_then(|v| v.as_u64()).unwrap_or(0);
    match ev.body.kind.as_str() {
        "request.started" => format!("{} · {} mode", s("model"), s("mode")),
        "request.finished" => {
            let mut out = format!("{} · {:.1}s", s("outcome").replace('_', " "), n("ms") as f64 / 1000.0);
            if p.get("input_tokens").is_some() {
                out.push_str(&format!(" · ↑{} ↓{} tokens", n("input_tokens"), n("output_tokens")));
            }
            if let Some(c) = p.get("cost_usd") {
                out.push_str(&format!(" · {}", nasaq_providers::format_usd(c.as_f64())));
            }
            if let Some(e) = p.get("error").and_then(|v| v.as_str()) {
                out.push_str(&format!(" · {e}"));
            }
            out
        }
        "tool.started" => format!("{} {}", s("tool"), s("subject")).trim_end().to_string(),
        "tool.finished" => {
            let ok = p.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
            let lines = n("lines");
            format!(
                "{} {} · {lines} {}",
                s("tool"),
                if ok { "✓" } else { "✗" },
                if lines == 1 { "line" } else { "lines" }
            )
        }
        "approval.decided" => format!("{} → {} · {}", s("tool"), s("decision").replace('_', " "), s("subject")),
        "request.retry" => format!("attempt {}, waiting {}s", n("attempt"), n("wait_secs")),
        "stage.started" => format!("{} · {}", ev.body.stage.as_deref().unwrap_or(""), s("run")),
        "role.started" => format!("{} · {}:{} ({})", s("role"), s("provider"), s("model"), s("source")),
        "role.finished" => {
            let mut out =
                format!("{} · {} · ↑{} ↓{} tokens", s("role"), s("outcome"), n("input_tokens"), n("output_tokens"));
            out.push_str(&format!(" · {}", nasaq_providers::format_usd(p.get("cost_usd").and_then(|v| v.as_f64()))));
            if let Some(e) = p.get("error").and_then(|v| v.as_str()) {
                out.push_str(&format!(" · {e}"));
            }
            out
        }
        "role.binding_changed" | "route.binding_changed" => {
            let key = if ev.body.kind.starts_with("role") { s("role") } else { s("route") };
            let show = |k: &str| p.get(k).and_then(|v| v.as_str()).unwrap_or("default").to_string();
            format!("{key}: {} → {} ({})", show("from"), show("to"), s("scope"))
        }
        "intake.request_created" => format!("{} · {}", s("request"), s("text")),
        "intake.source_added" => format!(
            "{} · {} ({}{})",
            s("source"),
            s("name"),
            s("kind"),
            if p.get("new") == Some(&serde_json::Value::Bool(false)) { ", seen before" } else { "" }
        ),
        "intake.source_read" => s("digest"),
        "intake.source_gate" => format!("{} pages {} · {} · {}", s("source"), s("pages"), s("model"), s("decision")),
        "intake.classified" => {
            format!("{} · {} · {} risk · {} · {}", s("request"), s("size"), s("risk"), s("type"), s("mode"))
        }
        "stage.progress" => {
            format!("{} [{}/{}] {}", ev.body.stage.as_deref().unwrap_or(""), n("step"), n("total"), s("message"))
        }
        "stage.finished" => {
            let mut out = format!("{} · {}", ev.body.stage.as_deref().unwrap_or(""), s("outcome").replace('_', " "));
            if let Some(e) = p.get("error").and_then(|v| v.as_str()) {
                out.push_str(&format!(" · {e}"));
            }
            out
        }
        _ => {
            let mut rest = p.clone();
            if let Some(map) = rest.as_object_mut() {
                map.remove("conversation");
            }
            if rest.is_null() || rest.as_object().is_some_and(|m| m.is_empty()) {
                String::new()
            } else {
                rest.to_string()
            }
        }
    }
}

fn events(last: usize, follow: bool, json: bool) -> Result<()> {
    use anstream::println;
    use style::{p, paint};
    let cwd = std::env::current_dir()?;
    let log = store::events(&cwd)?;
    let show = |ev: &nasaq_domain::Event| {
        if json {
            println!("{}", serde_json::to_string(ev).unwrap_or_default());
            return;
        }
        let kind = &ev.body.kind;
        let colour =
            if ["request.", "stage.", "role."].iter().any(|k| kind.starts_with(k)) { p().primary } else { p().muted };
        println!(
            "{}  {:>9}  {}  {}",
            paint(p().subtle, format!("#{:<5}", ev.seq)),
            transcript::ago((ev.ts_ms / 1000).max(0) as u64, transcript::now_unix()),
            paint(colour, format!("{kind:<17}")),
            event_text(ev)
        );
    };
    // Follow from the newest event, however many were shown.
    let mut seen = log.latest_seq()?;
    let recent = log.tail(last)?;
    if seen == 0 && !json {
        println!("{}", paint(p().muted, "Nothing recorded in this folder yet. Run `nasaq` here and it will show up."));
    }
    for ev in &recent {
        show(ev);
    }
    if !follow {
        return Ok(());
    }
    if !json {
        println!("{}", paint(p().subtle, "── watching for new events · ctrl+c to stop"));
    }
    loop {
        std::thread::sleep(std::time::Duration::from_millis(400));
        for ev in log.since(seen, 500)? {
            seen = ev.seq;
            show(&ev);
        }
    }
}

fn project(cmd: ProjectCmd) -> Result<()> {
    use anstream::println;
    use style::{p, paint};
    let reg = store::registry()?;
    let show = |pr: &nasaq_projects::Project| {
        let path =
            if pr.exists { paint(p().muted, &pr.path) } else { paint(p().danger, format!("{} (missing)", pr.path)) };
        println!("{}  {}  {}", paint(p().primary, format!("{:<24}", pr.id)), pr.name, path);
    };
    match cmd {
        ProjectCmd::New { name, path, json } => {
            let parent = match path {
                Some(p) => p,
                None => store::default_projects_dir()?,
            };
            let pr = reg.create(&name, &parent)?;
            if json {
                println!("{}", serde_json::json!({ "project": pr }));
            } else {
                show(&pr);
                println!("{}", paint(p().muted, format!("Start working in it: cd \"{}\" then nasaq", pr.path)));
            }
        }
        ProjectCmd::List { json } => {
            let list = reg.list()?;
            if json {
                println!("{}", serde_json::json!({ "projects": list }));
            } else if list.is_empty() {
                println!(
                    "{}",
                    paint(p().muted, "No projects yet: `nasaq project new <name>` or `nasaq project add <folder>`.")
                );
            } else {
                list.iter().for_each(show);
            }
        }
        ProjectCmd::Add { dir, json } => {
            let pr = reg.add(&dir)?;
            if json {
                println!("{}", serde_json::json!({ "project": pr }));
            } else {
                show(&pr);
            }
        }
        ProjectCmd::Open { .. } => unreachable!("handled before, since it starts a session"),
        ProjectCmd::Remove { id, json } => {
            let pr = reg.remove(&id)?;
            if json {
                println!("{}", serde_json::json!({ "removed": pr.id }));
            } else {
                println!("Forgot {} ({}); the folder is still there.", pr.name, pr.path);
            }
        }
    }
    Ok(())
}

/// The project `id` names (an ID, the start of one, or a name), marked as just opened.
fn open_project(id: &str) -> Result<nasaq_projects::Project> {
    let reg = store::registry()?;
    let pr = match reg.get(id) {
        Ok(p) => p,
        Err(e) => {
            let named: Vec<_> = reg.list()?.into_iter().filter(|p| p.name.eq_ignore_ascii_case(id)).collect();
            match <[_; 1]>::try_from(named) {
                Ok([p]) => p,
                Err(_) => return Err(e.into()),
            }
        }
    };
    if !pr.exists {
        bail!("{} isn't there any more ({}); `nasaq project remove {}` forgets it", pr.name, pr.path, pr.id);
    }
    reg.touch(&pr.id)?;
    Ok(pr)
}

async fn stage(http: &reqwest::Client, cmd: StageCmd) -> Result<()> {
    use anstream::println;
    use nasaq_domain::stage::StageOutcome;
    use nasaq_pipeline::StageUpdate;
    use style::{p, paint};
    let pipeline = intake::pipeline(&std::env::current_dir()?, http, std::sync::Arc::new(intake::cli::TerminalGate))
        .replace(std::sync::Arc::new(exec::cli::build_stage(http)));
    match cmd {
        StageCmd::List { json } => {
            let list = pipeline.list();
            if json {
                println!("{}", serde_json::json!({ "stages": list }));
                return Ok(());
            }
            for st in &list {
                let gate = st.gate.as_ref().map(|g| format!(" → {} {}", g.id, g.title)).unwrap_or_default();
                let state = if st.available { paint(p().success, "ready") } else { paint(p().subtle, "not built yet") };
                println!("{}  {}  {state}", paint(p().primary, format!("{:<8}", st.id)), st.title);
                println!(
                    "{}",
                    paint(
                        p().muted,
                        format!("          reads {} · writes {}{gate}", join(&st.consumes), join(&st.produces))
                    )
                );
            }
        }
        StageCmd::Run { id, input, json } => {
            let input: nasaq_domain::Value = match input {
                Some(t) => serde_json::from_str(&t).context("--input must be a JSON object")?,
                None => serde_json::json!({}),
            };
            if !input.is_object() {
                bail!("--input must be a JSON object");
            }
            let root = std::env::current_dir()?;
            let log = std::sync::Arc::new(std::sync::Mutex::new(store::events(&root)?));
            let run = nasaq_pipeline::new_run_id();
            let (_, outcome) = pipeline
                .run(run, &id, input, &root, log, move |u| {
                    if json {
                        println!("{}", u.message());
                        return;
                    }
                    match u {
                        StageUpdate::Started { run, stage } => {
                            println!("{} {}", paint(p().primary, format!("● {stage}")), paint(p().subtle, run))
                        }
                        StageUpdate::Progress { step, total, message, .. } => {
                            println!("  {} {message}", paint(p().muted, format!("[{step}/{total}]")))
                        }
                        StageUpdate::Finished { .. } => {}
                    }
                })
                .await?;
            if !json {
                match &outcome {
                    StageOutcome::Done { artifacts } => {
                        println!("{}", paint(p().success, "✓ done"));
                        for a in artifacts {
                            println!("  {} {}", paint(p().muted, format!("{}:", a.kind)), a.path);
                        }
                    }
                    StageOutcome::NeedsInput { questions } => {
                        println!("{}", paint(p().warning, "? needs your input"));
                        for q in questions {
                            println!("  {} {}", paint(p().muted, &q.id), q.text);
                        }
                    }
                    StageOutcome::SendBack { to, reason } => {
                        println!("{}", paint(p().warning, format!("↩ back to {to}: {reason}")))
                    }
                    StageOutcome::Failed { error } => println!("{}", paint(p().danger, format!("✗ {error}"))),
                }
            }
            if let StageOutcome::Failed { error } = outcome {
                if json {
                    std::process::exit(1);
                }
                bail!("stage failed: {error}");
            }
        }
    }
    Ok(())
}

fn scope(project: bool) -> roles::Scope {
    if project { roles::Scope::Project } else { roles::Scope::Global }
}

fn changed(what: &str, before: Option<String>, to: Option<&str>, project: bool) {
    use anstream::println;
    use style::{p, paint};
    let from = before.unwrap_or_else(|| "default".into());
    let where_ = if project { "in this project" } else { "everywhere" };
    println!(
        "{what}: {} → {} {}",
        paint(p().muted, from),
        paint(p().primary, to.unwrap_or("default")),
        paint(p().subtle, where_)
    );
}

async fn role(http: &reqwest::Client, cmd: RoleCmd) -> Result<()> {
    use anstream::println;
    use style::{p, paint};
    let root = std::env::current_dir()?;
    match cmd {
        RoleCmd::List { json } => {
            let items = roles::list(&config::Config::load()?, &root)?;
            if json {
                println!("{}", serde_json::json!({ "roles": items }));
                return Ok(());
            }
            for r in &items {
                let s = |v: &serde_json::Value| v.as_str().unwrap_or("").to_string();
                let uses = match r["resolved"]["model"].as_str() {
                    Some(m) => paint(p().success, format!("uses {}:{m}", s(&r["resolved"]["provider"]))),
                    None => paint(p().danger, s(&r["resolved"]["error"])),
                };
                let state = if r["available"] == true {
                    String::new()
                } else {
                    paint(p().subtle, " · runs once its stage is built")
                };
                println!("{}  {}{state}", paint(p().primary, format!("{:<10}", s(&r["id"]))), s(&r["display"]["en"]));
                println!(
                    "            {} {}  {uses}",
                    s(&r["binding"]),
                    paint(p().muted, format!("({})", s(&r["source"])))
                );
                for why in r["resolved"]["skipped"].as_array().into_iter().flatten() {
                    // Unset routes get one hint below instead of a line per role.
                    if !s(why).contains("route isn't set") {
                        println!("            {}", paint(p().warning, format!("skipped {}", s(why))));
                    }
                }
            }
            let unset: Vec<String> = roles::routes(&config::Config::load()?, &root)?
                .iter()
                .filter(|r| r["model"].is_null())
                .filter_map(|r| r["route"].as_str().map(String::from))
                .collect();
            if !unset.is_empty() {
                println!(
                    "{}",
                    paint(
                        p().muted,
                        format!(
                            "\nRoutes not set: {}. Roles on them use your default model until you set them, e.g.\n  nasaq route set smart anthropic:claude-opus-5-5",
                            unset.join(", ")
                        )
                    )
                );
            }
        }
        RoleCmd::Set { role, binding, project } => {
            let before = roles::change(&root, scope(project), roles::Change::Role(&role), Some(&binding))?;
            changed(&role, before, Some(&binding), project);
        }
        RoleCmd::Reset { role, project } => {
            let before = roles::change(&root, scope(project), roles::Change::Role(&role), None)?;
            changed(&role, before, None, project);
        }
        RoleCmd::Run { role, text, model, json } => {
            let input = match text {
                Some(t) => t,
                None => {
                    let mut s = String::new();
                    std::io::Read::read_to_string(&mut std::io::stdin(), &mut s)?;
                    s
                }
            };
            if input.trim().is_empty() {
                bail!("give the role some text: `nasaq role run {role} \"…\"` or pipe it in");
            }
            let out = roles::run(http, &root, &role, &input, model.as_deref(), |u| {
                if json {
                    return;
                }
                match u {
                    nasaq_roles::RoleUpdate::Attempt { attempt, max } if attempt > 1 => {
                        anstream::eprintln!("{}", paint(p().muted, format!("  attempt {attempt} of {max}")))
                    }
                    nasaq_roles::RoleUpdate::Rejected { errors, .. } => {
                        anstream::eprintln!(
                            "{}",
                            paint(p().warning, format!("  ✗ didn't match the schema: {}", errors.join("; ")))
                        )
                    }
                    _ => {}
                }
            })
            .await?;
            let r = &out.resolved;
            match out.run {
                Ok(run) => {
                    if json {
                        println!(
                            "{}",
                            serde_json::json!({ "output": run.output, "role": role, "provider": r.provider, "model": r.model,
                                "source": r.source, "attempts": run.attempts,
                                "input_tokens": run.usage.input_tokens, "output_tokens": run.usage.output_tokens,
                                "cost_usd": out.cost_usd })
                        );
                    } else {
                        println!("{}", serde_json::to_string_pretty(&run.output)?);
                        println!(
                            "{}",
                            paint(
                                p().muted,
                                format!(
                                    "✓ valid · {}:{} ({}) · {} attempt{} · ↑{} ↓{} tokens · {}",
                                    r.provider,
                                    r.model,
                                    serde_json::to_value(r.source)?.as_str().unwrap_or(""),
                                    run.attempts,
                                    if run.attempts == 1 { "" } else { "s" },
                                    run.usage.input_tokens,
                                    run.usage.output_tokens,
                                    nasaq_providers::format_usd(out.cost_usd)
                                )
                            )
                        );
                    }
                }
                Err(e) => bail!("{e}"),
            }
        }
    }
    Ok(())
}

fn settings(cmd: SettingsCmd) -> Result<()> {
    use anstream::println;
    use settings_api::Scope;
    use style::{p, paint};
    let root = std::env::current_dir()?;
    match cmd {
        SettingsCmd::Show { json } => {
            let v = settings_api::get(&root)?;
            if json {
                println!("{v}");
                return Ok(());
            }
            let text = |v: &serde_json::Value| match v {
                serde_json::Value::Null => None,
                serde_json::Value::String(s) => Some(s.clone()),
                other => Some(other.to_string()),
            };
            for item in v["items"].as_array().into_iter().flatten() {
                let key = item["key"].as_str().unwrap_or("");
                let effective = text(&item["effective"]).unwrap_or_else(|| "not set".into());
                let from = match (v["project"].as_bool(), text(&item["project"])) {
                    (Some(true), Some(own)) if key != "inherit_rules" || own == "false" => {
                        format!("this project: {own}")
                    }
                    (Some(true), _) => "inherits the default".into(),
                    _ => "default (not a project)".into(),
                };
                println!("{:<14} {} {}", key, paint(p().primary, effective), paint(p().muted, from));
                if let Some(e) = item["error"].as_str() {
                    println!("{:<14} {}", "", paint(p().danger, e));
                }
            }
            println!(
                "{}",
                paint(
                    p().subtle,
                    format!(
                        "your defaults for every project: {} and {}",
                        v["files"]["default_instructions"].as_str().unwrap_or(""),
                        v["files"]["default_policy"].as_str().unwrap_or("")
                    )
                )
            );
        }
        SettingsCmd::Set { key, value, project } => {
            let scope = if project { Scope::Project } else { Scope::Default };
            let before = settings_api::set(&root, &key, scope, Some(&value))?;
            changed(&key, before, Some(&value), project);
        }
        SettingsCmd::Reset { key } => {
            let before = settings_api::set(&root, &key, Scope::Project, None)?;
            changed(&key, before, None, true);
        }
    }
    Ok(())
}

fn route(cmd: RouteCmd) -> Result<()> {
    use anstream::println;
    use style::{p, paint};
    let root = std::env::current_dir()?;
    match cmd {
        RouteCmd::List { json } => {
            let items = roles::routes(&config::Config::load()?, &root)?;
            if json {
                println!("{}", serde_json::json!({ "routes": items }));
                return Ok(());
            }
            for r in &items {
                let model = match r["model"].as_str() {
                    Some(m) => paint(p().primary, m),
                    None => paint(p().subtle, "not set: no connected model can run it"),
                };
                println!(
                    "{:<10} {model} {}",
                    r["route"].as_str().unwrap_or(""),
                    paint(p().muted, r["source"].as_str().unwrap_or(""))
                );
                if let Some(why) = r["reason"].as_str() {
                    println!("{:<10} {}", "", paint(p().subtle, why));
                }
            }
            let filled: std::collections::BTreeSet<&str> =
                items.iter().filter(|r| r["source"] == "auto").filter_map(|r| r["model"].as_str()).collect();
            if filled.len() == 1 && items.iter().filter(|r| r["source"] == "auto").count() > 1 {
                println!(
                    "{}",
                    paint(
                        p().muted,
                        "Only one model is known for these routes: `nasaq provider models <name>` fetches a provider's full list."
                    )
                );
            }
            if let Some(s) = items.first().and_then(|r| r["strategy"].as_str()) {
                println!(
                    "{}",
                    paint(p().muted, format!("Unset routes are filled by strategy `{s}` (`nasaq route strategy`)."))
                );
            }
        }
        RouteCmd::Set { route, model, project } => {
            let before = roles::change(&root, scope(project), roles::Change::Route(&route), Some(&model))?;
            changed(&format!("route {route}"), before, Some(&model), project);
        }
        RouteCmd::Reset { route, project } => {
            let before = roles::change(&root, scope(project), roles::Change::Route(&route), None)?;
            changed(&format!("route {route}"), before, None, project);
        }
        RouteCmd::Strategy { strategy, project } => {
            let to = (strategy != "default").then_some(strategy.as_str());
            let before = roles::set_strategy(&root, scope(project), to)?;
            changed("route strategy", before, to, project);
        }
    }
    Ok(())
}

fn join(items: &[String]) -> String {
    if items.is_empty() { "nothing".into() } else { items.join(", ") }
}

fn skills() -> Result<()> {
    use anstream::println;
    use style::{p, paint};
    let cat = nasaq_warsha::Catalog::discover(&std::env::current_dir()?);
    if cat.skills.is_empty() {
        println!(
            "{}",
            paint(
                p().muted,
                "No skills installed. `scripts/install` copies the repository's hiraf/ folder into the library:"
            )
        );
    }
    for s in &cat.skills {
        println!(
            "{}  {}",
            paint(p().primary, format!("{:<16}", s.name)),
            paint(p().muted, format!("{} · {}", s.hirfa, s.source.name()))
        );
        println!("  {}", s.description);
    }
    for problem in &cat.problems {
        println!("{} {problem}", paint(p().warning, "skipped:"));
    }
    if let Some(lib) = nasaq_warsha::library_dir() {
        println!("{}", paint(p().subtle, format!("library: {}", lib.display())));
    }
    Ok(())
}

fn capabilities(http: &reqwest::Client, as_json: bool) -> Result<()> {
    use anstream::println;
    use style::{p, paint};
    let root = std::env::current_dir()?;
    let items = capabilities::list_capabilities(&root, http)?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&items)?);
        return Ok(());
    }
    if items.is_empty() {
        println!(
            "{}",
            paint(p().muted, "No capabilities installed. `scripts/install` copies hiraf/ into the library.")
        );
    }
    let cloud = capabilities::cloud_policy(&config::Config::load()?, &root);
    println!(
        "{}",
        paint(p().subtle, format!("privacy: cloud = {} (nasaq settings set cloud never|ask|allow)", cloud.name()))
    );
    for c in &items {
        let picked = match c["picked"].as_object() {
            Some(pk) => {
                let steps: Vec<&str> =
                    pk["steps"].as_array().into_iter().flatten().filter_map(|s| s.as_str()).collect();
                let runs: Vec<&str> = pk["runs"].as_array().into_iter().flatten().filter_map(|s| s.as_str()).collect();
                paint(p().success, format!("✓ {} ({})", steps.join(" → "), runs.join(", ")))
            }
            None => paint(p().warning, "✗ can't run here".to_string()),
        };
        println!("{}  {}", paint(p().primary, format!("{:<18}", c["id"].as_str().unwrap_or(""))), picked);
        println!("  {}", c["summary"].as_str().unwrap_or(""));
        for s in c["skipped"].as_array().into_iter().flatten() {
            println!(
                "  {}",
                paint(
                    p().muted,
                    format!("· {}: {}", s["method"].as_str().unwrap_or(""), s["reason"].as_str().unwrap_or(""))
                )
            );
        }
    }
    Ok(())
}

async fn connect(cmd: ConnectCmd, http: &reqwest::Client) -> Result<()> {
    use anstream::println;
    use style::{p, paint};
    let root = std::env::current_dir()?;
    match cmd {
        ConnectCmd::List { json } => {
            let items = capabilities::list_connections(&root)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&items)?);
                return Ok(());
            }
            if items.is_empty() {
                println!("{}", paint(p().muted, "No installed skill uses a connection."));
            }
            for c in &items {
                let state = if c["connected"] == true {
                    paint(p().success, "connected")
                } else {
                    paint(p().muted, "not set up")
                };
                println!(
                    "{}  {}  {}",
                    paint(p().primary, format!("{:<16}", c["id"].as_str().unwrap_or(""))),
                    state,
                    paint(p().subtle, c["name"].as_str().unwrap_or(""))
                );
                if let Some(d) = c["docs"].as_str().filter(|d| !d.is_empty()) {
                    println!("  {}", paint(p().subtle, d));
                }
            }
        }
        ConnectCmd::Add { id, set } => {
            let mut values = std::collections::BTreeMap::new();
            for s in &set {
                let (k, v) = s.split_once('=').ok_or_else(|| anyhow::anyhow!("--set takes field=value, not `{s}`"))?;
                values.insert(k.trim().to_string(), v.to_string());
            }
            let cat = nasaq_warsha::Catalog::discover(&root);
            let def = cat
                .connection(&id)
                .ok_or_else(|| anyhow::anyhow!("no installed skill defines `{id}` (see `nasaq connect list`)"))?;
            for f in &def.fields {
                if values.contains_key(&f.name) {
                    continue;
                }
                if !std::io::IsTerminal::is_terminal(&std::io::stdin()) {
                    continue;
                }
                let label = if f.label.is_empty() { f.name.clone() } else { f.label.clone() };
                let v = if f.secret {
                    rpassword::prompt_password(format!("{label}: "))?
                } else {
                    let hint = f.default.as_deref().map(|d| format!(" [{d}]")).unwrap_or_default();
                    print!("{label}{hint}: ");
                    std::io::Write::flush(&mut std::io::stdout())?;
                    let mut line = String::new();
                    std::io::stdin().read_line(&mut line)?;
                    line.trim().to_string()
                };
                if !v.is_empty() {
                    values.insert(f.name.clone(), v);
                }
            }
            capabilities::add_connection(&root, &id, &values)?;
            println!("{} {id}", paint(p().success, "Connected"));
        }
        ConnectCmd::Remove { id } => {
            capabilities::remove_connection(&root, &id)?;
            println!("Removed {id} and its secrets");
        }
        ConnectCmd::Import { file, project, json } => {
            let text = std::fs::read_to_string(&file).with_context(|| format!("reading {}", file.display()))?;
            let items = hiraf::import_mcp(&root, &text, project)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&items)?);
                return Ok(());
            }
            for i in &items {
                let id = i["id"].as_str().unwrap_or("");
                let state = if i["connected"] == true {
                    paint(p().success, "connected".to_string())
                } else {
                    let missing: Vec<&str> =
                        i["missing"].as_array().into_iter().flatten().filter_map(|m| m.as_str()).collect();
                    paint(p().warning, format!("needs {}: nasaq connect add {id}", missing.join(", ")))
                };
                println!(
                    "{}  {}  {}",
                    paint(p().primary, format!("{:<16}", id)),
                    paint(
                        p().subtle,
                        format!(
                            "{} · {}",
                            i["transport"].as_str().unwrap_or(""),
                            i["capability"].as_str().unwrap_or("")
                        )
                    ),
                    state
                );
                let secrets: Vec<&str> =
                    i["secrets"].as_array().into_iter().flatten().filter_map(|m| m.as_str()).collect();
                if !secrets.is_empty() {
                    println!(
                        "  {}",
                        paint(p().muted, format!("in the keychain, not in files: {}", secrets.join(", ")))
                    );
                }
                for n in i["notes"].as_array().into_iter().flatten().filter_map(|n| n.as_str()) {
                    println!("  {}", paint(p().muted, n));
                }
            }
            println!(
                "{}",
                paint(p().subtle, "Next: `nasaq connect test <id>` lists each server's tools for the model.")
            );
        }
        ConnectCmd::Test { id, json } => {
            let r = hiraf::test_connection(&root, http, &id).await?;
            if json {
                println!("{}", serde_json::to_string_pretty(&r)?);
                return Ok(());
            }
            if r["kind"] == "service" {
                println!("{} {id}: {}", paint(p().success, "✓"), r["detail"].as_str().unwrap_or(""));
                return Ok(());
            }
            let tools = r["tools"].as_array().cloned().unwrap_or_default();
            println!(
                "{} {id}: {} {} · {} tools",
                paint(p().success, "✓"),
                r["server"]["name"].as_str().unwrap_or("?"),
                r["server"]["version"].as_str().unwrap_or(""),
                tools.len()
            );
            for t in &tools {
                let d: String =
                    t["description"].as_str().unwrap_or("").lines().next().unwrap_or("").chars().take(90).collect();
                println!(
                    "  {}  {}",
                    paint(p().primary, format!("{:<24}", t["name"].as_str().unwrap_or(""))),
                    paint(p().muted, d)
                );
            }
            if r["summary_updated"] == true {
                println!("{}", paint(p().subtle, "The model now sees these tools in the capability's description."));
            }
        }
    }
    Ok(())
}

fn hirfa_cmd(cmd: HirfaCmd) -> Result<()> {
    use anstream::println;
    use style::{p, paint};
    let root = std::env::current_dir()?;
    let list = |v: &serde_json::Value| -> String {
        v.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_string)).collect::<Vec<_>>().join(", ")
    };
    match cmd {
        HirfaCmd::List { json } => {
            let items = hiraf::list(&root);
            if json {
                println!("{}", serde_json::to_string_pretty(&items)?);
                return Ok(());
            }
            if items.is_empty() {
                println!(
                    "{}",
                    paint(p().muted, "No Hiraf here. `nasaq hirfa install <folder|.zip|git URL>` adds one.")
                );
            }
            for h in &items {
                let state = if h["enabled"] == true { paint(p().success, "on ") } else { paint(p().muted, "off") };
                let mut extra = Vec::new();
                if let Some(v) = h["pinned"].as_str() {
                    extra.push(format!("pinned {v}"));
                }
                let versions = h["versions"].as_array().map(Vec::len).unwrap_or(0);
                if versions > 1 {
                    extra.push(format!("{versions} versions: {}", list(&h["versions"])));
                }
                println!(
                    "{} {}  {}  {}",
                    state,
                    paint(p().primary, format!("{:<18}", h["id"].as_str().unwrap_or(""))),
                    paint(
                        p().subtle,
                        format!("{} · {}", h["version"].as_str().unwrap_or(""), h["source"].as_str().unwrap_or(""))
                    ),
                    paint(p().muted, extra.join(" · "))
                );
                for (label, key) in
                    [("skills", "skills"), ("capabilities", "capabilities"), ("connections", "connections")]
                {
                    let v = list(&h[key]);
                    if !v.is_empty() {
                        println!("    {}", paint(p().muted, format!("{label}: {v}")));
                    }
                }
                if let Some(n) = h["note"].as_str() {
                    println!("    {} {n}", paint(p().warning, "!"));
                }
            }
        }
        HirfaCmd::Install { source, project, replace, yes } => {
            let proj = project.then_some(root.as_path());
            let h = hiraf::inspect(&source, &root, proj)?;
            println!(
                "{} {} {}",
                paint(p().primary, h["id"].as_str().unwrap_or("")),
                h["version"].as_str().unwrap_or(""),
                paint(p().muted, h["description"].as_str().unwrap_or(""))
            );
            if h["imported"] == true {
                println!("  {}", paint(p().muted, "wrapped from SKILL.md files into a Hirfa"));
            }
            for (label, v) in
                [("skills", list(&h["skills"])), ("connects to", list(&h["connections"])), ("needs", list(&h["needs"]))]
            {
                if !v.is_empty() {
                    println!("  {label}: {v}");
                }
            }
            for c in h["capabilities"].as_array().into_iter().flatten() {
                println!("  capability {} ({})", c["id"].as_str().unwrap_or(""), list(&c["runs"]));
            }
            if h["uses_cloud"] == true {
                println!(
                    "  {}",
                    paint(
                        p().warning,
                        "sends data to online services when those methods run (your `cloud` setting decides)"
                    )
                );
            }
            println!("  into {}", h["destination"].as_str().unwrap_or(""));
            if h["exists"] == true && !replace {
                bail!("this version is already installed; add --replace to install it again");
            }
            if !yes {
                if !std::io::IsTerminal::is_terminal(&std::io::stdin()) {
                    bail!("run with --yes to install without a terminal");
                }
                print!("Install it? [y/N] ");
                std::io::Write::flush(&mut std::io::stdout())?;
                let mut line = String::new();
                std::io::stdin().read_line(&mut line)?;
                if !matches!(line.trim(), "y" | "Y" | "yes") {
                    println!("Not installed.");
                    return Ok(());
                }
            }
            let done = hiraf::install_from(&source, &root, proj, replace)?;
            println!(
                "{} {} {}",
                paint(p().success, "Installed"),
                done["id"].as_str().unwrap_or(""),
                done["version"].as_str().unwrap_or("")
            );
        }
        HirfaCmd::Enable { id, project } => {
            hiraf::set_enabled(&root, &id, true, project)?;
            println!("{id} is on{}", if project { " in this project" } else { "" });
        }
        HirfaCmd::Disable { id, project } => {
            hiraf::set_enabled(&root, &id, false, project)?;
            println!(
                "{id} is off{}",
                if project { " in this project" } else { " everywhere (a project can turn it back on)" }
            );
        }
        HirfaCmd::Remove { id, version, project } => {
            for g in hiraf::remove(&root, &id, version.as_deref(), project)? {
                println!("Removed {g}");
            }
        }
        HirfaCmd::Pin { id, version } => {
            let p_ = hiraf::pin(&root, &id, version.as_deref())?;
            println!("Pinned {id} {} in .nasaq/hiraf.lock", p_["version"].as_str().unwrap_or(""));
        }
        HirfaCmd::Unpin { id } => {
            hiraf::unpin(&root, &id)?;
            println!("{id} follows the newest installed version again");
        }
        HirfaCmd::Sync { dir } => {
            let dir = match dir {
                Some(d) => d,
                None => {
                    hiraf::bundled_dir().ok_or_else(|| anyhow::anyhow!("no `hiraf` folder next to nasaq; name one"))?
                }
            };
            for (id, version, action) in hiraf::sync(&dir)? {
                let what = match action {
                    nasaq_warsha::install::Synced::Added => paint(p().success, "added"),
                    nasaq_warsha::install::Synced::Updated { from } => {
                        paint(p().success, format!("updated from {from}"))
                    }
                    nasaq_warsha::install::Synced::Current => paint(p().muted, "up to date"),
                    nasaq_warsha::install::Synced::Newer { installed } => {
                        paint(p().muted, format!("kept {installed} (newer than the bundle)"))
                    }
                };
                println!("{id} {version}: {what}");
            }
        }
        HirfaCmd::Env { ids, json } => {
            if !json {
                println!("{}", paint(p().muted, "Preparing packages (the first time can take a few minutes)…"));
            }
            let items = hiraf::prepare_envs(&root, &ids)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&items)?);
                return Ok(());
            }
            if items.is_empty() {
                println!("{}", paint(p().muted, "No Hirfa here needs packages."));
            }
            let mut bad = 0;
            for i in &items {
                let id = i["id"].as_str().unwrap_or("");
                let kind = i["kind"].as_str().unwrap_or("");
                if i["ok"] == true {
                    let failed = list(&i["failed"]);
                    let tail = if failed.is_empty() { String::new() } else { format!(" · didn't install: {failed}") };
                    println!(
                        "{} {id} ({kind}) {}{tail}",
                        paint(p().success, "✓"),
                        paint(p().subtle, i["dir"].as_str().unwrap_or(""))
                    );
                } else {
                    bad += 1;
                    println!("{} {id} ({kind}): {}", paint(p().warning, "✗"), i["error"].as_str().unwrap_or(""));
                }
            }
            if bad > 0 {
                bail!("{bad} environment(s) couldn't be prepared");
            }
        }
        HirfaCmd::Verify { json } => {
            let items = hiraf::verify(&root)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&items)?);
                return Ok(());
            }
            if items.is_empty() {
                println!("{}", paint(p().muted, "This project pins no Hiraf."));
            }
            let mut bad = 0;
            for i in &items {
                let ok = i["state"] == "ok";
                bad += usize::from(!ok);
                let mark = if ok { paint(p().success, "✓") } else { paint(p().warning, "✗") };
                println!("{mark} {}", i["detail"].as_str().unwrap_or(""));
            }
            if bad > 0 {
                bail!("{bad} pin(s) don't match what's installed");
            }
        }
    }
    Ok(())
}

/// One line for `nasaq doctor` on what the command guard does here.
fn command_guard_summary(support: nasaq_platform::process::WriteGuardStatus) -> String {
    use nasaq_platform::process::{WriteGuardStatus, write_guard_disabled_by_env};
    let tree = "commands stop with everything they start";
    match support {
        _ if write_guard_disabled_by_env() => format!("{tree}; write guard off (NASAQ_COMMAND_GUARD=off)"),
        WriteGuardStatus::Enforced => format!("{tree}; writes limited to the project, temp and tool caches"),
        WriteGuardStatus::Unavailable(why) => format!("{tree}; write guard unavailable: {why}"),
        WriteGuardStatus::NotOnThisOs | WriteGuardStatus::Off => format!("{tree}; no write guard on this OS"),
    }
}

fn doctor() -> Result<()> {
    use anstream::println;
    use style::{p, paint};
    println!("{} {}", paint(p().bold, "nasaq"), env!("CARGO_PKG_VERSION"));
    println!("os: {} / {}", std::env::consts::OS, std::env::consts::ARCH);
    println!("workspace: {}", std::env::current_dir()?.display());
    println!("config: {}", config::Config::path()?.display());
    println!("project data: {}", store::db_path(&std::env::current_dir()?)?.display());
    println!("command guard: {}", command_guard_summary(nasaq_platform::process::write_guard_support()));
    let cfg = config::Config::load()?;
    println!("providers: {}", cfg.providers.len());
    for prov in &cfg.providers {
        let key = match &prov.secret {
            None => paint(p().muted, "no key needed"),
            Some(s) => match s.load() {
                Ok(_) => paint(p().success, "key in keychain"),
                Err(e) => paint(p().danger, format!("PROBLEM: {e}")),
            },
        };
        println!("  {:<14} {key}", prov.name);
    }
    let env = nasaq_providers::Registry::builtin().env_keys();
    if !env.is_empty() {
        let vars: Vec<_> = env.iter().map(|(_, v)| format!("${v}")).collect();
        println!(
            "{}",
            paint(
                p().info,
                format!("keys found in environment: {} (import with `nasaq provider add --from-env`)", vars.join(", "))
            )
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Cli {
        Cli::try_parse_from(std::iter::once("nasaq").chain(args.iter().copied())).expect("parses")
    }

    #[test]
    fn skip_permissions_and_aliases() {
        assert!(parse(&["--skip-permissions"]).skip_permissions);
        assert!(parse(&["--dangerously-skip-permissions"]).skip_permissions);
        assert_eq!(parse(&["--mode", "plan"]).mode, Some(CliMode::Plan));
        assert_eq!(parse(&["--permission-mode", "bypass"]).mode, Some(CliMode::Bypass));
        assert!(Cli::try_parse_from(["nasaq", "--skip-permissions", "--permission-mode", "ask"]).is_err());
    }

    #[test]
    fn no_command_guard_flag() {
        assert!(!parse(&[]).no_command_guard);
        assert!(parse(&["--no-command-guard"]).no_command_guard);
        assert!(parse(&["serve", "--stdio", "--no-command-guard"]).no_command_guard);
    }

    #[test]
    fn prompt_print_and_subcommands() {
        let c = parse(&["-p", "fix it", "-C", "some/dir"]);
        assert!(c.print);
        assert_eq!(c.prompt.as_deref(), Some("fix it"));
        assert_eq!(c.cwd, Some(PathBuf::from("some/dir")));
        assert_eq!(parse(&["explain this"]).prompt.as_deref(), Some("explain this"));
        assert!(matches!(parse(&["provider", "list"]).command, Some(Command::Provider(ProviderCmd::List))));
    }

    #[test]
    fn continue_and_resume() {
        assert!(parse(&["-c"]).continue_last);
        assert_eq!(parse(&["--resume", "abc-12"]).resume.as_deref(), Some("abc-12"));
        assert_eq!(parse(&["-r"]).resume.as_deref(), Some(""), "no id means choose from a list");
        assert!(parse(&["--no-session-persistence", "-p", "hi"]).no_session_persistence);
        assert!(Cli::try_parse_from(["nasaq", "-c", "-r", "x"]).is_err());
        assert!(matches!(parse(&["sessions"]).command, Some(Command::Sessions)));
        assert!(matches!(
            parse(&["project", "new", "My Shop", "--json"]).command,
            Some(Command::Project(ProjectCmd::New { json: true, .. }))
        ));
        assert!(matches!(
            parse(&["events", "-f", "-n", "5"]).command,
            Some(Command::Events { last: 5, follow: true, json: false })
        ));
    }

    #[test]
    fn tool_rules_repeat() {
        let c = parse(&[
            "--allowed-tools",
            "shell_run(cargo test*)",
            "--allowedTools",
            "fs_write",
            "--disallowed-tools",
            "fs_edit",
        ]);
        assert_eq!(c.allowed_tools, ["shell_run(cargo test*)", "fs_write"]);
        assert_eq!(c.disallowed_tools, ["fs_edit"]);
    }
}
