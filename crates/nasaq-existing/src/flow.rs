//! The request flow (pipeline.md §9.1–9.5): one request taken through plan, assign and init as
//! far as the gates let it. After each stage the flow reads that stage's gate: approved (by a
//! person earlier, or by policy just now) → the next stage; waiting → the flow stops and says which
//! gate waits. The flow decides no gate itself; it only runs stages, so a hotfix in the fast lane
//! reaches `ready` exactly when policy (outside the model) approved G1 and G2 and G3 had nothing
//! new to approve. Every run is saved in the request's `flow.yaml` with its times.

use std::path::Path;
use std::time::Instant;

use futures_util::future::BoxFuture;
use nasaq_domain::NewEvent;
use nasaq_domain::stage::StageOutcome;
use nasaq_mimar::GateStatus;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::ExistingError;

/// Schema version of `flow.yaml`.
pub const FLOW_SCHEMA: u32 = 1;

/// One stage run, as the application reports it.
#[derive(Debug, Clone, PartialEq)]
pub struct StageRun {
    pub outcome: StageOutcome,
    /// Time inside model calls during the run.
    pub model_ms: u64,
    pub cost_usd: Option<f64>,
}

/// Runs a stage of the pipeline (the application's `run_stage`).
pub trait Runner: Send + Sync {
    /// Runs `stage` with `input` on the project.
    fn run<'a>(&'a self, stage: &'a str, input: Value) -> BoxFuture<'a, Result<StageRun, String>>;
}

/// A gate after a stage.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GateState {
    pub id: String,
    pub status: String,
    pub auto: bool,
    pub by: Option<String>,
}

/// One step of a flow.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Step {
    /// `istilam`, `plan`, `assign` or `init`.
    pub stage: String,
    /// `done`, `skipped`, `needs_input`, `send_back` or `failed`.
    pub outcome: String,
    pub ms: u64,
    pub model_ms: u64,
    pub cost_usd: Option<f64>,
    pub gate: Option<GateState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl Step {
    /// A step for a stage the application ran itself (intake).
    pub fn ran(stage: &str, outcome: &StageOutcome, ms: u64, model_ms: u64, cost_usd: Option<f64>) -> Self {
        Self {
            stage: stage.into(),
            outcome: outcome_name(outcome).into(),
            ms,
            model_ms,
            cost_usd,
            gate: None,
            detail: detail(outcome),
        }
    }
}

/// One flow run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Flow {
    pub flow: u32,
    pub id: String,
    pub request: String,
    /// `fast` or `normal`, from the classification.
    pub lane: String,
    /// `ready`, `waiting`, `needs_input`, `send_back` or `failed`.
    pub outcome: String,
    pub waiting: Option<Value>,
    pub steps: Vec<Step>,
    pub ms: u64,
    pub model_ms: u64,
    pub cost_usd: Option<f64>,
    pub started_unix: u64,
    pub error: Option<String>,
}

fn outcome_name(o: &StageOutcome) -> &'static str {
    match o {
        StageOutcome::Done { .. } => "done",
        StageOutcome::NeedsInput { .. } => "needs_input",
        StageOutcome::SendBack { .. } => "send_back",
        StageOutcome::Failed { .. } => "failed",
    }
}

fn detail(o: &StageOutcome) -> Option<String> {
    match o {
        StageOutcome::NeedsInput { questions } => {
            Some(questions.iter().map(|q| q.text.clone()).collect::<Vec<_>>().join("; "))
        }
        StageOutcome::SendBack { to, reason } => Some(format!("back to {to}: {reason}")),
        StageOutcome::Failed { error } => Some(error.clone()),
        StageOutcome::Done { .. } => None,
    }
}

fn g1(root: &Path, request: &str) -> Option<GateState> {
    let v = nasaq_planner::gate::view(root, request).ok()?;
    Some(GateState {
        id: "G1".into(),
        status: v.status.name().into(),
        auto: v.auto,
        by: v.decisions.last().map(|d| d.by.clone()),
    })
}

fn g2(root: &Path) -> Option<GateState> {
    let v = nasaq_assign::gate::view(root, Vec::new()).ok()?;
    Some(GateState {
        id: "G2".into(),
        status: v.status.name().into(),
        auto: v.auto,
        by: v.decisions.last().map(|d| d.by.clone()),
    })
}

fn g3(root: &Path) -> Option<GateState> {
    let v = nasaq_muassis::gate::view(root).ok()?;
    Some(GateState {
        id: "G3".into(),
        status: v.status.name().into(),
        auto: v.auto,
        by: v.decisions.last().map(|d| d.by.clone()),
    })
}

/// Options of a flow.
#[derive(Debug, Clone, Copy)]
pub struct Options {
    /// Run the `muwazzi` score review (off by default in a flow: it is the slow part).
    pub review: bool,
    pub diagnose: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self { review: false, diagnose: true }
    }
}

/// Takes `request` through plan, assign and init. `first` is a step the application already ran
/// (intake). `on_step` hears every step as it ends, with the request.
#[allow(clippy::too_many_arguments)]
pub async fn run(
    root: &Path,
    runner: &dyn Runner,
    id: &str,
    request: &str,
    first: Option<Step>,
    opts: Options,
    on_step: &(dyn Fn(&str, &Step) + Sync),
    log: &(dyn Fn(NewEvent) + Sync),
) -> Result<Flow, ExistingError> {
    let started = Instant::now();
    let lane = nasaq_intake::Store::new(root)
        .load_classification(request)?
        .map(|c| c.lane.name().to_string())
        .unwrap_or_else(|| "normal".into());
    let mut flow = Flow {
        flow: FLOW_SCHEMA,
        id: id.into(),
        request: request.into(),
        lane: lane.clone(),
        outcome: "ready".into(),
        waiting: None,
        steps: Vec::new(),
        ms: 0,
        model_ms: 0,
        cost_usd: None,
        started_unix: nasaq_mimar::store::now_unix(),
        error: None,
    };
    log(NewEvent::new("flow.started")
        .request(request.to_string())
        .payload(json!({ "run": id, "request": request, "lane": lane })));
    let push = |flow: &mut Flow, s: Step| {
        log(NewEvent::new("flow.stage").request(request.to_string()).payload(json!({
            "run": id, "stage": s.stage, "outcome": s.outcome, "ms": s.ms, "model_ms": s.model_ms,
            "cost_usd": s.cost_usd, "gate": s.gate,
        })));
        on_step(request, &s);
        flow.model_ms += s.model_ms;
        if let Some(c) = s.cost_usd {
            flow.cost_usd = Some(flow.cost_usd.unwrap_or(0.0) + c);
        }
        flow.steps.push(s);
    };
    if let Some(s) = first {
        let stop = s.outcome != "done";
        let d = s.detail.clone();
        push(&mut flow, s);
        if stop {
            flow.outcome = "needs_input".into();
            flow.waiting = Some(json!({ "stage": "istilam", "why": d }));
            return finish(root, flow, started, log);
        }
    }

    // Plan, unless G1 already approved a revision of this request.
    let planned = PlanStoreView::approved(root, request);
    if planned {
        push(&mut flow, skipped("plan", g1(root, request)));
    } else {
        let s = stage(runner, "plan", json!({ "request": request })).await;
        let (mut step, outcome) = s;
        step.gate = g1(root, request);
        let go = outcome.as_ref().is_some_and(|o| matches!(o, StageOutcome::Done { .. }))
            && step.gate.as_ref().is_some_and(|g| g.status == "approved");
        let st = step.clone();
        push(&mut flow, step);
        if !go {
            return stop(root, flow, started, &st, "G1", log);
        }
    }

    // Assign, unless G2 already approved an assignment of the live plan.
    let live_rev = nasaq_mimar::PlanStore::new(root).live()?.map(|p| p.meta.rev);
    let current = nasaq_assign::AssignStore::new(root).current()?;
    let assigned = current.as_ref().is_some_and(|c| Some(c.meta.plan_rev) == live_rev)
        && g2(root).is_some_and(|g| g.status == "approved");
    if assigned {
        push(&mut flow, skipped("assign", g2(root)));
    } else {
        let (mut step, outcome) = stage(runner, "assign", json!({ "review": opts.review })).await;
        step.gate = g2(root);
        let go = outcome.as_ref().is_some_and(|o| matches!(o, StageOutcome::Done { .. }))
            && step.gate.as_ref().is_some_and(|g| g.status == "approved");
        let st = step.clone();
        push(&mut flow, step);
        if !go {
            return stop(root, flow, started, &st, "G2", log);
        }
    }

    // Init: plans only the difference; G3 opens only when something new is installed or connected.
    let (mut step, outcome) = stage(runner, "init", json!({ "diagnose": opts.diagnose })).await;
    step.gate = g3(root);
    let done = outcome.as_ref().is_some_and(|o| matches!(o, StageOutcome::Done { .. }));
    let st = step.clone();
    push(&mut flow, step);
    if !done {
        return stop(root, flow, started, &st, "G3", log);
    }
    finish(root, flow, started, log)
}

struct PlanStoreView;

impl PlanStoreView {
    /// G1 approved the newest valid revision of `request`.
    fn approved(root: &Path, request: &str) -> bool {
        let s = nasaq_mimar::PlanStore::new(root);
        matches!(s.gate_status(request), Ok((GateStatus::Approved, Some(_), _)))
            && s.latest_valid_for(request).ok().flatten().is_some()
    }
}

fn skipped(stage: &str, gate: Option<GateState>) -> Step {
    Step {
        stage: stage.into(),
        outcome: "skipped".into(),
        ms: 0,
        model_ms: 0,
        cost_usd: None,
        gate,
        detail: Some("already approved".into()),
    }
}

async fn stage(runner: &dyn Runner, name: &str, input: Value) -> (Step, Option<StageOutcome>) {
    let t = Instant::now();
    match runner.run(name, input).await {
        Ok(r) => {
            let mut s = Step::ran(name, &r.outcome, t.elapsed().as_millis() as u64, r.model_ms, r.cost_usd);
            s.ms = t.elapsed().as_millis() as u64;
            (s, Some(r.outcome))
        }
        Err(e) => (
            Step {
                stage: name.into(),
                outcome: "failed".into(),
                ms: t.elapsed().as_millis() as u64,
                model_ms: 0,
                cost_usd: None,
                gate: None,
                detail: Some(e),
            },
            None,
        ),
    }
}

fn stop(
    root: &Path,
    mut flow: Flow,
    started: Instant,
    step: &Step,
    gate: &str,
    log: &(dyn Fn(NewEvent) + Sync),
) -> Result<Flow, ExistingError> {
    let waiting_gate = step.gate.as_ref().filter(|g| g.status == "awaiting");
    flow.outcome = match (step.outcome.as_str(), waiting_gate) {
        ("failed", _) => "failed",
        ("send_back", _) => "send_back",
        (_, Some(_)) => "waiting",
        _ => "needs_input",
    }
    .into();
    if flow.outcome == "failed" {
        flow.error = step.detail.clone();
    }
    let why = step.detail.clone().or_else(|| (gate == "G1").then(|| g1_why(root, step)).flatten());
    flow.waiting = Some(match waiting_gate {
        Some(_) => json!({ "gate": gate, "stage": step.stage, "why": why }),
        None => json!({ "stage": step.stage, "why": why }),
    });
    finish(root, flow, started, log)
}

/// Why the plan stage ended with no plan for G1 to decide (A56): the gate's state, and the
/// validator's errors in the newest revision when it couldn't be saved as a valid plan.
fn g1_why(root: &Path, step: &Step) -> Option<String> {
    let status = step.gate.as_ref().map_or("not opened", |g| g.status.as_str());
    let store = nasaq_mimar::PlanStore::new(root);
    let latest = store.latest().ok().flatten();
    let errors: Vec<String> = latest
        .as_ref()
        .and_then(|p| store.report(p, None).ok())
        .map(|r| {
            r.findings
                .iter()
                .filter(|f| f.severity == nasaq_mimar::Severity::Error)
                .take(5)
                .map(|f| format!("{} {}: {}", f.rule, f.node.as_deref().unwrap_or("plan"), f.message))
                .collect()
        })
        .unwrap_or_default();
    let rev = latest.as_ref().map(|p| p.meta.rev);
    Some(match (errors.is_empty(), rev) {
        (_, None) => format!("G1 is {status} and the planner saved no plan: plan the request again"),
        (true, Some(r)) => format!(
            "G1 is {status}: revision {r} waits for a decision (approve it, or send it back with what to change)"
        ),
        (false, Some(r)) => format!(
            "G1 is {status}: the newest revision {r} is a draft the validator refuses, so there is nothing to approve. \
             Fix it or plan again. {}",
            errors.join("; ")
        ),
    })
}

fn finish(
    root: &Path,
    mut flow: Flow,
    started: Instant,
    log: &(dyn Fn(NewEvent) + Sync),
) -> Result<Flow, ExistingError> {
    flow.ms = started.elapsed().as_millis() as u64;
    let mut runs = load(root, &flow.request)?;
    runs.push(flow.clone());
    save(root, &flow.request, &runs)?;
    log(NewEvent::new("flow.finished").request(flow.request.clone()).payload(json!({
        "run": flow.id, "request": flow.request, "outcome": flow.outcome, "lane": flow.lane, "ms": flow.ms,
        "model_ms": flow.model_ms, "cost_usd": flow.cost_usd,
    })));
    Ok(flow)
}

#[derive(Debug, Serialize, Deserialize)]
struct File {
    flows: u32,
    runs: Vec<Flow>,
}

fn path(root: &Path, request: &str) -> std::path::PathBuf {
    nasaq_intake::Store::new(root).request_dir(request).join("flow.yaml")
}

/// The flow runs of `request`, oldest first.
pub fn load(root: &Path, request: &str) -> Result<Vec<Flow>, ExistingError> {
    let p = path(root, request);
    match std::fs::read_to_string(&p) {
        Ok(t) => serde_yaml::from_str::<File>(&t)
            .map(|f| f.runs)
            .map_err(|e| ExistingError::Parse(format!("{}: {e}", p.display()))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(ExistingError::Io(format!("{}: {e}", p.display()))),
    }
}

fn save(root: &Path, request: &str, runs: &[Flow]) -> Result<(), ExistingError> {
    let body = serde_yaml::to_string(&File { flows: FLOW_SCHEMA, runs: runs.to_vec() })
        .map_err(|e| ExistingError::Parse(e.to_string()))?;
    let text = format!("# Every run_flow of this request: stages, gates, times (pipeline.md §9).\n{body}");
    nasaq_storage::write_atomic(&path(root, request), text.as_bytes())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plan_stage_with_nothing_to_approve_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let step = Step {
            stage: "plan".into(),
            outcome: "done".into(),
            ms: 0,
            model_ms: 0,
            cost_usd: None,
            gate: Some(GateState { id: "G1".into(), status: "sent_back".into(), auto: false, by: None }),
            detail: None,
        };
        let why = g1_why(dir.path(), &step).unwrap();
        assert!(why.contains("sent_back") && why.contains("no plan"), "{why}");
        // A draft the validator refuses: its errors are named.
        let plan = nasaq_mimar::Plan::empty(1, "REQ-0001", "mujaz");
        let saved = nasaq_mimar::PlanStore::new(dir.path()).save_revision(plan, None).unwrap();
        assert!(!saved.report.ok());
        let why = g1_why(dir.path(), &step).unwrap();
        assert!(why.contains("validator refuses") && why.contains("E0"), "{why}");
    }
}
