//! `nasaq plan`: plan a request with Al-Mukhattit, answer its questions, look at the plan and its
//! revisions, edit it with patches or AI proposals, and decide gate G1 (pipeline.md §6, §13).

use std::collections::BTreeMap;
use std::io::{BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anstream::println;
use anyhow::{Context, Result, anyhow, bail};
use clap::{Args, Subcommand};
use nasaq_domain::Value;
use nasaq_domain::stage::StageOutcome;
use nasaq_mimar::{Decision, Patch, PlanStore, render};
use nasaq_pipeline::StageUpdate;
use nasaq_planner::questions::{self, Skip};
use serde_json::json;

use crate::style::{p, paint};

/// `nasaq plan`.
#[derive(Args)]
#[command(args_conflicts_with_subcommands = true)]
pub struct PlanArgs {
    #[command(subcommand)]
    pub cmd: Option<PlanCmd>,
    /// The request to plan (REQ-0003 or 3; default: the newest one intake made ready).
    pub request: Option<String>,
    /// Planning depth: auto (from the classification), lamha, mujaz, mufassal or shamil.
    #[arg(long)]
    pub mode: Option<String>,
    /// Ask no questions; the planner records its assumptions instead.
    #[arg(long)]
    pub skip_questions: bool,
    /// What the planner must take into account (after a send-back, say).
    #[arg(long)]
    pub feedback: Option<String>,
    /// Print the result as JSON.
    #[arg(long)]
    pub json: bool,
}

/// How `plan show` prints.
#[derive(Args, Clone, Copy)]
#[group(multiple = false)]
pub struct Format {
    /// The readable plan document (Markdown).
    #[arg(long)]
    pub md: bool,
    /// An outline of the tree (the default).
    #[arg(long)]
    pub tree: bool,
    /// The plan as JSON, as the engine protocol sends it.
    #[arg(long)]
    pub json: bool,
}

/// `nasaq plan …`.
#[derive(Subcommand)]
pub enum PlanCmd {
    /// Answer the planner's questions, then plan. Questions you don't answer are skipped and
    /// their defaults become assumptions.
    Answer {
        request: String,
        /// An answer, as Q1="text"; repeat for more.
        #[arg(long = "answer", value_name = "Q=TEXT")]
        answers: Vec<String>,
        /// Skip this question (its default becomes an assumption); repeat for more.
        #[arg(long = "skip", value_name = "Q")]
        skip: Vec<String>,
        /// Skip every question.
        #[arg(long)]
        skip_all: bool,
        #[arg(long)]
        json: bool,
    },
    /// Show the plan: the live revision, a request's newest revision, or --rev N.
    Show {
        request: Option<String>,
        #[arg(long, value_name = "N")]
        rev: Option<u32>,
        #[command(flatten)]
        format: Format,
    },
    /// Run the MIMAR validator on a revision (default: live) or on a plan file.
    Validate {
        #[arg(long, value_name = "N", conflicts_with = "file")]
        rev: Option<u32>,
        /// A plan file (YAML or JSON) to check without saving it.
        #[arg(long, value_name = "FILE")]
        file: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Every revision, newest first, with its cause and validator counts.
    Revisions {
        #[arg(long)]
        json: bool,
    },
    /// What changed between two revisions.
    Diff {
        from: u32,
        to: u32,
        #[arg(long)]
        json: bool,
    },
    /// Apply a patch file (YAML or JSON) to the live plan; it becomes the next revision.
    Edit {
        patch: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Ask the planner to propose an edit; nothing changes until you accept it.
    Propose {
        instruction: String,
        /// A node the instruction is about; repeat for more.
        #[arg(long = "node", value_name = "CODE")]
        nodes: Vec<String>,
        #[arg(long)]
        json: bool,
    },
    /// The planner's proposals, newest first.
    Proposals {
        /// open, accepted, rejected or stale.
        #[arg(long)]
        status: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Apply a proposal to the live plan.
    Accept {
        id: String,
        #[arg(long)]
        json: bool,
    },
    /// Reject a proposal (it's kept, with your comment).
    Reject {
        id: String,
        #[arg(long)]
        comment: Option<String>,
    },
    /// Gate G1: where it stands, or approve, send back or cancel the plan.
    Gate {
        /// show (default), approve, approve-with-edits, send-back or cancel.
        #[arg(value_parser = ["show", "approve", "approve-with-edits", "send-back", "cancel"], default_value = "show")]
        decision: String,
        /// The request (default: the live plan's).
        #[arg(long)]
        request: Option<String>,
        /// Why (required for send-back: what to change).
        #[arg(long)]
        comment: Option<String>,
        /// For approve-with-edits: the patch file.
        #[arg(long, value_name = "FILE")]
        patch: Option<PathBuf>,
        /// For send-back: don't plan again now.
        #[arg(long)]
        no_replan: bool,
        #[arg(long)]
        json: bool,
    },
    /// The planning modes and their limits (built in, or this project's .nasaq/planning-modes.toml).
    Modes {
        #[arg(long)]
        json: bool,
    },
}

fn root() -> Result<PathBuf> {
    Ok(std::env::current_dir()?)
}

fn print_json(v: &Value) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(v)?);
    Ok(())
}

fn read_doc(path: &Path) -> Result<Value> {
    let text = std::fs::read_to_string(path).with_context(|| format!("can't read {}", path.display()))?;
    let v: Value = if path.extension().is_some_and(|e| e == "json") {
        serde_json::from_str(&text)?
    } else {
        serde_yaml::from_str(&text).with_context(|| format!("{} isn't YAML or JSON", path.display()))?
    };
    Ok(v)
}

fn read_patch(path: &Path) -> Result<Patch> {
    serde_json::from_value(read_doc(path)?).with_context(|| format!("{} isn't a patch", path.display()))
}

/// The newest request intake made ready.
fn newest_ready(root: &Path) -> Result<String> {
    let store = nasaq_intake::Store::new(root);
    store
        .requests()?
        .into_iter()
        .rev()
        .find(|r| r.status == nasaq_intake::RequestStatus::Ready)
        .map(|r| r.id)
        .ok_or_else(|| anyhow!("no request is ready to plan: start one with `nasaq task \"…\"`"))
}

/// `nasaq plan [REQ]`: runs the planner, asking its questions in a terminal.
pub async fn run(http: &reqwest::Client, args: PlanArgs) -> Result<()> {
    let root = root()?;
    let request = match &args.request {
        Some(r) => nasaq_intake::store::normalize_request_id(r),
        None => newest_ready(&root)?,
    };
    let mut input = json!({ "request": request });
    if let Some(m) = &args.mode {
        input["mode"] = json!(m);
    }
    if args.skip_questions {
        input["clarification"] = json!("skip");
    }
    if let Some(f) = &args.feedback {
        input["feedback"] = json!(f);
    }
    plan_and_report(http, &root, &request, input, args.json).await
}

/// Plans `request` again with `feedback` (after a send-back at G2) and prints the result.
pub async fn replan(http: &reqwest::Client, root: &Path, request: &str, feedback: &str, json_out: bool) -> Result<()> {
    plan_and_report(http, root, request, json!({ "request": request, "feedback": feedback }), json_out).await
}

async fn plan_and_report(
    http: &reqwest::Client,
    root: &Path,
    request: &str,
    input: Value,
    json_out: bool,
) -> Result<()> {
    let mut input = input;
    loop {
        let outcome = run_stage(http, root, input.clone(), json_out).await?;
        match outcome {
            StageOutcome::NeedsInput { .. } => {
                let interactive = !json_out && std::io::stdin().is_terminal() && std::io::stderr().is_terminal();
                if !interactive {
                    let q = super::questions_message(root, request)?.unwrap_or(Value::Null);
                    if json_out {
                        return print_json(&json!({ "outcome": "needs_input", "questions": q }));
                    }
                    print_questions(&q);
                    println!(
                        "\nAnswer with `nasaq plan answer {request} --answer Q1=\"…\"`, or skip with `--skip-all`."
                    );
                    return Ok(());
                }
                ask_in_terminal(root, request)?;
                input = json!({ "request": request });
            }
            StageOutcome::Failed { error } => bail!("{error}"),
            _ => return report(root, json_out),
        }
    }
}

async fn run_stage(http: &reqwest::Client, root: &Path, input: Value, json_out: bool) -> Result<StageOutcome> {
    let pipeline = crate::intake::pipeline(root, http, Arc::new(nasaq_intake::Later));
    let log = Arc::new(std::sync::Mutex::new(crate::store::events(root)?));
    let (_, outcome) = pipeline
        .run(nasaq_pipeline::new_run_id(), "plan", input, root, log, move |u| {
            if json_out {
                return;
            }
            if let StageUpdate::Progress { step, total, message, .. } = u {
                println!("  {} {message}", paint(p().muted, format!("[{step}/{total}]")));
            }
        })
        .await?;
    Ok(outcome)
}

fn print_questions(q: &Value) {
    for item in q["questions"].as_array().into_iter().flatten() {
        println!(
            "{}  {}\n     {}",
            paint(p().primary, item["id"].as_str().unwrap_or("")),
            item["text"].as_str().unwrap_or(""),
            paint(p().muted, format!("if skipped: {}", item["default"].as_str().unwrap_or("")))
        );
    }
}

fn ask_in_terminal(root: &Path, request: &str) -> Result<()> {
    let q = questions::load(root, request)?.ok_or_else(|| anyhow!("{request} has no questions"))?;
    eprintln!("\nAl-Mukhattit needs {} answer(s). Press Enter to skip one and keep its default.", q.items.len());
    let mut answers = BTreeMap::new();
    let stdin = std::io::stdin();
    for item in &q.items {
        eprintln!("\n{} {}", paint(p().primary, &item.id), item.text);
        if !item.why.is_empty() {
            eprintln!("   {}", paint(p().muted, &item.why));
        }
        eprint!("   {} ", paint(p().muted, format!("[{}] >", item.default)));
        std::io::stderr().flush()?;
        let mut line = String::new();
        stdin.lock().read_line(&mut line)?;
        if !line.trim().is_empty() {
            answers.insert(item.id.clone(), line.trim().to_string());
        }
    }
    let q = questions::answer(root, request, &answers, &Skip::These(Vec::new()))?;
    super::recorder(root)(nasaq_planner::answered_event(&q));
    Ok(())
}

/// Prints the newest revision and where G1 stands.
fn report(root: &Path, json_out: bool) -> Result<()> {
    let store = PlanStore::new(root);
    let latest = store.latest()?.ok_or_else(|| anyhow!("the planner saved no revision"))?;
    let plan = super::plan_message(root, Some(latest.meta.rev), None)?;
    let gate = super::gate_message(root, Some(&latest.meta.request))?;
    if json_out {
        return print_json(&json!({ "outcome": "done", "plan": plan, "gate": gate }));
    }
    println!();
    print!("{}", render::tree(&latest));
    print_findings(&plan["validation"]);
    if let Some(pl) = &latest.meta.planner {
        println!(
            "{}",
            paint(
                p().muted,
                format!(
                    "{} · {} calls · {} in / {} out tokens · {}",
                    pl.model,
                    pl.calls,
                    pl.input_tokens,
                    pl.output_tokens,
                    nasaq_providers::format_usd(pl.cost_usd)
                )
            )
        );
    }
    println!("Saved {}", store.relative(&store.revision_path(latest.meta.rev)));
    print_gate(&gate);
    Ok(())
}

fn print_findings(v: &Value) {
    let (e, w) = (v["errors"].as_u64().unwrap_or(0), v["warnings"].as_u64().unwrap_or(0));
    let head = format!("{e} errors, {w} warnings");
    println!("{}", if e > 0 { paint(p().danger, head) } else { paint(p().success, head) });
    for f in v["findings"].as_array().into_iter().flatten() {
        let style = if f["severity"] == "error" { p().danger } else { p().warning };
        println!(
            "  {} {} {}",
            paint(style, f["rule"].as_str().unwrap_or("")),
            paint(p().muted, f["node"].as_str().unwrap_or("-")),
            f["message"].as_str().unwrap_or("")
        );
    }
}

fn print_gate(g: &Value) {
    let status = g["status"].as_str().unwrap_or("none");
    let line = match status {
        "awaiting" => "G1 waits for you: `nasaq plan gate approve`, `send-back --comment \"…\"` or `cancel`".to_string(),
        "approved" if g["auto"] == true => "G1 approved by policy (Lamha, low risk)".to_string(),
        "approved" => "G1 approved".to_string(),
        "sent_back" => "G1: sent back".to_string(),
        "cancelled" => "G1: cancelled".to_string(),
        _ => "G1 can't open: the newest revision has validator errors (a draft). Fix it with `nasaq plan edit` or plan again.".to_string(),
    };
    println!("{}", paint(if status == "awaiting" { p().warning } else { p().muted }, line));
}

/// `nasaq plan <subcommand>`.
pub async fn command(http: &reqwest::Client, cmd: PlanCmd) -> Result<()> {
    let root = root()?;
    let store = PlanStore::new(&root);
    match cmd {
        PlanCmd::Answer { request, answers, skip, skip_all, json } => {
            let request = nasaq_intake::store::normalize_request_id(&request);
            let mut map = BTreeMap::new();
            for a in answers {
                let (k, v) = a.split_once('=').ok_or_else(|| anyhow!("write answers as Q1=\"text\""))?;
                map.insert(k.trim().to_uppercase(), v.trim().to_string());
            }
            let skip = if skip_all { Skip::All } else { Skip::These(skip) };
            let q = questions::answer(&root, &request, &map, &skip)?;
            super::recorder(&root)(nasaq_planner::answered_event(&q));
            plan_and_report(http, &root, &request, json!({ "request": request }), json).await
        }
        PlanCmd::Show { request, rev, format } => {
            let rev = match (rev, request) {
                (Some(r), _) => Some(r),
                (None, Some(req)) => {
                    let req = nasaq_intake::store::normalize_request_id(&req);
                    let found = store.revisions()?.into_iter().rev().find(|p| p.meta.request == req);
                    Some(found.ok_or_else(|| anyhow!("{req} has no plan revision"))?.meta.rev)
                }
                (None, None) => None,
            };
            let fmt = if format.md {
                "markdown"
            } else if format.json {
                "json"
            } else {
                "tree"
            };
            let msg = super::plan_message(&root, rev, Some(fmt))?;
            if msg["plan"].is_null() {
                println!("No plan here yet. Plan a request: nasaq plan REQ-0001");
                return Ok(());
            }
            match fmt {
                "json" => print_json(&msg),
                "markdown" => {
                    print!("{}", msg["markdown"].as_str().unwrap_or(""));
                    Ok(())
                }
                _ => {
                    print!("{}", msg["tree"].as_str().unwrap_or(""));
                    print_findings(&msg["validation"]);
                    Ok(())
                }
            }
        }
        PlanCmd::Validate { rev, file, json } => {
            let msg = match file {
                Some(f) => {
                    let plan = read_doc(&f)?;
                    let history: Vec<_> = store
                        .revisions()?
                        .into_iter()
                        .filter(|p| p.meta.state == nasaq_mimar::RevState::Valid)
                        .collect();
                    let live = store.live()?;
                    let check = nasaq_mimar::Check { history: &history, previous: live.as_ref(), mode: None };
                    let (_, r) = nasaq_mimar::validate::validate_value(&plan, check);
                    json!({ "rev": null, "validation": super::validation(&r) })
                }
                None => {
                    let plan = match rev {
                        Some(r) => store.revision(r)?,
                        None => super::pick(&store, None)?.ok_or(nasaq_mimar::MimarError::NoPlan)?,
                    };
                    let r = store.report(&plan, super::mode_of(&root, &plan).as_ref())?;
                    json!({ "rev": plan.meta.rev, "validation": super::validation(&r) })
                }
            };
            if json {
                return print_json(&msg);
            }
            print_findings(&msg["validation"]);
            if msg["validation"]["errors"].as_u64().unwrap_or(0) > 0 {
                bail!("the plan breaks MIMAR rules");
            }
            Ok(())
        }
        PlanCmd::Revisions { json } => {
            let msg = super::revisions_message(&root)?;
            if json {
                return print_json(&msg);
            }
            let items = msg["items"].as_array().cloned().unwrap_or_default();
            if items.is_empty() {
                println!("No plan revisions yet.");
            }
            for r in items {
                let live = if r["live"] == true { paint(p().success, " live") } else { String::new() };
                println!(
                    "{} {}{}  {}  {}  {} errors, {} warnings  {}",
                    paint(p().primary, format!("rev {}", r["rev"])),
                    paint(
                        p().muted,
                        format!("from {}", r["parent_rev"].as_u64().map(|v| v.to_string()).unwrap_or("-".into()))
                    ),
                    live,
                    r["request"].as_str().unwrap_or(""),
                    r["state"].as_str().unwrap_or(""),
                    r["errors"],
                    r["warnings"],
                    format!(
                        "{} by {}: {}",
                        r["cause"]["kind"].as_str().unwrap_or(""),
                        r["cause"]["by"].as_str().unwrap_or(""),
                        r["cause"]["summary"].as_str().unwrap_or("")
                    )
                );
            }
            Ok(())
        }
        PlanCmd::Diff { from, to, json } => {
            let d = super::diff_message(&root, from, to)?;
            if json {
                return print_json(&d);
            }
            print_diff(&d);
            Ok(())
        }
        PlanCmd::Edit { patch, json } => {
            let patch = read_patch(&patch)?;
            let msg = super::api::edit(&root, &patch, "user:local")?;
            if json {
                return print_json(&msg);
            }
            println!("rev {} ({})", msg["rev"], msg["state"].as_str().unwrap_or(""));
            print_findings(&msg["validation"]);
            print_diff(&msg["diff"]);
            Ok(())
        }
        PlanCmd::Propose { instruction, nodes, json } => {
            let model = super::RoleModel::new(http);
            let record = super::recorder(&root);
            let prop = nasaq_planner::propose::propose(&root, &model, &instruction, &nodes, &record).await?;
            if json {
                return print_json(&json!({ "proposal": prop }));
            }
            println!("{} on rev {}: {}", paint(p().primary, &prop.id), prop.base_rev, prop.patch.summary);
            if !prop.rationale.is_empty() {
                println!("{}", paint(p().muted, &prop.rationale));
            }
            print_diff(&serde_json::to_value(&prop.diff)?);
            print_findings(&serde_json::to_value(&prop.validation)?);
            println!("Apply it: nasaq plan accept {}   ·   or: nasaq plan reject {}", prop.id, prop.id);
            Ok(())
        }
        PlanCmd::Proposals { status, json } => {
            let items: Vec<_> = store
                .proposals()?
                .into_iter()
                .filter(|p| status.as_deref().is_none_or(|s| p.status.name() == s))
                .collect();
            if json {
                return print_json(&json!({ "proposals": items }));
            }
            if items.is_empty() {
                println!("No proposals.");
            }
            for pr in items {
                println!(
                    "{} {:<9} rev {}  {}",
                    paint(p().primary, &pr.id),
                    pr.status.name(),
                    pr.base_rev,
                    pr.instruction
                );
            }
            Ok(())
        }
        PlanCmd::Accept { id, json } => {
            let record = super::recorder(&root);
            let (saved, diff, prop) = nasaq_planner::propose::accept(&root, &id, "user:local", &record)?;
            if json {
                let live = store.live()?.map(|p| p.meta.rev);
                return print_json(&super::edited_message(&saved, live, &diff));
            }
            println!("{} applied: rev {} ({})", prop.id, saved.plan.meta.rev, saved.plan.meta.state.name());
            print_diff(&serde_json::to_value(&diff)?);
            Ok(())
        }
        PlanCmd::Reject { id, comment } => {
            let record = super::recorder(&root);
            let prop = nasaq_planner::propose::reject(&root, &id, comment.as_deref(), "user:local", &record)?;
            println!("{} rejected.", prop.id);
            Ok(())
        }
        PlanCmd::Gate { decision, request, comment, patch, no_replan, json } => {
            if decision == "show" {
                let g = super::gate_message(&root, request.as_deref())?;
                if json {
                    return print_json(&g);
                }
                print_gate(&g);
                for d in g["decisions"].as_array().into_iter().flatten() {
                    println!(
                        "  {} rev {} by {} {}",
                        d["decision"].as_str().unwrap_or(""),
                        d["rev"],
                        d["by"].as_str().unwrap_or(""),
                        d["comment"].as_str().unwrap_or("")
                    );
                }
                return Ok(());
            }
            let decision = Decision::parse(&decision.replace('-', "_")).ok_or_else(|| anyhow!("unknown decision"))?;
            let patch = patch.as_deref().map(read_patch).transpose()?;
            let record = super::recorder(&root);
            let d = nasaq_planner::gate::Decide {
                decision,
                request: request.as_deref(),
                comment: comment.as_deref(),
                patch,
                by: "user:local",
            };
            let view = nasaq_planner::gate::decide(&root, d, &record)?;
            let mut g = serde_json::to_value(&view)?;
            g["type"] = json!("plan_gate");
            if json && !(decision == Decision::SendBack && !no_replan) {
                return print_json(&g);
            }
            print_gate(&g);
            if decision == Decision::SendBack && !no_replan {
                let input = json!({ "request": view.request, "feedback": comment.unwrap_or_default() });
                return plan_and_report(http, &root, &view.request, input, json).await;
            }
            Ok(())
        }
        PlanCmd::Modes { json } => {
            let m = super::modes_message(&root)?;
            if json {
                return print_json(&m);
            }
            for mode in m["items"].as_array().into_iter().flatten() {
                println!(
                    "{} {}  {} questions · critic {} · {}–{} bricks · route {} · {}",
                    paint(p().primary, format!("{:<9}", mode["id"].as_str().unwrap_or(""))),
                    mode["display"]["ar"].as_str().unwrap_or(""),
                    mode["questions"],
                    if mode["critic"] == true { "yes" } else { "no" },
                    mode["bricks"]["min"],
                    mode["bricks"]["max"],
                    mode["route"].as_str().unwrap_or(""),
                    paint(p().muted, mode["source"].as_str().unwrap_or(""))
                );
            }
            Ok(())
        }
    }
}

fn print_diff(d: &Value) {
    let list = |k: &str| d[k].as_array().cloned().unwrap_or_default();
    for a in list("added") {
        println!(
            "  {} {} {}",
            paint(p().success, "+"),
            a["code"].as_str().unwrap_or(""),
            a["title"].as_str().unwrap_or("")
        );
    }
    for c in list("changed") {
        let fields: Vec<&str> =
            c["fields"].as_array().into_iter().flatten().filter_map(|f| f["field"].as_str()).collect();
        println!("  {} {} {}", paint(p().warning, "~"), c["code"].as_str().unwrap_or(""), fields.join(", "));
    }
    for m in list("moved") {
        println!(
            "  {} {} {} → {}",
            paint(p().info, ">"),
            m["code"].as_str().unwrap_or(""),
            m["from"].as_str().unwrap_or(""),
            m["to"].as_str().unwrap_or("")
        );
    }
    for s in list("superseded") {
        println!(
            "  {} {} {}",
            paint(p().danger, "-"),
            s["code"].as_str().unwrap_or(""),
            s["reason"].as_str().unwrap_or("")
        );
    }
    for o in list("other") {
        println!("  {} {}", paint(p().muted, "·"), o["field"].as_str().unwrap_or(""));
    }
}
