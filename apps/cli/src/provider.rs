//! `nasaq provider …`: paste-a-key onboarding (plan §11.2).

use std::io::{self, BufRead, Write};

use anyhow::{Context, Result, bail};
use nasaq_providers::{AuthType, Connection, ProviderManifest, Registry, pick_default_model};
use nasaq_secrets::{Fingerprint, SecretRef, redact};

use crate::config::{Config, ProviderConnection};

pub struct AddArgs {
    pub provider: Option<String>,
    pub name: Option<String>,
    pub base_url: Option<String>,
    pub from_env: bool,
    pub model: Option<String>,
}

pub async fn add(http: &reqwest::Client, args: AddArgs) -> Result<()> {
    let reg = Registry::builtin();
    let mut cfg = Config::load()?;

    // 1. Work out the provider and get the key.
    let (manifest, key): (&ProviderManifest, Option<String>) = match &args.provider {
        Some(id) => {
            let m = reg.get(id)?;
            let key = if m.auth.kind == AuthType::None {
                None
            } else if args.from_env {
                Some(key_from_env(m)?)
            } else {
                Some(prompt_key(&format!("Paste your {} API key: ", m.display_name))?)
            };
            (m, key)
        }
        None if args.base_url.is_some() => {
            let m = reg.get("custom")?;
            let k = prompt_key("API key (leave empty if none): ")?;
            (m, Some(k).filter(|k| !k.is_empty()))
        }
        None if args.from_env => {
            let found = reg.env_keys();
            let (m, var) = choose(
                &found,
                |(m, var)| format!("{} (from ${var})", m.display_name),
                "Found keys in the environment. Which one?",
            )?;
            eprintln!("Using ${var} for {}.", m.display_name);
            let key = std::env::var(var)?.trim().to_string();
            (*m, Some(key))
        }
        None => {
            let key = prompt_key("Paste an API key (OpenRouter, OpenAI, Anthropic, Gemini, Groq, xAI…): ")?;
            let found = reg.detect(&key);
            let m = match found.as_slice() {
                [one] => {
                    eprintln!("Detected: {}", one.display_name);
                    *one
                }
                [] => bail!(
                    "couldn't recognise that key. Name the provider: `nasaq provider add <id>` \
                     (see `nasaq provider catalog`)"
                ),
                many => *choose(many, |m| m.display_name.clone(), "That key format fits several providers:")?,
            };
            (m, Some(key))
        }
    };

    let name = args.name.clone().unwrap_or_else(|| manifest.id.clone());
    if cfg.find(&name).is_some() {
        bail!("a provider named `{name}` already exists; remove it first or pass --name");
    }

    // 2. Validate and discover models.
    let conn = Connection::new(manifest, args.base_url.as_deref(), key.clone())?;
    eprint!("Checking the key… ");
    io::stderr().flush().ok();
    let scrub = |e: &dyn std::fmt::Display| match &key {
        Some(k) => redact(&e.to_string(), k),
        None => e.to_string(),
    };
    conn.validate(http).await.map_err(|e| anyhow::anyhow!(scrub(&e)))?;
    eprintln!("ok");
    let models = match conn.discover_models(http).await {
        Ok(m) => m,
        Err(e) => {
            eprintln!("warning: model discovery failed: {}", scrub(&e));
            Vec::new()
        }
    };
    let default_model = args.model.clone().or_else(|| pick_default_model(manifest, &models));

    // 3. Store the key in the OS keychain; only a reference goes in config.
    let (secret, fingerprint) = match &key {
        Some(k) => {
            let r = SecretRef::for_connection(&name);
            r.store(k).context("saving the key to the OS keychain")?;
            (Some(r), Some(Fingerprint::of(k)))
        }
        None => (None, None),
    };

    cfg.providers.push(ProviderConnection {
        name: name.clone(),
        manifest_id: manifest.id.clone(),
        base_url: args.base_url.clone(),
        secret,
        fingerprint,
        default_model: default_model.clone(),
    });
    if cfg.default_provider.is_none() {
        cfg.default_provider = Some(name.clone());
    }
    cfg.save()?;

    eprintln!(
        "Added `{name}` ({} models available). Default model: {}",
        models.len(),
        default_model.as_deref().unwrap_or("(none — set with `nasaq provider default {name} --model …`)")
    );
    eprintln!("Try:  nasaq -p \"Hello\"");
    Ok(())
}

pub fn list() -> Result<()> {
    let cfg = Config::load()?;
    if cfg.providers.is_empty() {
        println!("No providers yet. Run `nasaq provider add`.");
        return Ok(());
    }
    for p in &cfg.providers {
        let star = if cfg.default_provider.as_deref() == Some(p.name.as_str()) { "*" } else { " " };
        let fp = p.fingerprint.as_ref().map(|f| f.to_string()).unwrap_or_else(|| "no key".into());
        println!(
            "{star} {:<14} {:<12} {:<22} model: {}",
            p.name,
            p.manifest_id,
            fp,
            p.default_model.as_deref().unwrap_or("-")
        );
    }
    Ok(())
}

pub fn remove(name: &str) -> Result<()> {
    let mut cfg = Config::load()?;
    let idx = cfg
        .providers
        .iter()
        .position(|p| p.name.eq_ignore_ascii_case(name))
        .with_context(|| format!("no provider named `{name}`"))?;
    let p = cfg.providers.remove(idx);
    if let Some(s) = &p.secret {
        s.delete()?;
    }
    if cfg.default_provider.as_deref() == Some(p.name.as_str()) {
        cfg.default_provider = cfg.providers.first().map(|p| p.name.clone());
    }
    cfg.save()?;
    println!("Removed `{}` and deleted its key from the keychain.", p.name);
    Ok(())
}

pub fn set_default(name: &str, model: Option<String>) -> Result<()> {
    let mut cfg = Config::load()?;
    let p = cfg.find_mut(name).with_context(|| format!("no provider named `{name}`"))?;
    let pname = p.name.clone();
    if let Some(m) = model {
        p.default_model = Some(m);
    }
    cfg.default_provider = Some(pname.clone());
    cfg.save()?;
    println!("Default provider: {pname}");
    Ok(())
}

pub async fn models(http: &reqwest::Client, name: Option<&str>) -> Result<()> {
    let cfg = Config::load()?;
    let p = cfg.resolve(name)?;
    let conn = connect(p)?;
    for m in conn.discover_models(http).await? {
        let mark = if p.default_model.as_deref() == Some(m.as_str()) { "*" } else { " " };
        println!("{mark} {m}");
    }
    Ok(())
}

pub fn catalog() {
    for m in Registry::builtin().all() {
        let how = match m.auth.kind {
            AuthType::None => "no key (local)".to_string(),
            _ if m.auth.env_vars.is_empty() => "API key".to_string(),
            _ => format!("API key, or ${}", m.auth.env_vars.join(" / $")),
        };
        println!("{:<11} {:<36} {how}", m.id, m.display_name);
    }
}

/// Build a live connection for a configured provider, loading its key.
pub fn connect(p: &ProviderConnection) -> Result<Connection<'static>> {
    let manifest = Registry::builtin().get(&p.manifest_id)?;
    let key = match &p.secret {
        Some(s) => Some(s.load().with_context(|| format!("loading the key for `{}`", p.name))?),
        None => None,
    };
    Ok(Connection::new(manifest, p.base_url.as_deref(), key)?)
}

fn key_from_env(m: &ProviderManifest) -> Result<String> {
    for var in &m.auth.env_vars {
        if let Ok(v) = std::env::var(var) {
            if !v.trim().is_empty() {
                eprintln!("Using ${var}.");
                return Ok(v.trim().to_string());
            }
        }
    }
    bail!("none of {:?} is set", m.auth.env_vars)
}

fn prompt_key(prompt: &str) -> Result<String> {
    let key = rpassword::prompt_password(prompt).context("reading the key")?;
    let key = key.trim().to_string();
    Ok(key)
}

fn choose<'a, T>(items: &'a [T], label: impl Fn(&T) -> String, title: &str) -> Result<&'a T> {
    match items {
        [] => bail!("nothing to choose from"),
        [one] => return Ok(one),
        _ => {}
    }
    eprintln!("{title}");
    for (i, it) in items.iter().enumerate() {
        eprintln!("  {}) {}", i + 1, label(it));
    }
    eprint!("Choose 1-{}: ", items.len());
    io::stderr().flush().ok();
    let mut line = String::new();
    io::stdin().lock().read_line(&mut line)?;
    let n: usize = line.trim().parse().context("enter a number")?;
    items.get(n.wrapping_sub(1)).context("choice out of range")
}
