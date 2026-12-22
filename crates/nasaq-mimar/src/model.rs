//! The plan file (mimar.md §3.5): `mimar: 1`, its `meta` block, the project framing, cycles and
//! the tree of pillars, features, stories and bricks (§3.1–§3.3). One [`Node`] type covers every
//! level; the validator checks which fields each level must have.

use serde::{Deserialize, Serialize};

/// Schema version of the plan file (`mimar: 1`).
pub const MIMAR_SCHEMA: u32 = 1;

fn is_false(b: &bool) -> bool {
    !*b
}

/// A whole plan revision.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    /// Schema version, always [`MIMAR_SCHEMA`].
    pub mimar: u32,
    pub meta: Meta,
    pub project: Project,
    #[serde(default)]
    pub cycles: Vec<Cycle>,
    #[serde(default)]
    pub tree: Vec<Node>,
}

/// Whether a revision may become the live plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RevState {
    /// No validator errors.
    #[default]
    Valid,
    /// Has validator errors; kept, never live.
    Draft,
}

impl RevState {
    /// `valid` or `draft`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Valid => "valid",
            Self::Draft => "draft",
        }
    }
}

/// What made a revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CauseKind {
    /// Al-Mukhattit planned (or re-planned) a request.
    #[default]
    Planner,
    /// A person or tool applied a patch.
    Edit,
    /// An accepted AI edit proposal.
    Proposal,
    /// An edit made while approving at gate G1.
    GateEdit,
}

/// Why a revision exists and who made it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cause {
    pub kind: CauseKind,
    /// `user:<name>`, `agent:<name>` or `role:mukhattit`.
    pub by: String,
    #[serde(default)]
    pub summary: String,
    /// The proposal it came from (`P-0002`).
    #[serde(default)]
    pub proposal: Option<String>,
}

/// The planner run that wrote a revision.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlannerInfo {
    /// `mukhattit@<role version>`.
    pub role: String,
    /// `provider:model`.
    pub model: String,
    #[serde(default)]
    pub input_tokens: u64,
    #[serde(default)]
    pub output_tokens: u64,
    /// USD, `None` when the model's price is unknown.
    #[serde(default)]
    pub cost_usd: Option<f64>,
    /// Model calls made.
    #[serde(default)]
    pub calls: u32,
}

/// Counts from the validator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Counts {
    pub errors: u32,
    pub warnings: u32,
}

/// The `meta` block (pipeline.md §6.7).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Meta {
    pub rev: u32,
    pub parent_rev: Option<u32>,
    /// The request this revision belongs to.
    pub request: String,
    /// `lamha`, `mujaz`, `mufassal` or `shamil`.
    pub mode: String,
    #[serde(default)]
    pub state: RevState,
    #[serde(default)]
    pub planner: Option<PlannerInfo>,
    #[serde(default)]
    pub validator: Counts,
    #[serde(default)]
    pub cause: Cause,
    #[serde(default)]
    pub created_unix: u64,
}

/// A measurable outcome.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Outcome {
    /// `O1`, `O2`…
    pub id: String,
    pub text: String,
    #[serde(default)]
    pub metric: String,
}

/// A source the plan draws on (an intake `SRC`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceRef {
    pub id: String,
    #[serde(default)]
    pub path: String,
    /// What it contributes.
    #[serde(default)]
    pub gives: String,
}

/// A project-level risk.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectRisk {
    pub text: String,
    #[serde(default)]
    pub mitigation: String,
}

/// The project framing (mimar.md §3.2, Level 0).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Project {
    pub title: String,
    #[serde(default)]
    pub vision: String,
    #[serde(default)]
    pub outcomes: Vec<Outcome>,
    #[serde(default)]
    pub constraints: Vec<String>,
    #[serde(default)]
    pub non_goals: Vec<String>,
    /// What the planner chose when a question was skipped or nobody could be asked.
    #[serde(default)]
    pub assumptions: Vec<String>,
    #[serde(default)]
    pub open_questions: Vec<String>,
    #[serde(default)]
    pub sources: Vec<SourceRef>,
    #[serde(default)]
    pub risks: Vec<ProjectRisk>,
}

/// A time-boxed iteration and the bricks planned into it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cycle {
    /// `C1`, `C2`…
    pub id: String,
    #[serde(default)]
    pub goal: String,
    /// Human review minutes available in the cycle.
    #[serde(default)]
    pub review_capacity_min: u32,
    /// Brick codes in this cycle.
    #[serde(default)]
    pub bricks: Vec<String>,
}

/// A node's level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeType {
    Pillar,
    Feature,
    Story,
    Brick,
}

impl NodeType {
    /// `pillar`, `feature`, `story` or `brick`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Pillar => "pillar",
            Self::Feature => "feature",
            Self::Story => "story",
            Self::Brick => "brick",
        }
    }

    /// The level of the code: a pillar's code has 1 part, a brick's 4.
    pub fn depth(self) -> usize {
        match self {
            Self::Pillar => 1,
            Self::Feature => 2,
            Self::Story => 3,
            Self::Brick => 4,
        }
    }

    /// The level below, if any.
    pub fn child(self) -> Option<Self> {
        match self {
            Self::Pillar => Some(Self::Feature),
            Self::Feature => Some(Self::Story),
            Self::Story => Some(Self::Brick),
            Self::Brick => None,
        }
    }
}

/// Where a node is in its lifecycle (mimar.md §6.3). Non-brick nodes are `draft` until
/// `superseded`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    #[default]
    Draft,
    Ready,
    Blocked,
    Rework,
    Dispatched,
    Building,
    Verifying,
    InReview,
    Done,
    Superseded,
}

impl Status {
    /// Bricks in this state can't be changed by a patch (pipeline.md §9.3).
    pub fn frozen(self) -> bool {
        matches!(self, Self::Dispatched | Self::Building | Self::Verifying | Self::InReview | Self::Done)
    }

    /// The status's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Ready => "ready",
            Self::Blocked => "blocked",
            Self::Rework => "rework",
            Self::Dispatched => "dispatched",
            Self::Building => "building",
            Self::Verifying => "verifying",
            Self::InReview => "in_review",
            Self::Done => "done",
            Self::Superseded => "superseded",
        }
    }
}

/// A feature's MoSCoW priority.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    Must,
    Should,
    Could,
    Wont,
}

/// What a brick produces (mimar.md §3.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrickKind {
    Code,
    Test,
    Doc,
    Design,
    Research,
    Spike,
    Infra,
    Data,
    Review,
}

/// A brick's risk (mimar.md §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Risk {
    Low,
    Medium,
    High,
    Critical,
}

impl Risk {
    /// The level's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Critical => "critical",
        }
    }
}

/// A per-brick human gate (mimar.md §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Gate {
    None,
    Review,
    ApproveBefore,
    ApproveAfter,
}

impl Gate {
    /// The gate's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Review => "review",
            Self::ApproveBefore => "approve_before",
            Self::ApproveAfter => "approve_after",
        }
    }
}

/// A brick's gates: one (`review`) or several (`[approve_before, review]`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Gates(pub Vec<Gate>);

impl Gates {
    /// Whether `g` is among them.
    pub fn has(&self, g: Gate) -> bool {
        self.0.contains(&g)
    }

    /// True when there's no gate other than `none`.
    pub fn is_none(&self) -> bool {
        self.0.iter().all(|g| *g == Gate::None)
    }

    /// `review` or `approve_before + review`.
    pub fn label(&self) -> String {
        if self.0.is_empty() {
            return "none".into();
        }
        self.0.iter().map(|g| g.name()).collect::<Vec<_>>().join(" + ")
    }
}

impl Serialize for Gates {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self.0.as_slice() {
            [] => Gate::None.serialize(s),
            [one] => one.serialize(s),
            many => many.serialize(s),
        }
    }
}

impl<'de> Deserialize<'de> for Gates {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum OneOrMany {
            One(Gate),
            Many(Vec<Gate>),
        }
        Ok(match OneOrMany::deserialize(d)? {
            OneOrMany::One(g) => Gates(vec![g]),
            OneOrMany::Many(v) => Gates(v),
        })
    }
}

/// How sure the estimate is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    Low,
    Medium,
    High,
}

/// A brick's dual budget (mimar.md §5).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Estimate {
    pub ai_turns: u32,
    pub review_min: u32,
    #[serde(default)]
    pub human_hours: f64,
    pub confidence: Confidence,
}

/// An acceptance item, with the check that proves it when there is one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Acceptance {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<String>,
}

/// What the agent must read before building.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Context {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contracts: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
}

/// Requests to Al-Muwazzi, not orders (pipeline.md §6.6).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hints {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_role: Option<String>,
}

/// A node of the tree at any level.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    /// The WBS code (`1.2.1.3`), stable for the node's life.
    pub id: String,
    #[serde(rename = "type")]
    pub node_type: NodeType,
    pub title: String,
    #[serde(default)]
    pub status: Status,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub superseded_reason: Option<String>,
    /// The parent's code before the node was moved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved_from: Option<String>,
    /// Far-term work that may stop above bricks for now.
    #[serde(default, skip_serializing_if = "is_false")]
    pub rolling_wave: bool,
    /// Why a rolling-wave branch has no bricks yet, so the person knows what the plan leaves for
    /// later (E12).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub deferred: String,

    // Pillar
    /// Pillar 0, the foundation.
    #[serde(default, skip_serializing_if = "is_false")]
    pub asas: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outcomes: Vec<String>,

    // Feature
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<Priority>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub value: String,

    // Story
    /// User story or enabler statement.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub statement: String,

    // Story and brick
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub acceptance: Vec<Acceptance>,

    // Brick
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<BrickKind>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub deliverable: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<Context>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub touches: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub depends_on: Vec<String>,
    /// A done brick this one changes the result of (pipeline.md §9.3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follows: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hints: Option<Hints>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub risk: Option<Risk>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub human_gate: Option<Gates>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimate: Option<Estimate>,

    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Node>,
}

impl Node {
    /// An empty node of `node_type` with `id` and `title`.
    pub fn new(id: &str, node_type: NodeType, title: &str) -> Self {
        Self {
            id: id.to_string(),
            node_type,
            title: title.to_string(),
            status: Status::Draft,
            description: String::new(),
            superseded_reason: None,
            moved_from: None,
            rolling_wave: false,
            deferred: String::new(),
            asas: false,
            outcomes: Vec::new(),
            priority: None,
            value: String::new(),
            statement: String::new(),
            acceptance: Vec::new(),
            kind: None,
            deliverable: String::new(),
            context: None,
            touches: Vec::new(),
            depends_on: Vec::new(),
            follows: None,
            hints: None,
            risk: None,
            human_gate: None,
            estimate: None,
            children: Vec::new(),
        }
    }

    /// The parent's code: `1.2.1` for `1.2.1.3`, `None` for a pillar.
    pub fn parent_code(code: &str) -> Option<&str> {
        code.rsplit_once('.').map(|(p, _)| p)
    }
}

impl Plan {
    /// An empty plan for `request` in `mode`, revision `rev`.
    pub fn empty(rev: u32, request: &str, mode: &str) -> Self {
        Self {
            mimar: MIMAR_SCHEMA,
            meta: Meta {
                rev,
                parent_rev: None,
                request: request.to_string(),
                mode: mode.to_string(),
                state: RevState::Valid,
                planner: None,
                validator: Counts::default(),
                cause: Cause::default(),
                created_unix: 0,
            },
            project: Project::default(),
            cycles: Vec::new(),
            tree: Vec::new(),
        }
    }

    /// Every node, depth first, with its parent's code and whether it or an ancestor is
    /// superseded.
    pub fn walk(&self) -> Vec<Walked<'_>> {
        fn go<'a>(n: &'a Node, parent: Option<&'a str>, gone: bool, out: &mut Vec<Walked<'a>>) {
            let gone = gone || n.status == Status::Superseded;
            out.push(Walked { node: n, parent, superseded: gone });
            for c in &n.children {
                go(c, Some(&n.id), gone, out);
            }
        }
        let mut out = Vec::new();
        for n in &self.tree {
            go(n, None, false, &mut out);
        }
        out
    }

    /// The node with code `code`.
    pub fn find(&self, code: &str) -> Option<&Node> {
        fn go<'a>(nodes: &'a [Node], code: &str) -> Option<&'a Node> {
            for n in nodes {
                if n.id == code {
                    return Some(n);
                }
                if let Some(f) = go(&n.children, code) {
                    return Some(f);
                }
            }
            None
        }
        go(&self.tree, code)
    }

    /// The node with code `code`, to change.
    pub fn find_mut(&mut self, code: &str) -> Option<&mut Node> {
        fn go<'a>(nodes: &'a mut [Node], code: &str) -> Option<&'a mut Node> {
            for n in nodes {
                if n.id == code {
                    return Some(n);
                }
                if let Some(f) = go(&mut n.children, code) {
                    return Some(f);
                }
            }
            None
        }
        go(&mut self.tree, code)
    }

    /// Active (not superseded) bricks.
    pub fn bricks(&self) -> Vec<&Node> {
        self.walk()
            .into_iter()
            .filter(|w| w.node.node_type == NodeType::Brick && !w.superseded)
            .map(|w| w.node)
            .collect()
    }
}

/// A node met while walking the tree.
#[derive(Debug, Clone, Copy)]
pub struct Walked<'a> {
    pub node: &'a Node,
    /// The parent's code (`None` for a pillar).
    pub parent: Option<&'a str>,
    /// The node or one of its ancestors is superseded.
    pub superseded: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gates_read_one_or_many_and_write_the_same_way() {
        let one: Gates = serde_yaml::from_str("review").unwrap();
        assert_eq!(one, Gates(vec![Gate::Review]));
        let many: Gates = serde_yaml::from_str("[approve_before, review]").unwrap();
        assert!(many.has(Gate::ApproveBefore) && many.has(Gate::Review));
        assert_eq!(serde_json::to_value(&one).unwrap(), "review");
        assert_eq!(serde_json::to_value(&many).unwrap(), serde_json::json!(["approve_before", "review"]));
        assert_eq!(many.label(), "approve_before + review");
    }

    #[test]
    fn the_spec_brick_parses() {
        let text = r#"
id: "1.2.1.3"
type: brick
title: "Rate-limit the login endpoint"
kind: code
deliverable: "Middleware limiting POST /auth/login to 5 attempts/min/IP, with 429 response"
acceptance:
  - text: "6th attempt within 60s returns 429 with Retry-After header"
    check: "pnpm test -- auth/rate-limit.spec.ts"
context:
  files: ["src/auth/login.ts"]
  sources: ["SRC1"]
  contracts: ["openapi/auth.yaml"]
  notes: "Follow existing middleware pattern"
touches: ["src/middleware/rate-limit.ts", "tests/auth/**"]
depends_on: ["1.2.1.1"]
hints: { needs: [], suggested_role: implementer }
risk: medium
human_gate: review
estimate: { ai_turns: 25, review_min: 15, human_hours: 0, confidence: medium }
status: ready
"#;
        let n: Node = serde_yaml::from_str(text).unwrap();
        assert_eq!(n.kind, Some(BrickKind::Code));
        assert_eq!(n.estimate.as_ref().unwrap().review_min, 15);
        assert_eq!(n.status, Status::Ready);
        assert_eq!(Node::parent_code(&n.id), Some("1.2.1"));
        let bad = text.replace("kind: code", "kind: coding");
        assert!(serde_yaml::from_str::<Node>(&bad).is_err(), "enums are checked");
        let unknown = format!("{text}\nagent: banna\n");
        assert!(serde_yaml::from_str::<Node>(&unknown).is_err(), "MIMAR+ fields don't belong in a brick");
    }

    #[test]
    fn walking_marks_everything_under_a_superseded_node() {
        let mut p = Plan::empty(1, "REQ-0001", "lamha");
        let mut pillar = Node::new("1", NodeType::Pillar, "P");
        let mut feature = Node::new("1.1", NodeType::Feature, "F");
        feature.status = Status::Superseded;
        feature.children.push(Node::new("1.1.1", NodeType::Story, "S"));
        pillar.children.push(feature);
        p.tree.push(pillar);
        let w = p.walk();
        assert_eq!(w.len(), 3);
        assert!(!w[0].superseded && w[1].superseded && w[2].superseded);
        assert_eq!(w[2].parent, Some("1.1"));
        assert!(p.find("1.1.1").is_some() && p.find("9").is_none());
    }
}
