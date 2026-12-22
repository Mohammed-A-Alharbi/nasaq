//! Past results (Reflection, execution.md §8; pipeline.md §9.4): `.nasaq/runs/history.yaml` holds one
//! result per brick per run, written by execution when a run ends. Al-Muwazzi reads it when it
//! routes: a brick whose similar past bricks failed on the route its difficulty gives starts one
//! route up. Similarity and the rule are code, never a model's choice.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use nasaq_mimar::{BrickKind, Node};
use serde::{Deserialize, Serialize};

use crate::AssignError;
use crate::model::TIERS;

/// Schema version of `history.yaml`.
pub const HISTORY_SCHEMA: u32 = 1;

/// How many folders of a touch path make its area.
const AREA_DEPTH: usize = 2;

/// One brick's result in one run.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PastResult {
    pub run: String,
    pub brick: String,
    /// The brick's kind (`code`, `test`…).
    pub kind: String,
    #[serde(default)]
    pub risk: Option<String>,
    /// Its touch set's areas ([`areas`]).
    #[serde(default)]
    pub areas: Vec<String>,
    /// The route its first attempt ran on.
    #[serde(default)]
    pub start_route: Option<String>,
    /// The route of its last attempt.
    #[serde(default)]
    pub route: Option<String>,
    /// Routes an attempt failed verification or a limit on.
    #[serde(default)]
    pub failed_on: Vec<String>,
    /// Done on its first attempt, never reworked or sent back.
    pub first_pass: bool,
    /// Its state when the run reported (`done`, `blocked`, `skipped`…).
    pub state: String,
    pub attempts: u32,
    /// A defect was found after it was done.
    #[serde(default)]
    pub escaped: bool,
    #[serde(default)]
    pub cost_usd: f64,
    #[serde(default)]
    pub estimate_usd: Option<f64>,
    pub unix: u64,
}

/// `history.yaml`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct History {
    /// Schema version, [`HISTORY_SCHEMA`].
    pub brick_history: u32,
    #[serde(default)]
    pub items: Vec<PastResult>,
}

/// `.nasaq/local/history.yaml` of the project at `root`: this computer's index of past results (each
/// delivered run's `metrics.yaml` is the committed record).
pub fn path(root: &Path) -> PathBuf {
    root.join(".nasaq").join("local").join("history.yaml")
}

/// The project's history; empty when there is none or it can't be read.
pub fn load(root: &Path) -> History {
    std::fs::read_to_string(path(root)).ok().and_then(|t| serde_yaml::from_str(&t).ok()).unwrap_or_default()
}

/// Adds `results` to the history, replacing the results of the same brick in the same run, and
/// sets `escaped` on every result whose brick is in `escaped`. Written atomically.
pub fn record(root: &Path, results: Vec<PastResult>, escaped: &BTreeSet<String>) -> Result<History, AssignError> {
    let mut h = load(root);
    h.brick_history = HISTORY_SCHEMA;
    h.items.retain(|x| !results.iter().any(|r| r.run == x.run && r.brick == x.brick));
    h.items.extend(results);
    for x in &mut h.items {
        if escaped.contains(&x.brick) && x.state == "done" {
            x.escaped = true;
        }
    }
    h.items.sort_by(|a, b| (a.unix, &a.run, &a.brick).cmp(&(b.unix, &b.run, &b.brick)));
    let text = serde_yaml::to_string(&h).map_err(|e| AssignError::Yaml { path: path(root), message: e.to_string() })?;
    nasaq_storage::local_dir(root, "").map_err(|e| AssignError::Io { path: path(root), source: e })?;
    nasaq_storage::write_atomic(&path(root), text.as_bytes())?;
    Ok(h)
}

/// A brick kind's name.
pub fn kind_name(kind: Option<BrickKind>) -> String {
    serde_json::to_value(kind.unwrap_or(BrickKind::Code))
        .ok()
        .and_then(|v| v.as_str().map(String::from))
        .unwrap_or_else(|| "code".into())
}

/// The areas of a touch set: each path up to its first wildcard, at most [`AREA_DEPTH`] folders
/// (`src/auth/limit.rs` → `src/auth`, `tests/**` → `tests`, `README.md` → `""`, the root).
pub fn areas(touches: &[String]) -> Vec<String> {
    let mut out = BTreeSet::new();
    for t in touches {
        let t = t.replace('\\', "/");
        let parts: Vec<&str> = t.trim_start_matches("./").split('/').filter(|p| !p.is_empty()).collect();
        let mut dirs = Vec::new();
        for (i, p) in parts.iter().enumerate() {
            if p.contains(['*', '?', '[', '{']) {
                break;
            }
            // The last part names a file unless the path ends with `/`.
            if i + 1 == parts.len() && !t.ends_with('/') {
                break;
            }
            dirs.push(*p);
            if dirs.len() == AREA_DEPTH {
                break;
            }
        }
        out.insert(dirs.join("/"));
    }
    out.into_iter().collect()
}

/// Whether past result `p` is like `brick`: the same kind and an area in common.
pub fn similar(p: &PastResult, brick: &Node) -> bool {
    if p.kind != kind_name(brick.kind) {
        return false;
    }
    let mine = areas(&brick.touches);
    p.areas.iter().any(|a| mine.contains(a))
}

/// A route raised by past results.
#[derive(Debug, Clone, PartialEq)]
pub struct Raise {
    /// The route index to start on.
    pub tier: usize,
    /// Why, for the assignment's reasons.
    pub reason: String,
}

/// The route `brick` should start on given past results, when they say to go up from `tier`:
/// similar bricks failed on `tier`'s route more often than they passed on it first time. Never
/// above the top route.
pub fn raise(brick: &Node, tier: usize, history: &History) -> Option<Raise> {
    let route = *TIERS.get(tier)?;
    if tier + 1 >= TIERS.len() {
        return None;
    }
    let like: Vec<&PastResult> = history.items.iter().filter(|p| similar(p, brick)).collect();
    let failed: Vec<&str> =
        like.iter().filter(|p| p.failed_on.iter().any(|r| r == route)).map(|p| p.brick.as_str()).collect();
    let passed = like
        .iter()
        .filter(|p| p.first_pass && p.start_route.as_deref() == Some(route) && p.failed_on.is_empty())
        .count();
    if failed.is_empty() || failed.len() <= passed {
        return None;
    }
    let mut names: Vec<&str> = failed.clone();
    names.dedup();
    let shown: Vec<&str> = names.iter().take(4).copied().collect();
    let more =
        if names.len() > shown.len() { format!(" and {} more", names.len() - shown.len()) } else { String::new() };
    let to = TIERS[tier + 1];
    Some(Raise {
        tier: tier + 1,
        reason: format!(
            "past results: {} similar brick{} failed on {route} ({}{more}): starts on {to}",
            failed.len(),
            if failed.len() == 1 { "" } else { "s" },
            shown.join(", ")
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::brick;

    fn past(code: &str, areas: &[&str], start: &str, failed_on: &[&str], first: bool) -> PastResult {
        PastResult {
            run: "RUN-0001".into(),
            brick: code.into(),
            kind: "code".into(),
            areas: areas.iter().map(|s| s.to_string()).collect(),
            start_route: Some(start.into()),
            route: Some(start.into()),
            failed_on: failed_on.iter().map(|s| s.to_string()).collect(),
            first_pass: first,
            state: "done".into(),
            attempts: 1,
            ..Default::default()
        }
    }

    #[test]
    fn areas_are_folders_up_to_a_wildcard() {
        let t: Vec<String> =
            ["src/auth/limit.rs", "tests/**", "README.md", "crates/ffi/src/lib.rs", "docs/"].map(String::from).into();
        assert_eq!(areas(&t), ["", "crates/ffi", "docs", "src/auth", "tests"]);
    }

    #[test]
    fn bricks_like_ones_that_failed_on_a_route_start_one_route_up() {
        let b = brick("1.2.1.1", &["crates/ffi/src/bind.rs"]);
        let mut h = History::default();
        assert_eq!(raise(&b, 1, &h), None, "no history, no change");
        h.items.push(past("1.1.1.1", &["crates/ffi"], "balanced", &["balanced"], false));
        let r = raise(&b, 1, &h).expect("raised");
        assert_eq!(r.tier, 2);
        assert_eq!(r.reason, "past results: 1 similar brick failed on balanced (1.1.1.1): starts on smart");
        // As many first-time passes on the route as failures: no change.
        h.items.push(past("1.1.1.2", &["crates/ffi"], "balanced", &[], true));
        assert_eq!(raise(&b, 1, &h), None);
        // Another area or kind isn't similar.
        h.items.push(past("1.1.1.3", &["src/ui"], "balanced", &["balanced"], false));
        let mut doc = past("1.1.1.4", &["crates/ffi"], "balanced", &["balanced"], false);
        doc.kind = "doc".into();
        h.items.push(doc);
        assert_eq!(raise(&b, 1, &h), None);
        // Failures on another route don't count, and the top route can't go higher.
        h.items.push(past("1.1.1.5", &["crates/ffi"], "fast", &["fast"], false));
        assert_eq!(raise(&b, 0, &h).map(|r| r.tier), Some(1));
        assert_eq!(raise(&b, 2, &h), None);
    }

    #[test]
    fn results_are_recorded_replaced_and_marked_escaped() {
        let d = tempfile::tempdir().unwrap();
        let a = past("1.1.1.1", &["src"], "fast", &[], true);
        record(d.path(), vec![a.clone()], &BTreeSet::new()).unwrap();
        let mut again = a.clone();
        again.attempts = 2;
        let h = record(d.path(), vec![again], &BTreeSet::from(["1.1.1.1".to_string()])).unwrap();
        assert_eq!(h.items.len(), 1);
        assert_eq!((h.items[0].attempts, h.items[0].escaped), (2, true));
        assert_eq!(load(d.path()).brick_history, HISTORY_SCHEMA);
    }
}
