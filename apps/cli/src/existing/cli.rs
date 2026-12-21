//! `nasaq reconcile`, `nasaq impact`, `nasaq flow`, `nasaq adopt` and `nasaq history`: work on a
//! project that already exists, and adopt a repository NASAQ hasn't seen (pipeline.md §9).

use std::path::PathBuf;
use std::sync::Arc;

use anstream::println;
use anyhow::{Result, bail};
use clap::{Args, Subcommand};
use nasaq_domain::Value;
use nasaq_existing::adopt::{self, AdoptOutcome, Decide};
use nasaq_existing::history;
use serde_json::json;

use super::{AppRunner, Start};
use crate::style::{p, paint};

fn root() -> Result<PathBuf> {
    Ok(std::env::current_dir()?)
}

fn print_json(v: &Value) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(v)?);
    Ok(())
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}

/// `nasaq reconcile`: what is true in this folder now. Reads only.
pub async fn reconcile(http: &reqwest::Client, codemap: bool, json: bool) -> Result<()> {
    let root = root()?;
    let v = super::reconcile_value(&root, http, codemap).await?;
    if json {
        return print_json(&v["state"]);
    }
    let st: nasaq_intake::ProjectState = serde_json::from_value(v["state"].clone())?;
    let kind = serde_json::to_value(st.project)?;
    let state = if st.ready { paint(p().success, "ready") } else { paint(p().warning, "needs attention") };
    println!("{} project · {state}", paint(p().primary, kind.as_str().unwrap_or("")));
    let g = &st.git;
    if g.repo {
        println!(
            "  git     {} at {} · {} uncommitted{}",
            g.branch.as_deref().unwrap_or("(detached)"),
            g.head.as_deref().unwrap_or("-").chars().take(10).collect::<String>(),
            g.uncommitted_count,
            if g.ahead + g.behind > 0 { format!(" · {} ahead, {} behind", g.ahead, g.behind) } else { String::new() }
        );
    } else {
        println!("  git     not a repository");
    }
    if let Some(pl) = &st.plan {
        let counts: Vec<String> = pl.by_status.iter().map(|(k, n)| format!("{n} {k}")).collect();
        println!(
            "  plan    rev {} · G1 {} · {} bricks{}",
            pl.live_rev.or(pl.latest_rev).map_or("-".into(), |r| r.to_string()),
            pl.gate,
            pl.bricks,
            if counts.is_empty() { String::new() } else { format!(" ({})", counts.join(", ")) }
        );
    }
    for b in &st.in_flight {
        println!("  {} {} {} · {}", paint(p().warning, "in flight"), b.code, b.status, b.touches.join(", "));
    }
    if let Some(a) = &st.assignment {
        println!("  assign  rev {} for plan rev {} · G2 {} · {} stale", a.rev, a.plan_rev, a.gate, a.stale.len());
    }
    if let Some(e) = &st.env {
        println!(
            "  env     plan {} · G3 {} · {} · {} drifted",
            e.plan.map_or("-".into(), |r| r.to_string()),
            e.gate,
            if e.ready { "ready" } else { "not ready" },
            e.drift.len()
        );
    }
    for i in &st.issues {
        println!("  {} {}", paint(p().warning, "!"), i.message);
    }
    if let Some(n) = v["codemap"].as_u64() {
        println!("  {}", paint(p().muted, format!("code map: {n} files in .nasaq/local/codemap.json")));
    }
    Ok(())
}

/// `nasaq task classify "<text>"`: what intake's rules would make of a request, saving nothing.
pub async fn classify(http: &reqwest::Client, text: &str, json: bool) -> Result<()> {
    let v = super::classify_value(&root()?, http, text).await?;
    let c = &v["classification"];
    if json {
        return print_json(c);
    }
    println!(
        "{} · {} · {} risk · mode {} · {} lane",
        paint(p().primary, s(c, "kind")),
        s(c, "size"),
        s(c, "risk"),
        s(c, "mode"),
        s(c, "lane")
    );
    for w in c["why"].as_array().into_iter().flatten().chain(c["lane_why"].as_array().into_iter().flatten()) {
        println!("  {}", paint(p().subtle, w.as_str().unwrap_or("")));
    }
    for m in c["matches"].as_array().into_iter().flatten() {
        println!("  {} {} {}", paint(p().muted, "matches"), s(m, "code"), s(m, "title"));
    }
    Ok(())
}

/// `nasaq impact <REQ>`: what the request touches, and its overlaps with work in flight.
pub fn impact(request: &str, json: bool) -> Result<()> {
    let v = super::impact_value(&root()?, request)?;
    if json {
        return print_json(&v);
    }
    let i = &v["impact"];
    if i.is_null() {
        println!("{} has no plan to compare with yet.", s(&v, "request"));
        return Ok(());
    }
    for (k, label) in [("pillars", "pillars"), ("features", "features"), ("bricks", "bricks")] {
        for h in i[k].as_array().into_iter().flatten() {
            println!("  {:<9} {} {}  {}", label, s(h, "code"), s(h, "title"), paint(p().subtle, s(h, "why")));
        }
    }
    for f in i["files"].as_array().into_iter().flatten() {
        println!("  files     {}", f.as_str().unwrap_or(""));
    }
    for c in i["contracts"].as_array().into_iter().flatten() {
        println!("  contract  {}", c.as_str().unwrap_or(""));
    }
    for c in i["conflicts"].as_array().into_iter().flatten() {
        println!(
            "  {} {} ({}) · {}",
            paint(p().warning, "conflict"),
            s(c, "brick"),
            s(c, "status"),
            s(c, "resolution")
        );
    }
    Ok(())
}

/// `nasaq flow`: runs a request through plan, assign and init, stopping at a gate that waits.
pub async fn flow(
    http: &reqwest::Client,
    text: Option<String>,
    request: Option<String>,
    review: bool,
    json: bool,
) -> Result<()> {
    let root = root()?;
    let start = match (request, text) {
        (Some(r), _) => Start::Request(r),
        (None, Some(t)) => Start::Text(json!({ "text": t })),
        (None, None) => bail!("say what you want done: nasaq flow \"…\", or nasaq flow --request REQ-0003"),
    };
    let runner = AppRunner::new(&root, http, Arc::new(nasaq_intake::Later), None, Arc::new(|_| {}));
    let opts = nasaq_existing::flow::Options { review, diagnose: true };
    let quiet = json;
    let f = super::run_flow(&root, &runner, &super::flow_id(), start, opts, &move |_, st| {
        if quiet {
            return;
        }
        let gate =
            st.gate.as_ref().map(|g| format!(" · {} {}{}", g.id, g.status, if g.auto { " (policy)" } else { "" }));
        println!(
            "  {:<8} {:<11} {:>6} ms (model {} ms){}",
            st.stage,
            st.outcome,
            st.ms,
            st.model_ms,
            gate.unwrap_or_default()
        );
    })
    .await?;
    if json {
        return print_json(&serde_json::to_value(&f)?);
    }
    let cost = f.cost_usd.map(|c| format!(" · ${c:.4}")).unwrap_or_default();
    let outcome = match f.outcome.as_str() {
        "ready" => paint(p().success, "ready"),
        "failed" => paint(p().danger, "failed"),
        o => paint(p().warning, o),
    };
    println!(
        "{} {} · {} lane · {} ms, {} ms in models{cost}",
        paint(p().primary, &f.request),
        outcome,
        f.lane,
        f.ms,
        f.model_ms
    );
    if let Some(w) = &f.waiting {
        println!("  waiting: {}", w["what"].as_str().unwrap_or(&w.to_string()));
    }
    if let Some(e) = &f.error {
        println!("  {}", paint(p().danger, e));
    }
    Ok(())
}

/// `nasaq adopt …`.
#[derive(Subcommand)]
pub enum AdoptCmd {
    /// Show the proposal: what was found, the NASAQ.md draft, the first plan and what approving writes.
    Show {
        #[arg(long)]
        json: bool,
    },
    /// Approve the proposal: NASAQ writes its files, plans the environment and commits a baseline.
    Approve {
        /// Use this file as NASAQ.md instead of the draft (approve_with_edits).
        #[arg(long, value_name = "FILE")]
        nasaq_md: Option<PathBuf>,
        #[arg(long)]
        comment: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Drop the proposal; the repository stays as it is.
    Cancel,
}

/// `nasaq adopt`.
#[derive(Args)]
#[command(args_conflicts_with_subcommands = true)]
pub struct AdoptArgs {
    #[command(subcommand)]
    pub cmd: Option<AdoptCmd>,
    /// Look again even when a proposal exists.
    #[arg(long)]
    pub refresh: bool,
    #[arg(long)]
    pub json: bool,
}

fn print_proposal(pr: &adopt::Proposal) {
    let d = &pr.discovery;
    println!(
        "{} {} · {} files · tree {}",
        paint(p().primary, "Adoption proposal"),
        pr.status,
        pr.files,
        pr.tree_hash.trim_start_matches("sha256:").chars().take(12).collect::<String>()
    );
    let langs: Vec<String> = d.languages.iter().map(|l| format!("{} ({})", l.id, l.files)).collect();
    println!("  languages  {}", langs.join(", "));
    for b in &d.build_systems {
        println!("  build      {} · {}", b.id, b.file);
    }
    for t in &d.test_commands {
        println!("  test       {}", t.command);
    }
    for r in &pr.environment.runtimes {
        println!("  runtime    {} {} ({})", r.name, r.version.as_deref().unwrap_or("-"), r.source);
    }
    for e in &d.env_names {
        println!("  env names  {} · {}", e.file, e.names.join(", "));
    }
    let areas: Vec<&str> = pr.plan.tree.iter().map(|n| n.title.as_str()).collect();
    println!("  first plan {} rolling-wave pillars: {}", areas.len(), areas.join(", "));
    println!("  approving writes:");
    for w in &pr.writes {
        println!("    {w}");
    }
    if pr.status == "proposed" {
        println!(
            "{}",
            paint(p().muted, "Nothing in the folder has changed. `nasaq adopt approve` or `nasaq adopt cancel`.")
        );
    }
}

/// `nasaq adopt`: discover (read-only), show, approve or cancel.
pub async fn adopt_cmd(http: &reqwest::Client, args: AdoptArgs) -> Result<()> {
    let root = root()?;
    let store = super::adopt_store(&root)?;
    let log = crate::plan::recorder(&root);
    match args.cmd {
        None => {
            let existing = store.load()?.filter(|p| p.status == "proposed" && !args.refresh);
            let pr = match existing {
                Some(p) => p,
                None => {
                    let host = crate::muassis::AppHost::new(http);
                    let key = crate::store::project_key(&root);
                    adopt::discover(&root, &store, &key, &host, "user:local", &log).await?
                }
            };
            if args.json {
                return print_json(&serde_json::to_value(&pr)?);
            }
            print_proposal(&pr);
            Ok(())
        }
        Some(AdoptCmd::Show { json }) => {
            let Some(pr) = store.load()? else { bail!("no adoption proposal here: run `nasaq adopt` first") };
            if json {
                return print_json(&serde_json::to_value(&pr)?);
            }
            print_proposal(&pr);
            Ok(())
        }
        Some(AdoptCmd::Cancel) => {
            let d = Decide { decision: "cancel", nasaq_md: None, comment: None, by: "user:local" };
            adopt::approve(&root, &store, d, &super::register, &log)?;
            println!("Adoption cancelled; nothing in the folder changed.");
            Ok(())
        }
        Some(AdoptCmd::Approve { nasaq_md, comment, json }) => {
            let text = nasaq_md.map(std::fs::read_to_string).transpose()?;
            let decision = if text.is_some() { "approve_with_edits" } else { "approve" };
            let d = Decide { decision, nasaq_md: text.as_deref(), comment: comment.as_deref(), by: "user:local" };
            let AdoptOutcome::Adopted(done) = adopt::approve(&root, &store, d, &super::register, &log)? else {
                return Ok(());
            };
            let after = super::after_adoption(&root, http, &done.written).await;
            if json {
                return print_json(&json!({ "request": done.request, "plan_rev": done.plan_rev,
                    "written": done.written, "env": after["env"], "baseline": after["baseline"],
                    "baseline_error": after["baseline_error"] }));
            }
            println!("{} adopted as {} (plan rev {})", paint(p().success, "✓"), done.request, done.plan_rev);
            for w in &done.written {
                println!("  wrote {w}");
            }
            let env = &after["env"];
            match env["error"].as_str() {
                Some(e) => println!("  {} {e}", paint(p().warning, "env not planned:")),
                None => println!(
                    "  env   plan {} · {} steps · G3 {} (nothing installed; `nasaq env apply` after G3)",
                    env["plan"],
                    env["steps"],
                    s(env, "gate")
                ),
            }
            match (after["baseline"].as_str(), after["baseline_error"].as_str()) {
                (Some(h), _) => println!("  baseline commit {h}"),
                (None, Some(e)) => println!("  {} {e}", paint(p().warning, "no baseline commit:")),
                _ => println!("  {}", paint(p().muted, "no baseline commit (not a Git repository)")),
            }
            Ok(())
        }
    }
}

/// `nasaq history …`.
#[derive(Subcommand)]
pub enum HistoryCmd {
    /// What the project looked like at a moment (unix seconds): live plan, assignment, environment.
    At { unix: u64 },
    /// Compare two revisions: `plan 2 5`, `assign 1 3` or `env 1 2`.
    Compare {
        #[arg(value_parser = ["plan", "assign", "env"])]
        kind: String,
        from: u32,
        to: u32,
    },
    /// The values to filter the plan by: state, pillar, role and model, wave, risk.
    Facets {
        /// Plan revision (default: live).
        #[arg(long)]
        rev: Option<u32>,
    },
}

/// `nasaq history`.
#[derive(Args)]
#[command(args_conflicts_with_subcommands = true)]
pub struct HistoryArgs {
    #[command(subcommand)]
    pub cmd: Option<HistoryCmd>,
    /// Only these kinds (repeat): request, plan, gate, assign, env, readiness, flow.
    #[arg(long = "kind")]
    pub kinds: Vec<String>,
    /// Only this request.
    #[arg(long)]
    pub request: Option<String>,
    #[arg(long)]
    pub json: bool,
}

/// `nasaq history`: the project's revisions and decisions, oldest first.
pub fn history_cmd(args: HistoryArgs) -> Result<()> {
    let root = root()?;
    match args.cmd {
        None => {
            let f = history::Filter {
                kinds: args.kinds,
                request: args.request.as_deref().map(nasaq_intake::store::normalize_request_id),
                ..Default::default()
            };
            let t = history::timeline(&root, &f)?;
            if args.json {
                return print_json(&serde_json::to_value(&t)?);
            }
            if t.items.is_empty() {
                println!("Nothing has happened here yet.");
            }
            for i in &t.items {
                println!(
                    "{}  {:<9} {:<10} {}",
                    paint(p().muted, i.at.to_string()),
                    i.kind,
                    paint(p().primary, &i.id),
                    i.summary
                );
            }
            Ok(())
        }
        Some(HistoryCmd::At { unix }) => print_json(&history::at(&root, unix)?),
        Some(HistoryCmd::Compare { kind, from, to }) => print_json(&history::compare(&root, &kind, from, to)?),
        Some(HistoryCmd::Facets { rev }) => print_json(&history::facets(&root, rev)?["facets"]),
    }
}
