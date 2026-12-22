//! Starting a waves run (engine-protocol.md, "Starting a waves run"): the start rules for every
//! brick, the bricks left out, the waves, the lanes, the budget and the coordinator model.

use std::collections::BTreeSet;

use nasaq_banna::engine::Preflight;
use nasaq_banna::run::{
    self, BrickRun, CoordinatorUse, Excluded, JournalInfo, Lane, ReviewCapacity, RunBudget, WaveRun,
};
use nasaq_banna::{BrickState, Exec, ExecError, Run, RunStatus};
use nasaq_mimar::{NodeType, Status};
use serde_json::{Value, json};

use crate::settings::{self, SMALL_PLAN};

/// How a waves run is started.
#[derive(Debug, Clone, Default)]
pub struct WavesOptions {
    /// The whole live plan.
    pub plan: bool,
    /// Or these bricks.
    pub bricks: Vec<String>,
    pub max_parallel: Option<u32>,
    pub by: String,
}

/// The start rules for a waves run, and what it would be.
#[derive(Debug, Clone, Default)]
pub struct WavesPreflight {
    pub ok: bool,
    pub problems: Vec<String>,
    pub warnings: Vec<String>,
    pub run_branch: String,
    pub max_parallel: u32,
    pub waves: Vec<WaveRun>,
    /// Each brick's own preflight and its wave.
    pub bricks: Vec<(Preflight, String, f64)>,
    pub excluded: Vec<Excluded>,
    pub coordinator: CoordinatorUse,
    pub coordinator_reason: String,
    pub cap_usd: Option<f64>,
    pub estimated_usd: f64,
    pub minutes_per_day: u32,
    /// Single-agent mode (execution.md §8): the bricks one builder builds in one attempt, the
    /// merged contract, and why.
    pub single: Option<Single>,
}

/// A run's bricks built as one unit.
#[derive(Debug, Clone)]
pub struct Single {
    pub covers: Vec<String>,
    pub contract: nasaq_mimar::Node,
    pub reason: String,
}

impl WavesPreflight {
    /// The `run_preflight` message's fields.
    pub fn message(&self) -> Value {
        let bricks: Vec<Value> = self
            .bricks
            .iter()
            .map(|(p, wave, est)| {
                json!({ "brick": p.brick, "title": p.title, "wave": wave, "ok": p.ok, "problems": p.problems,
                        "builder": p.builder, "verifier": p.verifier, "gates": p.gates, "limits": p.limits,
                        "estimate_usd": est })
            })
            .collect();
        let waves: Vec<Value> =
            self.waves.iter().map(|w| json!({ "id": w.id, "kind": w.kind, "bricks": w.bricks })).collect();
        let cap = self.cap_usd;
        json!({
            "ok": self.ok, "mode": "waves", "brick": null, "problems": self.problems, "warnings": self.warnings,
            "run_branch": self.run_branch, "max_parallel": self.max_parallel, "waves": waves, "bricks": bricks,
            "excluded": self.excluded,
            "coordinator": { "route": self.coordinator.route, "model": self.coordinator.model, "reason": self.coordinator_reason },
            "budget": { "cap_usd": cap, "estimated_usd": round(self.estimated_usd),
                        "pause_at_usd": cap.map(|c| round(c * 0.8)), "stop_at_usd": cap },
            "review": { "minutes_per_day": self.minutes_per_day },
            "single_agent": self.single.as_ref().map(|s| json!({ "covers": s.covers, "reason": s.reason })),
        })
    }
}

fn round(x: f64) -> f64 {
    (x * 10_000.0).round() / 10_000.0
}

/// Bricks of unfinished runs, which another run can't take.
fn held_elsewhere(exec: &Exec) -> BTreeSet<String> {
    exec.store()
        .all()
        .into_iter()
        .filter(|r| matches!(r.status, RunStatus::Running | RunStatus::Waiting | RunStatus::Paused))
        .flat_map(|r| r.bricks.into_iter().filter(|b| !b.state.terminal()))
        .flat_map(|b| std::iter::once(b.brick).chain(b.covers))
        .collect()
}

/// Checks the start rules of a waves run; writes nothing.
pub async fn preflight(exec: &Exec, opts: &WavesOptions) -> Result<WavesPreflight, ExecError> {
    let root = exec.root().to_path_buf();
    let plan = nasaq_mimar::PlanStore::new(&root).live()?;
    let plus = nasaq_assign::AssignStore::new(&root).current().ok().flatten();
    let mut w = WavesPreflight::default();
    let held = held_elsewhere(exec);
    let mut codes: Vec<String> = if opts.plan {
        plan.as_ref()
            .map(|p| {
                p.bricks()
                    .into_iter()
                    .filter(|n| n.node_type == NodeType::Brick)
                    .filter(|n| !matches!(n.status, Status::Done | Status::Superseded))
                    .filter(|n| !held.contains(&n.id))
                    .map(|n| n.id.clone())
                    .collect()
            })
            .unwrap_or_default()
    } else {
        let mut seen = BTreeSet::new();
        opts.bricks.iter().filter(|c| seen.insert(c.to_string())).cloned().collect()
    };
    if codes.is_empty() {
        w.problems.push(if opts.plan {
            "the live plan has no brick left to build".into()
        } else {
            "no brick given".into()
        });
    }
    for c in codes.iter().filter(|c| held.contains(*c)) {
        w.problems.push(format!("brick {c} is in another unfinished run"));
    }
    // Bricks of a person (or below autonomy 2) are left out, with what depends on them.
    let state = exec.host().snapshot(&root).await;
    let mut checked = Vec::new();
    for c in &codes {
        let p = exec.preflight_in(c, &state, &codes).await?;
        if let Some(why) = &p.not_allowed {
            w.excluded.push(Excluded { brick: c.clone(), reason: why.clone() });
        }
        checked.push(p);
    }
    loop {
        let out: BTreeSet<String> = w.excluded.iter().map(|e| e.brick.clone()).collect();
        let more: Vec<Excluded> = codes
            .iter()
            .filter(|c| !out.contains(*c))
            .filter_map(|c| {
                let n = plan.as_ref()?.find(c)?;
                let d = n.depends_on.iter().find(|d| out.contains(*d))?;
                Some(Excluded { brick: c.clone(), reason: format!("it depends on {d}, which is left out") })
            })
            .collect();
        if more.is_empty() {
            break;
        }
        w.excluded.extend(more);
    }
    let out: BTreeSet<String> = w.excluded.iter().map(|e| e.brick.clone()).collect();
    codes.retain(|c| !out.contains(c));
    checked.retain(|p| !out.contains(&p.brick));
    for p in &checked {
        for pr in &p.problems {
            // Run-wide rules repeat for each brick: once is enough.
            if !w.problems.contains(pr) {
                w.problems.push(pr.clone());
            }
        }
        for wa in &p.warnings {
            if !w.warnings.contains(wa) {
                w.warnings.push(wa.clone());
            }
        }
    }
    if codes.len() == 1 && opts.plan {
        w.warnings.push("only one brick is left: the run builds it alone".into());
    }

    // Waves: MIMAR+'s, with the bricks of this run.
    let mut waves: Vec<WaveRun> = plus
        .as_ref()
        .map(|m| {
            m.waves
                .iter()
                .map(|wv| WaveRun {
                    id: wv.id.clone(),
                    kind: serde_json::to_value(wv.kind)
                        .ok()
                        .and_then(|v| v.as_str().map(String::from))
                        .unwrap_or_default(),
                    bricks: wv.bricks.iter().filter(|b| codes.contains(b)).cloned().collect(),
                    status: "pending".into(),
                })
                .filter(|wv| !wv.bricks.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let unplaced: Vec<String> =
        codes.iter().filter(|c| !waves.iter().any(|wv| wv.bricks.contains(c))).cloned().collect();
    if !unplaced.is_empty() {
        waves.push(WaveRun {
            id: format!("W{}", waves.len() + 1),
            kind: "serial".into(),
            bricks: unplaced,
            status: "pending".into(),
        });
    }
    let wave_of =
        |c: &str| waves.iter().find(|wv| wv.bricks.iter().any(|b| b == c)).map(|wv| wv.id.clone()).unwrap_or_default();
    let est = |c: &str| {
        plus.as_ref().and_then(|m| m.assignments.get(c)).map_or(0.0, |a| a.estimate.ai_cost_usd.unwrap_or(0.0))
    };
    w.bricks = checked
        .into_iter()
        .map(|p| {
            let (wv, e) = (wave_of(&p.brick), est(&p.brick));
            (p, wv, e)
        })
        .collect();
    w.waves = waves;

    let s = settings::load(&root);
    w.minutes_per_day = s.minutes_per_day;
    w.max_parallel = opts
        .max_parallel
        .or(s.max_parallel)
        .or(plus.as_ref().map(|m| m.budget.max_parallel_agents).filter(|n| *n > 0))
        .unwrap_or(2)
        .clamp(1, settings::MAX_PARALLEL);
    w.cap_usd = plus.as_ref().and_then(|m| m.budget.ai_cost_usd_cap);
    w.estimated_usd = w.bricks.iter().map(|(_, _, e)| e).sum();
    // Single-agent mode: the bricks in wave order, one builder, one attempt, one verification.
    if let Some(pl) = plan.as_ref()
        && let Some(reason) = crate::single::applies(&root, pl, &codes, s.single_agent)
    {
        let order: Vec<String> = w.waves.iter().flat_map(|wv| wv.bricks.iter().cloned()).collect();
        if let Some(contract) = crate::single::unit(pl, &order) {
            w.waves = vec![WaveRun {
                id: "W1".into(),
                kind: "serial".into(),
                bricks: vec![contract.id.clone()],
                status: "pending".into(),
            }];
            w.max_parallel = 1;
            w.coordinator_reason = format!("single-agent mode: {reason}");
            w.single = Some(Single { covers: order, contract, reason });
        }
    }
    match plus.as_ref().map(|m| &m.coordinator) {
        _ if w.single.is_some() => {}
        Some(c) if codes.len() > SMALL_PLAN && c.resolved.is_some() => {
            w.coordinator =
                CoordinatorUse { route: c.route.clone(), model: c.resolved.clone(), ..CoordinatorUse::default() };
            w.coordinator_reason = format!("{} bricks: a coordinator model makes the judgement calls", codes.len());
        }
        Some(_) if codes.len() > SMALL_PLAN => {
            w.coordinator_reason = "no coordinator model is assigned: code decides".into();
        }
        _ => {
            w.coordinator_reason = format!("S-size plan: {} bricks, no coordinator model", codes.len());
        }
    }
    w.coordinator.reason = w.coordinator_reason.clone();
    let next = exec.store().ids().iter().filter_map(|i| i[4..].parse::<u32>().ok()).max().unwrap_or(0) + 1;
    w.run_branch = format!("nasaq/run-{next:04}");
    w.ok = w.problems.is_empty() && !codes.is_empty();
    Ok(w)
}

/// Opens a waves run (`mode: waves`, status `running`) and returns its id; [`crate::host_run`]
/// then advances it.
pub async fn start(exec: &Exec, opts: &WavesOptions) -> Result<String, ExecError> {
    let w = preflight(exec, opts).await?;
    if !w.ok {
        return Err(ExecError::Failed(format!("Can't start the run:\n- {}", w.problems.join("\n- "))));
    }
    let git = nasaq_banna::git::Git::new(exec.root());
    let id = exec.store().next_id()?;
    let branch = format!("nasaq/run-{}", &id[4..]);
    let first = &w.bricks[0].0;
    let mut snap = first.snapshot.clone();
    snap.branch = branch.clone();
    if git.branch_exists(&branch).await {
        return Err(ExecError::Conflict(format!("the branch {branch} exists already; delete or rename it")));
    }
    git.create_branch(&branch, &snap.base).await?;
    let mut bricks: Vec<BrickRun> = w
        .bricks
        .iter()
        .map(|(p, wave, _)| BrickRun {
            brick: p.brick.clone(),
            title: p.title.clone(),
            state: BrickState::Ready,
            max_attempts: p.max_attempts,
            branch: format!("{branch}-{}", p.brick),
            builder: p.builder.clone(),
            verifier: p.verifier.clone(),
            gates: p.gates.clone(),
            limits: p.limits.clone(),
            evidence: nasaq_mudaqqiq::evidence::rel(&p.brick),
            wave: Some(wave.clone()),
            ..BrickRun::default()
        })
        .collect();
    if let Some(single) = &w.single {
        bricks = vec![unit_run(exec, &w, single, &branch)];
    }
    let now = run::now();
    let mut r = Run {
        run_state: run::RUN_SCHEMA,
        id: id.clone(),
        mode: "waves".into(),
        status: RunStatus::Running,
        snapshot: snap,
        bricks,
        cap_usd: w.cap_usd,
        warnings: w.warnings.clone(),
        by: opts.by.clone(),
        started_unix: now,
        updated_unix: now,
        max_parallel: w.max_parallel,
        waves: w.waves.clone(),
        lanes: (1..=w.max_parallel).map(|lane| Lane { lane, brick: None, since_unix: None }).collect(),
        budget: Some(RunBudget { cap_usd: w.cap_usd, ..RunBudget::default() }),
        review: Some(ReviewCapacity { minutes_per_day: w.minutes_per_day, ..ReviewCapacity::default() }),
        coordinator: w.coordinator.clone(),
        excluded: w.excluded.clone(),
        journal: JournalInfo::default(),
        ..Run::default()
    };
    exec.store().save(&mut r)?;
    exec.store().clear_stop(&id);
    let codes: Vec<&String> = r.bricks.iter().map(|b| &b.brick).collect();
    exec.store().journal_keyed(
        &id,
        "run",
        "start",
        None,
        Some(&format!("run:{id}")),
        json!({ "bricks": codes.len(), "branch": branch, "max_parallel": w.max_parallel, "mode": "waves",
                "single_agent": w.single.as_ref().map(|s| &s.covers) }),
    )?;
    exec.host().log(
        exec.root(),
        nasaq_domain::NewEvent::new("run.started").request(r.snapshot.request.clone()).payload(json!({
            "run": id, "bricks": codes, "branch": branch, "base": r.snapshot.base, "mode": "waves",
            "max_parallel": w.max_parallel,
        })),
    );
    Ok(id)
}

/// The one brick run of single-agent mode: the merged contract, built by the builder of the
/// brick on the strongest route, with limits for all its work.
fn unit_run(exec: &Exec, w: &WavesPreflight, single: &Single, branch: &str) -> BrickRun {
    let pre: Vec<Preflight> = w.bricks.iter().map(|(p, _, _)| p.clone()).collect();
    let first = &pre[0];
    let builder = crate::single::builder_of(&pre).unwrap_or(first);
    let est: f64 = w.bricks.iter().map(|(_, _, e)| e).sum();
    let s = nasaq_banna::settings::load(exec.root());
    let mut limits = nasaq_banna::settings::limits(&single.contract, (est > 0.0).then_some(est), None, &s);
    let summed: f64 = pre.iter().map(|p| p.limits.cost_usd).sum();
    limits.cost_usd = first.per_brick_cap.map_or(summed, |c| c.max(summed));
    let code = single.contract.id.clone();
    BrickRun {
        brick: code.clone(),
        title: single.contract.title.clone(),
        state: BrickState::Ready,
        max_attempts: pre.iter().map(|p| p.max_attempts).max().unwrap_or(first.max_attempts),
        branch: format!("{branch}-{code}"),
        builder: builder.builder.clone(),
        verifier: builder.verifier.clone(),
        gates: nasaq_banna::settings::gates(&single.contract),
        limits,
        evidence: nasaq_mudaqqiq::evidence::rel(&code),
        wave: Some("W1".into()),
        contract: Some(single.contract.clone()),
        covers: single.covers.clone(),
        ..BrickRun::default()
    }
}
