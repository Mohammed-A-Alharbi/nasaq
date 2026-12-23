//! Al-Banna, the builder, and the `build` stage (execution.md §3.2, §4–§6; ADR 0024).
//!
//! One brick at a time (M8, `mode: single`): [`Exec::start`] checks the start rules, opens a run
//! (`.nasaq/runs/RUN-NNNN/`, [`run`]) with its branch `nasaq/run-NNNN`, and [`Exec::advance`] moves
//! the brick through `ready → dispatched → building → verifying → in_review → done` (or `rework`,
//! `blocked`): a Git worktree on `nasaq/run-NNNN-<brick>` ([`git`]), a context pack built by code
//! ([`context`]), the builder's agent loop with the brick's write scope, limits and checkpoint
//! commits ([`builder`]), verification through Al-Mudaqqiq in a clean checkout ([`verify`]), the
//! B-gates and the merge into the run branch. Models, approvals, the project snapshot and live
//! messages come from the application through [`ExecHost`].
//!
//! When a run ends, [`report`] writes its metrics and report (Reflection) and [`deliver`] opens G4:
//! merge into the target or a pull request. [`reviews`] records the minutes of every B-gate a
//! person decides, against the day's review capacity (M10, ADR 0026).
//!
//! On the container tier [`tier`] runs each attempt's commands and checks in the project's
//! container, and [`notice`] turns what needs a person into `run_notice` and an OS notification
//! (M11, ADR 0028).

pub mod builder;
pub mod context;
pub mod costs;
pub mod deliver;
pub mod engine;
pub mod git;
pub mod meter;
pub mod notice;
pub mod outputs;
pub mod report;
pub mod reviews;
pub mod run;
pub mod settings;
pub mod stage;
pub mod tier;
pub mod verify;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures_util::future::BoxFuture;
use nasaq_agent_runtime::Model;
use nasaq_domain::NewEvent;
use nasaq_intake::state::ProjectState;
use nasaq_policy::{Mode, Policy};
use nasaq_providers::Price;
use serde_json::Value;

pub use costs::RunCosts;
pub use engine::{Decide, Exec, Merged, Preflight, Shared, StartOptions, by_person};
pub use nasaq_agent_runtime::{Approval, ApprovalRequest};
pub use run::{BrickRun, BrickState, Run, RunStatus, RunStore};

/// Why an execution command failed. [`ExecError::code`] is the protocol's error code.
#[derive(Debug, thiserror::Error)]
pub enum ExecError {
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: std::io::Error },
    #[error("{path}: {message}")]
    Parse { path: PathBuf, message: String },
    #[error(transparent)]
    Storage(#[from] nasaq_storage::StorageError),
    #[error(transparent)]
    Mimar(#[from] nasaq_mimar::MimarError),
    #[error(transparent)]
    Verify(#[from] nasaq_mudaqqiq::VerifyError),
    #[error("{0}")]
    Git(String),
    /// A start rule isn't met (the reasons, one per line).
    #[error("{0}")]
    Failed(String),
    #[error("{0}")]
    Busy(String),
    #[error("{0}")]
    NotAllowed(String),
    #[error("{0}")]
    Conflict(String),
    #[error("no run {0}")]
    NoRun(String),
    #[error("{0}")]
    Model(String),
}

impl ExecError {
    /// An I/O error on `path`.
    pub fn io(path: &Path, source: std::io::Error) -> Self {
        Self::Io { path: path.to_path_buf(), source }
    }

    /// The protocol's error code: `failed`, `busy`, `not_allowed` or `conflict`.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Busy(_) => "busy",
            Self::NotAllowed(_) => "not_allowed",
            Self::Conflict(_) => "conflict",
            _ => "failed",
        }
    }
}

/// A connected model for the builder.
#[derive(Clone)]
pub struct BuilderModel {
    pub model: Arc<dyn Model>,
    /// The id sent to the provider.
    pub id: String,
    /// Its price, to meter the cost cap (`None`: unpriced, the cap can't be enforced).
    pub price: Option<Price>,
}

/// The reviewer's structured answer.
#[derive(Debug, Clone)]
pub struct ReviewAnswer {
    pub output: Value,
    /// The model that answered (`provider:model`).
    pub model: String,
    pub cost_usd: Option<f64>,
    pub input_tokens: u64,
    pub output_tokens: u64,
}

/// What the application gives execution: models, the project's state, policy, approvals, and
/// where live messages and events go.
pub trait ExecHost: Send + Sync {
    /// The project's state now (reconcile).
    fn snapshot<'a>(&'a self, root: &'a Path) -> BoxFuture<'a, Result<ProjectState, String>>;

    /// Connects `binding` (`provider:model`) for the builder.
    fn connect<'a>(&'a self, binding: &'a str) -> BoxFuture<'a, Result<BuilderModel, String>>;

    /// Runs the `mudaqqiq` role on `binding` with `input`.
    fn review<'a>(
        &'a self,
        root: &'a Path,
        binding: &'a str,
        input: String,
    ) -> BoxFuture<'a, Result<ReviewAnswer, String>>;

    /// The connected models, `provider:model`, in route order (to find a reviewer).
    fn models(&self, root: &Path) -> Vec<String>;

    /// The project's permission policy in `mode`.
    fn policy(&self, root: &Path, mode: Mode) -> Result<Policy, String>;

    /// A live protocol message.
    fn emit(&self, msg: Value);

    /// An event for the project's log.
    fn log(&self, root: &Path, ev: NewEvent);

    /// Asks a person to approve a builder's action in `ask` mode (`id` names the request).
    fn approve<'a>(
        &'a self,
        run: &'a str,
        brick: &'a str,
        id: &'a str,
        req: &'a ApprovalRequest,
    ) -> BoxFuture<'a, Approval>;

    /// Capability tools' broker for a builder in project `root`: connections, models and the
    /// project's cloud policy for web search, fetch and the rest (`None`: local tools only).
    fn broker(&self, _root: &Path) -> Option<Arc<dyn nasaq_tools::Broker>> {
        None
    }

    /// The values of connection `id` (secrets included), for a brick whose MIMAR+ lists it; `None`
    /// when it isn't set up.
    fn connection(&self, _id: &str) -> Option<std::collections::BTreeMap<String, String>> {
        None
    }

    /// The container runtime for the container tier (`docker` or `podman`, and how to run it), or
    /// `None` when none answers. Asked only when a project's tier is `container`.
    fn container_runtime<'a>(&'a self) -> BoxFuture<'a, Option<(String, Arc<dyn nasaq_tools::sandbox::Runtime>)>> {
        Box::pin(tier::detect())
    }

    /// Shows `notice` as an OS notification when the person's settings allow it; returns what
    /// happened: `shown`, `off` or `unavailable`. Never waits for the notification.
    fn notify(&self, _root: &Path, _notice: &notice::Notice) -> String {
        "off".into()
    }

    /// Plays interface sound `name` (`nasaq_platform::sound::NAMES`) when the person's `sound`
    /// setting allows it; returns what happened: `played`, `off` or `unavailable`. Never waits.
    fn sound(&self, _root: &Path, _name: &str) -> String {
        "off".into()
    }
}

/// `<data>/worktrees/<project-key>/`: where a project's brick worktrees live.
pub fn worktrees_dir(root: &Path) -> Result<PathBuf, ExecError> {
    let data = nasaq_platform::paths::data_dir().map_err(|e| ExecError::Git(e.to_string()))?;
    Ok(data.join("worktrees").join(nasaq_projects::key(root)))
}
