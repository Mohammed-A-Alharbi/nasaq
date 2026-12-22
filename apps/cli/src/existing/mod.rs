//! Existing projects in the app (pipeline.md §9): reconcile for intake, the `istilam` role as the
//! classifier's fallback, the request flow over the app's pipeline, adoption, the history, the
//! `nasaq reconcile|impact|flow|adopt|history` commands and the engine protocol's commands for them.

pub mod api;
pub mod cli;

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use anyhow::{Result, anyhow};
use futures_util::future::BoxFuture;
use nasaq_domain::Value;
use nasaq_domain::stage::StageOutcome;
use nasaq_existing::flow::{self, Runner, StageRun};
use nasaq_existing::reconcile::Reconciler;
use nasaq_intake::{Classifier, Gate, Store, TypeAnswer};
use nasaq_pipeline::{Pipeline, StageUpdate};
use serde_json::json;

use crate::config::Config;

/// Reconcile with this app's computer and model pool.
pub fn reconciler(http: &reqwest::Client) -> Reconciler {
    Reconciler { host: Arc::new(crate::muassis::AppHost::new(http)), pool: Some(Arc::new(crate::assign::AppEnv)) }
}

/// The `reconcile` message's state for `root`; with `codemap`, the code map is written too.
pub async fn reconcile_value(root: &Path, http: &reqwest::Client, codemap: bool) -> Result<Value> {
    let host = crate::muassis::AppHost::new(http);
    let state = nasaq_existing::reconcile::reconcile(root, &host, Some(&crate::assign::AppEnv)).await?;
    let mut v = json!({ "type": "reconcile", "state": state });
    if codemap && root.join(".nasaq").is_dir() {
        v["codemap"] = json!(nasaq_existing::codemap::write(root)?);
    }
    Ok(v)
}

/// The `istilam` role, asked about a type no rule decided.
pub struct RoleClassifier {
    pub http: reqwest::Client,
}

impl Classifier for RoleClassifier {
    fn local(&self, root: &Path) -> Option<bool> {
        let cfg = Config::load().ok()?;
        let def = nasaq_roles::get("istilam").ok()?;
        let layers = crate::roles::layers(&cfg, root, Default::default()).ok()?;
        let r = crate::roles::resolve(&cfg, &layers, &def).ok()?;
        let p = cfg.find(&r.provider).or_else(|| cfg.providers.iter().find(|p| p.manifest_id == r.provider))?;
        Some(crate::capabilities::is_local(p))
    }

    fn classify<'a>(&'a self, root: &'a Path, prompt: &'a str) -> BoxFuture<'a, Result<TypeAnswer, String>> {
        Box::pin(async move {
            let def = nasaq_roles::get("istilam").map_err(|e| e.to_string())?;
            let out =
                crate::roles::run_def(&self.http, root, def, prompt, None, json!({ "purpose": "classify" }), |_| {})
                    .await
                    .map_err(|e| format!("{e:#}"))?;
            let run = out.run.map_err(|e| e.to_string())?;
            Ok(TypeAnswer {
                kind: run.output["type"].as_str().unwrap_or_default().to_string(),
                reason: run.output["reason"].as_str().unwrap_or_default().to_string(),
                model: format!("{}:{}", out.resolved.provider, out.resolved.model),
                cost_usd: out.cost_usd,
            })
        })
    }
}

/// The model time and cost of the `role.finished` events after `seq`.
fn model_time(root: &Path, seq: u64) -> (u64, Option<f64>) {
    let Ok(log) = crate::store::events(root) else { return (0, None) };
    let mut ms = 0;
    let mut cost: Option<f64> = None;
    for e in log.since(seq, 5000).unwrap_or_default() {
        if e.body.kind == "role.finished" {
            ms += e.body.payload["ms"].as_u64().unwrap_or(0);
            if let Some(c) = e.body.payload["cost_usd"].as_f64() {
                cost = Some(cost.unwrap_or(0.0) + c);
            }
        }
    }
    (ms, cost)
}

/// Runs stages of the app's pipeline in this process, passing their updates to `on_update`.
pub struct AppRunner {
    root: std::path::PathBuf,
    pipeline: Pipeline,
    on_update: Arc<dyn Fn(&StageUpdate) + Send + Sync>,
}

impl AppRunner {
    /// The runner for `root` (G0 answered by `gate`; `sink` hears the environment steps).
    pub fn new(
        root: &Path,
        http: &reqwest::Client,
        gate: Arc<dyn Gate>,
        sink: Option<nasaq_muassis::stage::Sink>,
        on_update: Arc<dyn Fn(&StageUpdate) + Send + Sync>,
    ) -> Self {
        let pipeline = crate::intake::pipeline(root, http, gate).replace(Arc::new(crate::muassis::stage(http, sink)));
        Self { root: root.to_path_buf(), pipeline, on_update }
    }

    async fn go(&self, stage: &str, input: Value) -> Result<StageRun, String> {
        let log = crate::store::events(&self.root).map_err(|e| format!("{e:#}"))?;
        let seq = log.latest_seq().unwrap_or(0);
        let log = Arc::new(Mutex::new(log));
        let f = self.on_update.clone();
        let (_, outcome) = self
            .pipeline
            .run(nasaq_pipeline::new_run_id(), stage, input, &self.root, log, move |u| f(u))
            .await
            .map_err(|e| e.to_string())?;
        let (model_ms, cost_usd) = model_time(&self.root, seq);
        Ok(StageRun { outcome, model_ms, cost_usd })
    }
}

impl Runner for AppRunner {
    fn run<'a>(&'a self, stage: &'a str, input: Value) -> BoxFuture<'a, Result<StageRun, String>> {
        Box::pin(self.go(stage, input))
    }
}

/// What a flow starts from: a request that exists, or text intake takes first.
pub enum Start {
    Request(String),
    /// The `submit_task` fields (`text`, `attachments`, `preferences`).
    Text(Value),
}

/// A new flow id.
pub fn flow_id() -> String {
    format!("flow-{}", nasaq_pipeline::new_run_id())
}

/// Runs a flow `id`: intake first for [`Start::Text`], then plan, assign and init as far as the gates
/// let it. `on_step` hears each step, with the request.
pub async fn run_flow(
    root: &Path,
    runner: &AppRunner,
    id: &str,
    start: Start,
    opts: flow::Options,
    on_step: &(dyn Fn(&str, &flow::Step) + Sync),
) -> Result<flow::Flow> {
    let log = crate::plan::recorder(root);
    let (request, first) = match start {
        Start::Request(r) => (nasaq_intake::store::normalize_request_id(&r), None),
        Start::Text(cmd) => {
            let store = Store::new(root);
            let req = store.reserve_request_id()?;
            let input = crate::intake::api::stage_input(root, &cmd, &req);
            let t = Instant::now();
            let run = runner.go("istilam", input).await.map_err(|e| anyhow!(e))?;
            let ms = t.elapsed().as_millis() as u64;
            let step = flow::Step::ran("istilam", &run.outcome, ms, run.model_ms, run.cost_usd);
            if let StageOutcome::Failed { error } = &run.outcome {
                return Err(anyhow!("intake failed: {error}"));
            }
            (req, Some(step))
        }
    };
    let record = |e: nasaq_domain::NewEvent| log(e);
    Ok(flow::run(root, runner, id, &request, first, opts, on_step, &record).await?)
}

/// The `classification` message: the rules on `text` with this project's state, saving nothing
/// and asking no model.
pub async fn classify_value(root: &Path, http: &reqwest::Client, text: &str) -> Result<Value> {
    let state = if root.join(".nasaq").is_dir() {
        let host = crate::muassis::AppHost::new(http);
        nasaq_existing::reconcile::reconcile(root, &host, None).await.ok()
    } else {
        None
    };
    let outline = state.as_ref().map(|s| s.outline.clone()).unwrap_or_default();
    // As intake: a folder with nothing but NASAQ's and Git's files has no code yet.
    let empty = std::fs::read_dir(root)
        .map(|rd| {
            rd.flatten().all(|e| matches!(e.file_name().to_string_lossy().as_ref(), ".nasaq" | ".git" | ".gitignore"))
        })
        .unwrap_or(false);
    let mode = nasaq_intake::PlanningMode::Auto;
    let (mut c, _) = nasaq_intake::classify::classify_rules(
        text,
        mode,
        nasaq_intake::classify::Context {
            sources: &[],
            empty_project: empty,
            outline: &outline,
            files: Some(nasaq_intake::classify::project_files(root, 10_000)),
        },
    );
    let (lane, why) = nasaq_intake::lane::decide(
        &c,
        state.as_ref().filter(|s| s.project != nasaq_intake::ProjectKind::Unknown),
        &crate::intake::submitter(),
        &nasaq_intake::FastLaneSettings::load(root),
    );
    c.lane = lane;
    c.lane_why = why;
    Ok(json!({ "type": "classification", "classification": c.full(), "saved": false }))
}

/// The `impact` message for `request`: the saved impact, else worked out now from the live plan.
pub fn impact_value(root: &Path, request: &str) -> Result<Value> {
    let request = nasaq_intake::store::normalize_request_id(request);
    if let Some(i) = nasaq_planner::impact::load(root, &request)? {
        return Ok(json!({ "type": "impact", "request": request, "impact": i, "saved": true }));
    }
    let store = Store::new(root);
    let r = store.load_request(&request)?;
    let c = store.load_classification(&request)?;
    let Some(live) = nasaq_mimar::PlanStore::new(root).live()? else {
        return Ok(json!({ "type": "impact", "request": request, "impact": null, "saved": false }));
    };
    let files = nasaq_existing::codemap::paths(root).unwrap_or_else(|| nasaq_intake::discover::files(root).0);
    let i = nasaq_planner::impact::analyze(&request, &r.text, c.as_ref(), &live, &files);
    Ok(json!({ "type": "impact", "request": request, "impact": i, "saved": false }))
}

/// The adoption store for `root` in NASAQ's data folder.
pub fn adopt_store(root: &Path) -> Result<nasaq_existing::adopt::AdoptStore> {
    Ok(nasaq_existing::adopt::AdoptStore::new(&crate::store::data_dir()?, &crate::store::project_key(root)))
}

/// Registers `root` as a project (writes `.nasaq/project.toml`).
pub fn register(root: &Path) -> std::result::Result<(), String> {
    crate::store::registry().and_then(|r| Ok(r.add(root)?)).map(|_| ()).map_err(|e| format!("{e:#}"))
}

/// After an approved adoption: the environment plan (planned only: adoption installs nothing;
/// applying it is `env_apply` after G3), then the baseline commit. Returns the `env`, `baseline`
/// and `baseline_error` fields of `adopted`.
pub async fn after_adoption(root: &Path, http: &reqwest::Client, written: &[String]) -> Value {
    let host = crate::muassis::AppHost::new(http);
    let record = crate::plan::recorder(root);
    let env = match nasaq_muassis::apply::plan_now(root, &host, false, &record).await {
        Ok(planned) => {
            let v = nasaq_muassis::gate::view(root).ok();
            json!({ "plan": planned.plan.id, "steps": planned.plan.steps.len(),
                    "gate": v.as_ref().map(|v| v.status.name()), "auto": v.as_ref().map(|v| v.auto),
                    "diff": nasaq_muassis::plan::diff_lines(&planned.plan) })
        }
        Err(e) => json!({ "error": e.to_string() }),
    };
    let (baseline, why) = match nasaq_existing::adopt::baseline(root, &host, written).await {
        Ok(h) => (h, None),
        Err(e) => (None, Some(e)),
    };
    json!({ "env": env, "baseline": baseline, "baseline_error": why })
}
