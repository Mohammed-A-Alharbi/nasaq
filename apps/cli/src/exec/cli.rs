//! `nasaq run`, `nasaq brick` and `nasaq review`: build one brick with Al-Banna and verify it with
//! Al-Mudaqqiq (M8), or the whole plan in waves with Al-Munassiq (M9, ADR 0025), and decide B-gates.

use std::path::PathBuf;
use std::sync::Arc;

use anstream::println;
use anyhow::{Result, anyhow};
use clap::{Args, Subcommand};
use nasaq_banna::run::RunStatus;
use nasaq_banna::run::{BrickRun, GateKind, Run};
use nasaq_banna::{Decide, Exec, RunStore, StartOptions};
use nasaq_domain::Value;
use nasaq_munassiq::live;
use serde_json::json;

use super::{AppExec, Sink};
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

fn short(sha: &str) -> &str {
    sha.get(..10).unwrap_or(sha)
}

/// Shows live execution messages as lines.
fn lines() -> Sink {
    Arc::new(|m: Value| match s(&m, "type") {
        "brick_state" => {
            let reason =
                m["reason"].as_str().map(|r| format!(" · {}", r.lines().next().unwrap_or(""))).unwrap_or_default();
            println!("{} {} → {}{reason}", paint(p().primary, s(&m, "brick")), s(&m, "from"), s(&m, "to"));
        }
        "build_step" => {
            let st = &m["step"];
            match s(st, "kind") {
                "tool" if s(st, "phase") == "end" => {
                    let mark = if st["ok"].as_bool() == Some(true) { "·" } else { "!" };
                    let first = s(st, "output").lines().next().unwrap_or("").chars().take(100).collect::<String>();
                    println!("  {} {} {}", paint(p().muted, mark), s(st, "tool"), paint(p().muted, &first));
                }
                "commit" => println!("  {} {} {}", paint(p().success, "commit"), short(s(st, "sha")), s(st, "message")),
                "refused" => println!("  {} {}", paint(p().warning, "refused"), s(st, "reason")),
                "limit" => println!(
                    "  {} {} reached ({} of {})",
                    paint(p().warning, "limit"),
                    s(st, "limit"),
                    st["used"],
                    st["max"]
                ),
                "report" => println!("  {} {}", paint(p().primary, "report"), s(&st["report"], "summary")),
                "approval" => println!("  {} {} {}", paint(p().warning, "asks"), s(st, "tool"), s(st, "subject")),
                _ => {}
            }
        }
        "check_result" => {
            let c = &m["check"];
            let ok = c["ok"].as_bool() == Some(true);
            let mark = if ok {
                paint(p().success, "pass")
            } else if s(c, "severity") == "warning" {
                paint(p().warning, "warn")
            } else {
                paint(p().warning, "FAIL")
            };
            let layer = if m["layer"] == "self" { "self-check" } else { "verify" };
            println!("  {layer} {mark} {} {}", s(c, "id"), paint(p().muted, s(c, "text")));
        }
        "verdict" => {
            let r = &m["review"];
            let who = r["model"].as_str().unwrap_or("-");
            let verdict =
                r["skipped"].as_str().map(|x| format!("skipped ({x})")).unwrap_or_else(|| s(r, "verdict").to_string());
            println!("  review {verdict} by {who} → {}", s(&m, "next"));
        }
        "brick_gate" => {
            let g = &m["gate"];
            println!("{} {} gate {} {}", paint(p().warning, "gate"), s(&m, "brick"), s(g, "gate"), s(g, "status"));
        }
        _ => {}
    })
}

fn quiet() -> Sink {
    Arc::new(|_| {})
}

fn exec(http: &reqwest::Client, json: bool) -> Result<Exec> {
    let sink = if json { quiet() } else { lines() };
    Ok(Exec::new(&root()?, AppExec::terminal(http, sink)))
}

/// `nasaq run`.
#[derive(Args)]
#[command(args_conflicts_with_subcommands = true)]
pub struct RunArgs {
    #[command(subcommand)]
    pub cmd: Option<RunCmd>,
    /// One brick to build alone (1.1.1.1). Without it, the whole live plan runs in waves.
    pub brick: Option<String>,
    /// These bricks in waves instead of the whole plan (comma-separated: 1.1.1.1,1.1.1.2).
    #[arg(long, value_delimiter = ',', conflicts_with = "brick")]
    pub bricks: Vec<String>,
    /// Builders at once, 1 to 16 (default: the assignment's max_parallel_agents, else 2).
    #[arg(long, value_name = "N", conflicts_with = "brick")]
    pub max_parallel: Option<u32>,
    /// Hand the run to the engine service (`nasaq serve --socket`) and return.
    #[arg(long, conflicts_with = "brick")]
    pub detach: bool,
    /// Check the start rules and show what would run; nothing is written.
    #[arg(long)]
    pub dry_run: bool,
    #[arg(long)]
    pub json: bool,
}

/// `nasaq run …`.
#[derive(Subcommand)]
pub enum RunCmd {
    /// A run: its bricks, their states, gates and cost (default: the newest run).
    Status {
        run: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Every run, newest first.
    List {
        #[arg(long)]
        json: bool,
    },
    /// Stop a run: builders stop after their current step and their bricks are blocked.
    Stop { run: Option<String> },
    /// Pause a waves run: no new brick starts; bricks in flight finish their step.
    Pause {
        run: Option<String>,
        /// Why, for the run's record.
        #[arg(long)]
        note: Option<String>,
    },
    /// Resume a paused or stopped waves run (also one whose host stopped), with live progress.
    Resume { run: Option<String> },
    /// Follow a waves run live; Ctrl+C only stops following.
    Attach { run: Option<String> },
    /// Decide a waves run's budget pause.
    Budget {
        run: Option<String>,
        /// A new cap in dollars, above what is spent.
        #[arg(long, value_name = "USD", conflicts_with_all = ["cheap_only", "stop"])]
        raise_cap: Option<f64>,
        /// Only bricks on the cheapest route go on; the cap rises by their estimates.
        #[arg(long, conflicts_with = "stop")]
        cheap_only: bool,
        /// Stop the run.
        #[arg(long)]
        stop: bool,
    },
    /// A waves run's journal: every step, as recorded before and after it ran.
    Journal {
        run: Option<String>,
        /// Show records after this one.
        #[arg(long, default_value_t = 0)]
        after: usize,
        #[arg(long, default_value_t = 200)]
        limit: usize,
        #[arg(long)]
        json: bool,
    },
}

fn print_run(r: &Run) {
    let cap = r.cap_usd.map(|c| format!(" of ${c:.2}")).unwrap_or_default();
    println!(
        "{} {} · {} · branch {} from {} · ${:.4}{cap}{}",
        paint(p().primary, &r.id),
        r.status.name(),
        r.mode,
        r.snapshot.branch,
        r.snapshot.target,
        r.cost_usd,
        if r.unpriced { " (some calls unpriced)" } else { "" }
    );
    if r.waves_mode() {
        print_waves(r);
    }
    for b in &r.bricks {
        print_brick(b);
    }
    for w in &r.warnings {
        println!("  {} {w}", paint(p().warning, "!"));
    }
}

fn print_brick(b: &BrickRun) {
    println!(
        "  {} {} · {} · attempt {}/{} · ${:.4} · {} turns",
        paint(p().primary, &b.brick),
        b.title,
        b.state.name(),
        b.attempt,
        b.max_attempts,
        b.used.cost_usd,
        b.used.turns
    );
    println!(
        "    builder {} ({}) · reviewer {}{}",
        b.builder.model,
        b.builder.mode,
        b.verifier.model.as_deref().unwrap_or("-"),
        if b.verifier.same_model { " (same model: a person reviews)" } else { "" }
    );
    for g in &b.gates {
        let st = serde_json::to_value(g.status).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default();
        println!(
            "    gate {} {st}{}",
            g.gate.name(),
            g.reason.as_deref().map(|r| format!(" · {r}")).unwrap_or_default()
        );
    }
    if let Some(r) = &b.reason {
        for (i, l) in r.lines().take(12).enumerate() {
            println!("    {}{l}", if i == 0 { "why: " } else { "     " });
        }
    }
    if let Some(m) = &b.merge {
        println!("    merged {}", short(m));
    }
    println!("    evidence {}", b.evidence);
}

/// `nasaq run …`.
pub async fn run_cmd(http: &reqwest::Client, args: RunArgs) -> Result<()> {
    match args.cmd {
        Some(RunCmd::Status { run, json }) => {
            let e = exec(http, true)?;
            let r = match run {
                Some(id) => Some(e.store().load(&id)?),
                None => e.store().latest()?,
            };
            match (r, json) {
                (Some(r), true) => print_json(&r.view()),
                (Some(r), false) => {
                    print_run(&r);
                    Ok(())
                }
                (None, true) => print_json(&Value::Null),
                (None, false) => {
                    println!("No runs yet. Start one with `nasaq run <brick>`.");
                    Ok(())
                }
            }
        }
        Some(RunCmd::List { json }) => {
            let all = exec(http, true)?.store().all();
            if json {
                return print_json(&json!(all.iter().map(|r| r.view()).collect::<Vec<_>>()));
            }
            if all.is_empty() {
                println!("No runs yet.");
            }
            for r in all {
                let bricks: Vec<&str> = r.bricks.iter().map(|b| b.brick.as_str()).collect();
                println!(
                    "{} {} · {} · ${:.4}",
                    paint(p().primary, &r.id),
                    r.status.name(),
                    bricks.join(", "),
                    r.cost_usd
                );
            }
            Ok(())
        }
        Some(RunCmd::Stop { run: Some(id) }) if is_waves(&id) => {
            post(http, &id, json!({ "cmd": "run_stop", "by": "user:local" })).await?;
            println!("Asked {id} to stop: builders stop after their current step.");
            Ok(())
        }
        Some(RunCmd::Stop { run: None }) if newest_waves(unfinished).is_some() => {
            let id = newest_waves(unfinished).map(|r| r.id).unwrap_or_default();
            post(http, &id, json!({ "cmd": "run_stop", "by": "user:local" })).await?;
            println!("Asked {id} to stop: builders stop after their current step.");
            Ok(())
        }
        Some(RunCmd::Pause { run, note }) => {
            let id = waves_id(run, unfinished)?;
            post(http, &id, json!({ "cmd": "run_pause", "by": "user:local", "note": note })).await?;
            println!(
                "Paused {id}: no new brick starts; bricks in flight finish their step. `nasaq run resume` goes on."
            );
            Ok(())
        }
        Some(RunCmd::Resume { run }) => {
            let id = waves_id(run, |r| unfinished(r) || r.status == RunStatus::Stopped)?;
            let store = RunStore::new(&root()?);
            live::post(&store, &id, &json!({ "cmd": "run_resume", "by": "user:local" }))?;
            follow(http, &id, true).await
        }
        Some(RunCmd::Attach { run }) => {
            let id = waves_id(run, |_| true)?;
            follow(http, &id, false).await
        }
        Some(RunCmd::Budget { run, raise_cap, cheap_only, stop }) => {
            let id = waves_id(run, unfinished)?;
            let cmd = match (raise_cap, cheap_only, stop) {
                (Some(cap), _, _) => {
                    json!({ "cmd": "decide_run_budget", "option": "raise_cap", "cap_usd": cap, "by": "user:local" })
                }
                (None, true, _) => json!({ "cmd": "decide_run_budget", "option": "cheap_only", "by": "user:local" }),
                (None, false, true) => json!({ "cmd": "decide_run_budget", "option": "stop", "by": "user:local" }),
                _ => {
                    let r = RunStore::new(&root()?).load(&id)?;
                    print_run(&r);
                    println!("Decide with `--raise-cap <USD>`, `--cheap-only` or `--stop`.");
                    return Ok(());
                }
            };
            if stop {
                post(http, &id, cmd).await?;
                println!("Asked {id} to stop.");
                return Ok(());
            }
            live::post(&RunStore::new(&root()?), &id, &cmd)?;
            follow(http, &id, true).await
        }
        Some(RunCmd::Journal { run, after, limit, json }) => {
            let id = waves_id(run, |_| true)?;
            let all = RunStore::new(&root()?).read_journal(&id);
            let page = nasaq_munassiq::journal::page(&all, after, limit.clamp(1, 2000));
            if json {
                return print_json(&json!({ "run": id, "items": page, "total": all.len() }));
            }
            for r in &page {
                let brick = r["brick"].as_str().map(|b| format!(" {b}")).unwrap_or_default();
                let key = r["key"].as_str().map(|k| format!(" [{k}]")).unwrap_or_default();
                println!(
                    "{:>5} {} {}{brick}{key} {}",
                    r["n"],
                    s(r, "activity"),
                    s(r, "phase"),
                    paint(p().muted, r["detail"].to_string())
                );
            }
            println!("{} of {} records", page.len(), all.len());
            Ok(())
        }
        Some(RunCmd::Stop { run }) => {
            let e = exec(http, true)?;
            let (r, running) = e.stop(run.as_deref())?;
            if running {
                println!("Asked {} to stop: the builder stops after its current step.", r.id);
            } else if r.status.name() == "waiting" {
                e.stop_waiting(&r.id)?;
                println!("Stopped {}.", r.id);
            } else {
                println!("{} is {}; there is nothing to stop.", r.id, r.status.name());
            }
            Ok(())
        }
        None if args.brick.is_none() && args.bricks.len() != 1 => run_waves(http, &args).await,
        None => {
            let brick = args
                .brick
                .clone()
                .or_else(|| args.bricks.first().cloned())
                .ok_or_else(|| anyhow!("which brick? `nasaq run <brick>` (see `nasaq plan show`)"))?;
            let e = exec(http, args.json)?;
            if args.dry_run {
                let pf = e.preflight(&brick).await?;
                if args.json {
                    return print_json(&pf.message());
                }
                let state = if pf.ok { paint(p().success, "can start") } else { paint(p().warning, "can't start") };
                println!("{} {} · {state} · branch {}", paint(p().primary, &brick), pf.title, pf.run_branch);
                for x in pf.problems.iter().chain(pf.not_allowed.iter()) {
                    println!("  {} {x}", paint(p().warning, "!"));
                }
                for w in &pf.warnings {
                    println!("  {} {w}", paint(p().muted, "·"));
                }
                println!(
                    "  builder {} ({}) · reviewer {}{}",
                    pf.builder.model,
                    pf.builder.mode,
                    pf.verifier.model.as_deref().unwrap_or("-"),
                    if pf.verifier.same_model { " (same model: a person reviews)" } else { "" }
                );
                println!(
                    "  limits {} turns · ${:.2} · {} minutes · gates {}",
                    pf.limits.turns,
                    pf.limits.cost_usd,
                    pf.limits.minutes,
                    if pf.gates.is_empty() {
                        "none".to_string()
                    } else {
                        pf.gates.iter().map(|g| g.gate.name()).collect::<Vec<_>>().join(", ")
                    }
                );
                for c in &pf.checks {
                    if let Some(cmd) = c["command"].as_str() {
                        println!("  check {} `{cmd}`", s(c, "id"));
                    }
                }
                return Ok(());
            }
            let id = e.start(&StartOptions { brick: brick.clone(), by: "user:local".into() }).await?;
            if !args.json {
                println!("Started {id} for brick {brick}.");
            }
            let r = e.advance(&id).await?;
            if args.json {
                return print_json(&r.view());
            }
            print_run(&r);
            if let Some(b) = r.brick(&brick)
                && b.awaiting().is_some()
            {
                println!("Review it: `nasaq review {brick}`, then `--approve` or `--send-back \"…\"`.");
            }
            Ok(())
        }
    }
}

/// `nasaq brick …`.
#[derive(Subcommand)]
pub enum BrickCmd {
    /// A brick in its newest run: state, attempts, gates, cost and evidence.
    Show {
        brick: String,
        #[arg(long)]
        run: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Start a blocked or rework brick again (attempts are counted again).
    Retry {
        brick: String,
        /// Something for the next attempt to know.
        #[arg(long)]
        note: Option<String>,
    },
    /// Take a brick out of its run.
    Skip {
        brick: String,
        #[arg(long)]
        reason: String,
    },
}

/// `nasaq brick …`.
pub async fn brick_cmd(http: &reqwest::Client, cmd: BrickCmd) -> Result<()> {
    match cmd {
        BrickCmd::Show { brick, run, json } => {
            let e = exec(http, true)?;
            let v = e.brick_view(&brick, run.as_deref())?;
            if json {
                return print_json(&v);
            }
            let b: BrickRun = serde_json::from_value(v["brick"].clone())?;
            println!("{}", paint(p().muted, s(&v, "run")));
            print_brick(&b);
            if let Some(r) = v["report"].as_object() {
                println!("    report {}", r.get("summary").and_then(|x| x.as_str()).unwrap_or(""));
            }
            for c in v["checks"].as_array().into_iter().flatten() {
                let mark = if c["ok"].as_bool() == Some(true) { "pass" } else { "fail" };
                println!("    check {mark} {} {}", s(c, "id"), paint(p().muted, s(c, "text")));
            }
            Ok(())
        }
        BrickCmd::Retry { brick, note } if waves_of(&brick).is_some() => {
            let id = waves_of(&brick).unwrap_or_default();
            live::post(
                &RunStore::new(&root()?),
                &id,
                &json!({ "cmd": "retry_brick", "brick": brick, "note": note, "run": id }),
            )?;
            follow(http, &id, true).await
        }
        BrickCmd::Skip { brick, reason } if waves_of(&brick).is_some() => {
            let id = waves_of(&brick).unwrap_or_default();
            post(http, &id, json!({ "cmd": "skip_brick", "brick": brick, "reason": reason, "run": id })).await?;
            println!("Asked {id} to skip brick {brick}.");
            Ok(())
        }
        BrickCmd::Retry { brick, note } => {
            let e = exec(http, false)?;
            let r = e.retry(&brick, note.as_deref(), None).await?;
            let r = e.advance(&r.id).await?;
            print_run(&r);
            Ok(())
        }
        BrickCmd::Skip { brick, reason } => {
            let e = exec(http, false)?;
            let r = e.skip(&brick, &reason, None).await?;
            print_run(&r);
            Ok(())
        }
    }
}

/// `nasaq review`.
#[derive(Args)]
pub struct ReviewArgs {
    /// The brick to review; without it, the bricks waiting for you.
    pub brick: Option<String>,
    /// Approve it: merged into the run branch (or, at `approve_before`, the build starts).
    #[arg(long, conflicts_with = "send_back")]
    pub approve: bool,
    /// With --approve: a comment kept with the decision.
    #[arg(long, requires = "approve")]
    pub comment: Option<String>,
    /// Send it back with a note: the next attempt starts with it.
    #[arg(long, value_name = "NOTE")]
    pub send_back: Option<String>,
    /// Decide, but don't go on building.
    #[arg(long)]
    pub no_continue: bool,
    #[arg(long)]
    pub json: bool,
}

/// `nasaq review`.
pub async fn review_cmd(http: &reqwest::Client, args: ReviewArgs) -> Result<()> {
    let Some(brick) = args.brick else {
        let q = exec(http, true)?.review_queue();
        if args.json {
            return print_json(&json!(q));
        }
        if q.is_empty() {
            println!("Nothing waits for your review.");
        }
        for i in &q {
            println!(
                "{} {} · {} · {}{}",
                paint(p().primary, s(i, "brick")),
                s(i, "title"),
                s(i, "gate"),
                s(i, "run"),
                if i["same_model"].as_bool() == Some(true) { " · reviewed on the builder's own model" } else { "" }
            );
        }
        return Ok(());
    };
    let e = exec(http, args.json)?;
    if !args.approve && args.send_back.is_none() {
        let v = e.evidence_view(&brick, false);
        if args.json {
            return print_json(&v);
        }
        let ev = &v["evidence"];
        if ev.is_null() {
            println!("No evidence for brick {brick} yet.");
            return Ok(());
        }
        println!("{} {} · attempt {} · {}", paint(p().primary, &brick), s(ev, "run"), ev["attempt"], s(ev, "outcome"));
        let d = &ev["diff"];
        println!(
            "  diff {} files, +{} −{} ({}diff.patch)",
            d["files"].as_array().map_or(0, |f| f.len()),
            d["added"],
            d["removed"],
            s(&v, "path")
        );
        for f in d["files"].as_array().into_iter().flatten() {
            println!("    {} +{} −{}", s(f, "path"), f["added"], f["removed"]);
        }
        for c in ev["checks"].as_array().into_iter().flatten() {
            let mark =
                if c["ok"].as_bool() == Some(true) { paint(p().success, "pass") } else { paint(p().warning, "fail") };
            println!("  check {mark} {} {}", s(c, "id"), paint(p().muted, s(c, "text")));
        }
        let r = &ev["review"];
        if !r.is_null() {
            println!("  review {} by {}", r["verdict"].as_str().unwrap_or("skipped"), s(r, "model"));
            for x in r["reasons"].as_array().into_iter().flatten() {
                println!("    {}", x.as_str().unwrap_or(""));
            }
        }
        println!("  cost ${:.4}", ev["cost"]["total_usd"].as_f64().unwrap_or(0.0));
        println!("Approve: `nasaq review {brick} --approve`; send back: `nasaq review {brick} --send-back \"…\"`.");
        return Ok(());
    }
    let (decision, comment) = match &args.send_back {
        Some(n) => ("send_back", n.clone()),
        None => ("approve", args.comment.clone().unwrap_or_default()),
    };
    let run = e.store().with_brick(&brick).ok_or_else(|| anyhow!("brick {brick} isn't in a run"))?;
    let gate = run
        .brick(&brick)
        .and_then(|b| b.awaiting())
        .map(|g| g.gate)
        .ok_or_else(|| anyhow!("brick {brick} has no gate waiting for you"))?;
    if run.waves_mode() {
        // The run's host applies it, in order with the run's other steps.
        let cmd = json!({ "cmd": "decide_brick_gate", "brick": brick, "gate": gate.name(), "decision": decision,
                          "comment": comment, "by": "user:local", "run": run.id });
        live::post(e.store(), &run.id, &cmd)?;
        println!("Decided ({decision}) brick {brick}'s {} gate in {}.", gate.name(), run.id);
        return if args.no_continue {
            post(http, &run.id, Value::Null).await
        } else {
            follow(http, &run.id, true).await
        };
    }
    let (r, more) = e
        .decide_gate(&Decide {
            brick: &brick,
            gate,
            decision,
            comment: &comment,
            by: "user:local",
            run: Some(&run.id),
            req: None,
        })
        .await?;
    let r = if more && !args.no_continue { e.advance(&r.id).await? } else { r };
    if args.json {
        return print_json(&r.view());
    }
    match (gate, decision) {
        (GateKind::Review, "approve") => println!("Approved: brick {brick} is merged into {}.", r.snapshot.branch),
        (_, "send_back") => println!("Sent back: brick {brick} is in rework."),
        _ => println!("Approved the start of brick {brick}."),
    }
    print_run(&r);
    Ok(())
}

// ---- waves runs (M9, ADR 0025) ---------------------------------------------------------------

fn unfinished(r: &Run) -> bool {
    matches!(r.status, RunStatus::Running | RunStatus::Waiting | RunStatus::Paused)
}

fn is_waves(id: &str) -> bool {
    root().ok().and_then(|d| RunStore::new(&d).load(id).ok()).is_some_and(|r| r.waves_mode())
}

fn newest_waves(ok: impl Fn(&Run) -> bool) -> Option<Run> {
    let d = root().ok()?;
    RunStore::new(&d).all().into_iter().find(|r| r.waves_mode() && ok(r))
}

/// Run `run`, or the newest waves run that passes `ok`.
fn waves_id(run: Option<String>, ok: impl Fn(&Run) -> bool) -> Result<String> {
    match run {
        Some(id) => {
            if !is_waves(&id) {
                return Err(anyhow!("{id} isn't a waves run"));
            }
            Ok(id)
        }
        None => newest_waves(ok).map(|r| r.id).ok_or_else(|| anyhow!("no waves run here; start one with `nasaq run`")),
    }
}

/// Queues `cmd` for run `id`'s host and makes sure it has one (the service, else this terminal
/// until the run waits or ends).
async fn post(http: &reqwest::Client, id: &str, cmd: Value) -> Result<()> {
    let dir = root()?;
    let store = RunStore::new(&dir);
    if !cmd.is_null() {
        live::post(&store, id, &cmd)?;
    }
    if live::live_host(&store, id).is_some() || super::waves::service_host(&dir, id).await.is_some() {
        return Ok(());
    }
    let host = AppExec::terminal(http, quiet());
    nasaq_munassiq::host_run(&dir, host, id, &nasaq_munassiq::HostOptions { kind: "terminal".into() }).await?;
    Ok(())
}

fn print_waves(r: &Run) {
    let waves: Vec<String> = r.waves.iter().map(|w| format!("{} {} ({})", w.id, w.status, w.bricks.len())).collect();
    println!("  waves {} · {} builders at once", waves.join(" · "), r.max_parallel);
    if let Some(b) = &r.budget {
        let cap = b.cap_usd.map(|c| format!(" of ${c:.2}")).unwrap_or_else(|| " (no cap)".into());
        println!("  budget ${:.4}{cap} · {}", b.spent_usd + b.live_usd, b.state);
    }
    if let Some(pz) = &r.pause {
        println!(
            "  {} paused ({}) by {}: {} · options: {}",
            paint(p().warning, "!"),
            pz.reason,
            pz.by,
            pz.note,
            pz.options.join(", ")
        );
    }
    if let Some(h) = &r.host {
        println!("  hosted by {} {} since {}", h.kind, h.pid, h.since_unix);
    }
    let i = &r.integration;
    println!(
        "  integration {} merged · {} conflicts{}",
        i.merged,
        i.conflicts,
        if r.send_backs.is_empty() {
            String::new()
        } else {
            format!(" · {} sent back to the planner", r.send_backs.len())
        }
    );
    for x in &r.excluded {
        println!("  left out {} · {}", x.brick, x.reason);
    }
}

/// One live message of a waves run, as a line (besides the single-run ones).
fn waves_line(m: &Value) {
    match s(m, "type") {
        "run_wave" => println!("{} {} {}", paint(p().primary, "wave"), s(&m["wave"], "id"), s(&m["wave"], "status")),
        "run_integration" => {
            let extra = m["files"]
                .as_array()
                .map(|f| format!(" {}", f.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(", ")))
                .unwrap_or_default();
            let merge = m["merge"].as_str().map(|x| format!(" {}", short(x))).unwrap_or_default();
            println!(
                "{} {} {}{merge}{extra}",
                paint(p().primary, s(m, "brick")),
                s(m, "step"),
                paint(p().muted, s(m, "reason"))
            );
        }
        "run_failure" => println!(
            "{} {} {} → {} ({} → {})",
            paint(p().warning, s(m, "brick")),
            s(m, "kind"),
            s(m, "action"),
            s(m, "error").lines().next().unwrap_or(""),
            s(m, "from_model"),
            s(m, "to_model")
        ),
        "run_budget" => println!(
            "{} {} · ${:.4} of {} · options: {}",
            paint(p().warning, "budget"),
            s(m, "threshold"),
            m["budget"]["spent_usd"].as_f64().unwrap_or(0.0) + m["budget"]["live_usd"].as_f64().unwrap_or(0.0),
            m["budget"]["cap_usd"],
            m["options"]
                .as_array()
                .map(|o| o.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(", "))
                .unwrap_or_default()
        ),
        "run_decision" => {
            println!("{} {} → {} by {}", paint(p().primary, "decision"), s(m, "question"), s(m, "choice"), s(m, "by"))
        }
        "run_send_back" => {
            println!("{} {} sent back to the planner: {}", paint(p().warning, "!"), s(m, "brick"), m["proposal"])
        }
        "run_recovered" => println!(
            "{} recovered: {} interrupted, merges confirmed {}",
            paint(p().primary, s(m, "run")),
            m["interrupted"].as_array().map_or(0, Vec::len),
            m["merges_confirmed"]
        ),
        "run" => {
            let r = &m["run"];
            if let Some(c) = m["change"].as_str() {
                println!("{} {} · {c}", paint(p().primary, s(r, "id")), s(r, "status"));
            }
        }
        "error" => println!("{} {}", paint(p().warning, "error"), s(m, "message")),
        _ => {}
    }
}

/// Shows run `id` live until it waits, pauses or ends with nothing in flight. With `host`, this
/// terminal hosts the run when no one else does. Ctrl+C only stops following.
async fn follow(http: &reqwest::Client, id: &str, host: bool) -> Result<()> {
    let dir = root()?;
    let store = RunStore::new(&dir);
    let (mut tail, _) = live::Tail::open(&store, id, None)?;
    let show = lines();
    let mut hosting = None;
    if host && live::live_host(&store, id).is_none() && super::waves::service_host(&dir, id).await.is_none() {
        let h = AppExec::terminal(http, quiet());
        let (d, i) = (dir.clone(), id.to_string());
        hosting = Some(tokio::spawn(async move {
            nasaq_munassiq::host_run(&d, h, &i, &nasaq_munassiq::HostOptions { kind: "terminal".into() }).await
        }));
    }
    let mut idle = 0u32;
    loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {
                println!("Stopped following {id}; it goes on where it is hosted (`nasaq run attach` follows it again).");
                return Ok(());
            }
            _ = tokio::time::sleep(std::time::Duration::from_millis(150)) => {}
        }
        for m in tail.poll() {
            show(m.clone());
            waves_line(&m);
        }
        if let Some(h) = &hosting
            && h.is_finished()
        {
            if let Some(Ok(Err(e))) = hosting.take().and_then(futures_util::FutureExt::now_or_never) {
                println!("{} {e}", paint(p().warning, "error"));
            }
            for m in tail.poll() {
                show(m.clone());
                waves_line(&m);
            }
            break;
        }
        // Following a run hosted elsewhere: done when nobody hosts it any more.
        if hosting.is_none() && live::live_host(&store, id).is_none() {
            idle += 1;
            if idle > 10 {
                break;
            }
        } else {
            idle = 0;
        }
    }
    let r = store.load(id)?;
    print_run(&r);
    hint(&r);
    Ok(())
}

fn hint(r: &Run) {
    let review: Vec<&str> = r.bricks.iter().filter(|b| b.awaiting().is_some()).map(|b| b.brick.as_str()).collect();
    if !review.is_empty() {
        println!(
            "Waiting for you: {} (`nasaq review <brick>`, then `--approve` or `--send-back \"…\"`).",
            review.join(", ")
        );
    }
    if let Some(pz) = &r.pause {
        if pz.reason == "budget_100" {
            println!("Decide the budget: `nasaq run budget --raise-cap <USD>`, `--cheap-only` or `--stop`.");
        } else {
            println!("Paused: `nasaq run resume` goes on.");
        }
    }
}

/// `nasaq run` for the whole plan or `--bricks`: a waves run.
async fn run_waves(http: &reqwest::Client, args: &RunArgs) -> Result<()> {
    let dir = root()?;
    let opts = nasaq_munassiq::WavesOptions {
        plan: args.bricks.is_empty(),
        bricks: args.bricks.clone(),
        max_parallel: args.max_parallel,
        by: "user:local".into(),
    };
    let e = Exec::new(&dir, AppExec::terminal(http, quiet()));
    if args.dry_run {
        let pf = nasaq_munassiq::start::preflight(&e, &opts).await?;
        if args.json {
            return print_json(&pf.message());
        }
        let state = if pf.ok { paint(p().success, "can start") } else { paint(p().warning, "can't start") };
        println!(
            "{} bricks · {state} · branch {} · {} builders at once",
            pf.bricks.len(),
            pf.run_branch,
            pf.max_parallel
        );
        for x in &pf.problems {
            println!("  {} {x}", paint(p().warning, "!"));
        }
        for w in &pf.warnings {
            println!("  {} {w}", paint(p().muted, "·"));
        }
        for w in &pf.waves {
            println!("  {} {} · {}", w.id, w.kind, w.bricks.join(", "));
        }
        for (b, _, est) in &pf.bricks {
            println!("    {} {} · {} · ~${est:.3}", paint(p().primary, &b.brick), b.title, b.builder.model);
        }
        for x in &pf.excluded {
            println!("  left out {} · {}", x.brick, x.reason);
        }
        let cap = pf.cap_usd.map(|c| format!("${c:.2}")).unwrap_or_else(|| "no cap".into());
        println!("  budget ~${:.3} estimated · {cap} · coordinator: {}", pf.estimated_usd, pf.coordinator_reason);
        return Ok(());
    }
    let id = nasaq_munassiq::start::start(&e, &opts).await?;
    if args.detach {
        return match super::waves::service_host(&dir, &id).await {
            Some(h) => {
                println!(
                    "Started {id}; the engine service hosts it ({}). Follow it with `nasaq run attach`.",
                    h["pid"]
                );
                Ok(())
            }
            None => Err(anyhow!(
                "Started {id}, but no engine service answers: start it with `nasaq serve --socket`, or follow the run here with `nasaq run resume {id}`"
            )),
        };
    }
    if !args.json {
        println!("Started {id} in waves.");
    }
    follow(http, &id, true).await
}

/// The waves run brick `brick` is in, if its newest run is one.
fn waves_of(brick: &str) -> Option<String> {
    let d = root().ok()?;
    RunStore::new(&d).with_brick(brick).filter(|r| r.waves_mode()).map(|r| r.id)
}
