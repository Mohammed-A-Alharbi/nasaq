//! The MIMAR+ file (pipeline.md §7.4): what Al-Muwazzi decided for each brick of a plan revision.
//! It references bricks by code and never copies plan content, so the plan and MIMAR+ can't
//! disagree about what a brick is.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Schema version of `mimar-plus.yaml`.
pub const MIMAR_PLUS_SCHEMA: u32 = 1;

/// The assigner role's id and version, as recorded in `meta.assigner.role`.
pub const ROLE: &str = "muwazzi@1";

/// The coordinator role (Al-Munassiq).
pub const COORDINATOR: &str = "munassiq@1";

/// The routes by difficulty tier, cheapest first.
pub const TIERS: [&str; 3] = ["fast", "balanced", "smart"];

fn is_false(b: &bool) -> bool {
    !*b
}

/// One MIMAR+ revision.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MimarPlus {
    /// Schema version.
    pub mimar_plus: u32,
    pub meta: Meta,
    pub coordinator: Coordinator,
    pub budget: Budget,
    #[serde(default)]
    pub waves: Vec<Wave>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub added_dependencies: Vec<AddedDependency>,
    /// Bricks left out of this cycle (a `fewer_bricks` option).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deferred: Vec<String>,
    #[serde(default)]
    pub assignments: BTreeMap<String, Assignment>,
    pub requirements: Requirements,
    #[serde(default)]
    pub unassignable: Vec<Unassignable>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub send_back: Option<SendBack>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// Whether a revision can go to G2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    #[default]
    Ready,
    /// Some bricks are unassignable until the user acts.
    NeedsInput,
    /// Some bricks are too large or vague: back to the planner.
    SentBack,
}

impl State {
    /// The state's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::NeedsInput => "needs_input",
            Self::SentBack => "sent_back",
        }
    }
}

/// What made a revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CauseKind {
    #[default]
    Assign,
    Pin,
    Unpin,
    Reassign,
    Option,
    GateEdit,
}

impl CauseKind {
    /// The kind's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Assign => "assign",
            Self::Pin => "pin",
            Self::Unpin => "unpin",
            Self::Reassign => "reassign",
            Self::Option => "option",
            Self::GateEdit => "gate_edit",
        }
    }
}

/// Why a revision exists and who made it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cause {
    pub kind: CauseKind,
    /// `user:<name>`, `agent:<name>` or `role:muwazzi`.
    pub by: String,
    pub summary: String,
}

/// The model review of a run, for `meta.assigner`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssignerInfo {
    pub role: String,
    /// `provider:model` of the review call, `None` when none was made.
    pub model: Option<String>,
    /// Whether the review's answer was used.
    pub reviewed: bool,
    #[serde(default)]
    pub input_tokens: u64,
    #[serde(default)]
    pub output_tokens: u64,
    #[serde(default)]
    pub cost_usd: Option<f64>,
    /// Why the review call failed (the computed scores stand).
    #[serde(default)]
    pub error: Option<String>,
}

/// The revision's header.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Meta {
    pub rev: u32,
    pub parent_rev: Option<u32>,
    /// The plan revision assigned.
    pub plan_rev: u32,
    /// That revision's request.
    pub request: String,
    pub state: State,
    pub cause: Cause,
    pub assigner: AssignerInfo,
    pub created_unix: u64,
}

/// The coordinator model (Al-Munassiq), by plan size (pipeline.md §7.2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Coordinator {
    pub role: String,
    /// `None`: a single-agent run.
    pub route: Option<String>,
    pub resolved: Option<String>,
    pub reason: String,
}

/// Where the cost cap came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapSource {
    /// The request's `preferences.budget`.
    Request,
    /// `.nasaq/project.toml` `[budget]`.
    Project,
    /// The user's default for every project (`nasaq settings set budget_cap`).
    Default,
    /// A chosen `raise_cap` option.
    Option,
    #[default]
    None,
}

/// What an over-budget option does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OptionKind {
    CheaperRoutes,
    FewerBricks,
    RaiseCap,
}

/// A brick's route and model before or after an option.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RouteModel {
    pub route: Option<String>,
    pub model: Option<String>,
}

/// One brick moved to a cheaper route.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RouteChange {
    pub brick: String,
    pub from: RouteModel,
    pub to: RouteModel,
    pub saves_usd: f64,
}

/// A way back under the cap (pipeline.md §7.2, 8).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BudgetOption {
    /// `O1`, `O2`…
    pub id: String,
    pub kind: OptionKind,
    pub summary: String,
    /// The estimate with the option applied.
    pub estimated_usd: f64,
    pub saves_usd: f64,
    pub within_cap: bool,
    #[serde(default)]
    pub cap_usd: Option<f64>,
    #[serde(default)]
    pub defer: Vec<String>,
    #[serde(default)]
    pub changes: Vec<RouteChange>,
}

/// The cost of the plan against its caps.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Budget {
    pub ai_cost_usd_cap: Option<f64>,
    pub cap_source: CapSource,
    pub estimated_usd: f64,
    /// False when some bricks have no price.
    pub complete: bool,
    #[serde(default)]
    pub unpriced: Vec<String>,
    pub per_brick_cap_usd: Option<f64>,
    #[serde(default)]
    pub over_brick_cap: Vec<String>,
    pub max_parallel_agents: u32,
    pub review_min: u32,
    pub review_capacity_min: Option<u32>,
    pub over: bool,
    #[serde(default)]
    pub options: Vec<BudgetOption>,
}

/// A wave's kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WaveKind {
    Foundation,
    Parallel,
    Serial,
}

/// Bricks that run at the same time (mimar.md §6.5).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wave {
    /// `W0` (Asas), `W1`…
    pub id: String,
    pub kind: WaveKind,
    pub bricks: Vec<String>,
    pub review_min: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reasons: Vec<String>,
}

/// An order the waves added between two bricks whose touch sets overlap.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddedDependency {
    pub brick: String,
    pub after: String,
    pub reason: String,
}

/// The six difficulty factors (pipeline.md §7.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Factors {
    /// 0–2: mechanical edit … novel design.
    pub reasoning: u8,
    /// 0–2: one file … many files, shared interfaces.
    pub blast: u8,
    /// 0–1: a few files … large parts of the codebase.
    pub context: u8,
    /// 0–1: follows a pattern … no precedent.
    pub novelty: u8,
    /// 0–3: low … critical.
    pub risk: u8,
    /// 0–1: automated checks … human judgment only.
    pub verification: u8,
}

impl Factors {
    /// Their sum.
    pub fn sum(&self) -> u8 {
        self.reasoning + self.blast + self.context + self.novelty + self.risk + self.verification
    }
}

/// A score the model review moved.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Adjusted {
    /// −2…+2.
    pub by: i8,
    pub reason: String,
    pub model: String,
}

/// A brick's difficulty.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Difficulty {
    /// 1–10: the route is chosen by this.
    pub score: u8,
    /// The computed score, before the review.
    pub base: u8,
    pub factors: Factors,
    #[serde(default)]
    pub adjusted: Option<Adjusted>,
}

/// What happens after failed attempts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Escalate {
    pub after_failures: u32,
    /// The next route up, or `human`.
    pub to: String,
}

/// A brick's model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelChoice {
    /// `None` for a person.
    pub route: Option<String>,
    /// `provider:model`; `None` when no model qualifies (or a person does it).
    pub resolved: Option<String>,
    #[serde(default)]
    pub fallback: Vec<String>,
    pub escalate: Escalate,
    /// Set by hand: `route:<name>`, `provider:model` or `human`.
    #[serde(default)]
    pub pin: Option<String>,
    #[serde(default)]
    pub reasons: Vec<String>,
}

/// The expected spend of one brick (formula in ADR 0020).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CostEstimate {
    pub ai_turns: u32,
    pub input_tokens: u64,
    pub cached_input_tokens: u64,
    pub output_tokens: u64,
    pub model_usd: Option<f64>,
    pub verifier_usd: Option<f64>,
    /// Their sum; `None` when either price is unknown.
    pub ai_cost_usd: Option<f64>,
}

/// The reviewer of a brick's result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Verifier {
    pub agent: String,
    pub route: String,
    pub resolved: Option<String>,
    /// Whether `resolved` differs from the brick's own model.
    pub different_model: bool,
}

/// What one brick gets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Assignment {
    pub difficulty: Difficulty,
    /// `hirfa:core-agents/<role>@1`, or `human`.
    pub agent: String,
    /// 0–4 (mimar.md §4).
    pub autonomy: u8,
    pub model: ModelChoice,
    pub estimate: CostEstimate,
    /// Model capabilities the brick needs (`vision`).
    #[serde(default)]
    pub needs: Vec<String>,
    #[serde(default)]
    pub hiraf: Vec<String>,
    #[serde(default)]
    pub tools: Vec<String>,
    #[serde(default)]
    pub mcp: Vec<String>,
    #[serde(default)]
    pub connections: Vec<String>,
    /// Runs in its own Git worktree.
    pub worktree: bool,
    pub verifier: Verifier,
    #[serde(default)]
    pub reasons: Vec<String>,
    /// `sha256:` of the brick fields the assignment was made from.
    pub fingerprint: String,
    /// Set when the engine sends it: the live plan changed under this assignment. Never stored.
    #[serde(default, skip_serializing_if = "is_false")]
    pub stale: bool,
}

/// The project's isolation tier (pipeline.md §8.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Isolation {
    #[default]
    Host,
    Container,
}

impl Isolation {
    /// From `host` or `container`.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "host" => Some(Self::Host),
            "container" => Some(Self::Container),
            _ => None,
        }
    }
}

/// What Stage 3 must set up (pipeline.md §7.2, 7).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Requirements {
    pub isolation: Isolation,
    pub isolation_reason: String,
    #[serde(default)]
    pub runtimes: BTreeMap<String, String>,
    #[serde(default)]
    pub system_tools: Vec<String>,
    #[serde(default)]
    pub hiraf: Vec<String>,
    #[serde(default)]
    pub mcp_servers: Vec<String>,
    #[serde(default)]
    pub connections: Vec<String>,
    /// Connections not set up yet: Stage 3 asks for them.
    #[serde(default)]
    pub to_connect: Vec<String>,
    #[serde(default)]
    pub services: Vec<String>,
    #[serde(default)]
    pub ports: Vec<u16>,
}

/// Why a brick can't be assigned (pipeline.md §7.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Problem {
    Capability,
    Model,
    TooLarge,
    Vague,
    Cycle,
}

impl Problem {
    /// Whether the plan goes back to the planner for it.
    pub fn sends_back(self) -> bool {
        matches!(self, Self::TooLarge | Self::Vague)
    }

    /// The problem's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Capability => "capability",
            Self::Model => "model",
            Self::TooLarge => "too_large",
            Self::Vague => "vague",
            Self::Cycle => "cycle",
        }
    }
}

/// Something the user can do about an unassignable brick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    InstallHirfa,
    MarkHuman,
    AddProvider,
    SetRoute,
    ChangePlan,
    AllowCloud,
}

/// A suggested action.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Action {
    pub kind: ActionKind,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hirfa: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
    /// A terminal command.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// An engine command that does it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cmd: Option<Value>,
}

/// A brick that needs the user (or the planner) first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unassignable {
    pub brick: String,
    pub problem: Problem,
    pub reason: String,
    #[serde(default)]
    pub actions: Vec<Action>,
}

/// The plan goes back to a stage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SendBack {
    pub to: String,
    pub reason: String,
}

impl MimarPlus {
    /// The bricks in a wave, in wave order.
    pub fn scheduled(&self) -> Vec<&str> {
        self.waves.iter().flat_map(|w| w.bricks.iter().map(String::as_str)).collect()
    }

    /// The wave holding `brick`.
    pub fn wave_of(&self, brick: &str) -> Option<&Wave> {
        self.waves.iter().find(|w| w.bricks.iter().any(|b| b == brick))
    }
}

/// USD rounded to 1/10000 of a dollar, so files stay readable and stable.
pub fn usd(x: f64) -> f64 {
    (x * 10_000.0).round() / 10_000.0
}

/// Sort key for a code: `1.10` after `1.9`.
pub fn code_key(code: &str) -> Vec<u64> {
    nasaq_mimar::validate::code_key(code)
}
