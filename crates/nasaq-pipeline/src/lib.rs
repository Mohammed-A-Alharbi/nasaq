//! The stage contract and the engine that runs stages (pipeline.md §3.2).
//!
//! A [`Stage`] reads artifacts and writes artifacts; stages never call each other. The
//! [`Pipeline`] lists the stages in order and runs one, recording `stage.started`,
//! `stage.progress` and `stage.finished` in the project's event log, so every front end (the
//! terminal, the desktop board, another process following the log) sees the same run.

mod dummy;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use futures_util::future::BoxFuture;
use nasaq_domain::stage::{GateSpec, StageInfo, StageInput, StageOutcome};
use nasaq_domain::{NewEvent, Value};
use nasaq_events::EventLog;
use serde::Serialize;
use serde_json::json;

pub use dummy::Dummy;

/// Errors from running a stage (a stage's own failure is [`StageOutcome::Failed`], not this).
#[derive(Debug, thiserror::Error)]
pub enum PipelineError {
    #[error("no stage `{0}`")]
    UnknownStage(String),
    #[error("stage `{0}` isn't built yet")]
    NotAvailable(String),
    #[error("event log: {0}")]
    Events(#[from] nasaq_events::EventError),
}

/// A pipeline stage. Implementations must be resumable and idempotent: running twice with the
/// same input and artifacts gives the same result.
pub trait Stage: Send + Sync {
    /// What the pipeline lists for this stage.
    fn info(&self) -> StageInfo;

    /// Do the work, reporting progress through `cx`.
    fn run<'a>(&'a self, cx: &'a StageCx) -> BoxFuture<'a, StageOutcome>;
}

/// What a stage run reports, in order: one `Started`, any number of `Progress`, one `Finished`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum StageUpdate {
    #[serde(rename = "stage_started")]
    Started { run: String, stage: String },
    #[serde(rename = "stage_progress")]
    Progress { run: String, stage: String, step: u32, total: u32, message: String },
    #[serde(rename = "stage_finished")]
    Finished {
        run: String,
        stage: String,
        #[serde(flatten)]
        outcome: StageOutcome,
    },
}

impl StageUpdate {
    /// The event recorded for this update.
    pub fn event(&self) -> NewEvent {
        let (kind, stage, payload) = match self {
            Self::Started { run, stage } => ("stage.started", stage, json!({ "run": run })),
            Self::Progress { run, stage, step, total, message } => {
                ("stage.progress", stage, json!({ "run": run, "step": step, "total": total, "message": message }))
            }
            Self::Finished { run, stage, outcome } => {
                let mut p = serde_json::to_value(outcome).unwrap_or(Value::Null);
                if let Some(o) = p.as_object_mut() {
                    o.insert("run".into(), json!(run));
                }
                ("stage.finished", stage, p)
            }
        };
        NewEvent::new(kind).stage(stage.clone()).payload(payload)
    }

    /// The protocol message for this update (`stage_started`, `stage_progress`, `stage_finished`),
    /// with `artifacts` as plain paths.
    pub fn message(&self) -> Value {
        let mut v = serde_json::to_value(self).unwrap_or(Value::Null);
        if let (Self::Finished { outcome, .. }, Some(o)) = (self, v.as_object_mut()) {
            let artifacts: Vec<&str> = match outcome {
                StageOutcome::Done { artifacts } => artifacts.iter().map(|a| a.path.as_str()).collect(),
                _ => Vec::new(),
            };
            o.insert("artifacts".into(), json!(artifacts));
        }
        v
    }
}

/// What a running stage can see and do.
pub struct StageCx {
    /// The project folder.
    pub root: PathBuf,
    /// This run's id.
    pub run: String,
    /// The stage being run.
    pub stage: String,
    /// The input given to the run.
    pub input: StageInput,
    report: Box<dyn Fn(StageUpdate) + Send + Sync>,
    log: Arc<Mutex<EventLog>>,
}

impl StageCx {
    /// Reports progress: step `step` of `total`.
    pub fn progress(&self, step: u32, total: u32, message: impl Into<String>) {
        (self.report)(StageUpdate::Progress {
            run: self.run.clone(),
            stage: self.stage.clone(),
            step,
            total,
            message: message.into(),
        });
    }

    /// Records one of the stage's own events (`intake.source_added`…) in the project's log, tagged
    /// with this stage and run. A failed write is reported by the next append; the run goes on.
    pub fn record(&self, ev: NewEvent) {
        let mut ev = ev;
        if ev.stage.is_none() {
            ev.stage = Some(self.stage.clone());
        }
        if let Some(o) = ev.payload.as_object_mut() {
            o.entry("run").or_insert_with(|| json!(self.run));
        }
        if let Ok(l) = self.log.lock() {
            let _ = l.append(ev);
        }
    }

    /// Where this run keeps its files, created on first use: `.nasaq/local/runs/<run>/` (not
    /// committed).
    pub fn run_dir(&self) -> std::io::Result<PathBuf> {
        nasaq_storage::local_dir(&self.root, &format!("runs/{}", self.run))
    }
}

/// The stages, in pipeline order.
pub struct Pipeline {
    stages: Vec<Arc<dyn Stage>>,
}

impl Default for Pipeline {
    fn default() -> Self {
        Self::builtin()
    }
}

impl Pipeline {
    /// The planned stages (istilam, plan, assign, init, build; not built yet) and the dummy test stage. The
    /// application swaps in the stages it builds with [`Pipeline::replace`].
    pub fn builtin() -> Self {
        let planned = [
            (
                "istilam",
                "Intake · Istilam",
                &["request", "files"][..],
                &["request", "sources", "project-state"][..],
                None,
            ),
            (
                "plan",
                "Plan · Al-Mukhattit",
                &["request", "sources", "capabilities", "project-state"][..],
                &["mimar"][..],
                Some(("G1", "Approve the plan")),
            ),
            (
                "assign",
                "Assign · Al-Muwazzi",
                &["mimar", "warsha-catalog", "model-registry", "policy", "budget"][..],
                &["mimar-plus"][..],
                Some(("G2", "Approve the assignment and budget")),
            ),
            (
                "init",
                "Initialize · Al-Muassis",
                &["mimar-plus", "project-settings"][..],
                &["env", "readiness-report"][..],
                Some(("G3", "Approve the environment plan")),
            ),
            (
                "build",
                "Build · Al-Banna",
                &["mimar-plus", "env", "readiness-report"][..],
                &["code", "evidence"][..],
                Some(("B", "Review the brick")),
            ),
        ];
        let mut stages: Vec<Arc<dyn Stage>> = planned
            .into_iter()
            .map(|(id, title, consumes, produces, gate)| {
                Arc::new(Planned(StageInfo {
                    id: id.into(),
                    title: title.into(),
                    consumes: consumes.iter().map(|s| s.to_string()).collect(),
                    produces: produces.iter().map(|s| s.to_string()).collect(),
                    gate: gate.map(|(id, title)| GateSpec { id: id.into(), title: title.into() }),
                    available: false,
                })) as Arc<dyn Stage>
            })
            .collect();
        stages.push(Arc::new(Dummy));
        Self { stages }
    }

    /// A pipeline of exactly these stages.
    pub fn with(stages: Vec<Arc<dyn Stage>>) -> Self {
        Self { stages }
    }

    /// Puts `stage` in the place of the stage with the same id (a planned one, usually), or at
    /// the end when there's none.
    pub fn replace(mut self, stage: Arc<dyn Stage>) -> Self {
        let id = stage.info().id;
        match self.stages.iter().position(|s| s.info().id == id) {
            Some(i) => self.stages[i] = stage,
            None => self.stages.push(stage),
        }
        self
    }

    /// Every stage, in order.
    pub fn list(&self) -> Vec<StageInfo> {
        self.stages.iter().map(|s| s.info()).collect()
    }

    /// The stage with this id.
    pub fn get(&self, id: &str) -> Option<Arc<dyn Stage>> {
        self.stages.iter().find(|s| s.info().id == id).cloned()
    }

    /// Checks that stage `id` exists and is built, so a caller can refuse a run before starting it.
    pub fn runnable(&self, id: &str) -> Result<(), PipelineError> {
        match self.get(id) {
            None => Err(PipelineError::UnknownStage(id.into())),
            Some(s) if !s.info().available => Err(PipelineError::NotAvailable(id.into())),
            Some(_) => Ok(()),
        }
    }

    /// Runs stage `id` in `root` as run `run` (from [`new_run_id`]): records each update in `log`
    /// and passes it to `on_update`. Returns the run id and the outcome.
    #[allow(clippy::too_many_arguments)]
    pub async fn run(
        &self,
        run: String,
        id: &str,
        input: StageInput,
        root: &Path,
        log: Arc<Mutex<EventLog>>,
        on_update: impl Fn(&StageUpdate) + Send + Sync + 'static,
    ) -> Result<(String, StageOutcome), PipelineError> {
        self.runnable(id)?;
        let stage = self.get(id).ok_or_else(|| PipelineError::UnknownStage(id.into()))?;
        let emit = {
            let log = log.clone();
            move |u: StageUpdate| {
                if let Ok(l) = log.lock() {
                    // A failed write is reported by the next append; the run goes on.
                    let _ = l.append(u.event());
                }
                on_update(&u);
            }
        };
        let cx = StageCx {
            root: root.to_path_buf(),
            run: run.clone(),
            stage: id.to_string(),
            input,
            report: Box::new(emit),
            log,
        };
        (cx.report)(StageUpdate::Started { run: run.clone(), stage: id.into() });
        let outcome = stage.run(&cx).await;
        (cx.report)(StageUpdate::Finished { run: run.clone(), stage: id.into(), outcome: outcome.clone() });
        Ok((run, outcome))
    }
}

/// A stage from the plan that isn't built yet: listed, not runnable.
struct Planned(StageInfo);

impl Stage for Planned {
    fn info(&self) -> StageInfo {
        self.0.clone()
    }

    fn run<'a>(&'a self, _cx: &'a StageCx) -> BoxFuture<'a, StageOutcome> {
        Box::pin(async move { StageOutcome::Failed { error: format!("stage `{}` isn't built yet", self.0.id) } })
    }
}

/// A new run id, `run-<ms since 1970, base 36>`: unique enough for one project, sorts by time.
pub fn new_run_id() -> String {
    let mut n = nasaq_storage::now_ms().max(0) as u64;
    let mut s = Vec::new();
    while n > 0 {
        s.push(b"0123456789abcdefghijklmnopqrstuvwxyz"[(n % 36) as usize]);
        n /= 36;
    }
    s.reverse();
    format!("run-{}", String::from_utf8(s).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn log() -> (tempfile::TempDir, Arc<Mutex<EventLog>>) {
        let dir = tempfile::tempdir().unwrap();
        let log = EventLog::open(&dir.path().join("events.sqlite")).unwrap();
        (dir, Arc::new(Mutex::new(log)))
    }

    #[test]
    fn lists_the_planned_stages_in_order_then_the_test_stage() {
        let stages = Pipeline::builtin().list();
        let ids: Vec<_> = stages.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["istilam", "plan", "assign", "init", "build", "dummy"]);
        assert!(stages[..5].iter().all(|s| !s.available));
        assert_eq!(stages[1].gate.as_ref().unwrap().id, "G1");
        assert!(stages[5].available);
    }

    #[tokio::test]
    async fn the_dummy_stage_reports_progress_writes_its_artifact_and_records_events() {
        let project = tempfile::tempdir().unwrap();
        let (_d, log) = log();
        let seen = Arc::new(Mutex::new(Vec::<Value>::new()));
        let sink = seen.clone();
        let (run, outcome) = Pipeline::builtin()
            .run(new_run_id(), "dummy", json!({ "delay_ms": 0, "steps": 3 }), project.path(), log.clone(), move |u| {
                sink.lock().unwrap().push(u.message())
            })
            .await
            .unwrap();

        let StageOutcome::Done { artifacts } = &outcome else { panic!("{outcome:?}") };
        assert_eq!(artifacts[0].path, format!(".nasaq/local/runs/{run}/hello.yaml"));
        let text = std::fs::read_to_string(project.path().join(&artifacts[0].path)).unwrap();
        assert!(text.contains(&format!("run: {run}")));
        let ignore = std::fs::read_to_string(project.path().join(".nasaq/local/.gitignore")).unwrap();
        assert!(ignore.lines().any(|l| l == "*"), "run files are never committed");

        let types: Vec<String> = seen.lock().unwrap().iter().map(|m| m["type"].as_str().unwrap().to_string()).collect();
        assert_eq!(types, ["stage_started", "stage_progress", "stage_progress", "stage_progress", "stage_finished"]);
        let last = seen.lock().unwrap().last().unwrap().clone();
        assert_eq!(last["outcome"], "done");
        assert_eq!(last["artifacts"][0], artifacts[0].path.as_str());

        let events = log.lock().unwrap().since(0, 50).unwrap();
        let kinds: Vec<_> = events.iter().map(|e| e.body.kind.as_str()).collect();
        assert_eq!(kinds, ["stage.started", "stage.progress", "stage.progress", "stage.progress", "stage.finished"]);
        assert!(events.iter().all(|e| e.body.stage.as_deref() == Some("dummy")));
        assert_eq!(events[4].body.payload["run"], run.as_str());
        assert_eq!(events[4].body.payload["outcome"], "done");
    }

    #[tokio::test]
    async fn the_dummy_stage_can_ask_and_fail_on_request() {
        let project = tempfile::tempdir().unwrap();
        let (_d, log) = log();
        let p = Pipeline::builtin();
        let (_, asked) = p
            .run(new_run_id(), "dummy", json!({ "delay_ms": 0, "ask": true }), project.path(), log.clone(), |_| {})
            .await
            .unwrap();
        assert_eq!(asked.name(), "needs_input");
        let (_, failed) = p
            .run(new_run_id(), "dummy", json!({ "delay_ms": 0, "fail": "boom" }), project.path(), log, |_| {})
            .await
            .unwrap();
        assert_eq!(failed, StageOutcome::Failed { error: "boom".into() });
    }

    #[tokio::test]
    async fn planned_and_unknown_stages_are_refused() {
        let project = tempfile::tempdir().unwrap();
        let (_d, log) = log();
        let p = Pipeline::builtin();
        let err = p.run(new_run_id(), "plan", Value::Null, project.path(), log.clone(), |_| {}).await.unwrap_err();
        assert!(matches!(err, PipelineError::NotAvailable(_)));
        let err = p.run(new_run_id(), "nope", Value::Null, project.path(), log.clone(), |_| {}).await.unwrap_err();
        assert!(matches!(err, PipelineError::UnknownStage(_)));
        assert!(log.lock().unwrap().since(0, 10).unwrap().is_empty(), "nothing recorded for a refused run");
    }

    /// A built `istilam` that records one event of its own.
    struct Built;

    impl Stage for Built {
        fn info(&self) -> StageInfo {
            StageInfo {
                id: "istilam".into(),
                title: "Intake".into(),
                consumes: Vec::new(),
                produces: Vec::new(),
                gate: None,
                available: true,
            }
        }

        fn run<'a>(&'a self, cx: &'a StageCx) -> BoxFuture<'a, StageOutcome> {
            Box::pin(async move {
                cx.record(NewEvent::new("intake.request_created").request("REQ-0001").payload(json!({ "n": 1 })));
                StageOutcome::Done { artifacts: Vec::new() }
            })
        }
    }

    #[tokio::test]
    async fn a_built_stage_replaces_the_planned_one_and_records_its_own_events() {
        let p = Pipeline::builtin().replace(Arc::new(Built));
        let ids: Vec<_> = p.list().into_iter().map(|s| s.id).collect();
        assert_eq!(ids, ["istilam", "plan", "assign", "init", "build", "dummy"], "same place");
        assert!(p.runnable("istilam").is_ok());
        let project = tempfile::tempdir().unwrap();
        let (_d, log) = log();
        let (run, _) = p.run(new_run_id(), "istilam", Value::Null, project.path(), log.clone(), |_| {}).await.unwrap();
        let events = log.lock().unwrap().since(0, 10).unwrap();
        let own = events.iter().find(|e| e.body.kind == "intake.request_created").expect("recorded");
        assert_eq!(own.body.stage.as_deref(), Some("istilam"));
        assert_eq!(own.body.request.as_deref(), Some("REQ-0001"));
        assert_eq!(own.body.payload["run"], run.as_str());
        let added = Pipeline::with(Vec::new()).replace(Arc::new(Built));
        assert_eq!(added.list().len(), 1, "added when there's nothing to replace");
    }

    #[test]
    fn run_ids_are_unique_enough_and_sortable() {
        let a = new_run_id();
        std::thread::sleep(std::time::Duration::from_millis(2));
        let b = new_run_id();
        assert!(a.starts_with("run-") && a < b, "{a} < {b}");
    }
}
