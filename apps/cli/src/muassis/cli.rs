//! `nasaq env`: see what this computer has, plan the project's environment, decide gate G3, apply
//! the approved steps one at a time, and read the readiness report (pipeline.md §8).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anstream::println;
use anyhow::{Result, anyhow, bail};
use clap::{Args, Subcommand};
use nasaq_domain::Value;
use nasaq_domain::stage::StageOutcome;
use nasaq_mimar::Decision;
use nasaq_muassis::gate::{Decide, Status};
use nasaq_muassis::{EnvPlan, EnvStore, Isolation, StepState};
use nasaq_pipeline::StageUpdate;
use serde_json::json;

use super::AppHost;
use crate::style::{p, paint};

/// `nasaq env`.
#[derive(Args)]
pub struct EnvArgs {
    #[command(subcommand)]
    pub cmd: EnvCmd,
}

/// `nasaq env …`.
#[derive(Subcommand)]
pub enum EnvCmd {
    /// Show the runtimes, tools and container engines on this computer, with versions and paths.
    Detect {
        #[arg(long)]
        json: bool,
    },
    /// Plan the environment: what the approved MIMAR+ and `.nasaq/env/env.toml` need that this
    /// computer and folder don't have yet. Nothing is changed; gate G3 opens for the plan.
    Plan {
        /// Show the plan without saving it or writing env.toml.
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        json: bool,
    },
    /// Show the current environment plan (or plan N) and how far applying it got.
    Show {
        id: Option<u32>,
        #[arg(long)]
        json: bool,
    },
    /// Show gate G3: what approving lets NASAQ do, what is blocked, and the decisions so far.
    Gate {
        #[arg(long)]
        json: bool,
    },
    /// Approve the plan at G3 (approve_with_edits when steps are removed).
    Approve {
        /// Remove a step before approving (repeat for more): `--remove service:redis`.
        #[arg(long = "remove", value_name = "STEP")]
        remove: Vec<String>,
        /// A note kept with the decision.
        #[arg(long)]
        comment: Option<String>,
    },
    /// Decide G3 another way: send the plan back to Al-Muwazzi with a reason, or cancel it.
    Decide {
        /// `send_back` or `cancel` (or `approve`, `approve_with_edits`).
        decision: String,
        #[arg(long)]
        comment: Option<String>,
        #[arg(long = "remove", value_name = "STEP")]
        remove: Vec<String>,
    },
    /// Apply the approved plan one step at a time. A step that fails or needs you stops the run;
    /// run it again to go on from there (a crash resumes the same way).
    Apply {
        /// Don't ask the muassis model why a step failed.
        #[arg(long)]
        no_diagnose: bool,
        #[arg(long)]
        json: bool,
    },
    /// Run one failed or waiting step again, then the rest.
    Retry {
        step: String,
        #[arg(long)]
        no_diagnose: bool,
    },
    /// Stop a running apply after the step it is on; `nasaq env apply` goes on from the next step.
    Stop,
    /// Skip a step with a reason; readiness lists it as waived.
    Skip {
        step: String,
        #[arg(long)]
        reason: String,
    },
    /// Show the newest readiness report (or report N).
    Readiness {
        n: Option<u32>,
        #[arg(long)]
        json: bool,
    },
    /// Show where the environment stands: plan, gate, steps and readiness.
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Show or set the isolation tier: `host` (the OS sandbox) or `container` (Docker or Podman).
    /// Lowering below what MIMAR+ asks for needs `--confirm`.
    Isolation {
        tier: Option<String>,
        #[arg(long)]
        confirm: bool,
    },
    /// Compare env.lock with this computer now: changed versions, missing tools, stopped services.
    Drift {
        #[arg(long)]
        json: bool,
    },
    /// Print env.toml and env.lock.
    Files,
}

fn root() -> Result<PathBuf> {
    Ok(std::env::current_dir()?)
}

fn print_json(v: &Value) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(v)?);
    Ok(())
}

fn record(root: &Path) -> impl Fn(nasaq_domain::NewEvent) + Sync + use<> {
    let log = crate::store::events(root).ok().map(std::sync::Mutex::new);
    move |ev| {
        if let Some(l) = &log
            && let Ok(l) = l.lock()
        {
            let _ = l.append(ev);
        }
    }
}

fn state_mark(s: StepState) -> String {
    let (mark, style) = match s {
        StepState::Done => ("done", p().success),
        StepState::Failed => ("failed", p().danger),
        StepState::NeedsInput => ("needs you", p().warning),
        StepState::Skipped => ("skipped", p().muted),
        StepState::Running => ("running", p().info),
        StepState::Pending => ("", p().muted),
    };
    paint(style, mark).to_string()
}

fn print_plan(root: &Path, plan: &EnvPlan, journal: bool) {
    let j = journal.then(|| EnvStore::new(root).journal(plan).ok()).flatten();
    println!(
        "{} {}  {}",
        paint(p().bold, format!("Environment plan {}", plan.id)),
        paint(
            p().muted,
            format!("({} tier: {})", nasaq_muassis::isolation::name(plan.isolation.tier), plan.isolation.reason)
        ),
        paint(p().muted, format!("{} steps, {} already in place", plan.steps.len(), plan.unchanged.len())),
    );
    for s in &plan.steps {
        let st = j.as_ref().and_then(|j| j.get(&s.id)).map(|r| r.state).unwrap_or_default();
        let flag = if s.needs_approval { "*" } else { " " };
        println!("  {} {flag} {:<22} {}  {}", s.change.sign(), s.id, s.title, state_mark(st));
        if let Some(g) = &s.guide {
            println!("        {} {}", paint(p().muted, "Windows:"), g.windows);
            println!("        {} {}", paint(p().muted, "Linux:  "), g.linux);
        }
    }
    for b in &plan.blocked {
        println!("  {} {b}", paint(p().danger, "blocked:"));
    }
    for w in &plan.warnings {
        println!("  {} {w}", paint(p().warning, "note:"));
    }
    if !plan.unchanged.is_empty() && !journal {
        println!("  {}", paint(p().muted, format!("in place: {}", plan.unchanged.join("; "))));
    }
}

fn print_gate(root: &Path) -> Result<()> {
    let v = nasaq_muassis::gate::view(root)?;
    let status = v.status.name();
    println!("{} {}", paint(p().bold, "Gate G3:"), status);
    if let Some(plan) = EnvStore::new(root).current()? {
        if !plan.blocked.is_empty() {
            for o in &plan.options {
                println!("  {} {}", paint(p().muted, format!("{}:", o.id)), o.label);
            }
        }
        if v.status == Status::Awaiting && plan.blocked.is_empty() {
            println!(
                "  {}",
                paint(p().muted, "Approve with `nasaq env approve`, or `nasaq env decide send_back --comment …`")
            );
        }
    }
    Ok(())
}

async fn apply(http: &reqwest::Client, root: &Path, diagnose: bool, json_out: bool) -> Result<()> {
    let pipeline = crate::intake::pipeline(root, http, Arc::new(nasaq_intake::Later));
    let log = Arc::new(std::sync::Mutex::new(crate::store::events(root)?));
    let sink: nasaq_muassis::stage::Sink = Arc::new(move |m: Value| {
        if json_out || m["state"] == "running" {
            return;
        }
        let state = m["state"].as_str().unwrap_or("");
        let style = match state {
            "done" => p().success,
            "failed" => p().danger,
            "needs_input" => p().warning,
            _ => p().muted,
        };
        println!(
            "  {} {}  {}",
            paint(style, format!("{state:<11}")),
            m["step"].as_str().unwrap_or(""),
            m["message"].as_str().unwrap_or("")
        );
        if let Some(t) = m["output_tail"].as_str().filter(|t| !t.is_empty()) {
            for line in t.lines().rev().take(6).collect::<Vec<_>>().into_iter().rev() {
                println!("      {}", paint(p().muted, line));
            }
        }
        if let Some(d) = m["diagnosis"].as_object() {
            println!("      {} {}", paint(p().info, "Likely cause:"), d["cause"].as_str().unwrap_or(""));
            println!("      {} {}", paint(p().info, "Fix:"), d["fix"].as_str().unwrap_or(""));
        }
        if let Some(a) = m["ask"].as_object() {
            println!("      {}", a["text"].as_str().unwrap_or(""));
        }
    });
    let pipeline = pipeline.replace(Arc::new(super::stage(http, Some(sink))));
    let input = json!({ "diagnose": diagnose });
    let (_, outcome) =
        pipeline.run(nasaq_pipeline::new_run_id(), "init", input, root, log, |_: &StageUpdate| {}).await?;
    if json_out {
        let plan = EnvStore::new(root).current()?;
        return print_json(&json!({
            "outcome": outcome.name(),
            "steps": plan.as_ref().map(|p| super::steps_value(root, p)),
            "readiness": EnvStore::new(root).report(None)?,
        }));
    }
    match outcome {
        StageOutcome::Done { .. } => {
            if let Some(r) = EnvStore::new(root).report(None)? {
                let word = if r.ready { paint(p().success, "Ready") } else { paint(p().warning, "Not ready") };
                println!("{word}: {}", r.path);
            }
            Ok(())
        }
        StageOutcome::NeedsInput { questions } => {
            for q in questions {
                println!("{} {}", paint(p().warning, "Needs you:"), q.text);
            }
            Ok(())
        }
        StageOutcome::SendBack { reason, .. } => {
            println!("Sent back to Al-Muwazzi: {reason}");
            Ok(())
        }
        StageOutcome::Failed { error } => bail!("{error}"),
    }
}

fn decide(root: &Path, decision: Decision, comment: Option<&str>, remove: Vec<String>) -> Result<()> {
    let log = record(root);
    let d = Decide { decision, comment, remove, by: "user:local", plan: None };
    let plan = nasaq_muassis::gate::decide(root, d, nasaq_muassis::apply::auto_approve(root), &log)?;
    println!("G3 {}: plan {}", decision.name(), plan.id);
    if matches!(decision, Decision::Approve | Decision::ApproveWithEdits) {
        println!("{}", paint(p().muted, "Next: `nasaq env apply`"));
    }
    Ok(())
}

/// Runs `nasaq env …`.
pub async fn command(http: &reqwest::Client, cmd: EnvCmd) -> Result<()> {
    let root = root()?;
    match cmd {
        EnvCmd::Detect { json } => {
            let v = super::detection_value(&root, http).await?;
            if json {
                return print_json(&v["detection"]);
            }
            let d: nasaq_muassis::Detection = serde_json::from_value(v["detection"].clone())?;
            for line in nasaq_muassis::detect::lines(&d) {
                println!("{line}");
            }
            Ok(())
        }
        EnvCmd::Plan { dry_run, json } => {
            let log = record(&root);
            let planned = nasaq_muassis::apply::plan_now(&root, &AppHost::new(http), dry_run, &log).await?;
            if json {
                return print_json(&super::plan_value(&root, Some(&planned.plan), dry_run));
            }
            if dry_run {
                println!("{}", paint(p().muted, "Dry run: nothing saved"));
            } else if !planned.saved {
                println!("{}", paint(p().muted, "Nothing changed since the last plan"));
            }
            print_plan(&root, &planned.plan, !dry_run);
            if !dry_run {
                print_gate(&root)?;
            }
            Ok(())
        }
        EnvCmd::Show { id, json } => {
            let store = EnvStore::new(&root);
            let plan = match id {
                Some(id) => store.plan(id)?,
                None => store.current()?.ok_or_else(|| anyhow!("no environment plan yet: run `nasaq env plan`"))?,
            };
            if json {
                return print_json(&super::plan_value(&root, Some(&plan), false));
            }
            print_plan(&root, &plan, true);
            Ok(())
        }
        EnvCmd::Gate { json } => {
            if json {
                return print_json(&super::gate_value(&root)?);
            }
            print_gate(&root)
        }
        EnvCmd::Approve { remove, comment } => {
            let d = if remove.is_empty() { Decision::Approve } else { Decision::ApproveWithEdits };
            decide(&root, d, comment.as_deref(), remove)
        }
        EnvCmd::Decide { decision, comment, remove } => {
            let d = Decision::parse(&decision)
                .ok_or_else(|| anyhow!("`{decision}`: use approve, approve_with_edits, send_back or cancel"))?;
            decide(&root, d, comment.as_deref(), remove)
        }
        EnvCmd::Apply { no_diagnose, json } => Box::pin(apply(http, &root, !no_diagnose, json)).await,
        EnvCmd::Retry { step, no_diagnose } => {
            nasaq_muassis::apply::reset(&root, &step)?;
            Box::pin(apply(http, &root, !no_diagnose, false)).await
        }
        EnvCmd::Stop => {
            EnvStore::new(&root).request_stop()?;
            println!("Setup stops after the step it is on. `nasaq env apply` goes on from the next step.");
            Ok(())
        }
        EnvCmd::Skip { step, reason } => {
            let log = record(&root);
            nasaq_muassis::apply::skip(&root, &step, &reason, "user:local", &log)?;
            println!("Skipped {step}: {reason}");
            Ok(())
        }
        EnvCmd::Readiness { n, json } => {
            let v = super::readiness_value(&root, n)?;
            if json {
                return print_json(&v);
            }
            match v["markdown"].as_str() {
                Some(md) => println!("{md}"),
                None => println!("No readiness report yet: run `nasaq env apply`"),
            }
            Ok(())
        }
        EnvCmd::Status { json } => {
            let store = EnvStore::new(&root);
            let plan = store.current()?;
            let report = store.report(None)?;
            if json {
                return print_json(&json!({
                    "plan": plan.as_ref().map(|p| p.id),
                    "gate": super::gate_value(&root)?["status"],
                    "steps": plan.as_ref().map(|p| super::steps_value(&root, p)),
                    "ready": report.as_ref().map(|r| r.ready),
                }));
            }
            match &plan {
                Some(plan) => {
                    print_plan(&root, plan, true);
                    print_gate(&root)?;
                }
                None => println!("No environment plan yet: run `nasaq env plan`"),
            }
            if let Some(r) = report {
                println!("Readiness {}: {}", r.n, if r.ready { "ready" } else { "not ready" });
            }
            Ok(())
        }
        EnvCmd::Isolation { tier, confirm } => {
            let Some(tier) = tier else {
                let desired = nasaq_muassis::desired::Desired::read(&root)?.unwrap_or_default();
                let required = nasaq_muassis::apply::approved_plus(&root)?.map(|m| m.requirements.isolation);
                let c = nasaq_muassis::isolation::effective(&root, &desired, required);
                println!("{} ({})", nasaq_muassis::isolation::name(c.tier), c.reason);
                return Ok(());
            };
            let tier = Isolation::parse(&tier).ok_or_else(|| anyhow!("`{tier}`: use host or container"))?;
            let log = record(&root);
            nasaq_muassis::isolation::set(&root, tier, confirm, "user:local", &log)?;
            println!("Isolation: {}. Plan again with `nasaq env plan`.", nasaq_muassis::isolation::name(tier));
            Ok(())
        }
        EnvCmd::Drift { json } => {
            let v = super::drift_value(&root, http).await?;
            if json {
                return print_json(&v);
            }
            if v["locked"] != true {
                println!("No env.lock yet: apply a plan first");
            } else if v["ok"] == true {
                println!("{}", paint(p().success, "No drift: this computer matches env.lock"));
            } else {
                for i in v["items"].as_array().into_iter().flatten() {
                    println!(
                        "  {} {:<20} lock {}  now {}",
                        paint(p().warning, format!("{:<8}", i["kind"].as_str().unwrap_or(""))),
                        i["what"].as_str().unwrap_or(""),
                        i["lock"].as_str().unwrap_or("-"),
                        i["now"].as_str().unwrap_or("-"),
                    );
                }
            }
            Ok(())
        }
        EnvCmd::Files => {
            let v = super::files_value(&root)?;
            for k in ["env_toml", "env_lock"] {
                println!("{}", paint(p().bold, format!("# {}", v[k]["path"].as_str().unwrap_or(k))));
                println!("{}", v[k]["text"].as_str().filter(|t| !t.is_empty()).unwrap_or("(not written yet)"));
            }
            Ok(())
        }
    }
}
