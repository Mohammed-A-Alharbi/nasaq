//! `nasaq` — the NASAQ command-line interface.

mod chat;
mod config;
mod provider;
mod session;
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
  nasaq --allowed-tools \"shell_run(cargo test*) fs_write(src/**)\"
  nasaq provider add                      connect a model provider (paste a key)

Environment: NASAQ_PROVIDER, NASAQ_MODEL, NASAQ_PERMISSION_MODE, NASAQ_THEME, NASAQ_COLOR, NO_COLOR";

#[derive(Parser)]
#[command(
    name = "nasaq",
    bin_name = "nasaq",
    version,
    about = "NASAQ · نسق — model-independent agent engineering platform",
    long_about = "NASAQ · نسق — model-independent agent engineering platform.\n\n\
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
    #[arg(short = 'C', long = "cwd", value_name = "DIR")]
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
    /// List the saved conversations for this folder (resume with `nasaq -r <ID>`).
    Sessions,
    /// Check the local setup.
    Doctor,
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
    /// List the models a provider offers.
    Models { name: Option<String> },
    /// List every provider NASAQ knows how to connect to.
    Catalog,
}

#[tokio::main]
async fn main() {
    if let Err(e) = run().await {
        anstream::eprintln!("{}", style::paint(style::p().danger, format!("error: {e:#}")));
        std::process::exit(1);
    }
}

async fn run() -> Result<()> {
    let cli = Cli::parse();
    style::init(cli.theme, cli.color);
    if let Some(dir) = &cli.cwd {
        std::env::set_current_dir(dir).with_context(|| format!("can't work in {}", dir.display()))?;
    }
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
            ProviderCmd::Models { name } => provider::models(&http, name.as_deref().or(cli.provider.as_deref())).await,
            ProviderCmd::Catalog => {
                provider::catalog();
                Ok(())
            }
        },
        Some(Command::Sessions) => sessions(),
        Some(Command::Doctor) => doctor(),
        None if cli.print => chat::headless(&http, headless_prompt(cli.prompt)?, opts).await,
        None => chat::interactive(&http, cli.prompt, opts).await,
    }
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

fn doctor() -> Result<()> {
    use anstream::println;
    use style::{p, paint};
    println!("{} {}", paint(p().bold, "nasaq"), env!("CARGO_PKG_VERSION"));
    println!("os: {} / {}", std::env::consts::OS, std::env::consts::ARCH);
    println!("workspace: {}", std::env::current_dir()?.display());
    println!("config: {}", config::Config::path()?.display());
    println!("conversations: {}", transcript::folder_for(&std::env::current_dir()?)?.display());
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
