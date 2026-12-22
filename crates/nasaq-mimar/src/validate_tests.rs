//! One passing and one failing case per validator rule. [`good`] breaks no rule at all, so each
//! test changes one thing and looks for exactly that rule.

use super::*;
use crate::modes;

fn brick(id: &str, title: &str) -> Node {
    let mut b = Node::new(id, NodeType::Brick, title);
    b.kind = Some(BrickKind::Code);
    b.deliverable = format!("{title}, merged with tests");
    let own = id.replace('.', "_");
    b.acceptance = vec![Acceptance { text: "It works".into(), check: Some(format!("cargo test b{own}")) }];
    b.touches = vec![format!("src/{own}.rs")];
    b.risk = Some(Risk::Medium);
    b.human_gate = Some(Gates(vec![Gate::Review]));
    b.estimate = Some(Estimate { ai_turns: 20, review_min: 15, human_hours: 0.0, confidence: Confidence::High });
    b
}

fn story(id: &str, bricks: Vec<Node>) -> Node {
    let mut s = Node::new(id, NodeType::Story, "Login rate limit");
    s.statement = "As a user I want my account protected from guessing".into();
    s.acceptance = vec![Acceptance { text: "Given 5 failures When I try again Then I get 429".into(), check: None }];
    s.children = bricks;
    s
}

fn feature(id: &str, stories: Vec<Node>) -> Node {
    let mut f = Node::new(id, NodeType::Feature, "Login protection");
    f.priority = Some(Priority::Must);
    f.value = "Accounts can't be brute-forced".into();
    f.children = stories;
    f
}

/// A small plan that breaks no rule: Asas with one brick, one pillar with two bricks.
pub(crate) fn good() -> Plan {
    let mut p = Plan::empty(1, "REQ-0001", "mujaz");
    p.project.title = "Shop auth".into();
    p.project.vision = "Safe sign-in".into();
    p.project.outcomes = vec![Outcome { id: "O1".into(), text: "No brute force".into(), metric: "0 incidents".into() }];
    p.project.sources = vec![SourceRef { id: "SRC1".into(), path: "spec.md".into(), gives: "limits".into() }];
    let mut asas_brick = brick("0.1.1.1", "Project rules in NASAQ.md");
    asas_brick.kind = Some(BrickKind::Doc);
    asas_brick.risk = Some(Risk::Low);
    asas_brick.touches = vec!["NASAQ.md".into()];
    let mut asas = Node::new("0", NodeType::Pillar, "Asas");
    asas.asas = true;
    asas.children = vec![feature("0.1", vec![story("0.1.1", vec![asas_brick])])];
    let mut b1 = brick("1.1.1.1", "Rate-limit middleware");
    b1.context = Some(Context { sources: vec!["SRC1".into()], ..Default::default() });
    let mut b2 = brick("1.1.1.2", "Rate-limit tests");
    b2.kind = Some(BrickKind::Test);
    b2.depends_on = vec!["1.1.1.1".into()];
    let mut pillar = Node::new("1", NodeType::Pillar, "Authentication");
    pillar.outcomes = vec!["O1".into()];
    pillar.children = vec![feature("1.1", vec![story("1.1.1", vec![b1, b2])])];
    p.tree = vec![asas, pillar];
    p.cycles = vec![Cycle {
        id: "C1".into(),
        goal: "Ship it".into(),
        review_capacity_min: 600,
        bricks: vec!["0.1.1.1".into(), "1.1.1.1".into(), "1.1.1.2".into()],
    }];
    p
}

fn run(p: &Plan) -> Report {
    let modes = modes::load_with(None).unwrap();
    validate(p, Check { mode: modes::find(&modes, &p.meta.mode), ..Default::default() })
}

fn rules(r: &Report) -> Vec<&str> {
    r.findings.iter().map(|f| f.rule.as_str()).collect()
}

fn only(r: &Report, rule: &str) {
    assert!(!r.findings.is_empty(), "expected {rule}, got nothing");
    assert!(r.findings.iter().all(|f| f.rule == rule), "expected only {rule}: {:#?}", r.findings);
}

#[test]
fn the_good_plan_breaks_no_rule() {
    let r = run(&good());
    assert_eq!(r, Report::default(), "{:#?}", r.findings);
    assert!(r.ok());
}

#[test]
fn e01_schema_version_required_fields_and_levels() {
    let mut p = good();
    p.mimar = 2;
    only(&run(&p), "E01");
    let mut p = good();
    p.project.vision.clear();
    only(&run(&p), "E01");
    let mut p = good();
    p.find_mut("1.1").unwrap().priority = None;
    let r = run(&p);
    only(&r, "E01");
    assert_eq!(r.findings[0].node.as_deref(), Some("1.1"));
    let mut p = good();
    p.find_mut("1.1.1.2").unwrap().risk = None;
    only(&run(&p), "E01");
    // A value that isn't a plan at all.
    let (plan, r) = validate_value(&serde_json::json!({ "mimar": 1, "meta": {} }), Check::default());
    assert!(plan.is_none());
    assert_eq!(rules(&r), ["E01"]);
    let (plan, r) = validate_value(&serde_json::to_value(good()).unwrap(), Check::default());
    assert!(plan.is_some() && r.ok());
}

#[test]
fn e01_a_story_cant_sit_directly_under_a_pillar() {
    let mut p = good();
    let s = story("1.2", vec![brick("1.2.1", "x")]);
    p.find_mut("1").unwrap().children.push(s);
    let r = run(&p);
    assert!(r.rule("E01").iter().any(|f| f.message.contains("can't sit under")), "{:#?}", r.findings);
}

#[test]
fn e02_codes_unique_hierarchical_and_permanent() {
    let mut p = good();
    p.find_mut("1.1.1.2").unwrap().id = "1.1.1.1".into();
    p.find_mut("1.1.1.1").unwrap().depends_on.clear();
    p.cycles[0].bricks.pop();
    assert!(rules(&run(&p)).contains(&"E02"), "duplicate");
    let mut p = good();
    let b = p.find_mut("1.1.1.2").unwrap();
    b.id = "1.2.1.2".into();
    p.find_mut("1.1.1.1").unwrap().depends_on.clear();
    p.cycles[0].bricks[2] = "1.2.1.2".into();
    let r = run(&p);
    assert_eq!(r.rule("E02").len(), 1, "{:#?}", r.findings);
    assert!(r.rule("E02")[0].message.contains("doesn't extend"));
    // A moved node keeps its code.
    p.find_mut("1.2.1.2").unwrap().moved_from = Some("1.2.1".into());
    assert!(run(&p).rule("E02").is_empty());
    // Pillar 0 must be Asas.
    let mut p = good();
    p.tree[0].asas = false;
    assert!(rules(&run(&p)).contains(&"E02"));
    // Deleting a node from an earlier revision.
    let before = good();
    let mut p = good();
    p.meta.rev = 2;
    let s = p.find_mut("1.1.1").unwrap();
    s.children.pop();
    p.cycles[0].bricks.pop();
    let r = validate(&p, Check { history: std::slice::from_ref(&before), ..Default::default() });
    assert!(r.rule("E02").iter().any(|f| f.node.as_deref() == Some("1.1.1.2") && f.message.contains("gone")));
    // Superseding instead is fine.
    let mut p = good();
    p.meta.rev = 2;
    p.find_mut("1.1.1.2").unwrap().status = Status::Superseded;
    let r = validate(&p, Check { history: std::slice::from_ref(&before), ..Default::default() });
    assert!(r.rule("E02").is_empty(), "{:#?}", r.findings);
}

#[test]
fn e03_stories_need_bricks_unless_rolling_wave() {
    let mut p = good();
    let mut s = story("1.1.2", Vec::new());
    s.title = "Password reset".into();
    p.find_mut("1.1").unwrap().children.push(s);
    only(&run(&p), "E03");
    p.find_mut("1.1.2").unwrap().rolling_wave = true;
    // E12: a rolling-wave branch without bricks says why it waits.
    only(&run(&p), "E12");
    p.find_mut("1.1.2").unwrap().deferred = "Needs the mail provider chosen in cycle 1".into();
    assert!(run(&p).ok());
    // A feature can carry the flag for its whole branch.
    let mut p = good();
    let mut f = feature("1.2", vec![story("1.2.1", Vec::new())]);
    f.rolling_wave = true;
    f.deferred = "Cycle 3".into();
    p.find_mut("1").unwrap().children.push(f);
    assert!(run(&p).rule("E03").is_empty());
    // Work on a story is an error.
    let mut p = good();
    p.find_mut("1.1.1").unwrap().deliverable = "Some work".into();
    only(&run(&p), "E03");
}

#[test]
fn e04_dangling_references() {
    let mut p = good();
    p.find_mut("1.1.1.2").unwrap().depends_on = vec!["9.9.9.9".into()];
    only(&run(&p), "E04");
    let mut p = good();
    p.find_mut("1.1.1.1").unwrap().context.as_mut().unwrap().sources = vec!["SRC1".into(), "SRC7".into()];
    only(&run(&p), "E04");
    let mut p = good();
    p.find_mut("1").unwrap().outcomes.push("O9".into());
    only(&run(&p), "E04");
    let mut p = good();
    p.cycles[0].bricks.push("1.1.1.9".into());
    only(&run(&p), "E04");
    let mut p = good();
    p.find_mut("1.1.1.2").unwrap().depends_on = vec!["1.1".into()];
    only(&run(&p), "E04");
}

#[test]
fn e05_dependency_cycles() {
    let mut p = good();
    p.find_mut("1.1.1.1").unwrap().depends_on = vec!["1.1.1.2".into()];
    let r = run(&p);
    only(&r, "E05");
    assert_eq!(r.findings.len(), 1, "reported once");
    assert_eq!(r.findings[0].node.as_deref(), Some("1.1.1.1"));
    assert!(r.findings[0].message.contains("1.1.1.1 → 1.1.1.2 → 1.1.1.1"), "{}", r.findings[0].message);
}

#[test]
fn e06_bricks_have_the_contract() {
    for f in [
        |b: &mut Node| b.deliverable.clear(),
        |b: &mut Node| b.acceptance.clear(),
        |b: &mut Node| b.touches.clear(),
        |b: &mut Node| b.estimate = None,
    ] {
        let mut p = good();
        f(p.find_mut("1.1.1.2").unwrap());
        only(&run(&p), "E06");
    }
}

#[test]
fn e07_gate_at_least_the_risk_minimum() {
    let mut p = good();
    p.find_mut("1.1.1.2").unwrap().human_gate = Some(Gates(vec![Gate::None]));
    only(&run(&p), "E07");
    let mut p = good();
    let b = p.find_mut("1.1.1.2").unwrap();
    b.risk = Some(Risk::High);
    only(&run(&p), "E07");
    p.find_mut("1.1.1.2").unwrap().human_gate = Some(Gates(vec![Gate::ApproveBefore, Gate::Review]));
    assert!(run(&p).ok());
    p.find_mut("1.1.1.2").unwrap().risk = Some(Risk::Critical);
    only(&run(&p), "E07");
    p.find_mut("1.1.1.2").unwrap().human_gate = Some(Gates(vec![Gate::ApproveBefore, Gate::ApproveAfter]));
    assert!(run(&p).ok());
    // Asas bricks are reviewed even at low risk.
    let mut p = good();
    p.find_mut("0.1.1.1").unwrap().human_gate = Some(Gates(vec![Gate::None]));
    only(&run(&p), "E07");
}

#[test]
fn e08_pillars_and_outcomes_link_both_ways() {
    let mut p = good();
    p.find_mut("1").unwrap().outcomes.clear();
    let r = run(&p);
    only(&r, "E08");
    assert_eq!(r.findings.len(), 2, "the pillar and the orphaned outcome");
    let mut p = good();
    p.project.outcomes.push(Outcome { id: "O2".into(), text: "Fast".into(), metric: String::new() });
    only(&run(&p), "E08");
}

#[test]
fn e09_frozen_bricks_stay_as_they_were() {
    let mut before = good();
    before.find_mut("1.1.1.1").unwrap().status = Status::Done;
    let mut after = before.clone();
    after.meta.rev = 2;
    assert!(validate(&after, Check { previous: Some(&before), ..Default::default() }).rule("E09").is_empty());
    after.find_mut("1.1.1.1").unwrap().title = "Something else".into();
    let r = validate(&after, Check { previous: Some(&before), ..Default::default() });
    assert_eq!(rules(&r), ["E09"]);
    // A draft brick may change freely.
    let mut after = good();
    after.find_mut("1.1.1.2").unwrap().title = "Rate-limit tests, Arabic messages too".into();
    assert!(validate(&after, Check { previous: Some(&good()), ..Default::default() }).ok());
}

#[test]
fn e11_checks_that_cannot_fail() {
    for bad in
        ["cargo test; echo $?", "npm test || true", "pytest ; exit 0", "cargo test;echo done", "go test ./... || :"]
    {
        let mut p = good();
        p.find_mut("1.1.1.1").unwrap().acceptance[0].check = Some(bad.into());
        let r = run(&p);
        assert_eq!(r.rule("E11").len(), 1, "{bad}: {r:?}");
    }
    for fine in [
        "cargo test",
        "cargo test && cargo clippy",
        "review: the hunk stays inside mod tests",
        "Review: docs read well",
        "test -f a || test -f b",
    ] {
        let mut p = good();
        p.find_mut("1.1.1.1").unwrap().acceptance[0].check = Some(fine.into());
        assert!(run(&p).rule("E11").is_empty(), "{fine}");
    }
    assert_eq!(review_check("review: looks right"), Some("looks right"));
    assert_eq!(review_check("cargo test"), None);
}

#[test]
fn w10_whole_suite_checks_wait_for_the_bricks_still_to_come() {
    // 1.1.1.2 depends on 1.1.1.1: the whole suite on 1.1.1.1 can fail on 1.1.1.2's part.
    let mut p = good();
    p.find_mut("1.1.1.1").unwrap().acceptance[0].check = Some("python -m unittest discover -s tests -t .".into());
    only(&run(&p), "W10");
    assert!(suite_waits(&p, "1.1.1.1", &["1.1.1.1".into(), "1.1.1.2".into()]));
    // On the brick every other one comes before, it holds.
    let mut p = good();
    p.find_mut("1.1.1.2").unwrap().acceptance[0].check = Some("cargo test".into());
    assert!(run(&p).findings.is_empty(), "{:?}", run(&p).findings);
    assert!(!suite_waits(&p, "1.1.1.2", &["0.1.1.1".into(), "1.1.1.1".into(), "1.1.1.2".into()]));
    // A done brick has nothing left to build; a brick outside the run doesn't count.
    assert!(!suite_waits(&p, "1.1.1.1", &["1.1.1.1".into()]));
    p.find_mut("1.1.1.2").unwrap().status = Status::Done;
    assert!(!suite_waits(&p, "1.1.1.1", &["1.1.1.1".into(), "1.1.1.2".into()]));
}

#[test]
fn w11_checks_judged_by_filtering_output() {
    let mut p = good();
    p.find_mut("1.1.1.2").unwrap().acceptance[0].check = Some("cargo test 2>&1 | grep -q 'ok$'".into());
    only(&run(&p), "W11");
}

#[test]
fn e10_delta_rules_reasons_no_revival_and_follows_only_frozen_bricks() {
    let before = good();
    let check = |after: &Plan| validate(after, Check { previous: Some(&before), ..Default::default() });
    // Superseded without a reason; the children of a superseded node inherit its reason.
    let mut after = good();
    after.find_mut("1.1.1").unwrap().status = Status::Superseded;
    after.find_mut("1.1.1.1").unwrap().status = Status::Superseded;
    let r = check(&after);
    let e10: Vec<_> = r.rule("E10").iter().map(|f| f.node.clone().unwrap()).collect();
    assert_eq!(e10, ["1.1.1"], "only the top of the branch needs the reason: {r:?}");
    after.find_mut("1.1.1").unwrap().superseded_reason = Some("Dropped".into());
    assert!(check(&after).rule("E10").is_empty());
    // A superseded node never comes back.
    let mut gone = good();
    gone.find_mut("1.1.1.2").unwrap().status = Status::Superseded;
    gone.find_mut("1.1.1.2").unwrap().superseded_reason = Some("x".into());
    let mut back = gone.clone();
    back.find_mut("1.1.1.2").unwrap().status = Status::Ready;
    let r = validate(&back, Check { previous: Some(&gone), ..Default::default() });
    assert!(r.rule("E10")[0].message.contains("can't come back"), "{r:?}");
    // `follows` only for frozen bricks.
    let mut after = good();
    after.find_mut("1.1.1.2").unwrap().follows = Some("1.1.1.1".into());
    assert!(check(&after).rule("E10")[0].message.contains("follow only frozen"));
    let mut done = good();
    done.find_mut("1.1.1.1").unwrap().status = Status::Done;
    let mut after = done.clone();
    after.find_mut("1.1.1.2").unwrap().follows = Some("1.1.1.1".into());
    assert!(validate(&after, Check { previous: Some(&done), ..Default::default() }).rule("E10").is_empty());
    // Without a previous revision, nothing to compare.
    assert!(run(&after).rule("E10").is_empty());
}

#[test]
fn w01_review_minutes_and_the_hard_warning() {
    let mut p = good();
    p.find_mut("1.1.1.2").unwrap().estimate.as_mut().unwrap().review_min = 50;
    let r = run(&p);
    only(&r, "W01");
    assert!(!r.findings[0].hard && r.ok(), "a warning, not an error");
    p.find_mut("1.1.1.2").unwrap().estimate.as_mut().unwrap().review_min = 90;
    let r = run(&p);
    assert!(r.findings[0].hard && r.findings[0].message.contains("split"));
}

#[test]
fn w02_agent_turns() {
    let mut p = good();
    p.find_mut("1.1.1.2").unwrap().estimate.as_mut().unwrap().ai_turns = 140;
    only(&run(&p), "W02");
}

#[test]
fn w03_acceptance_without_check() {
    let mut p = good();
    p.find_mut("1.1.1.2").unwrap().acceptance[0].check = None;
    only(&run(&p), "W03");
}

#[test]
fn w04_overlapping_touch_sets_in_one_cycle() {
    let mut p = good();
    p.find_mut("1.1.1.2").unwrap().depends_on.clear();
    assert!(run(&p).ok() && run(&p).warnings == 0, "different files");
    p.find_mut("1.1.1.2").unwrap().touches = vec!["src/**".into()];
    let r = run(&p);
    only(&r, "W04");
    // A dependency path makes the order explicit.
    p.find_mut("1.1.1.2").unwrap().depends_on = vec!["1.1.1.1".into()];
    assert_eq!(run(&p).warnings, 0);
    assert!(overlaps("tests/auth/**", "tests/auth/login.rs"));
    assert!(overlaps("src/", "src/a.rs"));
    assert!(overlaps("src/**/*.ts", "src/auth/**"));
    assert!(!overlaps("src/a.rs", "src/b.rs"));
    assert!(!overlaps("docs/**", "src/**"));
}

#[test]
fn w05_low_confidence_needs_a_spike_first() {
    let mut p = good();
    p.find_mut("1.1.1.2").unwrap().estimate.as_mut().unwrap().confidence = Confidence::Low;
    only(&run(&p), "W05");
    p.find_mut("1.1.1.1").unwrap().kind = Some(BrickKind::Spike);
    assert_eq!(run(&p).warnings, 0, "1.1.1.2 depends on the spike");
}

#[test]
fn w06_cycle_over_capacity() {
    let mut p = good();
    p.cycles[0].review_capacity_min = 30;
    let r = run(&p);
    only(&r, "W06");
    assert_eq!(r.findings[0].node.as_deref(), Some("C1"));
}

#[test]
fn w07_unused_source() {
    let mut p = good();
    p.project.sources.push(SourceRef { id: "SRC2".into(), path: "x.pdf".into(), gives: String::new() });
    only(&run(&p), "W07");
}

#[test]
fn w08_activity_titles() {
    let mut p = good();
    p.find_mut("1.1.1.2").unwrap().title = "Work on tests".into();
    only(&run(&p), "W08");
    let mut p = good();
    p.find_mut("1.1").unwrap().title = "العمل على تسجيل الدخول".into();
    only(&run(&p), "W08");
    let mut p = good();
    p.find_mut("1.1.1.2").unwrap().title = "Error handler middleware".into();
    assert_eq!(run(&p).warnings, 0, "a deliverable that mentions handlers is fine");
}

#[test]
fn w09_far_from_the_mode_guide() {
    let mut p = good();
    p.meta.mode = "lamha".into();
    assert_eq!(run(&p).warnings, 0, "3 bricks is within lamha's 1–4");
    let s = p.find_mut("1.1.1").unwrap();
    for i in 3..=6 {
        let mut b = brick(&format!("1.1.1.{i}"), &format!("Brick {i}"));
        b.depends_on = vec!["1.1.1.1".into()];
        s.children.push(b);
    }
    let r = run(&p);
    only(&r, "W09");
    assert!(r.findings[0].message.contains("too much"));
}

#[test]
fn findings_are_sorted_and_stable() {
    let mut p = good();
    p.find_mut("1.1.1.2").unwrap().title = "Handle stuff".into();
    p.find_mut("1.1.1.2").unwrap().deliverable.clear();
    p.find_mut("1.1.1.1").unwrap().acceptance[0].check = None;
    let a = run(&p);
    let b = run(&p);
    assert_eq!(a, b);
    assert_eq!(a.findings[0].severity, Severity::Error, "errors first");
    let order: Vec<_> = a.findings.iter().map(|f| f.rule.as_str()).collect();
    assert_eq!(order, ["E06", "W03", "W08"]);
    assert!(code_key("1.10") > code_key("1.9"));
}
