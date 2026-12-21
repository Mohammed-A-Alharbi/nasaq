//! `nasaq task` and `nasaq source`: hand NASAQ a task with its files, and see what intake made of
//! them (pipeline.md §5).

use std::io::{BufRead, IsTerminal, Write};
use std::path::PathBuf;
use std::sync::Arc;

use anstream::println;
use anyhow::{Context, Result, bail};
use clap::{Args, Subcommand};
use futures_util::future::BoxFuture;
use nasaq_domain::Value;
use nasaq_domain::stage::StageOutcome;
use nasaq_intake::{Gate, GateAnswer, GateItem, Later, SourceRecord, Store};
use nasaq_pipeline::StageUpdate;
use serde_json::json;

use crate::style::{p, paint};

/// `nasaq task`.
#[derive(Args)]
#[command(args_conflicts_with_subcommands = true)]
pub struct TaskArgs {
    #[command(subcommand)]
    pub cmd: Option<TaskCmd>,
    /// What you want done, in your words (Arabic or English).
    pub text: Option<String>,
    /// Attach a file (spec, design tokens, PDF, screenshot…); repeat for more.
    #[arg(short = 'a', long = "attach", value_name = "FILE")]
    pub attach: Vec<PathBuf>,
    /// Planning depth: auto (NASAQ picks from size and risk), lamha, mujaz, mufassal or shamil.
    #[arg(long, value_parser = ["auto", "lamha", "mujaz", "mufassal", "shamil"], default_value = "auto")]
    pub mode: String,
    /// Whether pages the local pass couldn't read may go to a model: never, ask or allow
    /// (default: the project's [sources] cloud, else your privacy setting).
    #[arg(long, value_parser = ["never", "ask", "allow"])]
    pub cloud: Option<String>,
    /// Don't ask clarifying questions later; record assumptions instead.
    #[arg(long)]
    pub skip_questions: bool,
    /// Print the request as JSON at the end.
    #[arg(long)]
    pub json: bool,
}

/// `nasaq task list|show`.
#[derive(Subcommand)]
pub enum TaskCmd {
    /// The requests in this project, newest first.
    List {
        #[arg(long)]
        json: bool,
    },
    /// What intake's rules would make of a request here (type, size, risk, mode, lane, and why),
    /// without saving it or asking a model.
    Classify {
        text: String,
        #[arg(long)]
        json: bool,
    },
    /// One request: text, classification and its sources.
    Show {
        /// REQ-0003 (or 3).
        id: String,
        #[arg(long)]
        json: bool,
    },
}

/// `nasaq source …`.
#[derive(Subcommand)]
pub enum SourceCmd {
    /// The sources in this project (or of one request), with their digests.
    List {
        /// Only this request's sources.
        #[arg(long, value_name = "REQ")]
        request: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// One source: how it was read, page by page, and what's flagged.
    Show {
        /// SRC3.
        id: String,
        #[arg(long)]
        json: bool,
    },
    /// Print a source's extracted text (all, or some pages).
    Read {
        id: String,
        /// Pages, e.g. 4-6 or 1,3.
        #[arg(long)]
        pages: Option<String>,
        /// Most characters to print.
        #[arg(long, value_name = "N")]
        max_chars: Option<usize>,
    },
    /// Search the sources' text by keywords (Arabic and English).
    Search {
        query: String,
        /// Only this source.
        #[arg(long, value_name = "SRC")]
        source: Option<String>,
        #[arg(long, default_value_t = 10)]
        limit: usize,
        #[arg(long)]
        json: bool,
    },
    /// Gate G0: send a source's unread pages (all, or --pages) to a model to read them.
    Approve {
        id: String,
        #[arg(long)]
        pages: Option<String>,
        #[arg(long)]
        json: bool,
    },
}

/// Gate G0 in a terminal: asks once for all of a request's waiting pages.
pub struct TerminalGate;

impl Gate for TerminalGate {
    fn decide<'a>(&'a self, items: &'a [GateItem]) -> BoxFuture<'a, GateAnswer> {
        Box::pin(async move {
            if !std::io::stdin().is_terminal() || !std::io::stderr().is_terminal() {
                return GateAnswer::Later;
            }
            let mut err = anstream::stderr();
            let _ = writeln!(err, "{}", paint(p().warning, "? G0 · read these pages with a model?"));
            let mut total = 0.0;
            for i in items {
                let model = i.model.as_deref().unwrap_or("no model connected");
                let cost =
                    i.estimated_cost_usd.map(|c| format!("about ${c:.3}")).unwrap_or_else(|| "cost unknown".into());
                total += i.estimated_cost_usd.unwrap_or(0.0);
                let _ = writeln!(
                    err,
                    "  {} {} {} · {} · {model} · {cost}",
                    paint(p().primary, &i.source),
                    i.name,
                    nasaq_intake::chunk::pages_label(&i.pages),
                    i.reason
                );
            }
            let _ = write!(err, "  Send them (about ${total:.3} in all)? [y/N] ");
            let _ = err.flush();
            let answer = tokio::task::spawn_blocking(|| {
                let mut line = String::new();
                std::io::stdin().lock().read_line(&mut line).map(|_| line).unwrap_or_default()
            })
            .await
            .unwrap_or_default();
            match answer.trim().to_ascii_lowercase().as_str() {
                "y" | "yes" | "نعم" => GateAnswer::Approve,
                "n" | "no" | "لا" => GateAnswer::Deny,
                _ => GateAnswer::Later,
            }
        })
    }
}

fn store() -> Result<Store> {
    Ok(Store::new(&std::env::current_dir()?))
}

fn line(s: &SourceRecord) -> String {
    let mut out = format!("  {}", s.digest);
    for n in &s.needs {
        let what = if n.awaiting { "waiting for G0" } else { "unread" };
        out.push_str(&format!(
            "\n    {} {} {what} ({}: {}) · `nasaq source approve {}`",
            paint(p().warning, "!"),
            nasaq_intake::chunk::pages_label(&n.pages),
            n.capability,
            n.reason,
            s.id
        ));
    }
    for f in &s.flags {
        out.push_str(&format!("\n    {} {f}", paint(p().muted, "·")));
    }
    out
}

/// Prints one request.
fn print_task(store: &Store, id: &str) -> Result<()> {
    let r = store.load_request(id)?;
    let c = store.load_classification(&r.id)?;
    let state = match r.status.name() {
        "ready" => paint(p().success, "ready"),
        "needs_input" => paint(p().warning, "needs input"),
        "failed" => paint(p().danger, "failed"),
        s => paint(p().muted, s),
    };
    println!("{} {state}  {}", paint(p().primary, &r.id), r.text);
    if let Some(c) = c {
        println!(
            "  {}",
            paint(
                p().muted,
                format!(
                    "{} · {} risk · {} · mode {} · {} lane · by {}",
                    c.size.name(),
                    c.risk.name(),
                    c.kind.name(),
                    c.mode.name(),
                    c.lane.name(),
                    c.decided_by
                )
            )
        );
        for w in c.why.iter().chain(&c.lane_why) {
            println!("  {}", paint(p().subtle, w));
        }
    }
    if let Some(e) = &r.error {
        println!("  {}", paint(p().danger, e));
    }
    let idx = store.index()?;
    for s in r.sources.iter().filter_map(|s| idx.get(s)) {
        println!("{}", line(s));
    }
    Ok(())
}

/// `nasaq task "<text>"`: runs Istilam here.
pub async fn submit(http: &reqwest::Client, args: TaskArgs) -> Result<()> {
    let Some(text) = args.text.clone() else { bail!("say what you want done: nasaq task \"…\" [-a FILE]") };
    let root = std::env::current_dir()?;
    let mut attachments = Vec::new();
    for a in &args.attach {
        let abs = std::path::absolute(a).with_context(|| format!("can't find {}", a.display()))?;
        if !abs.is_file() {
            bail!("{} isn't a file", a.display());
        }
        attachments.push(json!({ "path": abs }));
    }
    let store = Store::new(&root);
    let id = store.reserve_request_id()?;
    let mut prefs = json!({ "planning_mode": args.mode });
    if args.skip_questions {
        prefs["clarification"] = json!("skip");
    }
    if let Some(c) = &args.cloud {
        prefs["sources_cloud"] = json!(c);
    }
    let input = json!({
        "id": id, "text": text, "attachments": attachments, "preferences": prefs,
        "submitter": super::submitter(), "project": super::project_id(&root),
    });
    let gate: Arc<dyn Gate> = if args.json { Arc::new(Later) } else { Arc::new(TerminalGate) };
    let pipeline = super::pipeline(&root, http, gate);
    let log = Arc::new(std::sync::Mutex::new(crate::store::events(&root)?));
    let json_out = args.json;
    let (_, outcome) = pipeline
        .run(nasaq_pipeline::new_run_id(), "istilam", input, &root, log, move |u| {
            if json_out {
                return;
            }
            if let StageUpdate::Progress { step, total, message, .. } = u {
                println!("  {} {message}", paint(p().muted, format!("[{step}/{total}]")));
            }
        })
        .await?;
    if json_out {
        let task = store.task(&id).unwrap_or(Value::Null);
        println!("{}", serde_json::to_string_pretty(&json!({ "outcome": outcome.name(), "task": task }))?);
    } else {
        println!();
        print_task(&store, &id)?;
        if let StageOutcome::NeedsInput { .. } = outcome {
            println!(
                "{}",
                paint(
                    p().warning,
                    "Some pages wait for your approval (G0): `nasaq source approve <SRC>`, or run the task again with --cloud allow."
                )
            );
        }
    }
    if let StageOutcome::Failed { error } = outcome {
        bail!("{error}");
    }
    Ok(())
}

/// `nasaq task list|show`.
pub fn task(cmd: TaskCmd) -> Result<()> {
    let store = store()?;
    match cmd {
        TaskCmd::List { json } => {
            let items = store.task_items()?;
            if json {
                println!("{}", serde_json::to_string_pretty(&json!({ "tasks": items }))?);
                return Ok(());
            }
            if items.is_empty() {
                println!("No tasks here yet. Start one: nasaq task \"…\" [-a FILE]");
            }
            for t in items {
                let c = &t["classification"];
                let flagged = t["flagged"].as_u64().unwrap_or(0);
                println!(
                    "{}  {:<11} {}  {}{}",
                    paint(p().primary, t["id"].as_str().unwrap_or("")),
                    t["status"].as_str().unwrap_or(""),
                    paint(
                        p().muted,
                        format!(
                            "{} {} {}",
                            c["size"].as_str().unwrap_or("-"),
                            c["risk"].as_str().unwrap_or("-"),
                            c["mode"].as_str().unwrap_or("-")
                        )
                    ),
                    crate::tui::truncate_to_width(t["text"].as_str().unwrap_or(""), 70),
                    if flagged > 0 { paint(p().warning, format!("  ({flagged} flagged)")) } else { String::new() }
                );
            }
        }
        TaskCmd::Classify { .. } => bail!("`nasaq task classify` needs the engine; run it from `nasaq`"),
        TaskCmd::Show { id, json } => {
            if json {
                println!("{}", serde_json::to_string_pretty(&store.task(&id)?)?);
            } else {
                print_task(&store, &id)?;
            }
        }
    }
    Ok(())
}

/// `nasaq source …`.
pub async fn source(http: &reqwest::Client, cmd: SourceCmd) -> Result<()> {
    let store = store()?;
    match cmd {
        SourceCmd::List { request, json } => {
            if json {
                let items = store.source_summaries(request.as_deref())?;
                println!("{}", serde_json::to_string_pretty(&json!({ "sources": items }))?);
                return Ok(());
            }
            let idx = store.index()?;
            let req = request.map(|r| nasaq_intake::store::normalize_request_id(&r));
            let mine: Vec<&SourceRecord> =
                idx.items.iter().filter(|s| req.as_ref().is_none_or(|r| s.requests.contains(r))).collect();
            if mine.is_empty() {
                println!("No sources yet. Attach files to a task: nasaq task \"…\" -a FILE");
            }
            for s in mine {
                println!("{}", line(s));
            }
        }
        SourceCmd::Show { id, json } => {
            let s = store.source(&id)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&s)?);
                return Ok(());
            }
            println!("{}", paint(p().primary, &s.digest));
            println!(
                "  {}",
                paint(
                    p().muted,
                    format!(
                        "{} · {} bytes · {} page(s) · {} ({}) · ${:.4} · from {} · used by {}",
                        s.kind.name(),
                        s.size,
                        s.pages,
                        s.method,
                        s.confidence.name(),
                        s.cost_usd,
                        s.path,
                        s.requests.join(", ")
                    )
                )
            );
            for r in &s.page_reads {
                println!(
                    "  page {:<4} {} ({}) · {} chars{}",
                    r.page,
                    r.method,
                    r.confidence.name(),
                    r.chars,
                    r.cost_usd.map(|c| format!(" · ${c:.4}")).unwrap_or_default()
                );
            }
            for q in &s.suspicious {
                let at =
                    q.page.map(|p| format!("page {p}")).or(q.line.map(|l| format!("line {l}"))).unwrap_or_default();
                println!("  {} suspicious {at}: {}", paint(p().warning, "!"), q.text);
            }
            println!("{}", line(&s).lines().skip(1).collect::<Vec<_>>().join("\n"));
        }
        SourceCmd::Read { id, pages, max_chars } => {
            let r = store.read(&id, pages.as_deref(), max_chars)?;
            println!("{}", r.text);
            if r.truncated {
                anstream::eprintln!("{}", paint(p().muted, "[cut; use --pages or --max-chars]"));
            }
        }
        SourceCmd::Search { query, source, limit, json } => {
            let hits = store.search(&query, source.as_deref(), limit)?;
            if json {
                let items: Vec<Value> = hits
                    .iter()
                    .map(|h| json!({ "id": h.source, "page": h.page, "score": h.score, "snippet": h.snippet }))
                    .collect();
                println!("{}", serde_json::to_string_pretty(&json!({ "hits": items }))?);
                return Ok(());
            }
            if hits.is_empty() {
                println!("No passage matches \"{query}\".");
            }
            for h in hits {
                println!(
                    "{} {}",
                    paint(p().primary, format!("{} p.{}", h.source, h.page)),
                    paint(p().muted, format!("{:.2}", h.score))
                );
                println!("  {}", h.snippet.replace('\n', " "));
            }
        }
        SourceCmd::Approve { id, pages, json } => {
            let root = std::env::current_dir()?;
            let rec = super::api::approve_now(&root, http, &id, pages.as_deref()).await?;
            if json {
                println!("{}", serde_json::to_string_pretty(&rec.summary())?);
            } else {
                println!("{} {}", paint(p().success, "✓ read"), rec.digest);
                println!("  {}", paint(p().muted, format!("cost so far ${:.4}", rec.cost_usd)));
            }
        }
    }
    Ok(())
}

/// `/task <text>` in a session: runs intake here; pages that need a model wait for
/// `nasaq source approve`. Returns what to show.
pub async fn slash(http: &reqwest::Client, text: &str) -> Result<String> {
    let text = text.trim();
    if text.is_empty() {
        bail!("/task <what you want done>  (attach files with `nasaq task \"…\" -a FILE`)");
    }
    let root = std::env::current_dir()?;
    let store = Store::new(&root);
    let id = store.reserve_request_id()?;
    let input = json!({ "id": id, "text": text, "submitter": super::submitter(), "project": super::project_id(&root) });
    let log = Arc::new(std::sync::Mutex::new(crate::store::events(&root)?));
    let pipeline = super::pipeline(&root, http, Arc::new(Later));
    let (_, outcome) = pipeline.run(nasaq_pipeline::new_run_id(), "istilam", input, &root, log, |_| {}).await?;
    if let StageOutcome::Failed { error } = outcome {
        bail!("{error}");
    }
    let r = store.load_request(&id)?;
    let c = store.load_classification(&id)?;
    Ok(match c {
        Some(c) => format!(
            "{} {} · {} · {} risk · {} · mode {} ({})",
            r.id,
            r.status.name(),
            c.size.name(),
            c.risk.name(),
            c.kind.name(),
            c.mode.name(),
            c.why.join("; ")
        ),
        None => format!("{} {}", r.id, r.status.name()),
    })
}
