//! The stage end to end on a fake computer: plan, G3, apply, resume, retry, skip, isolation,
//! containers, MCP and drift. Git is real, in temp folders.

use std::path::Path;
use std::sync::{Arc, Mutex};

use nasaq_mimar::Decision;
use serde_json::{Value, json};

use crate::apply::{self, Applied, Options, Report};
use crate::gate::{self, Decide};
use crate::model::*;
use crate::testkit::{self, Fake};
use crate::{EnvError, EnvStore, HirfaState};

fn quiet(_: nasaq_domain::NewEvent) {}

async fn run(root: &Path, host: &Fake) -> (EnvPlan, Journal, Applied, Vec<Value>) {
    let msgs = Mutex::new(Vec::new());
    let push = |v: Value| msgs.lock().unwrap().push(v);
    let rep = Report { run: "run-test", step: &push, log: &|_| {} };
    let desired = crate::desired::Desired::read(root).unwrap().unwrap_or_default();
    let (p, j, a) = apply::apply(root, host, &desired, Options { diagnose: true }, &rep).await.unwrap();
    (p, j, a, msgs.into_inner().unwrap())
}

fn approve(root: &Path) -> EnvPlan {
    gate::decide(
        root,
        Decide { decision: Decision::Approve, comment: None, remove: vec![], by: "user:local", plan: None },
        true,
        &quiet,
    )
    .unwrap()
}

fn requirements(extra: Value) -> Value {
    let mut r = json!({ "isolation": "host", "isolation_reason": "the project's setting", "runtimes": {}, "system_tools": ["git"],
        "hiraf": [], "mcp_servers": [], "connections": [], "to_connect": [], "services": [], "ports": [] });
    for (k, v) in extra.as_object().unwrap() {
        r[k] = v.clone();
    }
    r
}

fn ids(p: &EnvPlan) -> Vec<&str> {
    p.steps.iter().map(|s| s.id.as_str()).collect()
}

fn state(j: &Journal, id: &str) -> StepState {
    j.get(id).map(|r| r.state).unwrap_or_default()
}

#[tokio::test]
async fn a_new_folder_is_planned_gated_applied_locked_and_planned_again_as_nothing() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("shop");
    std::fs::create_dir_all(&root).unwrap();
    testkit::approved_plus(
        &root,
        requirements(
            json!({ "runtimes": { "node": "22", "python": "3.12" }, "hiraf": ["core-tools@1"], "connections": ["github"] }),
        ),
    );
    let host = Fake::with(&[("uv", "uv 0.5.11")]);
    {
        let mut s = host.state();
        s.hiraf.insert(
            "core-tools".into(),
            HirfaState { id: "core-tools".into(), bundled: true, packages: vec!["pypdf".into()], ..Default::default() },
        );
        s.connections.insert("github".into(), testkit::connection("github", true, false));
    }

    // A dry run saves nothing.
    let dry = apply::plan_now(&root, &host, true, &quiet).await.unwrap();
    assert!(!dry.saved && EnvStore::new(&root).current().unwrap().is_none());
    assert!(!crate::desired::path(&root).exists(), "a dry run doesn't write env.toml");

    let planned = apply::plan_now(&root, &host, false, &quiet).await.unwrap();
    let p = &planned.plan;
    assert_eq!(
        ids(p),
        [
            "workspace",
            "git",
            "scaffold",
            "isolation",
            "runtime:node",
            "runtime:python",
            "hirfa:core-tools",
            "connection:github",
            "asas",
            "readiness",
            "lock"
        ]
    );
    assert!(p.needs_gate && p.blocked.is_empty());
    let node = p.step("runtime:node").unwrap();
    assert!(node.needs_approval && node.can_auto && node.needs == ["network"], "{node:?}");
    assert_eq!(p.request.as_deref(), Some("REQ-0001"));
    assert!(crate::desired::path(&root).exists(), "env.toml written from MIMAR+");
    assert_eq!(gate::view(&root).unwrap().status, gate::Status::Awaiting);

    // Nothing happens before G3.
    let (_, _, a, _) = run(&root, &host).await;
    assert_eq!(a, Applied::AwaitingGate);
    assert!(!root.join(".git").exists());

    // The same plan isn't saved twice.
    let again = apply::plan_now(&root, &host, false, &quiet).await.unwrap();
    assert!(!again.saved && again.plan.id == p.id);

    approve(&root);
    let (plan, j, a, msgs) = run(&root, &host).await;
    assert_eq!(a, Applied::Done, "{:#?}", j);
    assert!(j.complete(&plan));
    for s in &plan.steps {
        let mine: Vec<&str> =
            msgs.iter().filter(|m| m["step"] == s.id.as_str()).map(|m| m["state"].as_str().unwrap()).collect();
        assert_eq!((mine.first(), mine.last()), (Some(&"running"), Some(&"done")), "{}: {mine:?}", s.id);
    }
    assert!(msgs.iter().all(|m| m["type"] == "env_step" && m["run"] == "run-test"));

    // What it made.
    assert!(root.join(".git").is_dir());
    assert!(crate::plan::ignores_local(&std::fs::read_to_string(root.join(".gitignore")).unwrap()));
    assert!(root.join(".gitattributes").exists() && root.join("NASAQ.md").exists());
    assert!(crate::plan::scaffold_missing(&root).is_empty());
    let lock = EnvStore::new(&root).lock().unwrap().unwrap();
    assert_eq!(lock.runtimes["node"].version, "22.12.0");
    assert_eq!(lock.runtimes["python"].version, "3.12.8");
    assert_eq!(lock.hiraf["core-tools"].version, "1.0.0");
    assert_eq!(lock.connections["github"].status, "ok");
    assert!(lock.readiness.ok && lock.readiness.report == "reports/readiness-0001.md");
    let text = std::fs::read_to_string(EnvStore::new(&root).lock_path()).unwrap();
    assert!(!text.contains(&*root.to_string_lossy()), "no absolute paths in env.lock");
    let report = EnvStore::new(&root).report(None).unwrap().unwrap();
    assert!(report.ready, "{report:#?}");
    assert!(
        std::fs::read_to_string(EnvStore::new(&root).report_path(1)).unwrap().contains("| `runtime:node` | 22 | ok |")
    );
    let local = EnvStore::new(&root).local().unwrap();
    assert!(local.baseline.as_ref().is_some_and(|b| b.len() == 40), "baseline commit: {local:?}");
    assert!(local.path_dirs.iter().any(|p| p.contains("fake")), "managed folders for PATH: {local:?}");
    assert!(host.ran("uv python install 3.12").len() == 1);

    // Everything is there now: the next plan only checks, and policy approves it.
    let next = apply::plan_now(&root, &host, false, &quiet).await.unwrap();
    assert!(next.saved);
    assert_eq!(ids(&next.plan), ["workspace", "isolation", "readiness", "lock"], "{:#?}", next.plan.unchanged);
    assert!(!next.plan.needs_gate);
    let v = gate::view(&root).unwrap();
    assert!(v.auto && v.status == gate::Status::Approved);
    let (_, _, a, _) = run(&root, &host).await;
    assert_eq!(a, Applied::Done);
    assert_eq!(host.ran("uv python install").len(), 1, "nothing installed twice");
    assert_eq!(EnvStore::new(&root).report_numbers().unwrap(), [1, 2]);
    let drift = crate::drift::check(&root, &host).await.unwrap();
    assert!(drift.ok && drift.locked, "{drift:?}");
    host.state().tools.insert("node".into(), "v22.1.0".into());
    let drift = crate::drift::check(&root, &host).await.unwrap();
    assert_eq!(drift.items[0].what, "runtime:node");
    assert_eq!(drift.items[0].kind, "changed");

    // A new request adds a Hirfa while node has drifted below what is needed: the diff fixes the
    // drift first.
    host.state().tools.insert("node".into(), "v20.11.0".into());
    host.state().hiraf.insert(
        "pdf-tools".into(),
        HirfaState { id: "pdf-tools".into(), bundled: true, packages: vec![], ..Default::default() },
    );
    testkit::approved_plus(
        &root,
        requirements(json!({ "runtimes": { "node": "22", "python": "3.12" }, "hiraf": ["core-tools@1", "pdf-tools@1"],
                             "connections": ["github"] })),
    );
    let delta = apply::plan_now(&root, &host, false, &quiet).await.unwrap();
    let order: Vec<&str> = ids(&delta.plan);
    let fix = order.iter().position(|s| *s == "runtime:node").unwrap();
    let add = order.iter().position(|s| *s == "hirfa:pdf-tools").unwrap();
    assert!(fix < add, "{order:?}");
    let lines = crate::plan::diff_lines(&delta.plan);
    assert_eq!((lines[0].sign.as_str(), lines[0].kind.as_str()), ("~", "fix"), "{lines:#?}");
    assert!(lines.iter().any(|l| l.sign == "+" && l.kind == "install" && l.step.as_deref() == Some("hirfa:pdf-tools")));
    assert!(lines.iter().any(|l| l.kind == "unchanged"));
    assert!(!gate::view(&root).unwrap().diff.is_empty());
}

#[tokio::test]
async fn a_failed_step_is_diagnosed_once_then_retried_and_a_crash_resumes_at_its_step() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("app");
    std::fs::create_dir_all(&root).unwrap();
    testkit::approved_plus(&root, requirements(json!({ "runtimes": { "python": "3.12" } })));
    let host = Fake::with(&[("uv", "uv 0.5.11")]);
    host.state().uv_fails = true;
    apply::plan_now(&root, &host, false, &quiet).await.unwrap();
    approve(&root);
    let (_, j, a, msgs) = run(&root, &host).await;
    assert!(matches!(&a, Applied::Failed(e) if e.starts_with("runtime:python")), "{a:?}");
    let r = j.get("runtime:python").unwrap();
    assert_eq!((r.state, r.attempts), (StepState::Failed, 1));
    assert!(r.output_tail.as_deref().unwrap().contains("no network"));
    assert_eq!(r.diagnosis.as_ref().unwrap().fix, "check the proxy");
    assert_eq!(host.state().diagnosed, 1, "one call per failure");
    assert!(msgs.last().unwrap()["diagnosis"]["retry"] == true);
    assert_eq!(state(&j, "workspace"), StepState::Done);
    assert_eq!(state(&j, "asas"), StepState::Pending);

    // A crash in the middle of the step: it is left `running`; the next apply checks it again.
    let store = EnvStore::new(&root);
    let plan = store.current().unwrap().unwrap();
    let mut j = store.journal(&plan).unwrap();
    j.entry("runtime:python").state = StepState::Running;
    store.save_journal(&j).unwrap();
    host.state().uv_fails = false;
    let (_, j, a, msgs) = run(&root, &host).await;
    assert_eq!(a, Applied::Done);
    assert_eq!(j.get("runtime:python").unwrap().attempts, 2);
    assert_eq!(j.get("workspace").unwrap().attempts, 1, "done steps aren't run again");
    assert!(msgs.iter().all(|m| m["step"] != "workspace"));

    // Retrying a done step does nothing; a failed one runs again.
    apply::reset(&root, "workspace").unwrap();
    assert_eq!(store.journal(&plan).unwrap().get("workspace").unwrap().state, StepState::Done);
}

#[tokio::test]
async fn a_connection_without_its_secret_needs_input_and_a_skip_is_waived_in_readiness() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("web");
    std::fs::create_dir_all(&root).unwrap();
    testkit::approved_plus(
        &root,
        requirements(
            json!({ "connections": ["supabase"], "to_connect": ["supabase"], "system_tools": ["git", "flutter"] }),
        ),
    );
    let host = Fake::default();
    host.state().connections.insert("supabase".into(), testkit::connection("supabase", false, false));
    let p = apply::plan_now(&root, &host, false, &quiet).await.unwrap().plan;
    let c = p.step("connection:supabase").unwrap();
    assert!(!c.can_auto && c.needs == ["secret:supabase"], "{c:?}");
    assert_eq!(p.summary.secrets, ["supabase"]);
    let f = p.step("tool:flutter").unwrap();
    assert!(!f.can_auto && f.guide.as_ref().unwrap().windows.contains("flutter"), "guided, never installed: {f:?}");
    approve(&root);

    let (_, j, a, _) = run(&root, &host).await;
    assert!(matches!(&a, Applied::NeedsInput(v) if v[0].0 == "tool:flutter"), "{a:?}");
    let ask = j.get("tool:flutter").unwrap().ask.clone().unwrap();
    assert!(ask.guide.unwrap().linux.contains("flutter"));
    apply::skip(&root, "tool:flutter", "desktop only, later", "user:local", &quiet).unwrap();

    let (_, j, a, _) = run(&root, &host).await;
    assert!(matches!(&a, Applied::NeedsInput(v) if v[0].0 == "connection:supabase"), "{a:?}");
    let ask = j.get("connection:supabase").unwrap().ask.clone().unwrap();
    assert_eq!(ask.cmd.as_ref().unwrap()["cmd"], "add_connection");
    assert!(ask.text.contains("keychain"));
    let refs = std::fs::read_to_string(root.join(".nasaq/connections.toml")).unwrap();
    assert!(refs.contains("needs_setup") && !refs.contains("token ="), "references only: {refs}");

    // The person connects it (secrets to the keychain, outside NASAQ's files); the step goes on.
    host.state().connections.insert("supabase".into(), testkit::connection("supabase", true, false));
    let (_, j, a, _) = run(&root, &host).await;
    assert_eq!(a, Applied::Done, "{j:#?}");
    let r = EnvStore::new(&root).report(None).unwrap().unwrap();
    let flutter = r.items.iter().find(|i| i.requirement == "tool:flutter").unwrap();
    assert_eq!(flutter.status, ItemStatus::Waived);
    assert!(flutter.evidence.contains("desktop only, later"));
    assert!(r.ready);
    assert!(matches!(apply::skip(&root, "lock", "x", "user:local", &quiet), Err(EnvError::NotAllowed(_))));
}

#[tokio::test]
async fn the_container_tier_without_docker_blocks_g3_and_is_never_lowered_silently() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("safe");
    std::fs::create_dir_all(&root).unwrap();
    testkit::approved_plus(&root, requirements(json!({ "isolation": "container", "runtimes": { "node": "22" } })));
    let host = Fake::default();
    let p = apply::plan_now(&root, &host, false, &quiet).await.unwrap().plan;
    assert_eq!(p.isolation.tier, Isolation::Container);
    assert_eq!(p.isolation.source, TierSource::Plan);
    assert!(!p.blocked.is_empty());
    let opts: Vec<&str> = p.options.iter().map(|o| o.id.as_str()).collect();
    assert_eq!(opts, ["guide", "switch_to_host", "cancel"]);
    let err = gate::decide(
        &root,
        Decide { decision: Decision::Approve, comment: None, remove: vec![], by: "user:local", plan: None },
        true,
        &quiet,
    );
    assert!(matches!(err, Err(EnvError::NotAllowed(_))), "a blocked plan can't be approved");
    let v = gate::view(&root).unwrap();
    assert_eq!(v.status, gate::Status::Awaiting);

    // Lowering needs a person's confirmation.
    let err = crate::isolation::set(&root, Isolation::Host, false, "user:local", &quiet);
    assert!(matches!(err, Err(EnvError::NotAllowed(_))));
    crate::isolation::set(&root, Isolation::Host, true, "user:local", &quiet).unwrap();
    let p = apply::plan_now(&root, &host, false, &quiet).await.unwrap().plan;
    assert_eq!((p.isolation.tier, p.isolation.source), (Isolation::Host, TierSource::User));
    assert!(p.blocked.is_empty());
    assert!(std::fs::read_to_string(root.join(".nasaq/project.toml")).unwrap().contains("isolation = \"host\""));
}

#[tokio::test]
async fn docker_set_to_windows_containers_blocks_the_container_tier_with_how_to_switch() {
    assert!(crate::detect::windows_containers("29.1.0 windows"));
    assert!(!crate::detect::windows_containers("29.1.0 linux"));
    assert!(!crate::detect::windows_containers("29.1.0"));
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("winbox");
    std::fs::create_dir_all(&root).unwrap();
    testkit::approved_plus(&root, requirements(json!({ "isolation": "container" })));
    let host = Fake::with(&[("docker", "Docker version 29.1.0, build x")]);
    {
        let mut s = host.state();
        s.docker_running = true;
        s.docker_windows = true;
    }
    let found = crate::detect::detect(&host).await;
    assert!(!found.containers.docker.running);
    assert!(
        found.containers.docker.detail.contains("Switch to Linux containers"),
        "{}",
        found.containers.docker.detail
    );
    assert_eq!(found.containers.preferred, None);
    assert_eq!(crate::steps::engine(&host).await, None);
    let p = apply::plan_now(&root, &host, false, &quiet).await.unwrap().plan;
    assert_eq!(p.isolation.tier, Isolation::Container, "never lowered on its own");
    assert!(p.blocked[0].contains("Switch to Linux containers"), "{:?}", p.blocked);
    assert_eq!(p.options[0].label, "Switch Docker Desktop to Linux containers, then plan again");
}

#[tokio::test]
async fn the_container_tier_with_docker_gets_its_definition_volumes_and_container() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("boxed");
    std::fs::create_dir_all(&root).unwrap();
    testkit::approved_plus(
        &root,
        requirements(json!({ "isolation": "container", "runtimes": { "node": "22" }, "services": ["postgres"] })),
    );
    let host = Fake::with(&[("docker", "Docker version 29.1.0, build x")]);
    host.state().docker_running = true;
    let p = apply::plan_now(&root, &host, false, &quiet).await.unwrap().plan;
    assert!(p.blocked.is_empty(), "{:?}", p.blocked);
    assert!(p.step("isolation").unwrap().needs.contains(&"docker".to_string()));
    assert_eq!(p.step("runtime:node").unwrap().change, Change::Check);
    approve(&root);
    let (_, j, a, _) = run(&root, &host).await;
    assert_eq!(a, Applied::Done, "{j:#?}");
    let name = crate::container::container_name(&root);
    assert_eq!(host.state().containers.get(&name).map(String::as_str), Some("running"));
    assert!(host.ran("docker volume create").len() == 2);
    let svc = crate::container::service_name(&root, "postgres");
    assert_eq!(host.state().containers.get(&svc).map(String::as_str), Some("running"));
    let def: Value =
        serde_json::from_str(&std::fs::read_to_string(EnvStore::new(&root).container_path()).unwrap()).unwrap();
    assert_eq!(def["image"], "mcr.microsoft.com/devcontainers/javascript-node:22");
    assert_eq!(j.get("runtime:node").unwrap().evidence.as_deref(), Some("node 22.12.0 in the container"));
    let lock = EnvStore::new(&root).lock().unwrap().unwrap();
    assert_eq!(lock.isolation, Isolation::Container);
    assert_eq!(lock.services["postgres"].status, "running");

    // A stopped service is drift.
    host.state().containers.insert(svc, "exited".into());
    let drift = crate::drift::check(&root, &host).await.unwrap();
    assert_eq!(drift.items[0].kind, "stopped");
}

#[tokio::test]
async fn mcp_servers_are_enabled_started_and_their_health_recorded() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("data");
    std::fs::create_dir_all(&root).unwrap();
    testkit::approved_plus(&root, requirements(json!({ "connections": ["db"], "mcp_servers": ["db"] })));
    let host = Fake::default();
    host.state().connections.insert("db".into(), testkit::connection("db", true, true));
    let p = apply::plan_now(&root, &host, false, &quiet).await.unwrap().plan;
    assert!(!p.step("connection:db").unwrap().needs_approval, "the MCP step tests it");
    assert!(p.step("mcp:db").unwrap().needs_approval);
    approve(&root);
    let (_, j, a, _) = run(&root, &host).await;
    assert_eq!(a, Applied::Done, "{j:#?}");
    assert!(j.get("mcp:db").unwrap().evidence.as_deref().unwrap().contains("2 tools: list_tables, run_sql"));
    assert_eq!(crate::steps::mcp_enabled(&root), ["db"]);
    let lock = EnvStore::new(&root).lock().unwrap().unwrap();
    assert_eq!(lock.mcp["db"].tools, Some(2));

    // A broken server fails its step, which can be retried alone.
    host.state().broken.insert("db".into());
    apply::reset(&root, "mcp:db").unwrap();
    let store = EnvStore::new(&root);
    let plan = store.current().unwrap().unwrap();
    let mut jj = store.journal(&plan).unwrap();
    jj.entry("mcp:db").state = StepState::Pending;
    jj.entry("readiness").state = StepState::Pending;
    jj.entry("lock").state = StepState::Pending;
    store.save_journal(&jj).unwrap();
    let (_, j, a, _) = run(&root, &host).await;
    assert!(matches!(a, Applied::Failed(_)));
    assert!(j.get("mcp:db").unwrap().output_tail.as_deref().unwrap().contains("401"));
}

#[tokio::test]
async fn g3_edits_send_backs_cancels_and_agents_are_handled() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("g3");
    std::fs::create_dir_all(&root).unwrap();
    testkit::approved_plus(&root, requirements(json!({ "services": ["redis"] })));
    let host = Fake::default();
    let p = apply::plan_now(&root, &host, false, &quiet).await.unwrap().plan;
    assert!(p.blocked.iter().any(|b| b.contains("redis")), "no Docker: {:?}", p.blocked);
    assert!(p.options.iter().any(|o| o.id == "remove"));

    let dec = |decision, remove: Vec<String>, comment: Option<&str>, by: &str| {
        gate::decide(&root, Decide { decision, comment, remove, by, plan: None }, true, &quiet)
    };
    assert!(matches!(
        dec(Decision::ApproveWithEdits, vec!["lock".into()], None, "user:local"),
        Err(EnvError::NotAllowed(_))
    ));
    assert!(matches!(dec(Decision::SendBack, vec![], None, "user:local"), Err(EnvError::Input(_))));
    let edited = dec(Decision::ApproveWithEdits, vec!["service:redis".into()], Some("later"), "user:local").unwrap();
    assert_eq!(edited.id, p.id + 1);
    assert!(edited.blocked.is_empty() && edited.step("service:redis").is_none());
    assert_eq!(edited.cause.kind, CauseKind::GateEdit);
    assert_eq!(gate::view(&root).unwrap().status, gate::Status::Approved);
    let stale = gate::decide(
        &root,
        Decide { decision: Decision::Cancel, comment: None, remove: vec![], by: "user:local", plan: Some(p.id) },
        true,
        &quiet,
    );
    assert!(matches!(stale, Err(EnvError::Conflict { .. })));
    dec(Decision::SendBack, vec![], Some("drop redis from the requirements"), "user:local").unwrap();
    let (_, _, a, _) = run(&root, &host).await;
    assert_eq!(a, Applied::SendBack("drop redis from the requirements".into()));

    // An agent that submitted the request can't decide its gate.
    let req: nasaq_intake::Request = serde_json::from_value(json!({ "request": 1, "id": "REQ-0001",
        "submitter": { "kind": "agent", "id": "agent:bot" }, "text": "x", "created_unix": 1 }))
    .unwrap();
    nasaq_intake::Store::new(&root).save_request(&req).unwrap();
    assert!(matches!(dec(Decision::Cancel, vec![], None, "agent:bot"), Err(EnvError::NotAllowed(_))));
    dec(Decision::Cancel, vec![], None, "user:local").unwrap();
    let (_, _, a, _) = run(&root, &host).await;
    assert_eq!(a, Applied::Cancelled);
}

#[tokio::test]
async fn the_init_stage_runs_through_the_pipeline_and_asks_at_g3() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("staged");
    std::fs::create_dir_all(&root).unwrap();
    testkit::approved_plus(&root, requirements(json!({ "runtimes": { "node": "22" }, "connections": ["tavily"] })));
    let host = Arc::new(Fake::default());
    host.state().connections.insert("tavily".into(), testkit::connection("tavily", false, false));
    let seen = Arc::new(Mutex::new(Vec::<Value>::new()));
    let sink = seen.clone();
    let stage = crate::Muassis::new(host.clone()).with_sink(Arc::new(move |v| sink.lock().unwrap().push(v)));
    let pipeline = nasaq_pipeline::Pipeline::builtin().replace(Arc::new(stage));
    let logdir = tempfile::tempdir().unwrap();
    let log = Arc::new(Mutex::new(nasaq_events::EventLog::open(&logdir.path().join("e.sqlite")).unwrap()));
    let (_, out) = pipeline.run("run-1".into(), "init", Value::Null, &root, log.clone(), |_| {}).await.unwrap();
    assert_eq!(out.name(), "needs_input", "{out:?}");
    approve(&root);
    let (_, out) = pipeline.run("run-2".into(), "init", Value::Null, &root, log.clone(), |_| {}).await.unwrap();
    assert_eq!(out.name(), "needs_input", "the key for tavily: {out:?}");

    // Skipped, the next run goes on with the same plan: its done steps, the skip and G3 stand.
    apply::skip(&root, "connection:tavily", "later", "user:local", &quiet).unwrap();
    let (_, out) = pipeline.run("run-3".into(), "init", Value::Null, &root, log.clone(), |_| {}).await.unwrap();
    assert_eq!(out.name(), "done", "{out:?}");
    assert_eq!(EnvStore::new(&root).plan_ids().unwrap(), [1], "no new plan mid-apply");
    let nasaq_domain::stage::StageOutcome::Done { artifacts } = out else { unreachable!() };
    let paths: Vec<&str> = artifacts.iter().map(|a| a.path.as_str()).collect();
    assert_eq!(paths, [".nasaq/env/env.toml", ".nasaq/env/env.lock", ".nasaq/env/reports/readiness-0001.md"]);
    assert!(seen.lock().unwrap().iter().any(|m| m["step"] == "runtime:node" && m["state"] == "done"));
    let kinds: Vec<String> = log.lock().unwrap().since(0, 500).unwrap().into_iter().map(|e| e.body.kind).collect();
    for k in [
        "env.detected",
        "env.plan_created",
        "gate.opened",
        "env.step.started",
        "env.step.done",
        "env.readiness",
        "env.lock_written",
    ] {
        assert!(kinds.iter().any(|x| x == k), "{k} in {kinds:?}");
    }
}

/// With Docker running on this computer: a real container from a small image, its volumes, a
/// command inside it, then everything removed again. Skipped (with a message) without Docker.
#[tokio::test]
async fn a_real_container_is_created_started_and_used_when_docker_runs() {
    if !nasaq_platform::system::real_container_tests_wanted() {
        eprintln!("skipped: real-container tests run in CI or with NASAQ_CONTAINER_TESTS=1");
        return;
    }
    let host = crate::System;
    if crate::steps::engine(&host).await.as_deref() != Some("docker") {
        eprintln!("skipped: Docker isn't running on this computer (`docker info` failed)");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("real-box");
    std::fs::create_dir_all(root.join(".nasaq/env")).unwrap();
    std::fs::write(
        crate::desired::path(&root),
        "schema = 1\n[isolation]\ntier = \"container\"\nsource = \"project\"\nimage = \"alpine:3.20\"\n",
    )
    .unwrap();
    std::fs::write(root.join("hello.txt"), "from the host\n").unwrap();
    let p = apply::plan_now(&root, &host, false, &quiet).await.unwrap().plan;
    assert_eq!(p.isolation.tier, Isolation::Container);
    approve(&root);
    let msgs = Mutex::new(Vec::new());
    let push = |v: Value| msgs.lock().unwrap().push(v);
    let rep = Report { run: "run-docker", step: &push, log: &|_| {} };
    let desired = crate::desired::Desired::read(&root).unwrap().unwrap();
    let result = apply::apply(&root, &host, &desired, Options { diagnose: false }, &rep).await;
    let name = crate::container::container_name(&root);
    let seen = host
        .run(&crate::Cmd::new(
            "docker",
            &crate::container::exec_args(&root, &[], &["cat", "/workspace/hello.txt"])
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
        ))
        .await;
    // Clean up before asserting.
    let _ = host.run(&crate::Cmd::new("docker", &["rm", "-f", &name])).await;
    for v in crate::container::volumes(&root) {
        let _ = host.run(&crate::Cmd::new("docker", &["volume", "rm", &v])).await;
    }
    let (_, j, a) = result.unwrap();
    assert_eq!(a, Applied::Done, "{j:#?}");
    assert!(j.get("isolation").unwrap().evidence.as_deref().unwrap().contains(&name));
    assert_eq!(seen.unwrap().first_line(), "from the host", "the folder is bind-mounted at /workspace");
}

#[tokio::test]
async fn a_stop_ends_the_apply_after_its_current_step_and_the_next_apply_goes_on() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("app");
    std::fs::create_dir_all(&root).unwrap();
    testkit::approved_plus(&root, requirements(json!({ "runtimes": { "python": "3.12" } })));
    let host = Fake::with(&[("uv", "uv 0.5.11")]);
    let plan = apply::plan_now(&root, &host, false, &quiet).await.unwrap().plan;
    // Every step says why it is there and how it is checked.
    for s in &plan.steps {
        assert!(!s.requirement.is_empty() && !s.check.is_empty(), "{} has no requirement or check", s.id);
    }
    let python = plan.steps.iter().find(|s| s.id == "runtime:python").unwrap();
    assert!(python.requirement.contains("python") && python.requirement.contains("3.12"), "{}", python.requirement);
    approve(&root);

    // A stop asked for before the apply started is stale: it doesn't stop the new run.
    let store = EnvStore::new(&root);
    store.request_stop().unwrap();
    // Asked for while the first step runs: that step finishes, nothing after it starts.
    let msgs = Mutex::new(Vec::new());
    let push = |v: Value| {
        if v["step"] == "workspace" && v["state"] == "running" {
            EnvStore::new(&root).request_stop().unwrap();
        }
        msgs.lock().unwrap().push(v);
    };
    let rep = Report { run: "run-test", step: &push, log: &|_| {} };
    let desired = crate::desired::Desired::read(&root).unwrap().unwrap_or_default();
    let (_, j, a) = apply::apply(&root, &host, &desired, Options { diagnose: true }, &rep).await.unwrap();
    let second = plan.steps[1].id.clone();
    assert_eq!(a, Applied::Stopped(second.clone()));
    assert_eq!(state(&j, "workspace"), StepState::Done);
    assert_eq!(state(&j, &second), StepState::Pending);
    assert!(!root.join(".nasaq/local/env/stop").exists(), "the request is used up");

    let (_, j, a, _) = run(&root, &host).await;
    assert_eq!(a, Applied::Done);
    assert_eq!(j.get("workspace").unwrap().attempts, 1, "the finished step isn't run again");
}

/// A51 and A52: someone else's repository gets nothing outside `.nasaq/` (no NASAQ.md,
/// `.gitattributes` or `.gitignore` line), and G3 commits NASAQ's own files, and only those.
#[tokio::test]
async fn someone_elses_repository_keeps_its_files_and_gets_nasaqs_committed_on_their_own() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("shop");
    std::fs::create_dir_all(root.join("src")).unwrap();
    let git = |args: &[&str]| {
        let o = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@localhost"])
            .args(args)
            .current_dir(&root)
            .output()
            .unwrap();
        assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8_lossy(&o.stdout).to_string()
    };
    git(&["init", "-q", "-b", "main"]);
    std::fs::write(root.join(".gitignore"), "__pycache__/\n").unwrap();
    std::fs::write(root.join("src/app.py"), "print(1)\n").unwrap();
    git(&["add", "-A"]);
    git(&["-c", "user.name=t", "-c", "user.email=t@localhost", "commit", "-q", "-m", "theirs"]);
    // The person's own work in progress, which G3 must leave alone.
    std::fs::write(root.join("src/app.py"), "print(2)\n").unwrap();
    assert!(crate::plan::foreign(&root));
    testkit::approved_plus(&root, requirements(json!({})));
    let host = Fake::with(&[]);
    let planned = apply::plan_now(&root, &host, false, &quiet).await.unwrap();
    let asas = planned.plan.step("asas").map(|s| s.detail.clone()).unwrap_or_default();
    assert!(!asas.contains("NASAQ.md"), "{asas}");
    approve(&root);
    let (plan, j, a, _) = run(&root, &host).await;
    assert_eq!(a, Applied::Done, "{j:#?}");
    assert!(j.complete(&plan));
    assert!(!root.join("NASAQ.md").exists() && !root.join(".gitattributes").exists());
    assert_eq!(std::fs::read_to_string(root.join(".gitignore")).unwrap(), "__pycache__/\n");
    let last = git(&["show", "--name-only", "--format=%s", "HEAD"]);
    assert!(last.starts_with("chore: NASAQ environment"), "{last}");
    assert!(last.lines().skip(1).filter(|l| !l.is_empty()).all(|l| l.starts_with(".nasaq/")), "{last}");
    assert!(!last.contains(".nasaq/local"), "{last}");
    assert_eq!(git(&["status", "--porcelain"]).trim(), "M src/app.py", "only the person's change is left");
}
