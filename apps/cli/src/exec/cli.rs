//! `nasaq run`, `nasaq brick` and `nasaq review`: build one brick with Al-Banna, verify it with
//! Al-Mudaqqiq, and decide its B-gates (execution.md, M8).

use std::path::PathBuf;
use std::sync::Arc;

use anstream::println;
use anyhow::{Result, anyhow};
use clap::{Args, Subcommand};
use nasaq_banna::run::{BrickRun, GateKind, Run};
use nasaq_banna::{Decide, Exec, StartOptions};
use nasaq_domain::Value;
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
    /// The brick to build (1.1.1.1).
    pub brick: Option<String>,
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
    /// Stop a run: the builder stops after its current step and the brick is blocked.
    Stop { run: Option<String> },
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
        None => {
            let brick =
                args.brick.ok_or_else(|| anyhow!("which brick? `nasaq run <brick>` (see `nasaq plan show`)"))?;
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
