//! `cargo xtask bench assign`: the assignment benchmark (M5 exit criterion). Each approved plan in
//! `bench/assigning/plans/` (real Al-Mukhattit plans from the planning benchmark) is assigned in
//! process by `nasaq-assign`, with a fixed pool of three Anthropic models priced from the provider
//! manifest, and checked:
//!
//! - (a) waves: every dependency runs in an earlier wave, no two bricks of a wave have overlapping
//!   touch sets, Asas runs first, and every brick to run is in exactly one wave;
//! - (b) delta: for each brick in turn, changing that brick (a new plan revision) re-assigns only
//!   it, and every other assignment is byte for byte the same;
//! - (c) budget: with a cap at half the estimate, the plan is over, the cheaper options' estimates
//!   are lower, and applying an option gives the estimate it promised.
//!
//! No model is called. `--live` instead plans and assigns one request with the `nasaq` binary
//! and real models (`--planner`, `--assigner`), recording tokens and cost. Results go to
//! `bench/results/assigning.jsonl` and `bench/results/ASSIGNING.md`.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use nasaq_assign::assign::{Job, run};
use nasaq_assign::inputs::{Catalog, Facts, Inputs, Price, Settings};
use nasaq_assign::{CapSource, MimarPlus, OptionKind, Pool, PoolModel};
use nasaq_mimar::{Node, Plan, Risk};
use serde_json::{Value, json};

/// The bench pool's models, by route.
const MODELS: [(&str, &str); 3] =
    [("fast", "claude-haiku-5-5"), ("balanced", "claude-sonnet-5-5"), ("smart", "claude-opus-5-5")];

/// The fixed pool: prices and capabilities from `providers/anthropic.yaml`, never typed in here.
pub fn pool() -> Pool {
    let overrides = Default::default();
    let mut p = Pool::default();
    for (route, id) in MODELS {
        let info = nasaq_providers::model_info("anthropic", id, None, &overrides);
        let full = format!("anthropic:{id}");
        p.models.push(PoolModel {
            id: full.clone(),
            local: false,
            capabilities: info.capabilities.iter().map(|c| c.name().to_string()).collect(),
            context_tokens: info.context_tokens,
            price: info.price.map(|x| Price { input: x.input, output: x.output, cached_input: x.cached_input }),
        });
        p.routes.insert(route.into(), full);
    }
    p.default_model = Some(format!("anthropic:{}", MODELS[1].1));
    p
}

/// Every fixture plan, by file stem, in name order.
pub fn plans(root: &Path) -> Result<Vec<(String, Plan)>, String> {
    let dir = root.join("bench/assigning/plans");
    let mut out = Vec::new();
    for e in fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?.filter_map(Result::ok) {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "yaml") {
            let text = fs::read_to_string(&p).map_err(|e| e.to_string())?;
            let plan: Plan = serde_yaml::from_str(&text).map_err(|e| format!("{}: {e}", p.display()))?;
            let id = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            out.push((id, plan));
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

struct World {
    pool: Pool,
    catalog: Catalog,
    settings: Settings,
    facts: Facts,
}

impl World {
    fn inputs<'a>(&'a self, plan: &'a Plan) -> Inputs<'a> {
        Inputs { plan, pool: &self.pool, catalog: &self.catalog, settings: &self.settings, facts: &self.facts }
    }
}

fn yaml<T: serde::Serialize>(v: &T) -> String {
    serde_yaml::to_string(v).unwrap_or_default()
}

/// (a): problems with the waves of `plus` for `plan`.
pub fn check_waves(plan: &Plan, plus: &MimarPlus) -> Vec<String> {
    let mut bad = Vec::new();
    let asas = nasaq_assign::assign::asas_bricks(plan);
    let mut placed: Vec<(usize, &str)> = Vec::new();
    for (i, w) in plus.waves.iter().enumerate() {
        for b in &w.bricks {
            placed.push((i, b));
        }
    }
    let wave = |c: &str| placed.iter().find(|(_, b)| *b == c).map(|(i, _)| *i);
    let mut seen = BTreeSet::new();
    for (_, b) in &placed {
        if !seen.insert(*b) {
            bad.push(format!("{b} is in more than one wave"));
        }
    }
    for b in plan.bricks() {
        if b.status == nasaq_mimar::Status::Done || plus.deferred.contains(&b.id) {
            continue;
        }
        let Some(wb) = wave(&b.id) else {
            bad.push(format!("{} is in no wave", b.id));
            continue;
        };
        for d in &b.depends_on {
            if let Some(wd) = wave(d)
                && wd >= wb
            {
                bad.push(format!("{} runs in W{wb} but depends on {d} in W{wd}", b.id));
            }
        }
        if !asas.contains(&b.id)
            && let Some(last_asas) = asas.iter().filter_map(|a| wave(a)).max()
            && wb <= last_asas
        {
            bad.push(format!("{} runs with or before Asas", b.id));
        }
    }
    for w in &plus.waves {
        let nodes: Vec<&Node> = w.bricks.iter().filter_map(|c| plan.find(c)).collect();
        for (i, x) in nodes.iter().enumerate() {
            for y in &nodes[i + 1..] {
                let clash = x.touches.iter().any(|a| y.touches.iter().any(|b| nasaq_mimar::validate::overlaps(a, b)));
                if clash {
                    bad.push(format!("{} and {} share {} with overlapping touch sets", x.id, y.id, w.id));
                }
            }
        }
    }
    bad
}

/// The change made to brick number `i` for (b).
fn mutate(b: &mut Node, i: usize) -> &'static str {
    match i % 4 {
        0 => {
            b.risk = Some(match b.risk.unwrap_or(Risk::Low) {
                Risk::Low => Risk::Medium,
                Risk::Medium => Risk::High,
                _ => Risk::Critical,
            });
            "risk up"
        }
        1 => {
            b.title.push_str(" (revised)");
            "title"
        }
        2 => {
            if let Some(e) = b.estimate.as_mut() {
                e.ai_turns += 7;
            }
            "estimate"
        }
        _ => {
            b.acceptance.push(nasaq_mimar::Acceptance { text: "Reviewed by the owner".into(), check: None });
            "acceptance"
        }
    }
}

/// (b): for each brick, whether changing it re-assigns only it. Returns (passed, total, failures).
fn check_delta(w: &World, plan: &Plan, first: &MimarPlus) -> (usize, usize, Vec<String>) {
    let codes: Vec<String> = plan.bricks().iter().map(|b| b.id.clone()).collect();
    let mut fails = Vec::new();
    let mut ok = 0;
    for (i, code) in codes.iter().enumerate() {
        let mut next = plan.clone();
        next.meta.rev += 1;
        let what = match next.find_mut(code) {
            Some(b) => mutate(b, i),
            None => continue,
        };
        let out = run(&Job::new(w.inputs(&next), Some(first), Some(plan)));
        let others_same = first
            .assignments
            .iter()
            .filter(|(c, _)| *c != code)
            .all(|(c, a)| out.plus.assignments.get(c).is_some_and(|b| yaml(a) == yaml(b)));
        if out.fresh == [code.clone()] && others_same {
            ok += 1;
        } else {
            fails.push(format!("{code} ({what}): re-assigned {:?}, others kept: {others_same}", out.fresh));
        }
    }
    (ok, codes.len(), fails)
}

/// (c): the budget options at a cap of half the estimate. Returns the result and problems.
fn check_budget(w: &World, plan: &Plan) -> (Value, Vec<String>) {
    let base = run(&Job::new(w.inputs(plan), None, None)).plus;
    let total = base.budget.estimated_usd;
    let mut s = w.settings.clone();
    s.cap = Some((total * 0.5 * 10_000.0).round() / 10_000.0);
    s.cap_source = CapSource::Project;
    let capped = World { pool: w.pool.clone(), catalog: w.catalog.clone(), settings: s, facts: w.facts.clone() };
    let p = run(&Job::new(capped.inputs(plan), None, None)).plus;
    let mut bad = Vec::new();
    if !p.budget.over {
        bad.push("not over a cap of half the estimate".into());
    }
    let mut rows = Vec::new();
    for o in &p.budget.options {
        let mut job = Job::new(capped.inputs(plan), Some(&p), Some(plan));
        match o.kind {
            OptionKind::CheaperRoutes => {
                for c in &o.changes {
                    job.pins.insert(c.brick.clone(), c.to.route.as_ref().map(|r| format!("route:{r}")));
                }
            }
            OptionKind::FewerBricks => job.defer = Some(o.defer.clone()),
            OptionKind::RaiseCap => job.cap = o.cap_usd,
        }
        let applied = run(&job).plus.budget;
        let lower = o.kind == OptionKind::RaiseCap || o.estimated_usd < total;
        let kept = (applied.estimated_usd - o.estimated_usd).abs() < 0.001;
        if !lower {
            bad.push(format!("{} ({:?}) is not lower: ${} vs ${total}", o.id, o.kind, o.estimated_usd));
        }
        if !kept {
            bad.push(format!("{} promised ${} but gives ${}", o.id, o.estimated_usd, applied.estimated_usd));
        }
        rows.push(
            json!({ "id": o.id, "kind": o.kind, "estimated_usd": o.estimated_usd, "applied_usd": applied.estimated_usd,
                          "within_cap": o.within_cap, "bricks": o.changes.len() + o.defer.len() }),
        );
    }
    if !p.budget.options.iter().any(|o| o.kind != OptionKind::RaiseCap) {
        bad.push("no cheaper option".into());
    }
    (json!({ "estimated_usd": total, "cap_usd": p.budget.ai_cost_usd_cap, "options": rows }), bad)
}

/// Runs the three checks on one plan.
pub fn bench_plan(id: &str, plan: &Plan) -> Value {
    let w = World { pool: pool(), catalog: Catalog::default(), settings: Settings::default(), facts: Facts::default() };
    let started = Instant::now();
    let first = run(&Job::new(w.inputs(plan), None, None)).plus;
    let ms = started.elapsed().as_secs_f64() * 1000.0;
    let waves = check_waves(plan, &first);
    let (delta_ok, delta_n, delta_fail) = check_delta(&w, plan, &first);
    let (budget, budget_bad) = check_budget(&w, plan);
    let routes: Vec<String> = first.assignments.values().filter_map(|a| a.model.route.clone()).collect();
    let count = |r: &str| routes.iter().filter(|x| *x == r).count();
    json!({
        "id": id, "bricks": first.assignments.len(), "waves": first.waves.len(),
        "added_dependencies": first.added_dependencies.len(), "estimated_usd": first.budget.estimated_usd,
        "routes": { "fast": count("fast"), "balanced": count("balanced"), "smart": count("smart") },
        "unassignable": first.unassignable.len(), "state": first.meta.state.name(),
        "coordinator": first.coordinator.resolved, "ms": (ms * 10.0).round() / 10.0,
        "waves_ok": waves.is_empty(), "wave_problems": waves,
        "delta_ok": delta_ok, "delta_total": delta_n, "delta_failures": delta_fail,
        "budget_ok": budget_bad.is_empty(), "budget": budget, "budget_problems": budget_bad,
    })
}

struct Opts {
    plans: Vec<String>,
    label: String,
    live: bool,
    task: String,
    /// `--live` on a fixture plan instead of planning a task.
    plan: Option<String>,
    planner: Option<String>,
    assigner: Option<String>,
    program: PathBuf,
    max_cost: f64,
}

fn parse(root: &Path, args: &[String]) -> Result<Opts, String> {
    let exe = format!("nasaq{}", std::env::consts::EXE_SUFFIX);
    let mut o = Opts {
        plans: Vec::new(),
        label: String::new(),
        live: false,
        task: "p01".into(),
        plan: None,
        planner: None,
        assigner: None,
        program: root.join("target/debug").join(exe),
        max_cost: 1.0,
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut val = || it.next().cloned().ok_or(format!("{a} needs a value"));
        match a.as_str() {
            "--plans" => {
                o.plans = val()?.split(',').filter(|s| !s.is_empty() && *s != "all").map(String::from).collect()
            }
            "--label" => o.label = val()?,
            "--live" => o.live = true,
            "--task" => o.task = val()?,
            "--plan" => o.plan = Some(val()?),
            "--planner" => o.planner = Some(val()?),
            "--assigner" => o.assigner = Some(val()?),
            "--program" => o.program = PathBuf::from(val()?),
            "--max-cost" => o.max_cost = val()?.parse().map_err(|_| "--max-cost takes USD")?,
            other => return Err(format!("unknown option {other}")),
        }
    }
    Ok(o)
}

fn append(root: &Path, r: &Value) -> Result<(), String> {
    let history = root.join("bench/results/assigning.jsonl");
    let mut text = fs::read_to_string(&history).unwrap_or_default();
    text.push_str(&r.to_string());
    text.push('\n');
    fs::write(&history, text).map_err(|e| e.to_string())
}

/// Runs `nasaq args…` in `dir` with the scratch data folder; returns its stdout as JSON.
fn nasaq(o: &Opts, dir: &Path, data: &Path, args: &[&str]) -> Result<Value, String> {
    let out = Command::new(&o.program)
        .args(args)
        .current_dir(dir)
        .env("NASAQ_DATA", data)
        .envs(crate::bench::NASAQ_ENV)
        .output()
        .map_err(|e| format!("{}: {e}", o.program.display()))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    serde_json::from_str(&stdout).map_err(|_| {
        let err = String::from_utf8_lossy(&out.stderr);
        format!("nasaq {}: {}", args.join(" "), err.trim().lines().last().unwrap_or("no JSON"))
    })
}

/// Tokens and cost per role, from the folder's `role.finished` events.
fn spend(o: &Opts, dir: &Path, data: &Path, role: &str) -> Value {
    let out = Command::new(&o.program)
        .args(["events", "-n", "2000", "--json"])
        .current_dir(dir)
        .env("NASAQ_DATA", data)
        .envs(crate::bench::NASAQ_ENV)
        .output();
    let (mut i, mut out_t, mut cost, mut calls, mut model) = (0u64, 0u64, 0.0, 0u32, Value::Null);
    if let Ok(out) = out {
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let Ok(ev) = serde_json::from_str::<Value>(line) else { continue };
            if ev["kind"] == "role.finished" && ev["payload"]["role"] == role {
                let p = &ev["payload"];
                i += p["input_tokens"].as_u64().unwrap_or(0);
                out_t += p["output_tokens"].as_u64().unwrap_or(0);
                cost += p["cost_usd"].as_f64().unwrap_or(0.0);
                calls += 1;
                if model.is_null() {
                    model = json!(format!(
                        "{}:{}",
                        p["provider"].as_str().unwrap_or(""),
                        p["model"].as_str().unwrap_or("")
                    ));
                }
            }
        }
    }
    json!({ "model": model, "calls": calls, "input_tokens": i, "output_tokens": out_t, "cost_usd": cost })
}

/// `--live`: plans task `o.task` with `o.planner` and assigns it with `o.assigner` in a scratch
/// folder and data folder. Policy must approve G1 (a low-risk Lamha task), or the run stops.
fn live(root: &Path, o: &Opts) -> Result<Value, String> {
    if !o.program.is_file() {
        return Err(format!("{} doesn't exist: `cargo build -p nasaq-cli` first", o.program.display()));
    }
    let tasks = crate::bench_plan::tasks(root)?;
    let t = match &o.plan {
        Some(_) => None,
        None => Some(tasks.iter().find(|t| t.id == o.task).ok_or(format!("no task {}", o.task))?),
    };
    let stamp = super::bench::stamp();
    let dir = root.join("target/bench-assign").join(stamp.replace(':', "-"));
    let (project, data) = (dir.join("project"), dir.join("data"));
    fs::create_dir_all(project.join(".nasaq")).map_err(|e| e.to_string())?;
    if let Some(t) = t
        && !t.repo.is_empty()
    {
        crate::bench_plan::copy_dir(&root.join("bench/planning/repos").join(&t.repo), &project)?;
    }
    let mut roles = String::from("[roles]\n");
    if let Some(m) = &o.planner {
        roles.push_str(&format!("mukhattit = \"{m}\"\n"));
    }
    if let Some(m) = &o.assigner {
        roles.push_str(&format!("muwazzi = \"{m}\"\n"));
    }
    // The bench pool's routes, in the scratch project only.
    roles.push_str("\n[routes]\n");
    for (route, id) in MODELS {
        roles.push_str(&format!("{route} = \"anthropic:{id}\"\n"));
    }
    // A cap the run can't pass silently, and the reason policy may approve G2.
    roles.push_str(&format!("\n[budget]\nai_cost_usd_cap = {:.2}\n", 50.0));
    fs::write(project.join(".nasaq/project.toml"), roles).map_err(|e| e.to_string())?;
    let started = Instant::now();
    let planner = match (t, &o.plan) {
        (Some(t), _) => {
            let task =
                nasaq(o, &project, &data, &["task", t.text.trim(), "--mode", &t.mode, "--cloud", "never", "--json"])?;
            let req = task["task"]["id"].as_str().ok_or("intake made no request")?.to_string();
            let mut plan = nasaq(o, &project, &data, &["plan", &req, "--skip-questions", "--json"])?;
            if plan["outcome"] == "needs_input" {
                plan = nasaq(o, &project, &data, &["plan", "answer", &req, "--skip-all", "--json"])?;
            }
            let planner = spend(o, &project, &data, "mukhattit");
            if planner["cost_usd"].as_f64().unwrap_or(0.0) > o.max_cost {
                return Err(format!("the planner alone cost ${}; stopping", planner["cost_usd"]));
            }
            if plan["gate"]["status"] != "approved" {
                return Err(format!(
                    "G1 is {} (policy approves only low-risk Lamha plans); pick another task",
                    plan["gate"]["status"]
                ));
            }
            planner
        }
        (None, Some(id)) => {
            // A fixture plan, approved at G1 in the scratch folder as the fixture it is.
            let text = fs::read_to_string(root.join("bench/assigning/plans").join(format!("{id}.yaml")))
                .map_err(|e| format!("{id}: {e}"))?;
            let plans = project.join(".nasaq/plans");
            fs::create_dir_all(plans.join("revisions")).map_err(|e| e.to_string())?;
            fs::write(plans.join("mimar.yaml"), &text).map_err(|e| e.to_string())?;
            fs::write(plans.join("revisions/rev-0001.yaml"), &text).map_err(|e| e.to_string())?;
            let plan: Plan = serde_yaml::from_str(&text).map_err(|e| e.to_string())?;
            let gates = json!({ "gates": 1, "items": [{ "gate": "G1", "request": plan.meta.request, "rev": plan.meta.rev,
                "decision": "approve", "by": "user:bench-fixture", "comment": "fixture plan", "unix": 1 }] });
            fs::write(plans.join("gates.yaml"), serde_yaml::to_string(&gates).unwrap_or_default())
                .map_err(|e| e.to_string())?;
            json!({ "model": null, "calls": 0, "input_tokens": 0, "output_tokens": 0, "cost_usd": 0.0 })
        }
        (None, None) => return Err("--live needs --task or --plan".into()),
    };
    let assigned = nasaq(o, &project, &data, &["assign", "--no-replan", "--json"])?;
    let secs = started.elapsed().as_secs_f64();
    let assigner = spend(o, &project, &data, "muwazzi");
    let (label, mode) = match t {
        Some(t) => (t.id.clone(), t.mode.clone()),
        None => (o.plan.clone().unwrap_or_default(), "fixture".to_string()),
    };
    let plus = &assigned["assignment"]["mimar_plus"];
    let adjusted: Vec<Value> = plus["assignments"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, a)| !a["difficulty"]["adjusted"].is_null())
        .map(|(c, a)| json!({ "brick": c, "by": a["difficulty"]["adjusted"]["by"], "reason": a["difficulty"]["adjusted"]["reason"] }))
        .collect();
    Ok(json!({
        "id": format!("live-{label}"), "live": true, "task": label, "mode": mode, "outcome": assigned["outcome"],
        "bricks": plus["assignments"].as_object().map(|m| m.len()), "waves": plus["waves"].as_array().map(Vec::len),
        "estimated_usd": plus["budget"]["estimated_usd"], "reviewed": plus["meta"]["assigner"]["reviewed"],
        "review_error": plus["meta"]["assigner"]["error"], "adjusted": adjusted, "gate": assigned["gate"]["status"],
        "planner": planner, "assigner": assigner, "secs": (secs * 10.0).round() / 10.0,
        "folder": dir.strip_prefix(root).unwrap_or(&dir).to_string_lossy(),
    }))
}

/// `cargo xtask bench assign [--plans a-p06,a-p12] [--label TEXT]`, `report`, or `--live [--task p01 | --plan a-p12]
/// [--planner provider:model] [--assigner provider:model] [--max-cost USD] [--program PATH]`.
pub fn main(root: &Path, args: &[String]) -> Result<(), String> {
    if args.first().map(String::as_str) == Some("report") {
        return report(root);
    }
    let o = parse(root, args)?;
    let stamp = super::bench::stamp();
    if o.live {
        let mut r = live(root, &o)?;
        r["run"] = json!(stamp);
        r["label"] = json!(o.label);
        eprintln!(
            "bench assign: live {}: planner {} ${:.4}, assigner {} ${:.4}, {} bricks, reviewed {}",
            r["task"],
            r["planner"]["model"],
            r["planner"]["cost_usd"].as_f64().unwrap_or(0.0),
            r["assigner"]["model"],
            r["assigner"]["cost_usd"].as_f64().unwrap_or(0.0),
            r["bricks"],
            r["reviewed"]
        );
        append(root, &r)?;
        return report(root);
    }
    let all = plans(root)?;
    let chosen: Vec<&(String, Plan)> =
        all.iter().filter(|(id, _)| o.plans.is_empty() || o.plans.contains(id)).collect();
    if chosen.is_empty() {
        return Err("no such plan".into());
    }
    let mut failed = 0;
    for (id, plan) in chosen {
        let mut r = bench_plan(id, plan);
        r["run"] = json!(stamp);
        r["label"] = json!(o.label);
        let pass = r["waves_ok"] == true && r["budget_ok"] == true && r["delta_ok"] == r["delta_total"];
        if !pass {
            failed += 1;
        }
        eprintln!(
            "bench assign: {id}: {} bricks, {} waves · waves {} · delta {}/{} · budget {}",
            r["bricks"],
            r["waves"],
            if r["waves_ok"] == true { "ok" } else { "FAIL" },
            r["delta_ok"],
            r["delta_total"],
            if r["budget_ok"] == true { "ok" } else { "FAIL" }
        );
        append(root, &r)?;
    }
    report(root)?;
    if failed > 0 { Err(format!("{failed} plan(s) failed a check")) } else { Ok(()) }
}

fn cell(v: &Value) -> String {
    match v {
        Value::Null => "-".into(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// Writes `bench/results/ASSIGNING.md` from the history: one table per run.
pub fn report(root: &Path) -> Result<(), String> {
    let text = fs::read_to_string(root.join("bench/results/assigning.jsonl")).unwrap_or_default();
    let rows: Vec<Value> = text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    let mut runs: Vec<String> = Vec::new();
    for r in &rows {
        let k = r["run"].as_str().unwrap_or("").to_string();
        if !runs.contains(&k) {
            runs.push(k);
        }
    }
    let mut md = String::from(
        "# Assignment benchmark results\n\nGenerated by `cargo xtask bench assign` from `assigning.jsonl`; newest run \
         first. Deterministic runs assign the plans in `bench/assigning/plans/` in process (pool: Claude Haiku, Sonnet \
         and Opus 5.5 at manifest prices; no model call) and check (a) waves against dependencies and touch sets, \
         (b) that changing one brick re-assigns only that brick, for every brick, and (c) that over a cap the cheaper \
         options lower the estimate and keep their promise. Live runs plan and assign one request with real models.\n",
    );
    for run in runs.iter().rev() {
        let mine: Vec<&Value> = rows.iter().filter(|r| r["run"] == run.as_str()).collect();
        let label = mine.first().and_then(|r| r["label"].as_str()).unwrap_or("");
        md.push_str(&format!("\n## {run}{}\n\n", if label.is_empty() { String::new() } else { format!(" · {label}") }));
        let det: Vec<&&Value> = mine.iter().filter(|r| r["live"] != true).collect();
        if !det.is_empty() {
            md.push_str(
                "| Plan | Bricks | Waves | Added deps | Routes f/b/s | Estimate | (a) Waves | (b) Delta | (c) Budget options | Time |\n\
                 |---|---|---|---|---|---|---|---|---|---|\n",
            );
            for r in det {
                let opts: Vec<String> = r["budget"]["options"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|o| format!("{} ${:.2}", cell(&o["kind"]), o["estimated_usd"].as_f64().unwrap_or(0.0)))
                    .collect();
                md.push_str(&format!(
                    "| {} | {} | {} | {} | {}/{}/{} | ${:.2} | {} | {}/{} | {} cap ${:.2}: {} | {}ms |\n",
                    cell(&r["id"]),
                    r["bricks"],
                    r["waves"],
                    r["added_dependencies"],
                    r["routes"]["fast"],
                    r["routes"]["balanced"],
                    r["routes"]["smart"],
                    r["estimated_usd"].as_f64().unwrap_or(0.0),
                    if r["waves_ok"] == true { "ok" } else { "FAIL" },
                    r["delta_ok"],
                    r["delta_total"],
                    if r["budget_ok"] == true { "ok" } else { "FAIL" },
                    r["budget"]["cap_usd"].as_f64().unwrap_or(0.0),
                    opts.join(", "),
                    r["ms"]
                ));
            }
        }
        for r in mine.iter().filter(|r| r["live"] == true) {
            md.push_str(&format!(
                "\nLive `{}` ({}): planner `{}` {} calls {}/{} tokens ${:.4} · assigner `{}` {} calls {}/{} tokens ${:.4} · \
                 {} bricks in {} waves, estimate ${:.2}, reviewed {}, {} score(s) adjusted · G2 {} · {}s\n",
                cell(&r["task"]),
                cell(&r["mode"]),
                cell(&r["planner"]["model"]),
                r["planner"]["calls"],
                r["planner"]["input_tokens"],
                r["planner"]["output_tokens"],
                r["planner"]["cost_usd"].as_f64().unwrap_or(0.0),
                cell(&r["assigner"]["model"]),
                r["assigner"]["calls"],
                r["assigner"]["input_tokens"],
                r["assigner"]["output_tokens"],
                r["assigner"]["cost_usd"].as_f64().unwrap_or(0.0),
                cell(&r["bricks"]),
                cell(&r["waves"]),
                r["estimated_usd"].as_f64().unwrap_or(0.0),
                cell(&r["reviewed"]),
                r["adjusted"].as_array().map(Vec::len).unwrap_or(0),
                cell(&r["gate"]),
                r["secs"]
            ));
            for a in r["adjusted"].as_array().into_iter().flatten() {
                md.push_str(&format!(
                    "- {} {:+}: {}\n",
                    cell(&a["brick"]),
                    a["by"].as_i64().unwrap_or(0),
                    cell(&a["reason"])
                ));
            }
        }
    }
    fs::write(root.join("bench/results/ASSIGNING.md"), md).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_fixture_plan_passes_the_three_checks() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let all = plans(root).unwrap();
        assert!(all.len() >= 5);
        for (id, plan) in &all {
            let r = bench_plan(id, plan);
            assert_eq!(r["waves_ok"], true, "{id}: {}", r["wave_problems"]);
            assert_eq!(r["delta_ok"], r["delta_total"], "{id}: {}", r["delta_failures"]);
            assert_eq!(r["budget_ok"], true, "{id}: {}", r["budget_problems"]);
        }
    }

    #[test]
    fn the_pool_has_manifest_prices() {
        let p = pool();
        assert_eq!(p.models.len(), 3);
        assert!(p.models.iter().all(|m| m.price.is_some() && m.has("vision")));
    }
}
