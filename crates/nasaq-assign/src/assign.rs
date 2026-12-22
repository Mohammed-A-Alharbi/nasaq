//! The assigner's core: one deterministic pass from a plan revision (and the MIMAR+ before it) to a
//! new MIMAR+. Stale bricks are assigned again; every other assignment is copied unchanged. The
//! model review only feeds [`Job::adjust`]; the rules here are applied after it.

use std::collections::{BTreeMap, BTreeSet};

use nasaq_mimar::{BrickKind, Gate, Node, NodeType, Plan, Priority, Risk, Status};
use serde_json::json;

use crate::inputs::{Inputs, Pool};
use crate::model::*;
use crate::route::{self, Rules};
use crate::waves::{self, Caps, Item};
use crate::{budget, difficulty, matching, stale};

/// One assignment pass.
#[derive(Debug, Clone)]
pub struct Job<'a> {
    pub inputs: Inputs<'a>,
    /// The current MIMAR+, if any.
    pub previous: Option<&'a MimarPlus>,
    /// The plan revision `previous` was made for (for the names of changed fields).
    pub previous_plan: Option<&'a Plan>,
    /// Bricks to assign again whatever their state.
    pub force: BTreeSet<String>,
    /// Pin changes: `Some(binding)` sets one, `None` removes it.
    pub pins: BTreeMap<String, Option<String>>,
    /// Scores the review moved.
    pub adjust: BTreeMap<String, Adjusted>,
    /// A new deferred list (a `fewer_bricks` option).
    pub defer: Option<Vec<String>>,
    /// A raised cap (a `raise_cap` option).
    pub cap: Option<f64>,
}

impl<'a> Job<'a> {
    /// A pass over `inputs` after `previous`.
    pub fn new(inputs: Inputs<'a>, previous: Option<&'a MimarPlus>, previous_plan: Option<&'a Plan>) -> Self {
        Self {
            inputs,
            previous,
            previous_plan,
            force: BTreeSet::new(),
            pins: BTreeMap::new(),
            adjust: BTreeMap::new(),
            defer: None,
            cap: None,
        }
    }
}

/// What a pass made.
#[derive(Debug, Clone)]
pub struct Outcome {
    pub plus: MimarPlus,
    /// Bricks assigned in this pass (new or again), in code order.
    pub fresh: Vec<String>,
    /// Why each stale brick was stale.
    pub stale: BTreeMap<String, Vec<String>>,
    /// Bricks that had an assignment and are no longer active.
    pub removed: Vec<String>,
}

/// The Asas bricks of `plan` (under an `asas` pillar).
pub fn asas_bricks(plan: &Plan) -> BTreeSet<String> {
    let pillars: BTreeSet<&str> = plan.tree.iter().filter(|p| p.asas).map(|p| p.id.as_str()).collect();
    plan.bricks()
        .into_iter()
        .filter(|b| b.id.split('.').next().is_some_and(|p| pillars.contains(p)))
        .map(|b| b.id.clone())
        .collect()
}

/// The MoSCoW priority of the feature a brick belongs to.
pub fn priority(plan: &Plan, brick: &str) -> Option<Priority> {
    let parts: Vec<&str> = brick.split('.').collect();
    let feature = parts.get(..2)?.join(".");
    plan.find(&feature).filter(|n| n.node_type == NodeType::Feature).and_then(|n| n.priority)
}

/// How many active bricks depend on each brick.
fn dependents(bricks: &[&Node]) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    for b in bricks {
        for d in &b.depends_on {
            *out.entry(d.clone()).or_insert(0) += 1;
        }
    }
    out
}

fn floor(risk: Option<Risk>) -> usize {
    usize::from(risk.is_some_and(|r| r >= Risk::High))
}

fn autonomy(brick: &Node) -> u8 {
    let max = match brick.risk.unwrap_or(Risk::Medium) {
        Risk::Low => 4,
        Risk::Medium => 3,
        Risk::High => 2,
        Risk::Critical => 1,
    };
    if brick.human_gate.as_ref().is_some_and(|g| g.has(Gate::ApproveBefore)) { max.min(2) } else { max }
}

fn action(kind: ActionKind, label: &str) -> Action {
    Action { kind, label: label.into(), hirfa: None, route: None, command: None, cmd: None }
}

fn change_plan(code: &str, instruction: String) -> Action {
    Action {
        cmd: Some(json!({ "cmd": "propose_plan_edit", "instruction": instruction, "nodes": [code] })),
        command: Some(format!("nasaq plan propose \"{instruction}\" --node {code}")),
        ..action(ActionKind::ChangePlan, "Change the brick in the plan")
    }
}

/// Bricks too large or too vague for one agent session (mimar.md §3.3, 1·1·1).
fn size_problems(b: &Node) -> Vec<Unassignable> {
    let mut out = Vec::new();
    let (turns, review) = b.estimate.as_ref().map(|e| (e.ai_turns, e.review_min)).unwrap_or((0, 0));
    if turns > 100 || review > 60 {
        let reason = format!(
            "{} is too large for one session and one review ({turns} agent turns, {review} review minutes; at most 100 and 60)",
            b.id
        );
        out.push(Unassignable {
            brick: b.id.clone(),
            problem: Problem::TooLarge,
            reason,
            actions: vec![change_plan(&b.id, format!("Split brick {} into bricks that each fit 1·1·1", b.id))],
        });
    }
    let kind = b.kind.unwrap_or(BrickKind::Code);
    let mut missing = Vec::new();
    if b.deliverable.trim().is_empty() {
        missing.push("a deliverable");
    }
    if b.acceptance.is_empty() {
        missing.push("acceptance");
    }
    if matching::writes(kind) && b.touches.is_empty() {
        missing.push("a touch set");
    }
    if !missing.is_empty() {
        out.push(Unassignable {
            brick: b.id.clone(),
            problem: Problem::Vague,
            reason: format!("{} is too vague to assign: it has no {}", b.id, missing.join(", no ")),
            actions: vec![change_plan(&b.id, format!("Make brick {} concrete: {}", b.id, missing.join(", ")))],
        });
    }
    out
}

/// The model a pin stands for, or why it can't be used. `human` is `Ok(None)`.
pub fn pin_target(pool: &Pool, pin: &str, local_only: bool) -> Result<Option<(Option<String>, String)>, String> {
    if pin == "human" {
        return Ok(None);
    }
    let (route, id) = match pin.strip_prefix("route:") {
        Some(r) => (Some(r.to_string()), route::route_model(pool, r)?.id.clone()),
        None => {
            if !pin.contains(':') {
                return Err(format!("`{pin}`: pin route:<name>, provider:model or human"));
            }
            let m = pool
                .get(pin)
                .ok_or_else(|| format!("{pin} isn't in the pool (reachable with your keys and allowed by [pool])"))?;
            let route = pool.routes.iter().find(|(_, v)| **v == m.id).map(|(k, _)| k.clone());
            (route, m.id.clone())
        }
    };
    let m = pool.get(&id).ok_or_else(|| format!("{id} isn't in the pool"))?;
    if local_only && !m.local {
        return Err(format!("{id} isn't local and the project is local-only"));
    }
    Ok(Some((route, id)))
}

/// A fresh assignment of `b`, its problems, and setup warnings.
fn assign_brick(
    inp: &Inputs<'_>,
    b: &Node,
    dependents: usize,
    pin: Option<&str>,
    adjust: Option<&Adjusted>,
) -> (Assignment, Vec<Unassignable>, Vec<String>) {
    let (pool, settings) = (inp.pool, inp.settings);
    let mut diff = difficulty::score(b, dependents);
    if let Some(a) = adjust {
        let by = a.by.clamp(-2, 2);
        diff.score = (i16::from(diff.base) + i16::from(by)).clamp(1, 10) as u8;
        diff.adjusted = Some(Adjusted { by, ..a.clone() });
    }
    let m = matching::matched(b, inp.catalog);
    let mut problems = m.unassignable.clone();
    let rules = Rules { floor: floor(b.risk), vision: m.needs.contains("vision"), local_only: settings.local_only };
    let mut tier = difficulty::tier(diff.score);
    let mut warnings = Vec::new();
    let mut reasons = vec![format!("difficulty {}: {}", diff.score, TIERS[tier])];
    // Past results (pipeline.md §9.4): bricks like ones that failed on this route start one up.
    if let Some(r) = crate::history::raise(b, tier.max(rules.floor), &inp.facts.history) {
        tier = r.tier;
        reasons.push(r.reason);
    }
    let mut human = false;
    let mut chosen: Option<(Option<String>, Option<String>)> = None;
    if let Some(p) = pin {
        match pin_target(pool, p, settings.local_only) {
            Ok(None) => {
                human = true;
                reasons = vec!["pinned to a person by hand".into()];
                chosen = Some((None, None));
            }
            Ok(Some((r, id))) => {
                reasons.push(format!("pinned by hand: {p}"));
                let pm = pool.get(&id);
                if rules.vision && pm.is_some_and(|m| !m.has("vision")) {
                    reasons.push(format!("warning: the pin keeps {id}, which can't read images"));
                }
                let t = r.as_deref().and_then(route::tier_of);
                if t.is_some_and(|t| t < rules.floor) {
                    reasons.push(format!(
                        "warning: the pin is below route:{} for {} risk",
                        TIERS[rules.floor],
                        b.risk.map(|r| r.name()).unwrap_or("")
                    ));
                }
                chosen = Some((r.or_else(|| Some(TIERS[tier].to_string())), Some(id)));
            }
            Err(why) => reasons.push(format!("pin {p} not used: {why}")),
        }
    }
    let (route_name, resolved) = match chosen {
        Some(c) => c,
        None => {
            let p = route::pick(pool, tier, &rules);
            reasons.extend(p.reasons);
            warnings.extend(p.warnings);
            (p.route, p.resolved)
        }
    };
    let used_tier = route_name.as_deref().and_then(route::tier_of).unwrap_or(tier);
    if resolved.is_none() && !human {
        let mut actions = vec![Action {
            command: Some("nasaq provider add".into()),
            ..action(ActionKind::AddProvider, "Add a provider key for a model that can do it")
        }];
        if !pool.routes.contains_key(TIERS[used_tier]) {
            let r = TIERS[used_tier];
            actions.push(Action {
                route: Some(r.into()),
                command: Some(format!("nasaq route set {r} provider:model")),
                ..action(ActionKind::SetRoute, &format!("Set route:{r}"))
            });
        }
        if settings.local_only {
            actions.push(action(ActionKind::AllowCloud, "Let this project use cloud models (local_only = false)"));
        }
        if rules.vision {
            actions.push(change_plan(&b.id, format!("Brick {} needs no image reading", b.id)));
        }
        actions.push(Action {
            command: Some(format!("nasaq assign pin {} human", b.id)),
            cmd: Some(json!({ "cmd": "pin_assign_model", "brick": b.id, "binding": "human" })),
            ..action(ActionKind::MarkHuman, "Give this brick to a person")
        });
        let need = if rules.vision { " that can read images" } else { "" };
        let place = if settings.local_only { " on this computer" } else { "" };
        problems.push(Unassignable {
            brick: b.id.clone(),
            problem: Problem::Model,
            reason: format!("No model in the pool{place}{need} for {}", b.id),
            actions,
        });
    }
    let fallback = if human { Vec::new() } else { route::fallback(pool, used_tier, &rules, resolved.as_deref()) };
    let hard = diff.score >= 7 || b.risk.is_some_and(|r| r >= Risk::High);
    let (v_route, v_model, different) = route::verifier(pool, hard, settings.local_only, resolved.as_deref());
    if !different && !human && v_model.is_some() {
        reasons.push("the verifier runs on the same model: no route gives another (`nasaq route set …`)".into());
    }
    let estimate = budget::estimate(b, pool, resolved.as_deref(), v_model.as_deref(), human);
    problems.extend(size_problems(b));
    let kind = b.kind.unwrap_or(BrickKind::Code);
    let a = Assignment {
        difficulty: diff,
        agent: if human { "human".into() } else { matching::agent(b) },
        autonomy: autonomy(b),
        model: ModelChoice {
            route: if human { None } else { route_name },
            resolved,
            fallback,
            escalate: if human {
                Escalate { after_failures: route::ESCALATE_AFTER, to: "human".into() }
            } else {
                route::escalate(used_tier)
            },
            pin: pin.map(String::from),
            reasons,
        },
        estimate,
        needs: m.needs.iter().cloned().collect(),
        hiraf: m.hiraf.iter().cloned().collect(),
        tools: matching::tools(b, &m),
        mcp: m.mcp.iter().cloned().collect(),
        connections: m.connections.iter().cloned().collect(),
        worktree: matching::writes(kind) && !human,
        verifier: Verifier {
            agent: "hirfa:core-agents/reviewer@1".into(),
            route: v_route,
            resolved: v_model,
            different_model: different,
        },
        reasons: m.reasons.clone(),
        fingerprint: stale::fingerprint(b),
        stale: false,
    };
    (a, problems, warnings)
}

/// The coordinator for `scheduled` bricks in `waves` waves (pipeline.md §7.2, 3).
fn coordinator(pool: &Pool, scheduled: usize, waves: usize, local_only: bool) -> Coordinator {
    let rules = Rules { floor: 0, vision: false, local_only };
    let mk = |route: Option<&str>, resolved: Option<String>, reason: String| Coordinator {
        role: COORDINATOR.into(),
        route: route.map(String::from),
        resolved,
        reason,
    };
    if scheduled <= 1 {
        return mk(None, None, format!("{scheduled} brick to run: a single-agent run"));
    }
    let size = format!("{scheduled} bricks in {waves} waves");
    if scheduled <= 10 {
        return mk(Some("balanced"), route::pick(pool, 1, &rules).resolved, format!("XS–S plan: {size}"));
    }
    if scheduled <= 30 {
        return mk(Some("smart"), route::pick(pool, 2, &rules).resolved, format!("M plan: {size}"));
    }
    let smart = route::pick(pool, 2, &rules).resolved;
    let widest = pool
        .models
        .iter()
        .filter(|m| route::unfit(m, &rules).is_none())
        .max_by(|a, b| {
            a.context_tokens
                .unwrap_or(0)
                .cmp(&b.context_tokens.unwrap_or(0))
                .then_with(|| (Some(&a.id) == smart.as_ref()).cmp(&(Some(&b.id) == smart.as_ref())))
                .then_with(|| b.id.cmp(&a.id))
        })
        .map(|m| m.id.clone());
    mk(Some("smart"), widest.or(smart), format!("L–XL plan: {size}; the largest context window in the pool"))
}

/// Runs one pass.
pub fn run(job: &Job<'_>) -> Outcome {
    let inp = &job.inputs;
    let plan = inp.plan;
    let bricks = plan.bricks();
    let by_code: BTreeMap<&str, &Node> = bricks.iter().map(|b| (b.id.as_str(), *b)).collect();
    let deps = dependents(&bricks);
    let asas = asas_bricks(plan);
    let prev = job.previous;
    let (stale, removed) = stale::detect(plan, job.previous_plan, prev, inp.pool);

    // Pins: the previous ones, then this pass's changes.
    let mut pins: BTreeMap<String, String> = prev
        .map(|p| p.assignments.iter().filter_map(|(c, a)| a.model.pin.clone().map(|pin| (c.clone(), pin))).collect())
        .unwrap_or_default();
    for (c, p) in &job.pins {
        match p {
            Some(p) => pins.insert(c.clone(), p.clone()),
            None => pins.remove(c),
        };
    }

    let mut assignments = BTreeMap::new();
    let mut problems: Vec<Unassignable> = Vec::new();
    let mut warnings: BTreeSet<String> = BTreeSet::new();
    let mut fresh = Vec::new();
    let mut order: Vec<&Node> = bricks.clone();
    order.sort_by_key(|b| code_key(&b.id));
    for b in order {
        let kept = prev.and_then(|p| p.assignments.get(&b.id));
        let pin_changed = job.pins.contains_key(&b.id);
        let redo = stale.contains_key(&b.id) || job.force.contains(&b.id) || pin_changed;
        let keep = match (kept, b.status) {
            (Some(_), s) if s.frozen() => true,
            (None, Status::Done) => continue,
            (Some(_), _) => !redo,
            (None, _) => false,
        };
        if keep {
            if let Some(a) = kept {
                assignments.insert(b.id.clone(), a.clone());
            }
            continue;
        }
        let (a, p, w) = assign_brick(
            inp,
            b,
            deps.get(&b.id).copied().unwrap_or(0),
            pins.get(&b.id).map(String::as_str),
            job.adjust.get(&b.id),
        );
        assignments.insert(b.id.clone(), a);
        problems.extend(p);
        warnings.extend(w);
        fresh.push(b.id.clone());
    }

    // Deferred bricks and the waves.
    let mut deferred: Vec<String> = job.defer.clone().or_else(|| prev.map(|p| p.deferred.clone())).unwrap_or_default();
    deferred.retain(|c| by_code.get(c.as_str()).is_some_and(|b| b.status != Status::Done));
    deferred.sort_by_key(|c| code_key(c));
    deferred.dedup();
    let skip: BTreeSet<&str> = deferred.iter().map(String::as_str).collect();
    let to_run: Vec<&Node> =
        bricks.iter().copied().filter(|b| b.status != Status::Done && !skip.contains(b.id.as_str())).collect();
    let running: BTreeSet<&str> = to_run.iter().map(|b| b.id.as_str()).collect();
    let items: Vec<Item> = to_run
        .iter()
        .map(|b| Item {
            code: b.id.clone(),
            asas: asas.contains(&b.id),
            depends_on: b.depends_on.iter().filter(|d| running.contains(d.as_str())).cloned().collect(),
            touches: b.touches.clone(),
            review_min: b.estimate.as_ref().map(|e| e.review_min).unwrap_or(0),
        })
        .collect();
    let caps = Caps { max_parallel: inp.settings.max_parallel_agents, review_min: inp.settings.review_min_per_wave };
    let sched = waves::compute(&items, caps);
    for c in &sched.cyclic {
        problems.push(Unassignable {
            brick: c.clone(),
            problem: Problem::Cycle,
            reason: format!("{c} is in a dependency cycle"),
            actions: vec![change_plan(c, format!("Break the dependency cycle through brick {c}"))],
        });
    }
    warnings.extend(sched.warnings.iter().cloned());
    let scheduled: Vec<String> = sched.waves.iter().flat_map(|w| w.bricks.clone()).collect();

    // Budget.
    let (cap, cap_source) = match (job.cap, prev.filter(|p| p.budget.cap_source == CapSource::Option)) {
        (Some(c), _) => (Some(c), CapSource::Option),
        (None, Some(p)) => (p.budget.ai_cost_usd_cap, CapSource::Option),
        _ => (inp.settings.cap, inp.settings.cap_source),
    };
    let mut budget = totals(&assignments, &scheduled, inp, cap, cap_source);
    let capacity = plan.cycles.first().map(|c| c.review_capacity_min).filter(|c| *c > 0);
    budget.review_capacity_min = capacity;
    if let Some(c) = capacity
        && budget.review_min > c
    {
        warnings.insert(format!("the bricks need {} review minutes; the cycle has {c}", budget.review_min));
    }
    if budget.over {
        budget.options = options(inp, &assignments, &scheduled, &budget);
    }

    let requirements = requirements(inp, &assignments, &scheduled);
    problems.sort_by(|a, b| code_key(&a.brick).cmp(&code_key(&b.brick)).then(a.problem.name().cmp(b.problem.name())));
    problems.dedup();
    let back: Vec<&Unassignable> = problems.iter().filter(|u| u.problem.sends_back()).collect();
    let send_back = (!back.is_empty()).then(|| SendBack {
        to: "plan".into(),
        reason: back.iter().map(|u| u.reason.clone()).collect::<Vec<_>>().join("; "),
    });
    let state = if send_back.is_some() {
        State::SentBack
    } else if problems.is_empty() {
        State::Ready
    } else {
        State::NeedsInput
    };
    let plus = MimarPlus {
        mimar_plus: MIMAR_PLUS_SCHEMA,
        meta: Meta {
            rev: 0,
            parent_rev: None,
            plan_rev: plan.meta.rev,
            request: plan.meta.request.clone(),
            state,
            cause: Cause::default(),
            assigner: AssignerInfo { role: ROLE.into(), ..AssignerInfo::default() },
            created_unix: 0,
        },
        coordinator: coordinator(inp.pool, scheduled.len(), sched.waves.len(), inp.settings.local_only),
        budget,
        waves: sched.waves,
        added_dependencies: sched.added,
        deferred,
        assignments,
        requirements,
        unassignable: problems,
        send_back,
        warnings: warnings.into_iter().collect(),
    };
    Outcome { plus, fresh, stale, removed }
}

/// The budget of the `scheduled` bricks.
fn totals(
    assignments: &BTreeMap<String, Assignment>,
    scheduled: &[String],
    inp: &Inputs<'_>,
    cap: Option<f64>,
    cap_source: CapSource,
) -> Budget {
    let mut estimated = 0.0;
    let mut unpriced = Vec::new();
    let mut over_brick = Vec::new();
    let mut review = 0;
    for c in scheduled {
        if let Some(b) = inp.plan.find(c) {
            review += b.estimate.as_ref().map(|e| e.review_min).unwrap_or(0);
        }
        let Some(a) = assignments.get(c) else { continue };
        match a.estimate.ai_cost_usd {
            Some(x) => {
                estimated += x;
                if inp.settings.per_brick_cap_usd.is_some_and(|cap| x > cap) {
                    over_brick.push(c.clone());
                }
            }
            None => unpriced.push(c.clone()),
        }
    }
    let estimated = usd(estimated);
    Budget {
        ai_cost_usd_cap: cap,
        cap_source,
        estimated_usd: estimated,
        complete: unpriced.is_empty(),
        unpriced,
        per_brick_cap_usd: inp.settings.per_brick_cap_usd,
        over_brick_cap: over_brick,
        max_parallel_agents: inp.settings.max_parallel_agents,
        review_min: review,
        review_capacity_min: None,
        over: cap.is_some_and(|c| estimated > c),
        options: Vec::new(),
    }
}

fn priority_rank(p: Option<Priority>) -> Option<u8> {
    match p {
        Some(Priority::Wont) => Some(0),
        Some(Priority::Could) => Some(1),
        Some(Priority::Should) => Some(2),
        _ => None,
    }
}

/// The ways back under the cap (pipeline.md §7.2, 8).
fn options(
    inp: &Inputs<'_>,
    assignments: &BTreeMap<String, Assignment>,
    scheduled: &[String],
    budget: &Budget,
) -> Vec<BudgetOption> {
    let Some(cap) = budget.ai_cost_usd_cap else { return Vec::new() };
    let total = budget.estimated_usd;
    let mut out = Vec::new();
    let cost = |c: &str| assignments.get(c).and_then(|a| a.estimate.ai_cost_usd).unwrap_or(0.0);

    // 1. Cheaper routes for the easiest bricks.
    let mut easy: Vec<(&String, &Assignment, &Node)> = scheduled
        .iter()
        .filter_map(|c| Some((c, assignments.get(c)?, inp.plan.find(c)?)))
        .filter(|(_, a, b)| a.model.pin.is_none() && a.agent != "human" && b.status != Status::Done)
        .collect();
    easy.sort_by(|x, y| {
        x.1.difficulty.score.cmp(&y.1.difficulty.score).then_with(|| code_key(x.0).cmp(&code_key(y.0)))
    });
    let mut left = total;
    let mut changes = Vec::new();
    for (c, a, b) in easy {
        if left <= cap {
            break;
        }
        let Some(t) = a.model.route.as_deref().and_then(route::tier_of) else { continue };
        if t == 0 || t - 1 < floor(b.risk) {
            continue;
        }
        let rules = Rules {
            floor: floor(b.risk),
            vision: a.needs.iter().any(|n| n == "vision"),
            local_only: inp.settings.local_only,
        };
        let Ok(m) = route::route_model(inp.pool, TIERS[t - 1]) else { continue };
        if route::unfit(m, &rules).is_some() || Some(&m.id) == a.model.resolved.as_ref() {
            continue;
        }
        let hard = a.difficulty.score >= 7 || b.risk.is_some_and(|r| r >= Risk::High);
        let (_, v, _) = route::verifier(inp.pool, hard, inp.settings.local_only, Some(&m.id));
        let e = budget::estimate(b, inp.pool, Some(&m.id), v.as_deref(), false);
        let (Some(new), Some(old)) = (e.ai_cost_usd, a.estimate.ai_cost_usd) else { continue };
        if new >= old {
            continue;
        }
        let saves = usd(old - new);
        left = usd(left - saves);
        changes.push(RouteChange {
            brick: c.clone(),
            from: RouteModel { route: a.model.route.clone(), model: a.model.resolved.clone() },
            to: RouteModel { route: Some(TIERS[t - 1].into()), model: Some(m.id.clone()) },
            saves_usd: saves,
        });
    }
    if !changes.is_empty() {
        out.push(BudgetOption {
            id: String::new(),
            kind: OptionKind::CheaperRoutes,
            summary: format!(
                "Move {} low-difficulty brick{} one route down",
                changes.len(),
                if changes.len() == 1 { "" } else { "s" }
            ),
            estimated_usd: left,
            saves_usd: usd(total - left),
            within_cap: left <= cap,
            cap_usd: None,
            defer: Vec::new(),
            changes,
        });
    }

    // 2. Fewer bricks this cycle, lowest priority and dearest first, with what depends on them.
    let asas = asas_bricks(inp.plan);
    let run: BTreeSet<&str> = scheduled.iter().map(String::as_str).collect();
    let mut cands: Vec<(u8, &String)> = scheduled
        .iter()
        .filter(|c| !asas.contains(*c))
        .filter_map(|c| priority_rank(priority(inp.plan, c)).map(|r| (r, c)))
        .collect();
    cands.sort_by(|x, y| {
        x.0.cmp(&y.0)
            .then_with(|| cost(y.1).partial_cmp(&cost(x.1)).unwrap_or(std::cmp::Ordering::Equal))
            .then_with(|| code_key(x.1).cmp(&code_key(y.1)))
    });
    let mut defer: BTreeSet<String> = BTreeSet::new();
    let mut left = total;
    for (_, c) in cands {
        if left <= cap {
            break;
        }
        if defer.contains(c) {
            continue;
        }
        // Everything that waits for it goes too; never a must-have.
        let mut closure: BTreeSet<String> = BTreeSet::from([c.clone()]);
        loop {
            let more: Vec<String> = inp
                .plan
                .bricks()
                .into_iter()
                .filter(|b| run.contains(b.id.as_str()) && !closure.contains(&b.id))
                .filter(|b| b.depends_on.iter().any(|d| closure.contains(d)))
                .map(|b| b.id.clone())
                .collect();
            if more.is_empty() {
                break;
            }
            closure.extend(more);
        }
        if closure.iter().any(|x| asas.contains(x) || priority_rank(priority(inp.plan, x)).is_none()) {
            continue;
        }
        let new: Vec<String> = closure.into_iter().filter(|x| !defer.contains(x)).collect();
        left = usd(left - new.iter().map(|x| cost(x)).sum::<f64>());
        defer.extend(new);
    }
    if !defer.is_empty() {
        let mut list: Vec<String> = defer.into_iter().collect();
        list.sort_by_key(|c| code_key(c));
        out.push(BudgetOption {
            id: String::new(),
            kind: OptionKind::FewerBricks,
            summary: format!(
                "Leave {} lower-priority brick{} for the next cycle",
                list.len(),
                if list.len() == 1 { "" } else { "s" }
            ),
            estimated_usd: left.max(0.0),
            saves_usd: usd(total - left.max(0.0)),
            within_cap: left <= cap,
            cap_usd: None,
            defer: list,
            changes: Vec::new(),
        });
    }

    // 3. Raise the cap to the next whole dollar.
    let new_cap = total.ceil().max(cap);
    out.push(BudgetOption {
        id: String::new(),
        kind: OptionKind::RaiseCap,
        summary: format!("Raise the cap to ${new_cap:.0}"),
        estimated_usd: total,
        saves_usd: 0.0,
        within_cap: true,
        cap_usd: Some(new_cap),
        defer: Vec::new(),
        changes: Vec::new(),
    });
    for (i, o) in out.iter_mut().enumerate() {
        o.id = format!("O{}", i + 1);
    }
    out
}

/// What Stage 3 must set up for the bricks that will run.
fn requirements(inp: &Inputs<'_>, assignments: &BTreeMap<String, Assignment>, scheduled: &[String]) -> Requirements {
    let mut r = Requirements {
        isolation: inp.settings.isolation,
        isolation_reason: "the project's setting".into(),
        runtimes: inp.facts.runtimes.clone(),
        ..Requirements::default()
    };
    let mut tools: BTreeSet<String> = BTreeSet::from(["git".to_string()]);
    tools.extend(inp.facts.tools.iter().cloned());
    let (mut hiraf, mut mcp, mut conns, mut services) =
        (BTreeSet::new(), BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    let ext_runtime = |path: &str| -> Option<&'static str> {
        let p = path.to_lowercase();
        let ext = p.rsplit('.').next().unwrap_or("");
        Some(match ext {
            "rs" => "rust",
            "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" => "node",
            "py" => "python",
            "dart" => "flutter",
            "go" => "go",
            _ => return None,
        })
    };
    let mut wanted: BTreeSet<String> = BTreeSet::new();
    for c in scheduled {
        let (Some(a), Some(b)) = (assignments.get(c), inp.plan.find(c)) else { continue };
        hiraf.extend(a.hiraf.iter().cloned());
        mcp.extend(a.mcp.iter().cloned());
        conns.extend(a.connections.iter().cloned());
        let m = matching::matched(b, inp.catalog);
        services.extend(m.services);
        wanted.extend(m.runtimes);
        wanted.extend(b.touches.iter().filter_map(|t| ext_runtime(t)).map(String::from));
        for h in &a.hiraf {
            let id = h.split('@').next().unwrap_or(h);
            if let Some(info) = inp.catalog.hirfa(id) {
                tools.extend(info.tools.iter().cloned());
                for (k, v) in &info.runtimes {
                    r.runtimes.entry(k.clone()).or_insert_with(|| v.clone());
                }
            }
        }
    }
    for w in wanted {
        let default = if w == "node" {
            "lts"
        } else if w == "python" {
            "3"
        } else {
            "stable"
        };
        r.runtimes.entry(w).or_insert_with(|| default.to_string());
    }
    r.system_tools = tools.into_iter().collect();
    r.hiraf = hiraf.into_iter().collect();
    r.mcp_servers = mcp.into_iter().collect();
    r.to_connect = conns.iter().filter(|c| !inp.catalog.connected.contains(*c)).cloned().collect();
    r.connections = conns.into_iter().collect();
    r.services = services.into_iter().collect();
    r
}

#[cfg(test)]
#[path = "assign_tests.rs"]
mod tests;
