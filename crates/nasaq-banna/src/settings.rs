//! A brick's settings for a run: limits (execution.md §3.2), the permission mode from its
//! autonomy, its B-gates (mimar.md §4) and the project's checks. `.nasaq/project.toml`:
//!
//! ```toml
//! [run]
//! max_attempts = 3      # attempts per brick before it is blocked
//! max_turns = 40        # model calls per attempt (default: ai_turns × 1.5 + 5, 10 to 150)
//! brick_minutes = 30    # wall clock per attempt
//! context_chars = 120000
//! compact_at_tokens = 80000  # compress old tool output past this (0: never; ADR 0027)
//!
//! [verify]
//! checks = ["cargo test"]   # the project's checks (default: what adoption discovered)
//! timeout_secs = 600
//!
//! [review]
//! minutes_per_day = 90      # a person's review capacity, UTC day
//! ```

use std::path::Path;

use nasaq_mimar::{Gate as PlanGate, Node, Risk};
use nasaq_policy::Mode;

use crate::run::{Gate, GateKind, GateSource, GateStatus, Limits};

/// Review minutes a day by default (execution.md §14, owner decision A22).
pub const MINUTES_PER_DAY: u32 = 90;

/// The `[run]`, `[verify]` and `[review]` settings.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub max_attempts: u32,
    pub max_turns: Option<u32>,
    pub brick_minutes: u32,
    pub context_chars: usize,
    /// Compress the builder's old tool output before a request passes this many tokens (0: never).
    pub compact_at_tokens: u64,
    pub checks: Vec<String>,
    pub timeout_secs: u64,
    /// `[review] minutes_per_day`: a person's review capacity (execution.md §14).
    pub minutes_per_day: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            max_attempts: 3,
            max_turns: None,
            brick_minutes: 30,
            context_chars: 120_000,
            compact_at_tokens: 80_000,
            checks: Vec::new(),
            timeout_secs: nasaq_mudaqqiq::command::DEFAULT_TIMEOUT_SECS,
            minutes_per_day: MINUTES_PER_DAY,
        }
    }
}

/// The settings of the project at `root`.
pub fn load(root: &Path) -> Settings {
    let mut s = Settings::default();
    let table: toml::Table = std::fs::read_to_string(root.join(".nasaq").join("project.toml"))
        .ok()
        .and_then(|t| toml::from_str(&t).ok())
        .unwrap_or_default();
    let int = |sec: &str, key: &str| table.get(sec).and_then(|t| t.get(key)).and_then(|v| v.as_integer());
    if let Some(v) = int("run", "max_attempts") {
        s.max_attempts = v.clamp(1, 10) as u32;
    }
    s.max_turns = int("run", "max_turns").map(|v| v.clamp(1, 500) as u32);
    if let Some(v) = int("run", "brick_minutes") {
        s.brick_minutes = v.clamp(1, 24 * 60) as u32;
    }
    if let Some(v) = int("run", "context_chars") {
        s.context_chars = v.clamp(10_000, 2_000_000) as usize;
    }
    if let Some(v) = int("run", "compact_at_tokens") {
        s.compact_at_tokens = if v <= 0 { 0 } else { v.clamp(8_000, 2_000_000) as u64 };
    }
    if let Some(v) = int("verify", "timeout_secs") {
        s.timeout_secs = v.clamp(5, 7200) as u64;
    }
    if let Some(v) = int("review", "minutes_per_day") {
        s.minutes_per_day = v.clamp(0, 24 * 60) as u32;
    }
    match table.get("verify").and_then(|t| t.get("checks")).and_then(|v| v.as_array()) {
        Some(list) => s.checks = list.iter().filter_map(|v| v.as_str().map(String::from)).collect(),
        None => s.checks = discovered_checks(root),
    }
    s
}

/// The test commands adoption discovered (`.nasaq/adopt/discovery.yaml`).
fn discovered_checks(root: &Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(root.join(".nasaq").join("adopt").join("discovery.yaml")) else {
        return Vec::new();
    };
    let v: serde_yaml::Value = serde_yaml::from_str(&text).unwrap_or_default();
    v.get("test_commands")
        .and_then(|t| t.as_sequence())
        .map(|s| s.iter().filter_map(|c| c.get("command").and_then(|c| c.as_str()).map(String::from)).collect())
        .unwrap_or_default()
}

/// A brick's limits per attempt: turns from its estimate with a margin, the per-brick cost cap
/// (else three times its estimate, else $2), minutes from the settings.
pub fn limits(brick: &Node, estimate_usd: Option<f64>, per_brick_cap: Option<f64>, s: &Settings) -> Limits {
    let turns = s.max_turns.unwrap_or_else(|| {
        let est = brick.estimate.as_ref().map(|e| e.ai_turns).unwrap_or(20);
        ((est as f64 * 1.5).ceil() as u32 + 5).clamp(10, 150)
    });
    let cost_usd = per_brick_cap.or(estimate_usd.map(|e| (e * 3.0).max(0.25))).unwrap_or(2.0);
    Limits { turns, cost_usd, minutes: s.brick_minutes }
}

/// The turn limit for the attempt after one that ran out of turns: twice as many, at most 150.
pub fn more_turns(turns: u32) -> u32 {
    turns.saturating_mul(2).clamp(10, 150)
}

/// The permission mode for an autonomy level (mimar.md §4): 2 asks, 3 and 4 run in `auto`; below
/// 2 an agent doesn't build (`None`). Never `bypass`.
pub fn mode(autonomy: u8) -> Option<Mode> {
    match autonomy {
        0 | 1 => None,
        2 => Some(Mode::Ask),
        _ => Some(Mode::Auto),
    }
}

/// A brick's B-gates: its `human_gate`, raised to its risk's minimum (mimar.md §4), in the order
/// they open: `approve_before`, `review`, `approve_after`.
pub fn gates(brick: &Node) -> Vec<Gate> {
    let mut out: Vec<Gate> = Vec::new();
    let mut add = |kind: GateKind, source: GateSource, reason: Option<String>| {
        if !out.iter().any(|g| g.gate == kind) {
            out.push(Gate {
                gate: kind,
                status: GateStatus::Pending,
                source,
                reason,
                opened_unix: None,
                decisions: Vec::new(),
            });
        }
    };
    if let Some(g) = &brick.human_gate {
        if g.has(PlanGate::ApproveBefore) {
            add(GateKind::ApproveBefore, GateSource::Plan, None);
        }
        if g.has(PlanGate::Review) {
            add(GateKind::Review, GateSource::Plan, None);
        }
        if g.has(PlanGate::ApproveAfter) {
            add(GateKind::ApproveAfter, GateSource::Plan, Some(AFTER.into()));
        }
    }
    match brick.risk {
        Some(Risk::Medium) => add(GateKind::Review, GateSource::Risk, Some("medium risk: a person reviews it".into())),
        Some(Risk::High) => {
            add(GateKind::ApproveBefore, GateSource::Risk, Some("high risk: a person approves the start".into()));
            add(GateKind::Review, GateSource::Risk, Some("high risk: a person reviews it".into()));
        }
        Some(Risk::Critical) => {
            add(GateKind::ApproveBefore, GateSource::Risk, Some("critical risk: a person approves the start".into()));
            add(
                GateKind::ApproveAfter,
                GateSource::Risk,
                Some("critical risk: a person approves the outcome after it is merged into the run branch".into()),
            );
        }
        _ => {}
    }
    out.sort_by_key(|g| match g.gate {
        GateKind::ApproveBefore => 0,
        GateKind::Review => 1,
        GateKind::ApproveAfter => 2,
    });
    out
}

/// Why a plan's `approve_after` gate waits.
const AFTER: &str = "a person approves the outcome after it is merged into the run branch";

#[cfg(test)]
mod tests {
    use super::*;
    use nasaq_mimar::{Estimate, Gates, NodeType};

    fn brick(risk: Risk, gate: Vec<PlanGate>) -> Node {
        let mut b = Node::new("1.1.1.1", NodeType::Brick, "B");
        b.risk = Some(risk);
        b.human_gate = Some(Gates(gate));
        b.estimate =
            Some(Estimate { ai_turns: 10, review_min: 5, human_hours: 0.0, confidence: nasaq_mimar::Confidence::High });
        b
    }

    #[test]
    fn an_attempt_out_of_turns_gets_twice_as_many_next_time() {
        // b01: a brick estimated at 6 turns had 14 and spent 11 reading the code, three times.
        assert_eq!(more_turns(14), 28);
        assert_eq!(more_turns(100), 150);
    }

    #[test]
    fn gates_are_never_below_the_risks_minimum() {
        assert!(gates(&brick(Risk::Low, vec![PlanGate::None])).is_empty());
        let g = gates(&brick(Risk::Low, vec![PlanGate::Review]));
        assert_eq!((g.len(), g[0].source), (1, GateSource::Plan));
        let g = gates(&brick(Risk::Medium, vec![PlanGate::None]));
        assert_eq!((g[0].gate, g[0].source), (GateKind::Review, GateSource::Risk));
        let g: Vec<_> = gates(&brick(Risk::High, vec![PlanGate::None])).iter().map(|g| g.gate).collect();
        assert_eq!(g, [GateKind::ApproveBefore, GateKind::Review]);
        let g: Vec<_> = gates(&brick(Risk::Critical, vec![PlanGate::None])).iter().map(|g| g.gate).collect();
        assert_eq!(g, [GateKind::ApproveBefore, GateKind::ApproveAfter]);
        let g: Vec<_> =
            gates(&brick(Risk::Medium, vec![PlanGate::ApproveAfter])).iter().map(|g| (g.gate, g.source)).collect();
        assert_eq!(g, [(GateKind::Review, GateSource::Risk), (GateKind::ApproveAfter, GateSource::Plan)]);
    }

    #[test]
    fn limits_and_modes() {
        let b = brick(Risk::Low, vec![]);
        let l = limits(&b, Some(0.1), None, &Settings::default());
        assert_eq!((l.turns, l.minutes), (20, 30));
        assert!((l.cost_usd - 0.3).abs() < 1e-9);
        assert_eq!(limits(&b, None, Some(3.0), &Settings::default()).cost_usd, 3.0);
        assert_eq!(mode(1), None);
        assert_eq!(mode(2), Some(Mode::Ask));
        assert_eq!(mode(4), Some(Mode::Auto));
    }

    #[test]
    fn project_settings_are_read() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".nasaq")).unwrap();
        std::fs::write(
            dir.path().join(".nasaq/project.toml"),
            "[run]\nmax_attempts = 2\nbrick_minutes = 5\n[verify]\nchecks = [\"cargo test\"]\ntimeout_secs = 60\n",
        )
        .unwrap();
        let s = load(dir.path());
        assert_eq!((s.max_attempts, s.brick_minutes, s.timeout_secs), (2, 5, 60));
        assert_eq!(s.checks, ["cargo test"]);
    }
}
