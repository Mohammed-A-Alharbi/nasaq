//! The records Istilam writes (pipeline.md §5.1, §5.3, §5.5): the request, each source with its
//! digest and how it was read, and the classification. Every file carries a schema version.

use serde::{Deserialize, Serialize};

/// Schema version of `request.yaml`.
pub const REQUEST_SCHEMA: u32 = 1;
/// Schema version of `classification.yaml`.
pub const CLASSIFICATION_SCHEMA: u32 = 1;
/// Schema version of `sources/index.yaml`.
pub const INDEX_SCHEMA: u32 = 1;

fn is_false(b: &bool) -> bool {
    !*b
}

/// Who submitted a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SubmitterKind {
    Human,
    Agent,
}

/// The person or agent behind a request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Submitter {
    pub kind: SubmitterKind,
    /// `user:<name>` or `agent:<name>`.
    pub id: String,
    /// The person an agent works for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_behalf_of: Option<String>,
}

impl Submitter {
    /// A person, `user:<name>`.
    pub fn human(name: &str) -> Self {
        Self { kind: SubmitterKind::Human, id: format!("user:{name}"), on_behalf_of: None }
    }
}

/// The planning mode asked for (pipeline.md §6.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlanningMode {
    #[default]
    Auto,
    Lamha,
    Mujaz,
    Mufassal,
    Shamil,
}

impl PlanningMode {
    /// From `auto`, `lamha`, `mujaz`, `mufassal` or `shamil`.
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "auto" => Self::Auto,
            "lamha" => Self::Lamha,
            "mujaz" => Self::Mujaz,
            "mufassal" => Self::Mufassal,
            "shamil" => Self::Shamil,
            _ => return None,
        })
    }

    /// The mode's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Lamha => "lamha",
            Self::Mujaz => "mujaz",
            Self::Mufassal => "mufassal",
            Self::Shamil => "shamil",
        }
    }

    /// One level deeper (Shamil stays Shamil).
    pub fn bump(self) -> Self {
        match self {
            Self::Auto | Self::Lamha => Self::Mujaz,
            Self::Mujaz => Self::Mufassal,
            Self::Mufassal | Self::Shamil => Self::Shamil,
        }
    }
}

/// Whether the planner may ask questions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Clarification {
    #[default]
    Ask,
    Skip,
}

/// What may leave this computer when reading sources (pipeline.md §5.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SourcesCloud {
    /// Only local steps and local models.
    Never,
    /// Gate G0: show what would be sent and wait.
    #[default]
    Ask,
    /// Send within the page cap and the reading budget.
    Allow,
}

impl SourcesCloud {
    /// From `never`, `ask` or `allow`.
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "never" => Self::Never,
            "ask" => Self::Ask,
            "allow" => Self::Allow,
            _ => return None,
        })
    }

    /// The setting's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Never => "never",
            Self::Ask => "ask",
            Self::Allow => "allow",
        }
    }
}

/// A cost cap for the whole request.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Budget {
    pub ai_cost_usd_cap: f64,
}

/// The submitter's preferences, with defaults filled in at intake.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Preferences {
    #[serde(default)]
    pub planning_mode: PlanningMode,
    #[serde(default)]
    pub clarification: Clarification,
    /// Overrides the project's `[sources] cloud` for this request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sources_cloud: Option<SourcesCloud>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget: Option<Budget>,
}

/// Where a request is in intake.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RequestStatus {
    #[default]
    Draft,
    Intake,
    /// A source waits for gate G0.
    NeedsInput,
    Ready,
    Failed,
}

impl RequestStatus {
    /// The status's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Intake => "intake",
            Self::NeedsInput => "needs_input",
            Self::Ready => "ready",
            Self::Failed => "failed",
        }
    }
}

/// `.nasaq/requests/REQ-NNNN/request.yaml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Request {
    /// Schema version.
    pub request: u32,
    /// `REQ-0001`, sequential per project.
    pub id: String,
    pub submitter: Submitter,
    /// The project's id (its folder key).
    #[serde(default)]
    pub project: String,
    pub text: String,
    /// The attached files' names, as the submitter knows them.
    #[serde(default)]
    pub attachments: Vec<String>,
    /// The sources the attachments became, in the same order (a file attached twice is one source).
    #[serde(default)]
    pub sources: Vec<String>,
    #[serde(default)]
    pub preferences: Preferences,
    pub created_unix: u64,
    #[serde(default)]
    pub status: RequestStatus,
    /// Why intake failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// What kind of file a source is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceKind {
    Text,
    Pdf,
    Docx,
    Image,
    Other,
}

impl SourceKind {
    /// The kind's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Pdf => "pdf",
            Self::Docx => "docx",
            Self::Image => "image",
            Self::Other => "other",
        }
    }
}

/// How sure a reading is (pipeline.md §5.5). Ordered from least to most sure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Confidence {
    Low,
    Medium,
    High,
}

impl Confidence {
    /// The level's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }
}

/// How one page was read, listed where it differs from the source's own method and confidence.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageRead {
    pub page: u32,
    /// `builtin`, `text-layer`, `ocr:tesseract`, `vision:<provider:model>`…
    pub method: String,
    pub confidence: Confidence,
    pub chars: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
}

/// Pages that need a step this computer couldn't do.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Need {
    /// `3`, `2-4`, `1,5`.
    pub pages: String,
    /// `ocr` or `vision`.
    pub capability: String,
    pub reason: String,
    /// Waiting for gate G0 (`source approve`), rather than only flagged.
    #[serde(default, skip_serializing_if = "is_false")]
    pub awaiting: bool,
}

/// A line that tries to instruct an AI: listed, never acted on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Suspicious {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    /// The line, shortened.
    pub text: String,
}

/// What the reader found about a source's shape.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Structure {
    /// `json`, `yaml`, `toml`, `csv`, `markdown`, `rust`, `pdf`, `png`…
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub format: String,
    /// `utf-8`, `utf-8-bom`, `utf-16le`, `utf-16be`, `lossy`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encoding: Option<String>,
    /// The natural language: `en`, `ar` or `mixed`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines: Option<usize>,
    /// Top-level keys (JSON, YAML, TOML, INI sections, env names).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<String>,
    /// CSV/TSV columns.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub columns: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows: Option<usize>,
    /// Top-level code symbols (`fn main`, `class App`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub symbols: Vec<String>,
    /// Markdown or document headings.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headings: Vec<String>,
    /// Image size in pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
}

/// One source in `sources/index.yaml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceRecord {
    /// `SRC1`, `SRC2`…
    pub id: String,
    pub name: String,
    /// The path inside the project, `pasted` for content without a file, or `external` for a file
    /// from outside the project.
    pub path: String,
    pub kind: SourceKind,
    pub size: u64,
    pub sha256: String,
    pub pages: u32,
    #[serde(default)]
    pub structure: Structure,
    /// What the reader made of it: `design tokens: 12 colors, 2 fonts`.
    #[serde(default)]
    pub summary: String,
    /// One line: `SRC3 · theme.json · design tokens: 12 colors, 2 fonts`, plus what wasn't read
    /// and whether anything looked suspicious.
    pub digest: String,
    /// How most of it was read.
    pub method: String,
    /// The lowest confidence of any page.
    pub confidence: Confidence,
    /// Pages read another way or less surely than the source as a whole.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub page_reads: Vec<PageRead>,
    /// What reading it cost in USD (model steps only).
    #[serde(default)]
    pub cost_usd: f64,
    /// Things the user should know: refused, unreadable, truncated…
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flags: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<Need>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suspicious: Vec<Suspicious>,
    /// The requests that attached it.
    #[serde(default)]
    pub requests: Vec<String>,
    pub added_unix: u64,
}

impl SourceRecord {
    /// Whether the user should look at it: unread pages, or not read surely (refused and
    /// unreadable files included). Notes in `flags` alone don't count.
    pub fn flagged(&self) -> bool {
        !self.needs.is_empty() || self.confidence == Confidence::Low
    }

    /// Whether some pages wait for gate G0.
    pub fn awaiting(&self) -> bool {
        self.needs.iter().any(|n| n.awaiting)
    }

    /// The source as front ends list it (`list_sources`).
    pub fn summary(&self) -> serde_json::Value {
        serde_json::json!({
            "id": self.id, "name": self.name, "path": self.path, "kind": self.kind.name(), "size": self.size,
            "pages": self.pages, "digest": self.digest, "method": self.method,
            "confidence": self.confidence.name(), "cost_usd": self.cost_usd, "flags": self.flags,
            "suspicious": self.suspicious.iter().map(|s| serde_json::json!({ "page": s.page, "text": s.text })).collect::<Vec<_>>(),
            "needs": self.needs.iter().map(|n| serde_json::json!({
                "pages": n.pages, "capability": n.capability, "reason": n.reason, "awaiting": n.awaiting,
            })).collect::<Vec<_>>(),
            "requests": self.requests,
        })
    }
}

/// `.nasaq/sources/index.yaml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceIndex {
    /// Schema version.
    pub sources: u32,
    #[serde(default)]
    pub items: Vec<SourceRecord>,
}

impl Default for SourceIndex {
    fn default() -> Self {
        Self { sources: INDEX_SCHEMA, items: Vec::new() }
    }
}

impl SourceIndex {
    /// The source with this id (case doesn't matter: `src3` is `SRC3`).
    pub fn get(&self, id: &str) -> Option<&SourceRecord> {
        self.items.iter().find(|s| s.id.eq_ignore_ascii_case(id))
    }

    /// The source with this id, to change.
    pub fn get_mut(&mut self, id: &str) -> Option<&mut SourceRecord> {
        self.items.iter_mut().find(|s| s.id.eq_ignore_ascii_case(id))
    }

    /// The next free id: one more than the highest.
    pub fn next_id(&self) -> String {
        let n = self.items.iter().filter_map(|s| s.id.strip_prefix("SRC")?.parse::<u32>().ok()).max().unwrap_or(0);
        format!("SRC{}", n + 1)
    }
}

/// How big a change is (pipeline.md §9.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Size {
    #[serde(rename = "XS")]
    Xs,
    S,
    M,
    L,
    #[serde(rename = "XL")]
    Xl,
}

impl Size {
    /// The size's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Xs => "XS",
            Self::S => "S",
            Self::M => "M",
            Self::L => "L",
            Self::Xl => "XL",
        }
    }
}

/// How much could go wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Risk {
    Low,
    Medium,
    High,
}

impl Risk {
    /// The level's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }
}

/// The kind of change (pipeline.md §9.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeType {
    Hotfix,
    Addition,
    NewFeature,
    Change,
    ScopeChange,
    FoundationChange,
    NewProject,
}

impl ChangeType {
    /// The type's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Hotfix => "hotfix",
            Self::Addition => "addition",
            Self::NewFeature => "new_feature",
            Self::Change => "change",
            Self::ScopeChange => "scope_change",
            Self::FoundationChange => "foundation_change",
            Self::NewProject => "new_project",
        }
    }
}

/// `.nasaq/requests/REQ-NNNN/classification.yaml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Classification {
    /// Schema version.
    pub classification: u32,
    pub size: Size,
    pub risk: Risk,
    #[serde(rename = "type")]
    pub kind: ChangeType,
    /// The planning mode chosen (never `auto`).
    pub mode: PlanningMode,
    /// Why each was chosen, in order: size, risk, type, mode.
    pub why: Vec<String>,
    /// Whether the request may take the hotfix fast lane (decided by policy, [`crate::lane`]).
    #[serde(default)]
    pub lane: Lane,
    /// Why the lane, one line per check.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lane_why: Vec<String>,
    /// `rules`, or `model:<provider:model>` when the `istilam` role decided the type.
    #[serde(default = "rules")]
    pub decided_by: String,
    /// Plan nodes the request's words match, best first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub matches: Vec<NodeMatch>,
}

fn rules() -> String {
    "rules".into()
}

/// The hotfix fast lane or the normal one (pipeline.md §9.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lane {
    Fast,
    #[default]
    Normal,
}

impl Lane {
    /// The lane's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Fast => "fast",
            Self::Normal => "normal",
        }
    }
}

/// A plan node whose title shares words with a request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeMatch {
    pub code: String,
    #[serde(rename = "type")]
    pub node_type: String,
    pub title: String,
    /// The share of the title's words the request has (0–1).
    pub score: f64,
}

impl Classification {
    /// A classification decided by the rules, in the normal lane.
    pub fn new(size: Size, risk: Risk, kind: ChangeType, mode: PlanningMode, why: Vec<String>) -> Self {
        Self {
            classification: CLASSIFICATION_SCHEMA,
            size,
            risk,
            kind,
            mode,
            why,
            lane: Lane::Normal,
            lane_why: Vec::new(),
            decided_by: rules(),
            matches: Vec::new(),
        }
    }

    /// `{size, risk, type, mode, lane}` for lists.
    pub fn short(&self) -> serde_json::Value {
        serde_json::json!({ "size": self.size.name(), "risk": self.risk.name(), "type": self.kind.name(),
                            "mode": self.mode.name(), "lane": self.lane.name() })
    }

    /// `{size, risk, type, mode, lane, why, lane_why, decided_by, matches}`.
    pub fn full(&self) -> serde_json::Value {
        let mut v = self.short();
        v["why"] = serde_json::json!(self.why.join("; "));
        v["lane_why"] = serde_json::json!(self.lane_why);
        v["decided_by"] = serde_json::json!(self.decided_by);
        v["matches"] = serde_json::json!(self.matches);
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip_through_serde() {
        for m in ["auto", "lamha", "mujaz", "mufassal", "shamil"] {
            let mode = PlanningMode::parse(m).unwrap();
            assert_eq!(serde_json::to_value(mode).unwrap(), m);
            assert_eq!(mode.name(), m);
        }
        assert_eq!(PlanningMode::Lamha.bump(), PlanningMode::Mujaz);
        assert_eq!(PlanningMode::Shamil.bump(), PlanningMode::Shamil);
        assert_eq!(serde_json::to_value(ChangeType::FoundationChange).unwrap(), "foundation_change");
        assert_eq!(serde_json::to_value(Size::Xl).unwrap(), "XL");
        assert_eq!(serde_json::to_value(RequestStatus::NeedsInput).unwrap(), "needs_input");
        assert!(Confidence::Low < Confidence::High);
        assert_eq!(SourcesCloud::parse("allow"), Some(SourcesCloud::Allow));
        assert_eq!(SourcesCloud::parse("sometimes"), None);
    }

    #[test]
    fn next_source_id_follows_the_highest() {
        let mut idx = SourceIndex::default();
        assert_eq!(idx.next_id(), "SRC1");
        let rec = |id: &str| SourceRecord {
            id: id.into(),
            name: "a".into(),
            path: "a".into(),
            kind: SourceKind::Text,
            size: 0,
            sha256: String::new(),
            pages: 1,
            structure: Structure::default(),
            summary: String::new(),
            digest: String::new(),
            method: "builtin".into(),
            confidence: Confidence::High,
            page_reads: Vec::new(),
            cost_usd: 0.0,
            flags: Vec::new(),
            needs: Vec::new(),
            suspicious: Vec::new(),
            requests: Vec::new(),
            added_unix: 0,
        };
        idx.items.push(rec("SRC1"));
        idx.items.push(rec("SRC7"));
        assert_eq!(idx.next_id(), "SRC8");
        assert!(idx.get("src7").is_some(), "ids match without case");
    }
}
