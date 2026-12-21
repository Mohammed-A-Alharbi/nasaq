//! `nasaq assign`: assign the approved plan with Al-Muwazzi, look at MIMAR+ (bricks, waves,
//! budget, stale bricks, revisions), pin or re-assign a brick, choose a budget option, and decide
//! gate G2 (pipeline.md §7, §4.4).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anstream::println;
use anyhow::{Result, anyhow, bail};
use clap::{Args, Subcommand};
use nasaq_assign::edit::{self, Decide, GateEdits};
use nasaq_assign::{AssignStore, CauseKind, MimarPlus, code_key};
use nasaq_domain::Value;
use nasaq_domain::stage::StageOutcome;
use nasaq_mimar::Decision;
use nasaq_pipeline::StageUpdate;
use serde_json::json;

use super::AppEnv;
use crate::style::{p, paint};

/// `nasaq assign`.
#[derive(Args)]
#[command(args_conflicts_with_subcommands = true)]
pub struct AssignArgs {
    #[command(subcommand)]
    pub cmd: Option<AssignCmd>,
    /// Show what the assigner would write, without saving or calling a model.
    #[arg(long)]
    pub dry_run: bool,
    /// Don't let the muwazzi model review the computed difficulty scores.
    #[arg(long)]
    pub no_review: bool,
    /// After a send-back to the planner, don't plan again now.
    #[arg(long)]
    pub no_replan: bool,
    /// Print the result as JSON.
    #[arg(long)]
    pub json: bool,
}

/// How `assign show` prints.
#[derive(Args, Clone, Copy)]
#[group(multiple = false)]
pub struct Format {
    /// The readable MIMAR+ document (Markdown).
    #[arg(long)]
    pub md: bool,
    /// MIMAR+ as JSON, as the engine protocol sends it.
    #[arg(long)]
    pub json: bool,
}

/// `nasaq assign …`.
#[derive(Subcommand)]
pub enum AssignCmd {
    /// Show MIMAR+ (a table of bricks), or one brick's assignment.
    Show {
        /// A brick code (1.2.1.3).
        brick: Option<String>,
        /// An assignment revision (default: the current one).
        #[arg(long, value_name = "N")]
        rev: Option<u32>,
        #[command(flatten)]
        format: Format,
    },
    /// The waves, in order, with the dependencies added for overlapping touch sets.
    Waves {
        #[arg(long)]
        json: bool,
    },
    /// The estimated cost against the cap, and the cheaper options when it is over.
    Budget {
        /// Apply a budget option (O1, O2…): a new assignment revision.
        #[arg(long, value_name = "ID")]
        choose: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Keep a brick on a model on later runs: route:<name>, provider:model, or human.
    Pin {
        brick: String,
        binding: String,
        #[arg(long)]
        json: bool,
    },
    /// Remove a brick's pin and assign it again by the rules.
    Unpin {
        brick: String,
        #[arg(long)]
        json: bool,
    },
    /// Assign one brick again (its pin stays).
    Reassign {
        brick: String,
        /// Let the muwazzi model review its score.
        #[arg(long)]
        review: bool,
        #[arg(long)]
        json: bool,
    },
    /// Bricks whose assignment the live plan changed under, and why.
    Stale {
        #[arg(long)]
        json: bool,
    },
    /// Every assignment revision, newest first.
    Revisions {
        #[arg(long)]
        json: bool,
    },
    /// What changed between two assignment revisions.
    Diff {
        from: u32,
        to: u32,
        #[arg(long)]
        json: bool,
    },
    /// Gate G2: where it stands, or approve, send the plan back to the planner, or cancel.
    Gate {
        /// show (default), approve, approve-with-edits, send-back or cancel.
        #[arg(value_parser = ["show", "approve", "approve-with-edits", "send-back", "cancel"], default_value = "show")]
        decision: String,
        /// Why (required for send-back: what the planner should change).
        #[arg(long)]
        comment: Option<String>,
        /// For approve-with-edits: a budget option to apply first (O1…).
        #[arg(long, value_name = "ID")]
        option: Option<String>,
        /// For approve-with-edits: a pin, as BRICK=BINDING (BRICK= removes it); repeat for more.
        #[arg(long = "pin", value_name = "BRICK=BINDING")]
        pins: Vec<String>,
        /// For send-back: don't plan again now.
        #[arg(long)]
        no_replan: bool,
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

fn current(root: &Path) -> Result<MimarPlus> {
    Ok(AssignStore::new(root).current()?.ok_or(nasaq_assign::AssignError::NothingAssigned)?)
}

fn money(x: Option<f64>) -> String {
    x.map(|v| format!("${v:.2}")).unwrap_or_else(|| "$?".into())
}

/// The table of bricks.
fn print_table(plus: &MimarPlus, stale: &[String]) {
    let mut codes: Vec<&String> = plus.assignments.keys().collect();
    codes.sort_by_key(|c| code_key(c));
    for code in codes {
        let a = &plus.assignments[code];
        let wave = plus.wave_of(code).map(|w| w.id.as_str()).unwrap_or("-");
        let model = a.model.resolved.as_deref().unwrap_or(if a.agent == "human" { "person" } else { "none" });
        let mut flags = Vec::new();
        if a.model.pin.is_some() {
            flags.push("pinned".to_string());
        }
        if let Some(adj) = &a.difficulty.adjusted {
            flags.push(format!("review {:+}", adj.by));
        }
        if stale.contains(code) {
            flags.push("stale".into());
        }
        println!(
            "{:<10} {:<3} {:>2}  {:<9} {:<34} {:>7}  {}",
            code,
            wave,
            a.difficulty.score,
            a.model.route.as_deref().unwrap_or("-"),
            model,
            money(a.estimate.ai_cost_usd),
            paint(p().muted, flags.join(", "))
        );
    }
}

fn print_summary(root: &Path, plus: &MimarPlus) {
    let b = &plus.budget;
    let cap = b.ai_cost_usd_cap.map(|c| format!("${c:.2}")).unwrap_or_else(|| "no cap".into());
    println!(
        "\nMIMAR+ rev {} for plan rev {} · {} · {} bricks in {} waves · {} estimated ({cap}){}",
        plus.meta.rev,
        plus.meta.plan_rev,
        plus.meta.state.name(),
        plus.assignments.len(),
        plus.waves.len(),
        money(Some(b.estimated_usd)),
        if b.complete { String::new() } else { format!(", no price for {}", b.unpriced.join(", ")) }
    );
    if let Some(c) = &plus.coordinator.resolved {
        println!("{}", paint(p().muted, format!("Coordinator {c}: {}", plus.coordinator.reason)));
    }
    let a = &plus.meta.assigner;
    if let Some(m) = &a.model {
        println!(
            "{}",
            paint(
                p().muted,
                format!(
                    "Reviewed by {m} · {} in / {} out tokens · {}",
                    a.input_tokens,
                    a.output_tokens,
                    nasaq_providers::format_usd(a.cost_usd)
                )
            )
        );
    } else if let Some(e) = &a.error {
        println!("{}", paint(p().warning, format!("The review failed ({e}); the computed scores stand")));
    }
    for u in &plus.unassignable {
        println!("{} {} ({}): {}", paint(p().warning, "!"), u.brick, u.problem.name(), u.reason);
        for act in &u.actions {
            let how = act.command.as_deref().map(|c| format!(" `{c}`")).unwrap_or_default();
            println!("    {}{how}", act.label);
        }
    }
    if let Some(sb) = &plus.send_back {
        println!("{}", paint(p().warning, format!("Sent back to the planner: {}", sb.reason)));
    }
    for w in &plus.warnings {
        println!("{}", paint(p().muted, format!("· {w}")));
    }
    if b.over {
        println!("{}", paint(p().warning, "Over the cap: see `nasaq assign budget`"));
    }
    if let Ok(g) = super::gate_message(root) {
        print_gate(&g);
    }
}

fn print_gate(g: &Value) {
    let status = g["status"].as_str().unwrap_or("none");
    let blocked: Vec<&str> = g["blocked"].as_array().into_iter().flatten().filter_map(|b| b.as_str()).collect();
    let line = match status {
        "awaiting" if blocked.is_empty() => {
            "G2 waits for you: `nasaq assign gate approve`, `send-back --comment \"…\"` or `cancel`".to_string()
        }
        "awaiting" => format!("G2 can't be approved yet: {}", blocked.join("; ")),
        "approved" if g["auto"] == true => "G2 approved by policy (priced, within the cap)".to_string(),
        "approved" => "G2 approved".to_string(),
        "sent_back" => "G2: sent back to the planner".to_string(),
        "cancelled" => "G2: cancelled".to_string(),
        _ => "Nothing is assigned yet: `nasaq assign`".to_string(),
    };
    println!("{}", paint(if status == "awaiting" { p().warning } else { p().muted }, line));
}

fn print_budget(plus: &MimarPlus) {
    let b = &plus.budget;
    println!(
        "Estimated {} · cap {} ({}) · {} review minutes{} · up to {} agents at once",
        money(Some(b.estimated_usd)),
        b.ai_cost_usd_cap.map(|c| format!("${c:.2}")).unwrap_or_else(|| "none".into()),
        serde_json::to_value(b.cap_source).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default(),
        b.review_min,
        b.review_capacity_min.map(|c| format!(" of {c}")).unwrap_or_default(),
        b.max_parallel_agents
    );
    if !b.complete {
        println!("{}", paint(p().warning, format!("No price for {}: not counted", b.unpriced.join(", "))));
    }
    if !b.over_brick_cap.is_empty() {
        println!("{}", paint(p().warning, format!("Over the per-brick cap: {}", b.over_brick_cap.join(", "))));
    }
    for o in &b.options {
        println!(
            "  {}  {}  → {} (saves {}){}",
            paint(p().primary, &o.id),
            o.summary,
            money(Some(o.estimated_usd)),
            money(Some(o.saves_usd)),
            if o.within_cap { "" } else { ", still over" }
        );
        for c in &o.changes {
            println!(
                "      {} {} → {}",
                c.brick,
                c.from.route.as_deref().unwrap_or("-"),
                c.to.route.as_deref().unwrap_or("-")
            );
        }
    }
    if b.over {
        println!("Choose one with `nasaq assign budget --choose O1`.");
    }
}

fn print_edited(v: &Value, json_out: bool) -> Result<()> {
    if json_out {
        return print_json(v);
    }
    let changed: Vec<&str> =
        v["diff"]["changed"].as_array().into_iter().flatten().filter_map(|c| c["brick"].as_str()).collect();
    println!(
        "Saved MIMAR+ rev {} ({}): {}{}",
        v["rev"],
        v["state"].as_str().unwrap_or(""),
        v["cause"]["summary"].as_str().unwrap_or(""),
        if changed.is_empty() { String::new() } else { format!(" · changed {}", changed.join(", ")) }
    );
    Ok(())
}

/// `nasaq assign`: runs the assigner on the approved plan.
pub async fn run(http: &reqwest::Client, args: AssignArgs) -> Result<()> {
    let root = root()?;
    if args.dry_run {
        let plus = nasaq_assign::stage::dry_run(&root, &AppEnv)?;
        if args.json {
            return print_json(&super::assignment_value(&root, Some(plus), true, None)?);
        }
        println!("{}", paint(p().muted, "Dry run: nothing saved, no model call"));
        print_table(&plus, &[]);
        print_budget(&plus);
        return Ok(());
    }
    let pipeline = crate::intake::pipeline(&root, http, Arc::new(nasaq_intake::Later));
    let log = Arc::new(std::sync::Mutex::new(crate::store::events(&root)?));
    let json_out = args.json;
    let input = json!({ "review": !args.no_review });
    let (_, outcome) = pipeline
        .run(nasaq_pipeline::new_run_id(), "assign", input, &root, log, move |u| {
            if json_out {
                return;
            }
            if let StageUpdate::Progress { step, total, message, .. } = u {
                println!("  {} {message}", paint(p().muted, format!("[{step}/{total}]")));
            }
        })
        .await?;
    if let StageOutcome::Failed { error } = &outcome {
        bail!("{error}");
    }
    let plus = current(&root)?;
    if json_out && !(matches!(outcome, StageOutcome::SendBack { .. }) && !args.no_replan) {
        let msg = super::assignment_message(&root, None, None)?;
        let gate = super::gate_message(&root)?;
        return print_json(&json!({ "outcome": outcome_name(&outcome), "assignment": msg, "gate": gate }));
    }
    if !json_out {
        println!();
        print_table(&plus, &[]);
        print_summary(&root, &plus);
    }
    if let StageOutcome::SendBack { reason, .. } = outcome
        && !args.no_replan
    {
        return crate::plan::cli::replan(http, &root, &plus.meta.request, &reason, json_out).await;
    }
    Ok(())
}

fn outcome_name(o: &StageOutcome) -> &'static str {
    match o {
        StageOutcome::Done { .. } => "done",
        StageOutcome::NeedsInput { .. } => "needs_input",
        StageOutcome::SendBack { .. } => "send_back",
        StageOutcome::Failed { .. } => "failed",
    }
}

fn parse_pins(pins: &[String]) -> Result<std::collections::BTreeMap<String, Option<String>>> {
    pins.iter()
        .map(|p| {
            let (b, v) = p.split_once('=').ok_or_else(|| anyhow!("`--pin {p}`: use BRICK=BINDING"))?;
            Ok((b.trim().to_string(), Some(v.trim()).filter(|v| !v.is_empty()).map(String::from)))
        })
        .collect()
}

/// `nasaq assign <subcommand>`.
pub async fn command(http: &reqwest::Client, cmd: AssignCmd) -> Result<()> {
    let root = root()?;
    let record = crate::plan::recorder(&root);
    match cmd {
        AssignCmd::Show { brick: Some(b), rev, format } => {
            let v = super::brick_message(&root, rev, &b)?;
            if format.json {
                return print_json(&v);
            }
            if format.md {
                bail!("--md shows the whole document; leave out the brick");
            }
            println!("{}", serde_yaml::to_string(&v)?);
            Ok(())
        }
        AssignCmd::Show { brick: None, rev, format } => {
            let fmt = if format.md { Some("markdown") } else { None };
            let v = super::assignment_message(&root, rev, fmt)?;
            if format.json {
                return print_json(&v);
            }
            if format.md {
                print!("{}", v["markdown"].as_str().unwrap_or(""));
                return Ok(());
            }
            let plus: MimarPlus = match super::pick(&root, rev)? {
                Some(p) => p,
                None => bail!("nothing is assigned yet: run `nasaq assign`"),
            };
            let stale: Vec<String> =
                v["stale"].as_array().into_iter().flatten().filter_map(|s| s.as_str().map(String::from)).collect();
            print_table(&plus, &stale);
            print_summary(&root, &plus);
            Ok(())
        }
        AssignCmd::Waves { json } => {
            let plus = current(&root)?;
            if json {
                return print_json(&json!({ "waves": plus.waves, "added_dependencies": plus.added_dependencies,
                                           "deferred": plus.deferred }));
            }
            for w in &plus.waves {
                println!(
                    "{} {:<10} {:>3} review min  {}",
                    paint(p().primary, &w.id),
                    serde_json::to_value(w.kind).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default(),
                    w.review_min,
                    w.bricks.join(", ")
                );
                for r in &w.reasons {
                    println!("    {}", paint(p().muted, r));
                }
            }
            for d in &plus.added_dependencies {
                println!("{}", paint(p().muted, format!("{} after {}: {}", d.brick, d.after, d.reason)));
            }
            if !plus.deferred.is_empty() {
                println!("Deferred to the next cycle: {}", plus.deferred.join(", "));
            }
            Ok(())
        }
        AssignCmd::Budget { choose: Some(id), json } => {
            let cur = current(&root)?;
            let e = edit::option_edit(&cur, &id, CauseKind::Option, "user:local", Some(cur.meta.rev))?;
            let out = edit::apply(&root, &AppEnv, &e, &record)?;
            print_edited(&super::edited_message(&out), json)?;
            if !json {
                print_budget(&out.plus);
            }
            Ok(())
        }
        AssignCmd::Budget { choose: None, json } => {
            let plus = current(&root)?;
            if json {
                return print_json(&serde_json::to_value(&plus.budget)?);
            }
            print_budget(&plus);
            Ok(())
        }
        AssignCmd::Pin { brick, binding, json } => {
            let out =
                edit::apply(&root, &AppEnv, &edit::pin_edit(&brick, Some(&binding), "user:local", None), &record)?;
            print_edited(&super::edited_message(&out), json)
        }
        AssignCmd::Unpin { brick, json } => {
            let out = edit::apply(&root, &AppEnv, &edit::pin_edit(&brick, None, "user:local", None), &record)?;
            print_edited(&super::edited_message(&out), json)
        }
        AssignCmd::Reassign { brick, review, json } => {
            let e = edit::reassign_edit(&brick, "user:local", None);
            let reviewer = super::reviewer(http);
            let r = if review { Some(reviewer.as_ref()) } else { None };
            let out = nasaq_assign::stage::apply_reviewed(&root, &AppEnv, r, &e, &record).await?;
            print_edited(&super::edited_message(&out), json)
        }
        AssignCmd::Stale { json } => {
            let list = edit::stale_list(&root, &AppEnv)?;
            if json {
                return print_json(&super::stale_value(&list));
            }
            if list.items.is_empty() && list.removed.is_empty() {
                println!("Nothing is stale: MIMAR+ matches plan rev {}", list.live_plan_rev.unwrap_or_default());
                return Ok(());
            }
            for i in &list.items {
                println!("{:<10} {}", i.brick, i.reasons.join("; "));
            }
            if !list.removed.is_empty() {
                println!("No longer in the plan: {}", list.removed.join(", "));
            }
            println!("Assign them again with `nasaq assign` (other bricks keep their assignment).");
            Ok(())
        }
        AssignCmd::Revisions { json } => {
            let v = super::revisions_message(&root)?;
            if json {
                return print_json(&v);
            }
            for r in v["items"].as_array().into_iter().flatten() {
                println!(
                    "{} rev {:<3} plan rev {:<3} {:<11} {:>7}  {}",
                    if r["current"] == true { "*" } else { " " },
                    r["rev"],
                    r["plan_rev"],
                    r["state"].as_str().unwrap_or(""),
                    money(r["estimated_usd"].as_f64()),
                    r["cause"]["summary"].as_str().unwrap_or("")
                );
            }
            Ok(())
        }
        AssignCmd::Diff { from, to, json } => {
            let v = super::diff_message(&root, from, to)?;
            if json {
                return print_json(&v);
            }
            for c in v["changed"].as_array().into_iter().flatten() {
                println!("{}", c["brick"].as_str().unwrap_or(""));
                for f in c["fields"].as_array().into_iter().flatten() {
                    println!("    {}: {} → {}", f["field"].as_str().unwrap_or(""), f["from"], f["to"]);
                }
            }
            for (label, key) in [("added", "added"), ("removed", "removed")] {
                let list: Vec<&str> = v[key].as_array().into_iter().flatten().filter_map(|x| x.as_str()).collect();
                if !list.is_empty() {
                    println!("{label}: {}", list.join(", "));
                }
            }
            if !v["waves"].is_null() {
                println!("the waves changed");
            }
            println!("estimate {} → {}", money(v["budget"]["from"].as_f64()), money(v["budget"]["to"].as_f64()));
            Ok(())
        }
        AssignCmd::Gate { decision, comment, option, pins, no_replan, json } => {
            if decision == "show" {
                let g = super::gate_message(&root)?;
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
            let edits = (option.is_some() || !pins.is_empty())
                .then(|| parse_pins(&pins).map(|pins| GateEdits { option, pins }))
                .transpose()?;
            let d = Decide { decision, comment: comment.as_deref(), edits, by: "user:local" };
            edit::decide(&root, &AppEnv, d, &record)?;
            let g = super::gate_message(&root)?;
            let replan = decision == Decision::SendBack && !no_replan;
            if json && !replan {
                return print_json(&g);
            }
            print_gate(&g);
            if replan {
                let request = g["request"].as_str().unwrap_or("").to_string();
                return crate::plan::cli::replan(http, &root, &request, &comment.unwrap_or_default(), json).await;
            }
            Ok(())
        }
    }
}
