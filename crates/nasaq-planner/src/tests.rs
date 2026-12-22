use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Mutex};

use futures_util::future::BoxFuture;
use nasaq_domain::stage::StageOutcome;
use nasaq_events::EventLog;
use nasaq_intake::{
    ChangeType, Classification, PlanningMode, Preferences, Request, RequestStatus, Risk, Size, Store, Submitter,
    SubmitterKind,
};
use nasaq_mimar::{GateStatus, PlanStore, RevState};
use nasaq_pipeline::Pipeline;
use serde_json::{Value, json};

use crate::*;

/// A model that answers each call with the next scripted output and keeps the calls.
pub(crate) struct Fake {
    answers: Mutex<VecDeque<Value>>,
    pub calls: Mutex<Vec<Call>>,
}

impl Fake {
    pub fn new(answers: Vec<Value>) -> Arc<Self> {
        Arc::new(Self { answers: Mutex::new(answers.into()), calls: Mutex::new(Vec::new()) })
    }

    fn steps(&self) -> Vec<String> {
        self.calls.lock().unwrap().iter().map(|c| format!("{}:{}", c.step, c.purpose)).collect()
    }
}

impl Model for Fake {
    fn call<'a>(&'a self, _root: &'a Path, call: &'a Call) -> BoxFuture<'a, Result<Answer, String>> {
        Box::pin(async move {
            self.calls.lock().unwrap().push(call.clone());
            let output = self.answers.lock().unwrap().pop_front().ok_or("no more scripted answers")?;
            Ok(Answer {
                output,
                model: "fake:planner".into(),
                input_tokens: 100,
                output_tokens: 50,
                cost_usd: Some(0.01),
            })
        })
    }
}

fn brick(key: &str, risk: &str, gate: &str, deps: &[&str]) -> Value {
    json!({
        "key": key, "title": format!("Login limit middleware {key}"), "kind": "code",
        "deliverable": "Middleware with 429", "acceptance": [{ "text": "6th try gets 429", "check": "cargo test" }],
        "context": { "files": ["src/auth.rs"] }, "touches": [format!("src/{key}.rs")], "depends_on": deps,
        "risk": risk, "human_gate": [gate],
        "estimate": { "ai_turns": 20, "review_min": 15, "human_hours": 0, "confidence": "high" }
    })
}

fn plan_json(bricks: Vec<Value>, asas: bool) -> Value {
    let mut pillars = vec![json!({ "title": "Login safety", "outcomes": ["O1"], "features": [{
        "title": "Rate limits", "priority": "must", "value": "Stops brute force",
        "stories": [{ "title": "Limited login", "statement": "As a user, I want…", "acceptance": ["Given 5 tries…"], "bricks": bricks }]
    }] })];
    if asas {
        pillars.insert(0, json!({ "asas": true, "title": "Asas", "features": [{ "title": "Project rules", "priority": "must",
            "value": "Shared ground", "stories": [{ "title": "Rules file", "statement": "To enable…", "acceptance": ["Given…"],
            "bricks": [{ "key": "a1", "title": "NASAQ.md project rules", "kind": "doc", "deliverable": "NASAQ.md",
                "acceptance": [{ "text": "exists", "check": "test -f NASAQ.md" }], "touches": ["NASAQ.md"], "risk": "low",
                "human_gate": ["review"], "estimate": { "ai_turns": 5, "review_min": 10, "human_hours": 0, "confidence": "high" } }] }] }] }));
    }
    json!({ "title": "Login safety", "vision": "No brute force on logins",
        "outcomes": [{ "id": "O1", "text": "Brute force stopped", "metric": "429 after 5 tries" }], "pillars": pillars })
}

struct Project {
    dir: tempfile::TempDir,
    log: Arc<Mutex<EventLog>>,
    /// Intake's type for the requests: a new project without a foundation, else a change.
    kind: ChangeType,
}

impl Project {
    /// A project with NASAQ.md (`foundation`), or a new one with nothing yet.
    fn new(foundation: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        if foundation {
            std::fs::write(dir.path().join("NASAQ.md"), "# rules\n").unwrap();
        }
        let log = Arc::new(Mutex::new(EventLog::open(&dir.path().join("e.sqlite")).unwrap()));
        Self { dir, log, kind: if foundation { ChangeType::Change } else { ChangeType::NewProject } }
    }

    /// Someone else's repository: code, but no NASAQ.md.
    fn existing() -> Self {
        let p = Self { kind: ChangeType::Change, ..Self::new(false) };
        std::fs::create_dir_all(p.root().join("src")).unwrap();
        std::fs::write(p.root().join("src/auth.rs"), "pub fn login() {}\n").unwrap();
        p
    }

    fn root(&self) -> &Path {
        self.dir.path()
    }

    fn request(&self, id: &str, mode: PlanningMode, kind: SubmitterKind, risk: Risk) {
        let store = Store::new(self.root());
        let submitter = match kind {
            SubmitterKind::Human => Submitter::human("mo"),
            SubmitterKind::Agent => Submitter { kind, id: "agent:bot".into(), on_behalf_of: None },
        };
        store
            .save_request(&Request {
                request: 1,
                id: id.into(),
                submitter,
                project: "p".into(),
                text: "Rate-limit the login endpoint".into(),
                attachments: vec![],
                sources: vec![],
                preferences: Preferences { planning_mode: mode, ..Default::default() },
                created_unix: 1,
                status: RequestStatus::Ready,
                error: None,
            })
            .unwrap();
        let mode = if mode == PlanningMode::Auto { PlanningMode::Mujaz } else { mode };
        store.save_classification(id, &Classification::new(Size::S, risk, self.kind, mode, vec![])).unwrap();
    }

    async fn plan(&self, model: Arc<Fake>, input: Value) -> StageOutcome {
        let p = Pipeline::with(vec![Arc::new(Mukhattit::new(model))]);
        p.run(nasaq_pipeline::new_run_id(), "plan", input, self.root(), self.log.clone(), |_| {}).await.unwrap().1
    }

    fn kinds(&self) -> Vec<String> {
        self.log.lock().unwrap().tail(500).unwrap().into_iter().map(|e| e.body.kind).collect()
    }
}

#[tokio::test]
async fn lamha_is_one_call_and_policy_approves_low_risk() {
    let p = Project::new(true);
    p.request("REQ-0001", PlanningMode::Lamha, SubmitterKind::Human, Risk::Low);
    let model = Fake::new(vec![plan_json(vec![brick("b1", "low", "none", &[])], false)]);
    let out = p.plan(model.clone(), json!({ "request": "REQ-0001" })).await;
    assert!(matches!(out, StageOutcome::Done { .. }), "{out:?}");
    assert_eq!(model.steps(), ["plan:draft"], "no questions, no critic");
    assert_eq!(model.calls.lock().unwrap()[0].route, "route:fast");
    let store = PlanStore::new(p.root());
    let live = store.live().unwrap().unwrap();
    assert_eq!((live.meta.rev, live.meta.state), (1, RevState::Valid));
    assert_eq!(live.meta.planner.as_ref().unwrap().calls, 1);
    assert!(store.markdown_path().is_file());
    let g = gate::view(p.root(), "REQ-0001").unwrap();
    assert!(g.auto && g.status == GateStatus::Approved, "{g:?}");
    let kinds = p.kinds();
    assert!(kinds.contains(&"plan.revision_created".to_string()) && kinds.contains(&"gate.decided".to_string()));
    assert!(kinds.contains(&"plan.node.added".to_string()));
}

#[tokio::test]
async fn validator_errors_go_back_and_the_fix_is_saved() {
    let p = Project::new(true);
    p.request("REQ-0001", PlanningMode::Mujaz, SubmitterKind::Human, Risk::Medium);
    // Medium risk with no gate breaks E07; the fix adds the review gate.
    let model = Fake::new(vec![
        json!({ "questions": [] }),
        plan_json(vec![brick("b1", "medium", "none", &[]), brick("b2", "low", "none", &["b1"])], false),
        plan_json(vec![brick("b1", "medium", "review", &[]), brick("b2", "low", "none", &["b1"])], false),
    ]);
    let out = p.plan(model.clone(), json!({ "request": "REQ-0001" })).await;
    assert!(matches!(out, StageOutcome::Done { .. }), "{out:?}");
    assert_eq!(model.steps(), ["questions:clarify", "plan:draft", "plan:fix"]);
    let fix = model.calls.lock().unwrap()[2].input.clone();
    assert!(fix.contains("E07") && fix.contains("1.1.1.1"), "the errors and codes go back: {fix}");
    let live = PlanStore::new(p.root()).live().unwrap().unwrap();
    assert_eq!(live.find("1.1.1.2").unwrap().depends_on, ["1.1.1.1"]);
    let g = gate::view(p.root(), "REQ-0001").unwrap();
    assert_eq!(g.status, GateStatus::Awaiting);
}

#[tokio::test]
async fn a_fix_that_makes_the_plan_worse_never_replaces_the_better_draft() {
    let p = Project::new(true);
    p.request("REQ-0001", PlanningMode::Mujaz, SubmitterKind::Human, Risk::Medium);
    // b08: one error, and the fix gave five. Here one E07, then two in each fix.
    let worse = plan_json(vec![brick("b1", "medium", "none", &[]), brick("b2", "medium", "none", &["b1"])], false);
    let model = Fake::new(vec![
        json!({ "questions": [] }),
        plan_json(vec![brick("b1", "medium", "none", &[]), brick("b2", "low", "none", &["b1"])], false),
        worse.clone(),
        worse,
    ]);
    let _ = p.plan(model.clone(), json!({ "request": "REQ-0001" })).await;
    assert_eq!(model.steps(), ["questions:clarify", "plan:draft", "plan:fix", "plan:fix"]);
    let calls = model.calls.lock().unwrap().clone();
    assert_eq!(calls[3].input, calls[2].input, "the second fix starts from the better draft, as the first did");
    let kept = PlanStore::new(p.root()).latest().unwrap().unwrap();
    assert_eq!(kept.meta.validator.errors, 1, "the draft with one error is the one saved");
}

#[tokio::test]
async fn questions_wait_for_answers_and_skips_become_assumptions() {
    let p = Project::new(true);
    p.request("REQ-0001", PlanningMode::Mujaz, SubmitterKind::Human, Risk::Medium);
    let model = Fake::new(vec![json!({ "questions": [
        { "text": "Per IP or per account?", "why": "changes the store", "default": "Per IP" },
        { "text": "Which store?", "why": "infra brick", "default": "In memory" },
        { "text": "A third one", "why": "over the limit", "default": "x" }
    ] })]);
    let out = p.plan(model.clone(), json!({ "request": "REQ-0001" })).await;
    let StageOutcome::NeedsInput { questions } = out else { panic!("{out:?}") };
    assert_eq!(questions.len(), 2, "Mujaz asks at most 2");
    // Running again before answering asks nothing new.
    let again = p.plan(model.clone(), json!({ "request": "REQ-0001" })).await;
    assert!(matches!(again, StageOutcome::NeedsInput { .. }));
    assert_eq!(model.steps().len(), 1);

    let answers = std::collections::BTreeMap::from([("Q1".to_string(), "Per account".to_string())]);
    questions::answer(p.root(), "REQ-0001", &answers, &questions::Skip::These(vec![])).unwrap();
    let model = Fake::new(vec![plan_json(vec![brick("b1", "medium", "review", &[])], false)]);
    let out = p.plan(model.clone(), json!({ "request": "REQ-0001" })).await;
    assert!(matches!(out, StageOutcome::Done { .. }), "{out:?}");
    let draft = model.calls.lock().unwrap()[0].input.clone();
    assert!(draft.contains("Q1: Per IP or per account? → Per account"), "{draft}");
    let live = PlanStore::new(p.root()).live().unwrap().unwrap();
    assert!(
        live.project.assumptions.iter().any(|a| a.starts_with("In memory (assumed")),
        "{:?}",
        live.project.assumptions
    );
}

#[tokio::test]
async fn agents_get_no_questions_and_cant_decide_their_own_g1() {
    let p = Project::new(true);
    p.request("REQ-0001", PlanningMode::Mujaz, SubmitterKind::Agent, Risk::Medium);
    let model = Fake::new(vec![plan_json(vec![brick("b1", "medium", "review", &[])], false)]);
    let out = p.plan(model.clone(), json!({ "request": "REQ-0001" })).await;
    assert!(matches!(out, StageOutcome::Done { .. }), "{out:?}");
    assert_eq!(model.steps(), ["plan:draft"]);
    let d = |by: &'static str| gate::Decide {
        decision: nasaq_mimar::Decision::Approve,
        request: Some("REQ-0001"),
        comment: None,
        patch: None,
        by,
    };
    let err = gate::decide(p.root(), d("agent:bot"), &|_| {}).unwrap_err();
    assert!(matches!(err, PlannerError::NotAllowed(_)), "{err}");
    let v = gate::decide(p.root(), d("user:mo"), &|_| {}).unwrap();
    assert_eq!(v.status, GateStatus::Approved);
}

#[tokio::test]
async fn no_foundation_means_asas_and_the_critic_runs_in_mufassal() {
    let p = Project::new(false);
    p.request("REQ-0001", PlanningMode::Mufassal, SubmitterKind::Human, Risk::Medium);
    let good = plan_json(vec![brick("b1", "medium", "review", &[]), brick("b2", "medium", "review", &["b1"])], true);
    let model = Fake::new(vec![
        json!({ "questions": [] }),
        // The first draft forgets Asas: the planner sends it back.
        plan_json(vec![brick("b1", "medium", "review", &[])], false),
        good.clone(),
        json!({ "issues": [{ "kind": "gap", "where": "b2", "problem": "no tests", "fix": "add a test brick" }] }),
        good,
    ]);
    let out = p.plan(model.clone(), json!({ "request": "REQ-0001", "clarification": "ask" })).await;
    assert!(matches!(out, StageOutcome::Done { .. }), "{out:?}");
    assert_eq!(model.steps(), ["questions:clarify", "plan:draft", "plan:fix", "critic:critic", "plan:revise"]);
    assert!(model.calls.lock().unwrap()[2].input.contains("no foundation"));
    let live = PlanStore::new(p.root()).live().unwrap().unwrap();
    assert!(live.tree[0].asas && live.tree[0].id == "0");
    assert!(p.kinds().contains(&"plan.critic".to_string()));
}

#[tokio::test]
async fn someone_elses_repository_gets_no_asas_work() {
    // A51: a repository with code but no NASAQ.md isn't given NASAQ.md, conventions and contracts.
    let p = Project::existing();
    p.request("REQ-0001", PlanningMode::Mujaz, SubmitterKind::Human, Risk::Medium);
    let without = plan_json(vec![brick("b1", "medium", "review", &[])], false);
    let model = Fake::new(vec![plan_json(vec![brick("b1", "medium", "review", &[])], true), without]);
    let out = p.plan(model.clone(), json!({ "request": "REQ-0001", "clarification": "skip" })).await;
    assert!(matches!(out, StageOutcome::Done { .. }), "{out:?}");
    let calls = model.calls.lock().unwrap();
    assert!(calls[0].input.contains("Don't add an Asas pillar"), "{}", calls[0].input);
    assert!(calls[1].input.contains("leave out the Asas pillar"), "{}", calls[1].input);
    let live = PlanStore::new(p.root()).live().unwrap().unwrap();
    assert!(live.tree.iter().all(|n| !n.asas));
    assert_eq!(crate::stage::asas_rule(false, true, false, false), crate::draft::Asas::Allowed);
}

#[tokio::test]
async fn a_failed_revision_keeps_the_plan_before_the_critic() {
    let p = Project::new(false);
    p.request("REQ-0001", PlanningMode::Mufassal, SubmitterKind::Human, Risk::Medium);
    let good = plan_json(vec![brick("b1", "medium", "review", &[]), brick("b2", "medium", "review", &["b1"])], true);
    // No answer is scripted for the revision: that call fails.
    let model = Fake::new(vec![
        good,
        json!({ "issues": [{ "kind": "gap", "where": "b2", "problem": "no tests", "fix": "add a test brick" }] }),
    ]);
    let out = p.plan(model.clone(), json!({ "request": "REQ-0001", "clarification": "skip" })).await;
    assert!(matches!(out, StageOutcome::Done { .. }), "{out:?}");
    assert_eq!(model.steps(), ["plan:draft", "critic:critic", "plan:revise"]);
    assert_eq!(PlanStore::new(p.root()).live().unwrap().unwrap().meta.rev, 1, "the draft is the plan");
    assert!(p.kinds().contains(&"plan.critic".to_string()));
}

#[tokio::test]
async fn a_second_request_is_a_delta_patch_and_proposals_wait_for_acceptance() {
    let p = Project::new(true);
    p.request("REQ-0001", PlanningMode::Lamha, SubmitterKind::Human, Risk::Low);
    p.plan(Fake::new(vec![plan_json(vec![brick("b1", "low", "none", &[])], false)]), json!({ "request": "REQ-0001" }))
        .await;
    p.request("REQ-0002", PlanningMode::Lamha, SubmitterKind::Human, Risk::Low);
    let add = json!({ "summary": "Add a lockout brick", "rationale": "r", "ops": [{ "op": "add", "parent": "1.1.1", "ref": "x",
        "code": null, "node": { "type": "brick", "title": "Account lockout after 10 tries", "kind": "code",
        "deliverable": "Lockout", "acceptance": [{ "text": "locks", "check": "cargo test" }], "touches": ["src/lock.rs"],
        "risk": "low", "human_gate": "none", "estimate": { "ai_turns": 10, "review_min": 10, "human_hours": 0, "confidence": "high" } } }] });
    let model = Fake::new(vec![add]);
    let out = p.plan(model.clone(), json!({ "request": "REQ-0002" })).await;
    assert!(matches!(out, StageOutcome::Done { .. }), "{out:?}");
    assert_eq!(model.steps(), ["patch:delta"]);
    let store = PlanStore::new(p.root());
    let live = store.live().unwrap().unwrap();
    assert_eq!((live.meta.rev, live.meta.parent_rev, live.meta.request.as_str()), (2, Some(1), "REQ-0002"));
    assert!(live.find("1.1.1.2").is_some());

    let sup = json!({ "summary": "Drop lockout", "rationale": "Not asked for", "ops": [
        { "op": "supersede", "code": "1.1.1.2", "reason": "Out of scope" }] });
    let prop =
        propose::propose(p.root(), Fake::new(vec![sup]).as_ref(), "drop the lockout", &[], &|_| {}).await.unwrap();
    assert_eq!((prop.id.as_str(), prop.base_rev), ("P-0001", 2));
    assert_eq!(store.live().unwrap().unwrap().meta.rev, 2, "nothing changes until accepted");
    let (saved, diff, prop) = propose::accept(p.root(), "p-0001", "user:mo", &|_| {}).unwrap();
    assert_eq!(saved.plan.meta.rev, 3);
    assert_eq!(diff.superseded[0].code, "1.1.1.2");
    assert_eq!(prop.accepted_rev, Some(3));
    assert!(propose::reject(p.root(), "P-0001", None, "user:mo", &|_| {}).is_err(), "already decided");
}

#[tokio::test]
async fn a_fast_lane_hotfix_delta_is_approved_by_policy_and_a_normal_one_waits() {
    let p = Project::new(true);
    p.request("REQ-0001", PlanningMode::Lamha, SubmitterKind::Human, Risk::Low);
    // Rev 1: one medium-risk brick, approved by a person; it is building now.
    p.plan(
        Fake::new(vec![plan_json(vec![brick("b1", "medium", "review", &[])], false)]),
        json!({ "request": "REQ-0001" }),
    )
    .await;
    gate::decide(
        p.root(),
        gate::Decide {
            decision: nasaq_mimar::Decision::Approve,
            request: None,
            comment: None,
            patch: None,
            by: "user:mo",
        },
        &|_| {},
    )
    .unwrap();
    let store = PlanStore::new(p.root());
    let mut live = store.live().unwrap().unwrap();
    live.find_mut("1.1.1.1").unwrap().status = nasaq_mimar::Status::Building;
    live.meta.created_unix = 0;
    store.save_revision(live, None).unwrap();
    let fix = |touch: &str, risk: &str| {
        json!({ "summary": "Fix the empty password crash", "rationale": "r", "ops": [{ "op": "add", "parent": "1.1.1", "ref": "x",
        "code": null, "node": { "type": "brick", "title": "Reject empty passwords", "kind": "code",
        "deliverable": "Validation", "acceptance": [{ "text": "empty gets 400", "check": "cargo test" }], "touches": [touch],
        "risk": risk, "human_gate": "review", "estimate": { "ai_turns": 10, "review_min": 10, "human_hours": 0, "confidence": "high" } } }] })
    };
    let lane = |id: &str, l: nasaq_intake::model::Lane| {
        let s = Store::new(p.root());
        let mut c = s.load_classification(id).unwrap().unwrap();
        c.kind = ChangeType::Hotfix;
        c.lane = l;
        s.save_classification(id, &c).unwrap();
    };

    p.request("REQ-0002", PlanningMode::Lamha, SubmitterKind::Human, Risk::Medium);
    lane("REQ-0002", nasaq_intake::model::Lane::Fast);
    let out = p.plan(Fake::new(vec![fix("src/b1.rs", "medium")]), json!({ "request": "REQ-0002" })).await;
    assert!(matches!(out, StageOutcome::Done { .. }), "{out:?}");
    let g = gate::view(p.root(), "REQ-0002").unwrap();
    assert!(g.auto && g.status == GateStatus::Approved, "{g:?}");
    assert!(g.decisions[0].comment.starts_with("Hotfix fast lane"), "{:?}", g.decisions);
    let d = g.delta.as_ref().unwrap();
    assert_eq!((d.from, d.diff.added.len()), (2, 1));
    assert!(d.fast_lane.eligible);
    // The new brick overlaps 1.1.1.1, which is building: the dependency is added.
    let imp = impact::load(p.root(), "REQ-0002").unwrap().unwrap();
    assert_eq!(imp.conflicts.len(), 1);
    assert!(imp.conflicts[0].applied);
    assert_eq!(store.live().unwrap().unwrap().find("1.1.1.2").unwrap().depends_on, ["1.1.1.1"]);
    assert!(imp.stories.iter().any(|s| s.code == "1.1.1"), "{imp:?}");
    assert!(p.kinds().contains(&"plan.conflict".to_string()) && p.kinds().contains(&"plan.impact".to_string()));

    // The same hotfix in the normal lane waits for a person; so does one in the fast lane once the
    // owner turns the lane off.
    p.request("REQ-0003", PlanningMode::Lamha, SubmitterKind::Human, Risk::Medium);
    lane("REQ-0003", nasaq_intake::model::Lane::Normal);
    p.plan(Fake::new(vec![fix("src/c.rs", "medium")]), json!({ "request": "REQ-0003" })).await;
    let g = gate::view(p.root(), "REQ-0003").unwrap();
    assert_eq!(g.status, GateStatus::Awaiting);
    assert!(!g.delta.unwrap().fast_lane.eligible);
    p.request("REQ-0004", PlanningMode::Lamha, SubmitterKind::Human, Risk::Medium);
    lane("REQ-0004", nasaq_intake::model::Lane::Fast);
    std::fs::create_dir_all(p.root().join(".nasaq")).unwrap();
    std::fs::write(p.root().join(".nasaq/project.toml"), "[fast_lane]\nenabled = false\n").unwrap();
    p.plan(Fake::new(vec![fix("src/d.rs", "medium")]), json!({ "request": "REQ-0004" })).await;
    let g = gate::view(p.root(), "REQ-0004").unwrap();
    assert_eq!(g.status, GateStatus::Awaiting, "{g:?}");
    assert!(g.delta.unwrap().fast_lane.why.contains(&"[fast_lane] enabled = false".to_string()));
}

#[tokio::test]
async fn a_plan_that_stays_broken_is_saved_as_a_draft() {
    let p = Project::new(true);
    p.request("REQ-0001", PlanningMode::Lamha, SubmitterKind::Human, Risk::Low);
    let bad = plan_json(vec![brick("b1", "high", "none", &[])], false);
    let model = Fake::new(vec![bad.clone(), bad]);
    let out = p.plan(model.clone(), json!({ "request": "REQ-0001" })).await;
    assert!(matches!(out, StageOutcome::Done { .. }), "{out:?}");
    assert_eq!(model.steps(), ["plan:draft", "plan:fix"], "Lamha fixes once");
    let store = PlanStore::new(p.root());
    assert!(store.live().unwrap().is_none());
    assert_eq!(store.latest().unwrap().unwrap().meta.state, RevState::Draft);
    assert_eq!(gate::view(p.root(), "REQ-0001").unwrap().status, GateStatus::None);
    assert!(p.kinds().contains(&"plan.unresolved".to_string()));
}

#[tokio::test]
async fn a_request_intake_hasnt_finished_fails() {
    let p = Project::new(true);
    let out = p.plan(Fake::new(vec![]), json!({ "request": "REQ-0009" })).await;
    assert!(matches!(out, StageOutcome::Failed { .. }), "{out:?}");
    let out = p.plan(Fake::new(vec![]), json!({})).await;
    let StageOutcome::Failed { error } = out else { panic!() };
    assert!(error.contains("`request`"));
}
