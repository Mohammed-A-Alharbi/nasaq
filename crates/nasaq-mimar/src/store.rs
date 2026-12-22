//! Plan storage under `.nasaq/plans/` (ADR 0018):
//!
//! ```text
//! .nasaq/plans/
//!   mimar.yaml                 the live plan: the newest revision with no validator errors
//!   MIMAR.md                   the live plan, readable (generated)
//!   revisions/rev-0001.yaml    every revision, drafts included; written once, never changed
//!   proposals/P-0001.yaml      AI edit proposals and what became of them
//!   gates.yaml                 gate G1 decisions, oldest first
//! ```
//!
//! Files are written atomically; a revision number is taken by linking the finished file into
//! place, so two processes can't both write rev N.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::diff::Diff;
use crate::model::*;
use crate::modes::Mode;
use crate::patch::{self, Patch};
use crate::validate::{Check, Report, validate};
use crate::{MimarError, render};

/// Schema version of a proposal file.
pub const PROPOSAL_SCHEMA: u32 = 1;
/// Schema version of `gates.yaml`.
pub const GATES_SCHEMA: u32 = 1;

/// Where a proposal is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProposalStatus {
    #[default]
    Open,
    Accepted,
    Rejected,
    /// The plan moved on and its ops no longer fit.
    Stale,
}

impl ProposalStatus {
    /// The status's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Accepted => "accepted",
            Self::Rejected => "rejected",
            Self::Stale => "stale",
        }
    }
}

/// An AI edit proposal (pipeline.md §13): a patch with its reasons, not applied until accepted.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Proposal {
    /// Schema version.
    pub proposal: u32,
    /// `P-0001`.
    pub id: String,
    pub base_rev: u32,
    pub instruction: String,
    #[serde(default)]
    pub nodes: Vec<String>,
    #[serde(default)]
    pub status: ProposalStatus,
    #[serde(default)]
    pub rationale: String,
    pub patch: Patch,
    /// The validator on the plan with the patch applied.
    #[serde(default)]
    pub validation: Report,
    #[serde(default)]
    pub diff: Diff,
    /// `provider:model`.
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub cost_usd: Option<f64>,
    pub created_unix: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decided_unix: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accepted_rev: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
}

/// A gate G1 decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    Approve,
    ApproveWithEdits,
    SendBack,
    Cancel,
}

impl Decision {
    /// From `approve`, `approve_with_edits`, `send_back` or `cancel`.
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "approve" => Self::Approve,
            "approve_with_edits" => Self::ApproveWithEdits,
            "send_back" => Self::SendBack,
            "cancel" => Self::Cancel,
            _ => return None,
        })
    }

    /// The decision's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Approve => "approve",
            Self::ApproveWithEdits => "approve_with_edits",
            Self::SendBack => "send_back",
            Self::Cancel => "cancel",
        }
    }
}

/// One recorded gate decision.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GateEntry {
    /// `G1`.
    pub gate: String,
    pub request: String,
    pub rev: u32,
    pub decision: Decision,
    /// `user:<name>`, `agent:<name>` or `policy:auto`.
    pub by: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub comment: String,
    pub unix: u64,
}

/// `gates.yaml`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Gates {
    pub gates: u32,
    #[serde(default)]
    pub items: Vec<GateEntry>,
}

/// Where gate G1 stands for a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GateStatus {
    /// No valid revision for the request yet.
    None,
    Awaiting,
    Approved,
    SentBack,
    Cancelled,
}

impl GateStatus {
    /// The status's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Awaiting => "awaiting",
            Self::Approved => "approved",
            Self::SentBack => "sent_back",
            Self::Cancelled => "cancelled",
        }
    }
}

/// Seconds since 1970.
pub fn now_unix() -> u64 {
    (nasaq_storage::now_ms().max(0) / 1000) as u64
}

fn yaml<T: Serialize>(v: &T) -> Result<String, MimarError> {
    serde_yaml::to_string(v).map_err(|e| MimarError::Yaml { path: PathBuf::new(), message: e.to_string() })
}

/// A new revision, as saved.
#[derive(Debug, Clone)]
pub struct Saved {
    pub plan: Plan,
    pub report: Report,
    /// Whether it became the live plan.
    pub live: bool,
    pub path: PathBuf,
}

/// The plan files of one project.
#[derive(Debug, Clone)]
pub struct PlanStore {
    root: PathBuf,
}

impl PlanStore {
    /// The store of the project at `root`.
    pub fn new(root: &Path) -> Self {
        Self { root: root.to_path_buf() }
    }

    /// `.nasaq/plans/`.
    pub fn dir(&self) -> PathBuf {
        self.root.join(".nasaq").join("plans")
    }

    /// The live plan's file.
    pub fn live_path(&self) -> PathBuf {
        self.dir().join("mimar.yaml")
    }

    /// The readable document's file.
    pub fn markdown_path(&self) -> PathBuf {
        self.dir().join("MIMAR.md")
    }

    /// Revision `rev`'s file.
    pub fn revision_path(&self, rev: u32) -> PathBuf {
        self.dir().join("revisions").join(format!("rev-{rev:04}.yaml"))
    }

    /// A path relative to the project, with `/`.
    pub fn relative(&self, path: &Path) -> String {
        path.strip_prefix(&self.root)
            .unwrap_or(path)
            .components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/")
    }

    fn read<T: for<'de> Deserialize<'de>>(&self, path: &Path) -> Result<Option<T>, MimarError> {
        match std::fs::read_to_string(path) {
            Ok(text) => serde_yaml::from_str(&text)
                .map(Some)
                .map_err(|e| MimarError::Yaml { path: path.to_path_buf(), message: e.to_string() }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(MimarError::Io { path: path.to_path_buf(), source: e }),
        }
    }

    fn write(&self, path: &Path, text: &str) -> Result<(), MimarError> {
        nasaq_storage::write_atomic(path, text.as_bytes()).map_err(MimarError::from)
    }

    /// Revision numbers on disk, ascending.
    pub fn revision_numbers(&self) -> Result<Vec<u32>, MimarError> {
        let dir = self.dir().join("revisions");
        let entries = match std::fs::read_dir(&dir) {
            Ok(e) => e,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(MimarError::Io { path: dir, source: e }),
        };
        let mut out: Vec<u32> = entries
            .filter_map(|e| e.ok())
            .filter_map(|e| {
                let n = e.file_name().to_string_lossy().to_string();
                n.strip_prefix("rev-")?.strip_suffix(".yaml")?.parse().ok()
            })
            .collect();
        out.sort_unstable();
        Ok(out)
    }

    /// Revision `rev`.
    pub fn revision(&self, rev: u32) -> Result<Plan, MimarError> {
        self.read(&self.revision_path(rev))?.ok_or(MimarError::NoRevision(rev))
    }

    /// Every revision, oldest first.
    pub fn revisions(&self) -> Result<Vec<Plan>, MimarError> {
        self.revision_numbers()?.into_iter().map(|r| self.revision(r)).collect()
    }

    /// The live plan, if any, with the bricks' execution statuses on top (`crate::exec`).
    pub fn live(&self) -> Result<Option<Plan>, MimarError> {
        self.with_exec(self.read(&self.live_path())?)
    }

    /// The newest revision, draft or not, with the bricks' execution statuses on top.
    pub fn latest(&self) -> Result<Option<Plan>, MimarError> {
        let plan = match self.revision_numbers()?.last() {
            Some(r) => Some(self.revision(*r)?),
            None => None,
        };
        self.with_exec(plan)
    }

    fn with_exec(&self, plan: Option<Plan>) -> Result<Option<Plan>, MimarError> {
        let Some(mut plan) = plan else { return Ok(None) };
        crate::exec::overlay(&mut plan, &crate::exec::load(&self.root)?);
        Ok(Some(plan))
    }

    /// Validates `plan` against the history (the revisions that were valid; a draft never went
    /// live, so its codes bind nothing) and the revision it replaces.
    pub fn check(&self, plan: &Plan, previous: Option<&Plan>, mode: Option<&Mode>) -> Result<Report, MimarError> {
        let history: Vec<Plan> = self.revisions()?.into_iter().filter(|p| p.meta.state == RevState::Valid).collect();
        Ok(validate(plan, Check { history: &history, previous, mode }))
    }

    /// The validator's report on a saved revision, as it stood: against the valid revisions before
    /// it and its parent.
    pub fn report(&self, plan: &Plan, mode: Option<&Mode>) -> Result<Report, MimarError> {
        let all = self.revisions()?;
        let history: Vec<Plan> =
            all.iter().filter(|p| p.meta.state == RevState::Valid && p.meta.rev < plan.meta.rev).cloned().collect();
        let previous = plan.meta.parent_rev.and_then(|r| all.iter().find(|p| p.meta.rev == r));
        Ok(validate(plan, Check { history: &history, previous, mode }))
    }

    /// Saves `plan` as the next revision: sets `rev`, `parent_rev` (the live revision), the
    /// validator counts, `state` and `created_unix`, and makes it live when it has no errors.
    pub fn save_revision(&self, mut plan: Plan, mode: Option<&Mode>) -> Result<Saved, MimarError> {
        let live = self.live()?;
        let report = self.check_with_parent(&mut plan, live.as_ref(), mode)?;
        let dir = self.dir().join("revisions");
        std::fs::create_dir_all(&dir).map_err(|e| MimarError::Io { path: dir.clone(), source: e })?;
        // Take the next number by linking a finished file into place; retry if another process won.
        for _ in 0..20 {
            let rev = self.revision_numbers()?.last().copied().unwrap_or(0) + 1;
            plan.meta.rev = rev;
            let text = yaml(&plan)?;
            let tmp = dir.join(format!(".rev-{rev:04}.{}.tmp", std::process::id()));
            std::fs::write(&tmp, &text).map_err(|e| MimarError::Io { path: tmp.clone(), source: e })?;
            let path = self.revision_path(rev);
            let linked = std::fs::hard_link(&tmp, &path);
            let _ = std::fs::remove_file(&tmp);
            match linked {
                Ok(()) => {
                    let is_live = report.ok();
                    if is_live {
                        self.write(&self.live_path(), &text)?;
                        self.write(&self.markdown_path(), &render::markdown(&plan, Some(&report)))?;
                    }
                    return Ok(Saved { plan, report, live: is_live, path });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(MimarError::Io { path, source: e }),
            }
        }
        Err(MimarError::Busy)
    }

    fn check_with_parent(
        &self,
        plan: &mut Plan,
        live: Option<&Plan>,
        mode: Option<&Mode>,
    ) -> Result<Report, MimarError> {
        let next = self.revision_numbers()?.last().copied().unwrap_or(0) + 1;
        plan.mimar = MIMAR_SCHEMA;
        plan.meta.rev = next;
        plan.meta.parent_rev = live.map(|l| l.meta.rev);
        if plan.meta.created_unix == 0 {
            plan.meta.created_unix = now_unix();
        }
        let report = self.check(plan, live, mode)?;
        plan.meta.validator = report.counts();
        plan.meta.state = if report.ok() { RevState::Valid } else { RevState::Draft };
        Ok(report)
    }

    /// Applies `patch` to the live plan and saves the result as a new revision with `cause`.
    /// The patch must be against the live revision (or say none).
    pub fn apply_patch(&self, patch: &Patch, cause: Cause, mode: Option<&Mode>) -> Result<(Saved, Diff), MimarError> {
        let live = self.live()?.ok_or(MimarError::NoPlan)?;
        if let Some(base) = patch.base_rev
            && base != live.meta.rev
        {
            return Err(MimarError::Conflict { base, live: live.meta.rev });
        }
        let used = self.used_codes()?;
        let (mut next, _) = patch::apply(&live, patch, &used)?;
        next.meta.cause = cause;
        next.meta.planner = None;
        next.meta.created_unix = 0;
        let saved = self.save_revision(next, mode)?;
        let diff = crate::diff::diff(&live, &saved.plan);
        Ok((saved, diff))
    }

    /// What `patch` would do to the live plan, without saving: the plan, its report and the diff.
    pub fn preview_patch(&self, patch: &Patch, mode: Option<&Mode>) -> Result<(Plan, Report, Diff), MimarError> {
        let live = self.live()?.ok_or(MimarError::NoPlan)?;
        let (mut next, _) = patch::apply(&live, patch, &self.used_codes()?)?;
        let report = self.check_with_parent(&mut next, Some(&live), mode)?;
        let diff = crate::diff::diff(&live, &next);
        Ok((next, report, diff))
    }

    /// Every code any revision has used.
    pub fn used_codes(&self) -> Result<std::collections::BTreeSet<String>, MimarError> {
        Ok(self.revisions()?.iter().flat_map(patch::codes).collect())
    }

    fn proposal_path(&self, id: &str) -> PathBuf {
        self.dir().join("proposals").join(format!("{id}.yaml"))
    }

    /// Proposal `id`.
    pub fn proposal(&self, id: &str) -> Result<Proposal, MimarError> {
        self.read(&self.proposal_path(id))?.ok_or_else(|| MimarError::NoProposal(id.to_string()))
    }

    /// Every proposal, newest first.
    pub fn proposals(&self) -> Result<Vec<Proposal>, MimarError> {
        let dir = self.dir().join("proposals");
        let mut ids: Vec<String> = match std::fs::read_dir(&dir) {
            Ok(e) => e
                .filter_map(|e| e.ok())
                .filter_map(|e| e.file_name().to_string_lossy().strip_suffix(".yaml").map(String::from))
                .filter(|n| n.starts_with("P-"))
                .collect(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(MimarError::Io { path: dir, source: e }),
        };
        ids.sort();
        ids.reverse();
        ids.iter().map(|id| self.proposal(id)).collect()
    }

    /// Saves a new proposal with the next id (`P-0001`…).
    pub fn add_proposal(&self, mut p: Proposal) -> Result<Proposal, MimarError> {
        let n =
            self.proposals()?.iter().filter_map(|p| p.id.strip_prefix("P-")?.parse::<u32>().ok()).max().unwrap_or(0);
        p.id = format!("P-{:04}", n + 1);
        p.proposal = PROPOSAL_SCHEMA;
        self.save_proposal(&p)?;
        Ok(p)
    }

    /// Writes proposal `p` over its file.
    pub fn save_proposal(&self, p: &Proposal) -> Result<(), MimarError> {
        self.write(&self.proposal_path(&p.id), &yaml(p)?)
    }

    /// `gates.yaml`.
    pub fn gates(&self) -> Result<Gates, MimarError> {
        Ok(self.read(&self.dir().join("gates.yaml"))?.unwrap_or(Gates { gates: GATES_SCHEMA, items: Vec::new() }))
    }

    /// Records a gate decision.
    pub fn record_gate(&self, entry: GateEntry) -> Result<(), MimarError> {
        let mut g = self.gates()?;
        g.gates = GATES_SCHEMA;
        g.items.push(entry);
        self.write(&self.dir().join("gates.yaml"), &yaml(&g)?)
    }

    /// The newest valid revision of `request`.
    pub fn latest_valid_for(&self, request: &str) -> Result<Option<Plan>, MimarError> {
        Ok(self.revisions()?.into_iter().rev().find(|p| p.meta.request == request && p.meta.state == RevState::Valid))
    }

    /// Where G1 stands for `request`, the revision it is about, and its decisions.
    pub fn gate_status(&self, request: &str) -> Result<(GateStatus, Option<u32>, Vec<GateEntry>), MimarError> {
        let rev = self.latest_valid_for(request)?.map(|p| p.meta.rev);
        let decisions: Vec<GateEntry> =
            self.gates()?.items.into_iter().filter(|e| e.gate == "G1" && e.request == request).collect();
        let Some(rev) = rev else { return Ok((GateStatus::None, None, decisions)) };
        let status = match decisions.last() {
            None => GateStatus::Awaiting,
            Some(d) if d.decision == Decision::Cancel => GateStatus::Cancelled,
            Some(d) if d.rev < rev => GateStatus::Awaiting,
            Some(d) => match d.decision {
                Decision::Approve | Decision::ApproveWithEdits => GateStatus::Approved,
                Decision::SendBack => GateStatus::SentBack,
                Decision::Cancel => GateStatus::Cancelled,
            },
        };
        Ok((status, Some(rev), decisions))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn store() -> (tempfile::TempDir, PlanStore) {
        let d = tempfile::tempdir().unwrap();
        let s = PlanStore::new(d.path());
        (d, s)
    }

    #[test]
    fn a_valid_revision_goes_live_and_a_draft_doesnt() {
        let (_d, s) = store();
        let saved = s.save_revision(crate::validate::tests::good(), None).unwrap();
        assert!(saved.live);
        assert_eq!((saved.plan.meta.rev, saved.plan.meta.parent_rev), (1, None));
        assert_eq!(s.relative(&saved.path), ".nasaq/plans/revisions/rev-0001.yaml");
        assert!(s.markdown_path().is_file());
        let mut bad = crate::validate::tests::good();
        bad.project.vision.clear();
        let saved = s.save_revision(bad, None).unwrap();
        assert!(!saved.live);
        assert_eq!(saved.plan.meta.state, RevState::Draft);
        assert_eq!((saved.plan.meta.rev, saved.plan.meta.parent_rev), (2, Some(1)));
        assert_eq!(s.live().unwrap().unwrap().meta.rev, 1, "the draft never became live");
        assert_eq!(s.latest().unwrap().unwrap().meta.rev, 2);
        assert_eq!(s.revision_numbers().unwrap(), [1, 2]);
    }

    #[test]
    fn a_patch_makes_the_next_revision_with_its_cause_and_conflicts_are_caught() {
        let (_d, s) = store();
        s.save_revision(crate::validate::tests::good(), None).unwrap();
        let patch: Patch = serde_json::from_value(json!({ "base_rev": 1, "ops": [
            { "op": "update", "code": "1.1.1.2", "set": { "title": "Rate-limit tests for Arabic errors" } }
        ] }))
        .unwrap();
        let cause = Cause { kind: CauseKind::Edit, by: "user:local".into(), summary: "Rename".into(), proposal: None };
        let (saved, diff) = s.apply_patch(&patch, cause, None).unwrap();
        assert!(saved.live);
        assert_eq!((saved.plan.meta.rev, saved.plan.meta.parent_rev), (2, Some(1)));
        assert_eq!(saved.plan.meta.cause.kind, CauseKind::Edit);
        assert_eq!(diff.changed[0].code, "1.1.1.2");
        let err = s.apply_patch(&patch, Cause::default(), None).unwrap_err();
        assert!(matches!(err, MimarError::Conflict { base: 1, live: 2 }), "{err}");
        // A code from a superseded-then-gone node is never reused.
        let add: Patch = serde_json::from_value(json!({ "ops": [{ "op": "add", "parent": "1.1.1", "node": {
            "type": "brick", "title": "Third", "kind": "test", "deliverable": "d", "acceptance": [{ "text": "t", "check": "c" }],
            "touches": ["x"], "risk": "low", "human_gate": "none",
            "estimate": { "ai_turns": 1, "review_min": 1, "confidence": "high" } } }] }))
        .unwrap();
        let (saved, _) = s.apply_patch(&add, Cause::default(), None).unwrap();
        assert!(saved.plan.find("1.1.1.3").is_some());
    }

    #[test]
    fn proposals_get_ids_and_gates_track_the_latest_revision() {
        let (_d, s) = store();
        let saved = s.save_revision(crate::validate::tests::good(), None).unwrap();
        let p = Proposal {
            proposal: 1,
            id: String::new(),
            base_rev: 1,
            instruction: "split".into(),
            nodes: vec![],
            status: ProposalStatus::Open,
            rationale: String::new(),
            patch: Patch { patch: 1, base_rev: Some(1), summary: String::new(), ops: vec![] },
            validation: Report::default(),
            diff: Diff::default(),
            model: String::new(),
            cost_usd: None,
            created_unix: 1,
            decided_unix: None,
            accepted_rev: None,
            comment: None,
        };
        assert_eq!(s.add_proposal(p.clone()).unwrap().id, "P-0001");
        assert_eq!(s.add_proposal(p).unwrap().id, "P-0002");
        assert_eq!(s.proposals().unwrap()[0].id, "P-0002", "newest first");

        assert_eq!(s.gate_status("REQ-0001").unwrap().0, GateStatus::Awaiting);
        assert_eq!(s.gate_status("REQ-0009").unwrap().0, GateStatus::None);
        let entry = |d: Decision, rev: u32| GateEntry {
            gate: "G1".into(),
            request: "REQ-0001".into(),
            rev,
            decision: d,
            by: "user:local".into(),
            comment: String::new(),
            unix: 1,
        };
        s.record_gate(entry(Decision::SendBack, saved.plan.meta.rev)).unwrap();
        assert_eq!(s.gate_status("REQ-0001").unwrap().0, GateStatus::SentBack);
        let mut again = crate::validate::tests::good();
        again.meta.created_unix = 5;
        s.save_revision(again, None).unwrap();
        assert_eq!(s.gate_status("REQ-0001").unwrap().0, GateStatus::Awaiting, "a new revision reopens G1");
        s.record_gate(entry(Decision::Approve, 2)).unwrap();
        let (st, rev, decisions) = s.gate_status("REQ-0001").unwrap();
        assert_eq!((st, rev, decisions.len()), (GateStatus::Approved, Some(2), 2));
    }
}
