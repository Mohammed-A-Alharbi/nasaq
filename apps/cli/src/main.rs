//! `nasaq` — the NASAQ command-line interface.

mod chat;
mod config;
mod provider;

use anyhow::Result;
use clap::{Parser, Subcommand};

use chat::{ChatOpts, CliMode, OutputFormat};

#[derive(Parser)]
#[command(name = "nasaq", version, about = "NASAQ · نسق — model-independent agent engineering platform")]
struct Cli {
    /// Run one prompt headlessly and exit.
    #[arg(short = 'p', long = "print", value_name = "PROMPT")]
    prompt: Option<String>,
    /// Configured provider to use (default: the default provider).
    #[arg(long, global = true)]
    provider: Option<String>,
    /// Model ID (default: the provider's default model).
    #[arg(long, global = true)]
    model: Option<String>,
    /// System prompt.
    #[arg(long)]
    system: Option<String>,
    #[arg(long, default_value_t = 8192)]
    max_tokens: u32,
    /// plan: read-only · ask: approve changes and commands · auto: run within policy.
    /// Default: `.nasaq/policy.toml`, else ask.
    #[arg(long, value_enum)]
    mode: Option<CliMode>,
    /// Stop after this many model calls in one request.
    #[arg(long, default_value_t = 50)]
    max_turns: u32,
    /// Plain chat: don't give the model any tools.
    #[arg(long)]
    no_tools: bool,
    #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
    output_format: OutputFormat,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Manage model providers (paste an API key to connect).
    #[command(subcommand)]
    Provider(ProviderCmd),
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
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

async fn run() -> Result<()> {
    let cli = Cli::parse();
    let http = reqwest::Client::builder()
        .user_agent(concat!("nasaq/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(std::time::Duration::from_secs(15))
        .build()?;

    let opts = ChatOpts {
        provider: cli.provider.clone(),
        model: cli.model.clone(),
        max_tokens: cli.max_tokens,
        max_turns: cli.max_turns,
        mode: cli.mode,
        no_tools: cli.no_tools,
        format: cli.output_format,
        system: cli.system.clone(),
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
        Some(Command::Doctor) => doctor(),
        None => match cli.prompt {
            Some(p) => chat::headless(&http, p, opts).await,
            None => chat::interactive(&http, opts).await,
        },
    }
}

fn doctor() -> Result<()> {
    println!("nasaq {}", env!("CARGO_PKG_VERSION"));
    println!("os: {} / {}", std::env::consts::OS, std::env::consts::ARCH);
    println!("config: {}", config::Config::path()?.display());
    let cfg = config::Config::load()?;
    println!("providers: {}", cfg.providers.len());
    for p in &cfg.providers {
        let key = match &p.secret {
            None => "no key needed".to_string(),
            Some(s) => match s.load() {
                Ok(_) => "key in keychain".to_string(),
                Err(e) => format!("PROBLEM: {e}"),
            },
        };
        println!("  {:<14} {key}", p.name);
    }
    let env = nasaq_providers::Registry::builtin().env_keys();
    if !env.is_empty() {
        let vars: Vec<_> = env.iter().map(|(_, v)| format!("${v}")).collect();
        println!("keys found in environment: {} (import with `nasaq provider add --from-env`)", vars.join(", "));
    }
    Ok(())
}
