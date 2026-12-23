//! Execution in the app (execution.md, M8): the [`ExecHost`] that gives `nasaq-banna` this app's
//! models, reconcile, policy, approvals and event log, the `nasaq run|brick|review` commands
//! ([`cli`]) and the engine protocol's execution commands ([`api`]).

pub mod api;
pub mod cli;
pub mod waves;

use std::collections::HashMap;
use std::io::IsTerminal;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use futures_util::future::BoxFuture;
use nasaq_agent_runtime::{Approval, ApprovalRequest, GatewayModel};
use nasaq_banna::{BuilderModel, ExecHost, ReviewAnswer};
use nasaq_domain::{NewEvent, Value};
use nasaq_intake::state::ProjectState;
use nasaq_policy::{Mode, Policy};
use nasaq_roles::Binding;
use serde_json::json;
use tokio::sync::oneshot;

use crate::config::Config;

/// One engine's execution state: whether a brick is being advanced, and the builder's actions
/// waiting for a person (`ask` mode).
#[derive(Default)]
pub struct Slot {
    pub running: Arc<AtomicBool>,
    approvals: Mutex<HashMap<String, oneshot::Sender<Approval>>>,
    /// Waves runs this engine is attached to: the task that copies each one's live log here.
    pub attached: Mutex<HashMap<String, tokio::task::AbortHandle>>,
}

impl Slot {
    fn key(run: &str, brick: &str, id: &str) -> String {
        format!("{run}/{brick}/{id}")
    }

    /// Answers a waiting approval; `false` when there's none with this id.
    pub fn answer(&self, run: &str, brick: &str, id: &str, a: Approval) -> bool {
        let tx = self.approvals.lock().ok().and_then(|mut m| m.remove(&Self::key(run, brick, id)));
        match tx {
            Some(tx) => tx.send(a).is_ok(),
            None => false,
        }
    }
}

/// How live messages are shown.
pub type Sink = Arc<dyn Fn(Value) + Send + Sync>;

/// The app's side of execution.
pub struct AppExec {
    http: reqwest::Client,
    sink: Sink,
    slot: Arc<Slot>,
    /// Approvals are asked in the terminal (else they wait for `approve_build_step`).
    terminal: bool,
    /// The run sounds (never the same one twice within 300 ms).
    player: nasaq_platform::sound::Player,
}

impl AppExec {
    /// For the engine protocol: messages go to `sink`, approvals wait in `slot`.
    pub fn serve(http: &reqwest::Client, sink: Sink, slot: Arc<Slot>) -> Arc<Self> {
        Arc::new(Self { http: http.clone(), sink, slot, terminal: false, player: Default::default() })
    }

    /// For a terminal command.
    pub fn terminal(http: &reqwest::Client, sink: Sink) -> Arc<Self> {
        Arc::new(Self {
            http: http.clone(),
            sink,
            slot: Arc::new(Slot::default()),
            terminal: true,
            player: Default::default(),
        })
    }
}

/// The provider connection and model for `binding` (`provider:model`).
fn find(cfg: &Config, binding: &str) -> Result<(crate::config::ProviderConnection, String), String> {
    let (provider, model) = match Binding::parse(binding)? {
        Binding::Model { provider, model } => (provider, model),
        Binding::Route(r) => return Err(format!("`route:{r}` isn't a model; assign the brick again")),
    };
    let p = cfg
        .find(&provider)
        .or_else(|| cfg.providers.iter().find(|p| p.manifest_id == provider))
        .ok_or_else(|| format!("{provider} isn't connected"))?;
    Ok((p.clone(), model))
}

/// The connected models in route order (`fast`, `balanced`, `smart`, then the others).
pub fn route_models(root: &Path) -> Vec<String> {
    let Ok(cfg) = Config::load() else { return Vec::new() };
    let Ok(layers) = crate::roles::layers(&cfg, root, Default::default()) else { return Vec::new() };
    let mut names: Vec<String> = ["fast", "balanced", "smart"].iter().map(|s| s.to_string()).collect();
    for r in layers.set_routes().keys().chain(layers.auto.keys()) {
        if !names.contains(r) {
            names.push(r.clone());
        }
    }
    let mut out: Vec<String> = Vec::new();
    for r in names {
        if let Some(Binding::Model { provider, model }) = layers.route(&r) {
            let b = format!("{provider}:{model}");
            if !out.contains(&b) {
                out.push(b);
            }
        }
    }
    out
}

impl ExecHost for AppExec {
    fn snapshot<'a>(&'a self, root: &'a Path) -> BoxFuture<'a, Result<ProjectState, String>> {
        Box::pin(async move {
            let host = crate::muassis::AppHost::new(&self.http);
            nasaq_existing::reconcile::reconcile(root, &host, Some(&crate::assign::AppEnv))
                .await
                .map_err(|e| e.to_string())
        })
    }

    fn connect<'a>(&'a self, binding: &'a str) -> BoxFuture<'a, Result<BuilderModel, String>> {
        Box::pin(async move {
            let cfg = Config::load().map_err(|e| format!("{e:#}"))?;
            let (p, model) = find(&cfg, binding)?;
            let conn = crate::provider::connect(&p).map_err(|e| format!("{e:#}"))?;
            let info = crate::pricing::resolve(&self.http, &p, &conn, &model).await;
            Ok(BuilderModel {
                model: Arc::new(GatewayModel { http: self.http.clone(), conn }),
                id: model,
                price: info.price,
            })
        })
    }

    fn review<'a>(
        &'a self,
        root: &'a Path,
        binding: &'a str,
        input: String,
    ) -> BoxFuture<'a, Result<ReviewAnswer, String>> {
        Box::pin(async move {
            let def = nasaq_roles::get("mudaqqiq").map_err(|e| e.to_string())?;
            let out = crate::roles::run_def(
                &self.http,
                root,
                def,
                &input,
                Some(binding),
                json!({ "purpose": "review" }),
                |_| {},
            )
            .await
            .map_err(|e| format!("{e:#}"))?;
            let model = format!("{}:{}", out.resolved.provider, out.resolved.model);
            let run = out.run.map_err(|e| e.to_string())?;
            Ok(ReviewAnswer {
                output: run.output,
                cost_usd: out.cost_usd,
                input_tokens: run.usage.input_tokens,
                output_tokens: run.usage.output_tokens,
                model,
            })
        })
    }

    fn models(&self, root: &Path) -> Vec<String> {
        route_models(root)
    }

    fn policy(&self, root: &Path, mode: Mode) -> Result<Policy, String> {
        let user = crate::config::defaults_file("policy.toml").ok();
        Policy::load_layered(user.as_deref(), root, Some(mode)).map_err(|e| e.to_string())
    }

    fn emit(&self, msg: Value) {
        (self.sink)(msg);
    }

    fn log(&self, root: &Path, ev: NewEvent) {
        if let Ok(log) = crate::store::events(root) {
            let _ = log.append(ev);
        }
    }

    fn approve<'a>(
        &'a self,
        run: &'a str,
        brick: &'a str,
        id: &'a str,
        req: &'a ApprovalRequest,
    ) -> BoxFuture<'a, Approval> {
        Box::pin(async move {
            if self.terminal {
                if !std::io::stdin().is_terminal() {
                    return Approval::Deny {
                        feedback: Some(
                            "no one can approve here: the brick runs in `ask` mode without a terminal".into(),
                        ),
                    };
                }
                let subject = match &req.subject {
                    nasaq_domain::Subject::None => String::new(),
                    nasaq_domain::Subject::Path(p) | nasaq_domain::Subject::Command(p) => p.clone(),
                };
                eprint!("  allow {} {subject} ({})? [y]es / [a]lways / [n]o: ", req.tool, req.reason);
                let answer = tokio::task::spawn_blocking(|| {
                    let mut line = String::new();
                    std::io::stdin().read_line(&mut line).map(|_| line).unwrap_or_default()
                })
                .await
                .unwrap_or_default();
                return match answer.trim().to_ascii_lowercase().as_str() {
                    "y" | "yes" => Approval::Once,
                    "a" | "always" => Approval::Always,
                    _ => Approval::Deny { feedback: None },
                };
            }
            let (tx, rx) = oneshot::channel();
            if let Ok(mut m) = self.slot.approvals.lock() {
                m.insert(Slot::key(run, brick, id), tx);
            }
            rx.await.unwrap_or(Approval::Deny { feedback: Some("the approval was dropped".into()) })
        })
    }

    /// The same broker the plain agent has: the project's connections, models and cloud policy,
    /// so a brick that needs web search or fetch can use them (b06: every fetch was refused as
    /// `cloud: never` because builders had no broker).
    fn broker(&self, root: &Path) -> Option<Arc<dyn nasaq_tools::Broker>> {
        Some(crate::capabilities::AppBroker::new(root, &self.http, None))
    }

    fn connection(&self, id: &str) -> Option<std::collections::BTreeMap<String, String>> {
        Config::load().ok()?.connections.get(id)?.load(id)
    }

    fn notify(&self, root: &Path, notice: &nasaq_banna::notice::Notice) -> String {
        if nasaq_platform::notify::off_by_env() {
            return "off".into();
        }
        let setting = crate::settings_api::notify_setting(root);
        if !nasaq_banna::notice::enabled(setting.as_deref(), &notice.kind) {
            return "off".into();
        }
        nasaq_platform::notify::show(&notice.title, &notice.body).name().into()
    }

    fn sound(&self, root: &Path, name: &str) -> String {
        crate::settings_api::play_sound(&self.player, root, name).name().into()
    }
}

impl nasaq_munassiq::CoordHost for AppExec {
    fn judge<'a>(
        &'a self,
        root: &'a Path,
        binding: &'a str,
        input: String,
    ) -> BoxFuture<'a, Result<ReviewAnswer, String>> {
        Box::pin(async move {
            let def = nasaq_roles::get("munassiq").map_err(|e| e.to_string())?;
            let out = crate::roles::run_def(
                &self.http,
                root,
                def,
                &input,
                Some(binding),
                json!({ "purpose": "coordinate" }),
                |_| {},
            )
            .await
            .map_err(|e| format!("{e:#}"))?;
            let model = format!("{}:{}", out.resolved.provider, out.resolved.model);
            let run = out.run.map_err(|e| e.to_string())?;
            Ok(ReviewAnswer {
                output: run.output,
                cost_usd: out.cost_usd,
                input_tokens: run.usage.input_tokens,
                output_tokens: run.usage.output_tokens,
                model,
            })
        })
    }

    fn propose_plan<'a>(
        &'a self,
        root: &'a Path,
        instruction: String,
        nodes: Vec<String>,
    ) -> BoxFuture<'a, Result<nasaq_munassiq::Planned, String>> {
        Box::pin(async move {
            let model = crate::plan::RoleModel::new(&self.http);
            let record = crate::plan::recorder(root);
            nasaq_planner::propose::propose(root, &model, &instruction, &nodes, &record)
                .await
                .map(|p| nasaq_munassiq::Planned { id: p.id, model: p.model, cost_usd: p.cost_usd })
                .map_err(|e| e.to_string())
        })
    }

    fn route_model(&self, root: &Path, route: &str) -> Option<String> {
        let cfg = Config::load().ok()?;
        let layers = crate::roles::layers(&cfg, root, Default::default()).ok()?;
        match layers.route(route)? {
            Binding::Model { provider, model } => Some(format!("{provider}:{model}")),
            Binding::Route(_) => None,
        }
    }

    fn answer(&self, run: &str, brick: &str, id: &str, approval: Approval) -> bool {
        self.slot.answer(run, brick, id, approval)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nasaq_banna::ExecHost;

    #[test]
    fn a_builder_gets_the_projects_capability_broker() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".nasaq")).unwrap();
        std::fs::write(dir.path().join(".nasaq/project.toml"), "[capabilities]\ncloud = \"allow\"\n").unwrap();
        let host = AppExec::terminal(&reqwest::Client::new(), Arc::new(|_| {}));
        let broker = host.broker(dir.path()).expect("builders get a broker, as the plain agent does");
        assert_eq!(broker.cloud(), nasaq_warsha::CloudPolicy::Allow);
    }
}
