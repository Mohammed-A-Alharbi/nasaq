//! The assigner's pass: the M5 exit criteria (one changed brick re-assigns only that brick; an
//! over-budget plan offers cheaper options) and the rules around them.

use std::collections::BTreeSet;

use nasaq_mimar::*;

use super::Outcome;
use super::*;
use crate::inputs::{CapabilityInfo, Catalog, ConnectionInfo, Facts, HirfaInfo, MethodInfo, Settings};
use crate::testkit::{brick, plan, pool};

struct World {
    plan: Plan,
    pool: Pool,
    catalog: Catalog,
    settings: Settings,
    facts: Facts,
}

impl World {
    fn new() -> Self {
        Self {
            plan: plan(),
            pool: pool(),
            catalog: Catalog::default(),
            settings: Settings::default(),
            facts: Facts::default(),
        }
    }

    fn inputs(&self) -> Inputs<'_> {
        Inputs {
            plan: &self.plan,
            pool: &self.pool,
            catalog: &self.catalog,
            settings: &self.settings,
            facts: &self.facts,
        }
    }

    fn run(&self) -> Outcome {
        run(&Job::new(self.inputs(), None, None))
    }

    fn after(&self, prev: &MimarPlus, old: &Plan) -> Outcome {
        run(&Job::new(self.inputs(), Some(prev), Some(old)))
    }
}

fn yaml(a: &Assignment) -> String {
    serde_yaml::to_string(a).unwrap()
}

fn brick_mut<'a>(p: &'a mut Plan, code: &str) -> &'a mut Node {
    p.find_mut(code).unwrap()
}

#[test]
fn changing_one_brick_reassigns_only_that_brick_byte_for_byte() {
    let mut w = World::new();
    let first = w.run().plus;
    assert_eq!(first.assignments.len(), 5);
    let old = w.plan.clone();
    {
        let b = brick_mut(&mut w.plan, "1.1.1.2");
        b.risk = Some(Risk::High);
        b.touches.push("src/b_test.rs".into());
    }
    w.plan.meta.rev = 2;
    let second = w.after(&first, &old);
    assert_eq!(second.fresh, ["1.1.1.2"]);
    assert_eq!(second.stale["1.1.1.2"], ["changed: touches, risk"]);
    for (code, a) in &first.plus_assignments() {
        let b = &second.plus.assignments[*code];
        if *code == "1.1.1.2" {
            assert_ne!(yaml(a), yaml(b));
        } else {
            assert_eq!(yaml(a), yaml(b), "{code} kept byte for byte");
        }
    }
    assert_eq!(second.plus.meta.plan_rev, 2);
    // Nothing changed: nothing is assigned again, and the result is the same.
    let third = w.after(&second.plus, &w.plan);
    assert!(third.fresh.is_empty());
    assert_eq!(third.plus, second.plus);
}

trait Assignments {
    fn plus_assignments(&self) -> Vec<(&String, &Assignment)>;
}

impl Assignments for MimarPlus {
    fn plus_assignments(&self) -> Vec<(&String, &Assignment)> {
        self.assignments.iter().collect()
    }
}

#[test]
fn done_bricks_are_never_reassigned() {
    let mut w = World::new();
    let first = w.run().plus;
    let old = w.plan.clone();
    {
        let b = brick_mut(&mut w.plan, "1.1.1.1");
        b.status = Status::Done;
    }
    // Its model leaves the pool: a live brick would be stale; a done one keeps its record.
    let gone = first.assignments["1.1.1.1"].model.resolved.clone().unwrap();
    w.pool.models.retain(|m| m.id != gone);
    for v in w.pool.routes.values_mut() {
        if *v == gone {
            *v = "anthropic:claude-opus-5-5".into();
        }
    }
    let second = w.after(&first, &old);
    assert!(!second.fresh.contains(&"1.1.1.1".to_string()));
    assert_eq!(yaml(&first.assignments["1.1.1.1"]), yaml(&second.plus.assignments["1.1.1.1"]));
    assert!(second.plus.wave_of("1.1.1.1").is_none(), "done bricks run in no wave");
    // A done brick that never had an assignment gets none.
    let mut fresh = World::new();
    brick_mut(&mut fresh.plan, "1.2.1.1").status = Status::Done;
    assert!(!fresh.run().plus.assignments.contains_key("1.2.1.1"));
}

#[test]
fn waves_put_asas_first_and_split_overlapping_touch_sets() {
    let w = World::new();
    let p = w.run().plus;
    let ids: Vec<(&str, Vec<&str>)> =
        p.waves.iter().map(|w| (w.id.as_str(), w.bricks.iter().map(String::as_str).collect())).collect();
    assert_eq!(ids, [("W0", vec!["0.1.1.1"]), ("W1", vec!["1.1.1.1", "1.2.1.1"]), ("W2", vec!["1.1.1.2", "1.1.1.3"])]);
    assert_eq!(p.added_dependencies.len(), 1);
    assert_eq!(
        (p.added_dependencies[0].brick.as_str(), p.added_dependencies[0].after.as_str()),
        ("1.1.1.3", "1.1.1.1")
    );
    assert_eq!(p.waves[0].kind, WaveKind::Foundation);
}

#[test]
fn routes_follow_difficulty_and_the_hard_rules() {
    let mut w = World::new();
    brick_mut(&mut w.plan, "1.1.1.1").risk = Some(Risk::Critical);
    let doc = brick_mut(&mut w.plan, "1.2.1.1");
    doc.context.as_mut().unwrap().files.push("design/mock.png".into());
    let p = w.run().plus;
    let a = &p.assignments["1.2.1.1"];
    assert_eq!((a.difficulty.score, a.model.route.as_deref()), (1, Some("fast")));
    assert_eq!(a.needs, ["vision"]);
    assert!(a.tools.contains(&"image_view".to_string()));
    let crit = &p.assignments["1.1.1.1"];
    assert!(crit.model.route.as_deref() != Some("fast"));
    assert_eq!(crit.autonomy, 1);
    assert_eq!(crit.model.escalate.to, if crit.model.route.as_deref() == Some("smart") { "human" } else { "smart" });
    assert!(crit.verifier.different_model);
    assert_ne!(crit.verifier.resolved, crit.model.resolved);
    // A low-risk easy brick gets the fast route; at high risk it is lifted to balanced.
    let mut w2 = World::new();
    brick_mut(&mut w2.plan, "1.2.1.1").risk = Some(Risk::High);
    let lifted = &w2.run().plus.assignments["1.2.1.1"];
    assert_eq!(lifted.model.route.as_deref(), Some("balanced"));
    assert!(lifted.model.reasons.iter().any(|r| r.contains("balanced at least")), "{:?}", lifted.model.reasons);
}

#[test]
fn a_local_only_project_uses_local_models_or_says_it_cant() {
    let mut w = World::new();
    w.settings.local_only = true;
    let p = w.run().plus;
    for a in p.assignments.values() {
        assert_eq!(a.model.resolved.as_deref(), Some("ollama:qwen3:8b"));
    }
    assert!(!p.budget.complete, "the local model has no price, so the estimate isn't complete");
    assert_eq!(p.meta.state, State::Ready);
    // Images to read and no local model that can: unassignable, with what to do.
    brick_mut(&mut w.plan, "1.2.1.1").context.as_mut().unwrap().files.push("shot.png".into());
    let p = w.run().plus;
    assert_eq!(p.meta.state, State::NeedsInput);
    let u = p.unassignable.iter().find(|u| u.brick == "1.2.1.1").unwrap();
    assert_eq!(u.problem, Problem::Model);
    let kinds: Vec<ActionKind> = u.actions.iter().map(|a| a.kind).collect();
    assert!(kinds.contains(&ActionKind::AllowCloud) && kinds.contains(&ActionKind::MarkHuman), "{kinds:?}");
}

#[test]
fn pins_are_kept_on_later_runs_and_warn_when_they_break_a_rule() {
    let mut w = World::new();
    brick_mut(&mut w.plan, "1.1.1.1").risk = Some(Risk::High);
    let first = w.run().plus;
    let mut job = Job::new(w.inputs(), Some(&first), Some(&w.plan));
    job.pins.insert("1.1.1.1".into(), Some("route:fast".into()));
    let pinned = run(&job);
    assert_eq!(pinned.fresh, ["1.1.1.1"]);
    let a = &pinned.plus.assignments["1.1.1.1"];
    assert_eq!((a.model.route.as_deref(), a.model.pin.as_deref()), (Some("fast"), Some("route:fast")));
    assert!(
        a.model.reasons.iter().any(|r| r.contains("warning: the pin is below route:balanced")),
        "{:?}",
        a.model.reasons
    );
    // A later change to the brick keeps the pin.
    let old = w.plan.clone();
    brick_mut(&mut w.plan, "1.1.1.1").title = "Renamed".into();
    let again = w.after(&pinned.plus, &old);
    assert_eq!(again.plus.assignments["1.1.1.1"].model.pin.as_deref(), Some("route:fast"));
    // A person.
    let mut job = Job::new(w.inputs(), Some(&again.plus), Some(&w.plan));
    job.pins.insert("1.2.1.1".into(), Some("human".into()));
    let h = &run(&job).plus.assignments["1.2.1.1"];
    assert_eq!((h.agent.as_str(), h.model.resolved.as_deref(), h.worktree), ("human", None, false));
    // Pins outside the pool or the cloud in a local-only project are refused.
    assert!(pin_target(&w.pool, "openai:gpt-5", false).is_err());
    assert!(pin_target(&w.pool, "anthropic:claude-opus-5-5", true).is_err());
    assert!(pin_target(&w.pool, "ollama:qwen3:8b", true).is_ok());
}

#[test]
fn an_over_budget_plan_offers_cheaper_options_with_lower_estimates() {
    let mut w = World::new();
    for code in ["1.1.1.1", "1.1.1.2", "1.1.1.3", "1.2.1.1"] {
        brick_mut(&mut w.plan, code).estimate.as_mut().unwrap().ai_turns = 60;
    }
    let free = w.run().plus;
    assert!(!free.budget.over && free.budget.options.is_empty(), "no cap, never over");
    let total = free.budget.estimated_usd;
    w.settings.cap = Some(total * 0.6);
    w.settings.cap_source = CapSource::Project;
    let p = w.run().plus;
    assert!(p.budget.over);
    let kinds: Vec<OptionKind> = p.budget.options.iter().map(|o| o.kind).collect();
    assert_eq!(kinds, [OptionKind::CheaperRoutes, OptionKind::FewerBricks, OptionKind::RaiseCap]);
    for o in &p.budget.options[..2] {
        assert!(o.estimated_usd < total, "{o:?}");
        assert!((o.saves_usd - (total - o.estimated_usd)).abs() < 0.001);
    }
    let fewer = &p.budget.options[1];
    assert_eq!(fewer.defer, ["1.2.1.1"], "only the could-have brick; never a must-have");
    let raise = &p.budget.options[2];
    assert!(raise.cap_usd.unwrap() >= total && raise.within_cap);
    let cheap = &p.budget.options[0];
    assert!(cheap.changes.iter().all(|c| c.saves_usd > 0.0));

    // Choosing the cheaper routes: pins at the lower routes, and the estimate drops to the option's.
    let mut job = Job::new(w.inputs(), Some(&p), Some(&w.plan));
    for c in &cheap.changes {
        job.pins.insert(c.brick.clone(), Some(format!("route:{}", c.to.route.clone().unwrap())));
    }
    let applied = run(&job).plus;
    assert!(
        (applied.budget.estimated_usd - cheap.estimated_usd).abs() < 0.001,
        "{} vs {}",
        applied.budget.estimated_usd,
        cheap.estimated_usd
    );
    // Deferring takes the brick out of the waves and the estimate.
    let mut job = Job::new(w.inputs(), Some(&p), Some(&w.plan));
    job.defer = Some(fewer.defer.clone());
    let d = run(&job).plus;
    assert!(d.wave_of("1.2.1.1").is_none());
    assert!((d.budget.estimated_usd - fewer.estimated_usd).abs() < 0.001);
    // Raising the cap is kept in this MIMAR+ and carried to the next pass.
    let mut job = Job::new(w.inputs(), Some(&p), Some(&w.plan));
    job.cap = raise.cap_usd;
    let r = run(&job).plus;
    assert_eq!((r.budget.cap_source, r.budget.over), (CapSource::Option, false));
    assert_eq!(w.after(&r, &w.plan).plus.budget.ai_cost_usd_cap, raise.cap_usd);
}

#[test]
fn unpriced_models_are_flagged_never_free() {
    let mut w = World::new();
    w.pool.models.iter_mut().find(|m| m.id.ends_with("haiku-5-5")).unwrap().price = None;
    let p = w.run().plus;
    assert!(!p.budget.complete);
    assert!(p.budget.unpriced.contains(&"1.2.1.1".to_string()));
    assert_eq!(p.assignments["1.2.1.1"].estimate.ai_cost_usd, None);
}

#[test]
fn hiraf_connections_and_requirements() {
    let mut w = World::new();
    w.catalog = Catalog {
        hiraf: vec![HirfaInfo {
            id: "web".into(),
            version: "0.2.0".into(),
            capabilities: vec![CapabilityInfo {
                id: "web.search".into(),
                tool: "web_search".into(),
                methods: vec![MethodInfo { kind: "mcp".into(), connection: Some("tavily".into()) }],
                ..Default::default()
            }],
            connections: vec![ConnectionInfo { id: "tavily".into(), mcp: true }],
            runtimes: [("python".to_string(), ">=3.10".to_string())].into(),
            tools: vec!["uv".into()],
            ..Default::default()
        }],
        connected: BTreeSet::new(),
    };
    w.facts.runtimes.insert("rust".into(), "1.92".into());
    w.facts.tools.insert("cargo".into());
    brick_mut(&mut w.plan, "1.1.1.2").hints =
        Some(Hints { needs: vec!["web.search".into(), "postgres".into()], suggested_role: None });
    brick_mut(&mut w.plan, "1.2.1.1").touches = vec!["web/app.ts".into()];
    let p = w.run().plus;
    let a = &p.assignments["1.1.1.2"];
    assert_eq!(
        (a.hiraf.clone(), a.mcp.clone(), a.connections.clone()),
        (vec!["web@0.2.0".to_string()], vec!["tavily".to_string()], vec!["tavily".to_string()])
    );
    let r = &p.requirements;
    assert_eq!(r.to_connect, ["tavily"], "not connected yet: Stage 3 asks");
    assert_eq!(p.meta.state, State::Ready, "a missing connection isn't unassignable");
    assert_eq!(r.runtimes["rust"], "1.92");
    assert_eq!(r.runtimes["node"], "lts");
    assert_eq!(r.runtimes["python"], ">=3.10");
    assert_eq!(r.services, ["postgres"]);
    assert_eq!(r.system_tools, ["cargo", "git", "uv"]);
    assert_eq!(r.isolation, Isolation::Host);
    // Connected: nothing left to connect.
    w.catalog.connected.insert("tavily".into());
    assert!(w.run().plus.requirements.to_connect.is_empty());
}

#[test]
fn too_large_or_vague_bricks_send_the_plan_back() {
    let mut w = World::new();
    brick_mut(&mut w.plan, "1.1.1.2").estimate.as_mut().unwrap().review_min = 90;
    brick_mut(&mut w.plan, "1.1.1.3").deliverable.clear();
    let p = w.run().plus;
    assert_eq!(p.meta.state, State::SentBack);
    let sb = p.send_back.as_ref().unwrap();
    assert_eq!(sb.to, "plan");
    assert!(sb.reason.contains("1.1.1.2 is too large") && sb.reason.contains("1.1.1.3 is too vague"), "{}", sb.reason);
    let problems: Vec<Problem> = p.unassignable.iter().map(|u| u.problem).collect();
    assert_eq!(problems, [Problem::TooLarge, Problem::Vague]);
}

#[test]
fn the_coordinator_follows_the_plan_size() {
    let mut w = World::new();
    assert_eq!(w.run().plus.coordinator.route.as_deref(), Some("balanced"));
    let story = w.plan.find_mut("1.1.1").unwrap();
    for i in 4..=15 {
        story.children.push(brick(&format!("1.1.1.{i}"), &[&format!("src/m{i}.rs")]));
    }
    let c = w.run().plus.coordinator;
    assert_eq!((c.route.as_deref(), c.resolved.as_deref()), (Some("smart"), Some("anthropic:claude-opus-5-5")));
    let story = w.plan.find_mut("1.1.1").unwrap();
    for i in 16..=40 {
        story.children.push(brick(&format!("1.1.1.{i}"), &[&format!("src/m{i}.rs")]));
    }
    let c = w.run().plus.coordinator;
    assert!(c.reason.starts_with("L–XL"), "{}", c.reason);
    let mut one = World::new();
    one.plan.tree.truncate(1);
    assert_eq!(one.run().plus.coordinator.route, None, "one brick: a single-agent run");
}

#[test]
fn review_adjustments_stay_inside_the_hard_rules() {
    let mut w = World::new();
    brick_mut(&mut w.plan, "1.1.1.1").risk = Some(Risk::High);
    let first = w.run().plus;
    let mut job = Job::new(w.inputs(), None, None);
    job.adjust.insert("1.1.1.1".into(), Adjusted { by: -5, reason: "simple".into(), model: "m".into() });
    let p = run(&job).plus;
    let a = &p.assignments["1.1.1.1"];
    assert_eq!(i16::from(a.difficulty.score), i16::from(first.assignments["1.1.1.1"].difficulty.base) - 2, "at most 2");
    assert_eq!(a.difficulty.adjusted.as_ref().unwrap().by, -2);
    assert_ne!(a.model.route.as_deref(), Some("fast"), "high risk stays at balanced or above");
}

#[test]
fn a_superseded_dependency_makes_its_dependents_stale() {
    let mut w = World::new();
    let first = w.run().plus;
    let old = w.plan.clone();
    {
        let b = brick_mut(&mut w.plan, "1.1.1.1");
        b.status = Status::Superseded;
        b.superseded_reason = Some("not needed".into());
    }
    let second = w.after(&first, &old);
    assert_eq!(second.fresh, ["1.1.1.2"]);
    assert!(second.stale["1.1.1.2"][0].contains("dependency 1.1.1.1 superseded"));
    assert_eq!(second.removed, ["1.1.1.1"]);
    assert!(!second.plus.assignments.contains_key("1.1.1.1"));
}

#[test]
fn the_same_inputs_give_the_same_mimar_plus() {
    let w = World::new();
    assert_eq!(serde_yaml::to_string(&w.run().plus).unwrap(), serde_yaml::to_string(&w.run().plus).unwrap());
}

#[test]
fn bricks_like_ones_that_failed_on_their_route_start_one_route_up() {
    let mut w = World::new();
    let before = w.run().plus;
    let a = &before.assignments["1.1.1.2"];
    let route = a.model.route.clone().expect("a route");
    let tier = crate::route::tier_of(&route).expect("a tier");
    assert!(tier < 2, "the test needs a route below smart: {route}");
    let b = w.plan.find("1.1.1.2").unwrap().clone();
    w.facts.history.items.push(crate::history::PastResult {
        run: "RUN-0001".into(),
        brick: "1.9.1.1".into(),
        kind: crate::history::kind_name(b.kind),
        areas: crate::history::areas(&b.touches),
        start_route: Some(route.clone()),
        route: Some(route.clone()),
        failed_on: vec![route.clone()],
        first_pass: false,
        state: "blocked".into(),
        attempts: 3,
        ..Default::default()
    });
    let after = w.run().plus;
    let a = &after.assignments["1.1.1.2"];
    assert_eq!(a.model.route.as_deref(), Some(crate::model::TIERS[tier + 1]), "{:?}", a.model.reasons);
    assert!(
        a.model.reasons.iter().any(|r| r.starts_with("past results: 1 similar brick failed on")),
        "{:?}",
        a.model.reasons
    );
}
