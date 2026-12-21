//! The stage, edits and G2 on disk: G1 first, the review's bounds, a failed review, minimal
//! re-assignment on a new plan revision, pins with conflicts, and who may decide G2.

use std::path::Path;
use std::sync::{Arc, Mutex};

use futures_util::future::BoxFuture;
use nasaq_domain::stage::StageOutcome;
use nasaq_events::EventLog;
use nasaq_intake::{Preferences, Request, RequestStatus, Store, Submitter, SubmitterKind};
use nasaq_mimar::{Decision, GateEntry, Plan, PlanStore, RevState, Risk};
use nasaq_pipeline::Pipeline;
use serde_json::{Value, json};

use crate::edit::{self, Decide, GateEdits};
use crate::*;

struct Env;

impl Environment for Env {
    fn pool(&self, _root: &Path) -> Result<Pool, String> {
        Ok(crate::testkit::pool())
    }
    fn catalog(&self, _root: &Path) -> Result<Catalog, String> {
        Ok(Catalog::default())
    }
}

struct Fake(Result<Value, String>, Mutex<usize>);

impl Reviewer for Fake {
    fn review<'a>(&'a self, _root: &'a Path, input: &'a str) -> BoxFuture<'a, Result<ReviewAnswer, String>> {
        Box::pin(async move {
            assert!(input.contains("difficulty scores"));
            *self.1.lock().unwrap() += 1;
            self.0.clone().map(|output| ReviewAnswer {
                output,
                model: "anthropic:claude-haiku-5-5".into(),
                input_tokens: 900,
                output_tokens: 120,
                cost_usd: Some(0.0002),
            })
        })
    }
}

struct Project {
    dir: tempfile::TempDir,
    log: Arc<Mutex<EventLog>>,
}

impl Project {
    fn new(submitter: Submitter) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let log = Arc::new(Mutex::new(EventLog::open(&dir.path().join("e.sqlite")).unwrap()));
        Store::new(dir.path())
            .save_request(&Request {
                request: 1,
                id: "REQ-0001".into(),
                submitter,
                project: "p".into(),
                text: "Build it".into(),
                attachments: vec![],
                sources: vec![],
                preferences: Preferences::default(),
                created_unix: 1,
                status: RequestStatus::Ready,
                error: None,
            })
            .unwrap();
        Self { dir, log }
    }

    fn root(&self) -> &Path {
        self.dir.path()
    }

    /// Writes `plan` as revision `rev` and makes it live, as the plan store does for a valid plan.
    fn put_plan(&self, mut plan: Plan, rev: u32) {
        plan.meta.rev = rev;
        plan.meta.state = RevState::Valid;
        let s = PlanStore::new(self.root());
        let text = serde_yaml::to_string(&plan).unwrap();
        std::fs::create_dir_all(s.dir().join("revisions")).unwrap();
        std::fs::write(s.revision_path(rev), &text).unwrap();
        std::fs::write(s.live_path(), &text).unwrap();
    }

    fn approve_g1(&self, rev: u32) {
        PlanStore::new(self.root())
            .record_gate(GateEntry {
                gate: "G1".into(),
                request: "REQ-0001".into(),
                rev,
                decision: Decision::Approve,
                by: "user:mo".into(),
                comment: String::new(),
                unix: 1,
            })
            .unwrap();
    }

    async fn assign(&self, reviewer: Option<Arc<dyn Reviewer>>) -> StageOutcome {
        let p = Pipeline::with(vec![Arc::new(Muwazzi::new(Arc::new(Env), reviewer))]);
        p.run(nasaq_pipeline::new_run_id(), "assign", json!({}), self.root(), self.log.clone(), |_| {}).await.unwrap().1
    }

    fn kinds(&self) -> Vec<String> {
        self.log.lock().unwrap().tail(500).unwrap().into_iter().map(|e| e.body.kind).collect()
    }

    fn current(&self) -> MimarPlus {
        AssignStore::new(self.root()).current().unwrap().unwrap()
    }
}

fn human() -> Submitter {
    Submitter::human("mo")
}

#[tokio::test]
async fn the_stage_waits_for_g1_then_assigns_and_opens_g2() {
    let p = Project::new(human());
    p.put_plan(crate::testkit::plan(), 1);
    let out = p.assign(None).await;
    assert!(matches!(&out, StageOutcome::Failed { error } if error.contains("isn't approved at G1")), "{out:?}");
    p.approve_g1(1);
    let out = p.assign(None).await;
    assert!(matches!(out, StageOutcome::Done { .. }), "{out:?}");
    let plus = p.current();
    assert_eq!((plus.meta.rev, plus.meta.plan_rev, plus.meta.state), (1, 1, State::Ready));
    assert!(p.kinds().contains(&"gate.opened".to_string()));
    let v = edit::gate_view(p.root(), &Env).unwrap();
    assert_eq!((v.status, v.blocked.len()), (gate::Status::Awaiting, 0), "no cap: a person decides");
    // Nothing changed: running again saves nothing new.
    p.assign(None).await;
    assert_eq!(AssignStore::new(p.root()).revision_numbers().unwrap(), [1]);
}

#[tokio::test]
async fn the_review_moves_scores_within_bounds_and_a_failed_review_changes_nothing() {
    let p = Project::new(human());
    p.put_plan(crate::testkit::plan(), 1);
    p.approve_g1(1);
    let bad: Arc<dyn Reviewer> = Arc::new(Fake(Err("timed out".into()), Mutex::new(0)));
    p.assign(Some(bad)).await;
    let plain = p.current();
    assert!(!plain.meta.assigner.reviewed);
    assert_eq!(plain.meta.assigner.error.as_deref(), Some("timed out"));
    assert!(plain.assignments.values().all(|a| a.difficulty.adjusted.is_none()));

    let q = Project::new(human());
    q.put_plan(crate::testkit::plan(), 1);
    q.approve_g1(1);
    let base = plain.assignments["1.2.1.1"].difficulty.base;
    let good = Arc::new(Fake(
        Ok(
            json!({ "reviews": [{ "brick": "1.2.1.1", "score": i64::from(base) + 9, "reason": "Docs need the API in depth" }] }),
        ),
        Mutex::new(0),
    ));
    q.assign(Some(good.clone())).await;
    let r = q.current();
    assert_eq!(*good.1.lock().unwrap(), 1, "one call");
    let a = &r.assignments["1.2.1.1"];
    assert_eq!(a.difficulty.score, base + 2);
    assert_eq!(a.difficulty.adjusted.as_ref().unwrap().model, "anthropic:claude-haiku-5-5");
    assert!(r.meta.assigner.reviewed);
    assert_eq!((r.meta.assigner.input_tokens, r.meta.assigner.cost_usd), (900, Some(0.0002)));
    assert!(q.kinds().contains(&"assign.review".to_string()));
}

#[tokio::test]
async fn a_new_plan_revision_reassigns_only_the_changed_brick() {
    let p = Project::new(human());
    p.put_plan(crate::testkit::plan(), 1);
    p.approve_g1(1);
    let reviewer = Arc::new(Fake(Ok(json!({ "reviews": [] })), Mutex::new(0)));
    p.assign(Some(reviewer.clone())).await;
    let first = p.current();
    let mut plan = crate::testkit::plan();
    plan.find_mut("1.1.1.3").unwrap().risk = Some(Risk::High);
    p.put_plan(plan, 2);
    let stale = edit::stale_list(p.root(), &Env).unwrap();
    assert_eq!(stale.items.iter().map(|i| i.brick.as_str()).collect::<Vec<_>>(), ["1.1.1.3"]);
    let v = edit::gate_view(p.root(), &Env).unwrap();
    assert!(v.blocked[0].contains("plan moved on to rev 2"), "{:?}", v.blocked);
    // G1 approves rev 2; the assigner runs again and reviews only the stale brick.
    p.approve_g1(2);
    p.assign(Some(reviewer.clone())).await;
    let second = p.current();
    assert_eq!((second.meta.rev, second.meta.plan_rev), (2, 2));
    let d = diff::diff(&first, &second);
    assert_eq!(d.changed.iter().map(|c| c.brick.as_str()).collect::<Vec<_>>(), ["1.1.1.3"]);
    for (code, a) in &first.assignments {
        if code != "1.1.1.3" {
            assert_eq!(serde_yaml::to_string(a).unwrap(), serde_yaml::to_string(&second.assignments[code]).unwrap());
        }
    }
    assert_eq!(*reviewer.1.lock().unwrap(), 2);
    assert!(edit::stale_list(p.root(), &Env).unwrap().items.is_empty());
}

#[tokio::test]
async fn pins_conflicts_and_reassignment() {
    let p = Project::new(human());
    p.put_plan(crate::testkit::plan(), 1);
    p.approve_g1(1);
    p.assign(None).await;
    let log = |_| {};
    let e = edit::pin_edit("1.1.1.1", Some("route:smart"), "user:mo", Some(1));
    let out = edit::apply(p.root(), &Env, &e, &log).unwrap();
    assert_eq!(out.plus.meta.rev, 2);
    assert_eq!(out.plus.meta.cause.kind, CauseKind::Pin);
    assert_eq!(out.plus.assignments["1.1.1.1"].model.resolved.as_deref(), Some("anthropic:claude-opus-5-5"));
    assert_eq!(out.diff.changed.iter().map(|c| c.brick.as_str()).collect::<Vec<_>>(), ["1.1.1.1"]);
    // An edit against an old revision is refused.
    let stale = edit::pin_edit("1.1.1.2", Some("route:fast"), "user:mo", Some(1));
    assert!(matches!(edit::apply(p.root(), &Env, &stale, &log), Err(AssignError::Conflict { base: 1, current: 2 })));
    // Outside the pool: refused, nothing saved.
    let far = edit::pin_edit("1.1.1.2", Some("openai:gpt-5"), "user:mo", None);
    assert!(matches!(edit::apply(p.root(), &Env, &far, &log), Err(AssignError::NotAllowed(_))));
    let unpin = edit::pin_edit("1.1.1.1", None, "user:mo", None);
    let out = edit::apply(p.root(), &Env, &unpin, &log).unwrap();
    assert_eq!(out.plus.assignments["1.1.1.1"].model.pin, None);
    let re = edit::reassign_edit("1.1.1.2", "user:mo", None);
    let out = edit::apply(p.root(), &Env, &re, &log).unwrap();
    assert!(out.diff.changed.is_empty(), "the same inputs give the same assignment");
    assert_eq!(out.plus.meta.rev, 4);
    assert!(matches!(
        edit::apply(p.root(), &Env, &edit::reassign_edit("9.9.9.9", "user:mo", None), &log),
        Err(AssignError::Input(_))
    ));
}

#[tokio::test]
async fn g2_decisions_and_an_agent_cant_decide_its_own() {
    let p = Project::new(Submitter { kind: SubmitterKind::Agent, id: "agent:bot".into(), on_behalf_of: None });
    p.put_plan(crate::testkit::plan(), 1);
    p.approve_g1(1);
    p.assign(None).await;
    let log = |_| {};
    let own = Decide { decision: Decision::Approve, comment: None, edits: None, by: "agent:bot" };
    assert!(matches!(edit::decide(p.root(), &Env, own, &log), Err(AssignError::NotAllowed(_))));
    let no_comment = Decide { decision: Decision::SendBack, comment: Some(" "), edits: None, by: "user:mo" };
    assert!(edit::decide(p.root(), &Env, no_comment, &log).is_err());
    let edits = GateEdits { option: None, pins: [("1.2.1.1".to_string(), Some("route:balanced".to_string()))].into() };
    let ok = Decide {
        decision: Decision::ApproveWithEdits,
        comment: Some("docs matter"),
        edits: Some(edits),
        by: "user:mo",
    };
    let v = edit::decide(p.root(), &Env, ok, &log).unwrap();
    assert_eq!((v.status, v.rev), (gate::Status::Approved, Some(2)));
    assert_eq!(p.current().meta.cause.kind, CauseKind::GateEdit);
    let cancel = Decide { decision: Decision::Cancel, comment: None, edits: None, by: "user:mo" };
    assert_eq!(edit::decide(p.root(), &Env, cancel, &log).unwrap().status, gate::Status::Cancelled);
}

#[tokio::test]
async fn policy_approves_g2_within_a_project_cap() {
    let p = Project::new(human());
    std::fs::create_dir_all(p.root().join(".nasaq")).unwrap();
    std::fs::write(p.root().join(".nasaq/project.toml"), "[budget]\nai_cost_usd_cap = 20.0\n").unwrap();
    p.put_plan(crate::testkit::plan(), 1);
    p.approve_g1(1);
    p.assign(None).await;
    let v = edit::gate_view(p.root(), &Env).unwrap();
    assert!(v.auto && v.status == gate::Status::Approved, "{v:?}");
    assert_eq!(v.decisions[0].by, gate::POLICY);
}

#[tokio::test]
async fn too_large_bricks_send_the_plan_back() {
    let p = Project::new(human());
    let mut plan = crate::testkit::plan();
    plan.find_mut("1.1.1.2").unwrap().estimate.as_mut().unwrap().ai_turns = 400;
    p.put_plan(plan, 1);
    p.approve_g1(1);
    let out = p.assign(None).await;
    assert!(
        matches!(&out, StageOutcome::SendBack { to, reason } if to == "plan" && reason.contains("too large")),
        "{out:?}"
    );
    assert!(p.kinds().contains(&"assign.send_back".to_string()));
}

#[tokio::test]
async fn a_fast_lane_delta_shows_what_it_adds_and_policy_approves_it_under_max_usd() {
    let p = Project::new(human());
    p.put_plan(crate::testkit::plan(), 1);
    p.approve_g1(1);
    p.assign(None).await;
    let log = |_| {};
    let ok = Decide { decision: Decision::Approve, comment: None, edits: None, by: "user:mo" };
    edit::decide(p.root(), &Env, ok, &log).unwrap();
    let first = p.current();
    // The hotfix adds one brick; intake put the request in the fast lane.
    let store = Store::new(p.root());
    let mut c = nasaq_intake::Classification::new(
        nasaq_intake::Size::S,
        nasaq_intake::Risk::Low,
        nasaq_intake::ChangeType::Hotfix,
        nasaq_intake::PlanningMode::Lamha,
        vec![],
    );
    c.lane = nasaq_intake::model::Lane::Fast;
    store.save_classification("REQ-0001", &c).unwrap();
    std::fs::create_dir_all(p.root().join(".nasaq")).unwrap();
    std::fs::write(p.root().join(".nasaq/project.toml"), "[fast_lane]\nmax_usd = 100.0\n").unwrap();
    let mut plan = crate::testkit::plan();
    plan.find_mut("1.1.1").unwrap().children.push(crate::testkit::brick("1.1.1.4", &["src/fix.rs"]));
    p.put_plan(plan.clone(), 2);
    p.approve_g1(2);
    p.assign(None).await;
    let v = edit::gate_view(p.root(), &Env).unwrap();
    assert!(v.auto && v.status == gate::Status::Approved, "{v:?}");
    assert!(v.decisions.last().unwrap().comment.starts_with("Hotfix fast lane"));
    let d = v.delta.unwrap();
    assert_eq!(d.from, first.meta.rev);
    assert_eq!(d.bricks.new, ["1.1.1.4"]);
    assert_eq!(d.bricks.kept as usize, first.assignments.len());
    assert!(d.added_usd > 0.0 && d.fast_lane.eligible, "{d:?}");
    assert!(d.new_requirements.is_empty(), "{:?}", d.new_requirements);
    assert!(p.kinds().contains(&"gate.decided".to_string()));
    // Over max_usd, a person decides.
    std::fs::write(p.root().join(".nasaq/project.toml"), "[fast_lane]\nmax_usd = 0.0\n").unwrap();
    plan.find_mut("1.1.1").unwrap().children.push(crate::testkit::brick("1.1.1.5", &["src/fix2.rs"]));
    p.put_plan(plan, 3);
    p.approve_g1(3);
    p.assign(None).await;
    let v = edit::gate_view(p.root(), &Env).unwrap();
    assert_eq!(v.status, gate::Status::Awaiting, "{v:?}");
    let d = v.delta.unwrap();
    assert_eq!(d.bricks.new, ["1.1.1.5"]);
    assert!(d.fast_lane.why.iter().any(|w| w.contains("over $0.00")), "{:?}", d.fast_lane.why);
}
