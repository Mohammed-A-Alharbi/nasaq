//! Review minutes (execution.md §14, ADR 0026): every B-gate decision a person makes is recorded in
//! `.nasaq/runs/reviews.yaml` with the minutes it took, so the day's reviewing (UTC, A29) is counted
//! against `[review] minutes_per_day` across every run, and Reflection compares it with the estimates.
//!
//! The minutes are what the person reported, else measured from when the review was first opened
//! (`.nasaq/local/reviews/open.json`), else the brick's estimate.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::ExecError;
use crate::run::now;

/// Schema version of `reviews.yaml`.
pub const REVIEWS_SCHEMA: u32 = 1;

/// A review opened longer ago than this isn't measured (the person left it open).
const MEASURE_WITHIN_SECS: u64 = 3 * 3600;

/// The most minutes a measured review counts.
const MEASURED_MAX: u32 = 120;

/// The most minutes a person may report for one decision.
pub const REPORTED_MAX: u32 = 600;

/// One decision on a B-gate.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ReviewRecord {
    pub run: String,
    pub brick: String,
    /// `approve_before`, `review` or `approve_after`.
    pub gate: String,
    /// `approve`, `send_back` or `cancel`.
    pub decision: String,
    pub by: String,
    pub minutes: u32,
    /// `reported`, `measured` or `estimate`.
    pub source: String,
    pub estimate_min: u32,
    /// When the review was first opened (`get_review`), if it was.
    #[serde(default)]
    pub opened_unix: Option<u64>,
    pub decided_unix: u64,
    /// From the gate opening to the decision.
    #[serde(default)]
    pub waited_secs: Option<u64>,
}

/// `reviews.yaml`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Ledger {
    /// Schema version, [`REVIEWS_SCHEMA`].
    pub reviews: u32,
    #[serde(default)]
    pub items: Vec<ReviewRecord>,
}

/// The day's review capacity (engine-protocol.md, "The review queue and review minutes").
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Capacity {
    /// `YYYY-MM-DD`, UTC.
    pub day: String,
    pub minutes_per_day: u32,
    pub reviewed_today_min: u32,
    /// Estimates of the bricks waiting for a person or heading to one.
    pub waiting_min: u32,
    pub left_min: u32,
    pub over: bool,
}

impl Capacity {
    /// The capacity with `reviewed` minutes used today and `waiting` minutes waiting.
    pub fn new(minutes_per_day: u32, reviewed: u32, waiting: u32) -> Self {
        let left = minutes_per_day.saturating_sub(reviewed);
        Self {
            day: day(now()),
            minutes_per_day,
            reviewed_today_min: reviewed,
            waiting_min: waiting,
            left_min: left,
            over: waiting > left,
        }
    }
}

/// `.nasaq/local/reviews.yaml` of the project at `root`: every run's review records on this computer
/// (each delivered run commits its own in `RUN-NNNN/reviews.yaml`).
pub fn path(root: &Path) -> PathBuf {
    root.join(".nasaq").join("local").join("reviews.yaml")
}

/// The project's review records; empty when there are none.
pub fn load(root: &Path) -> Ledger {
    std::fs::read_to_string(path(root)).ok().and_then(|t| serde_yaml::from_str(&t).ok()).unwrap_or_default()
}

/// Appends `rec` (written atomically).
pub fn append(root: &Path, rec: ReviewRecord) -> Result<(), ExecError> {
    let mut l = load(root);
    l.reviews = REVIEWS_SCHEMA;
    l.items.push(rec);
    let text = serde_yaml::to_string(&l).map_err(|e| ExecError::Parse { path: path(root), message: e.to_string() })?;
    nasaq_storage::local_dir(root, "").map_err(|e| ExecError::io(root, e))?;
    nasaq_storage::write_atomic(&path(root), text.as_bytes())?;
    Ok(())
}

/// The UTC day of `unix`, `YYYY-MM-DD`.
pub fn day(unix: u64) -> String {
    // Days to a civil date (H. Hinnant's algorithm), for the proleptic Gregorian calendar.
    let z = (unix / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Minutes reviewed today (UTC) in the project, across runs.
pub fn reviewed_today(root: &Path) -> u32 {
    let today = day(now());
    load(root).items.iter().filter(|r| day(r.decided_unix) == today).map(|r| r.minutes).sum()
}

/// The minutes of a decision and their source: `reported` (1 to [`REPORTED_MAX`]), else
/// `measured` from `opened` when it is recent (1 to 120), else the `estimate`.
pub fn minutes(reported: Option<u32>, opened: Option<u64>, decided: u64, estimate: u32) -> (u32, &'static str) {
    if let Some(m) = reported.filter(|m| *m > 0) {
        return (m.min(REPORTED_MAX), "reported");
    }
    if let Some(o) = opened
        && o <= decided
        && decided - o <= MEASURE_WITHIN_SECS
    {
        let m = (decided - o).div_ceil(60) as u32;
        return (m.clamp(1, MEASURED_MAX), "measured");
    }
    (estimate, "estimate")
}

/// What is open: `run/brick/gate` → (first opened, the gate's `opened_unix` then).
type Open = BTreeMap<String, (u64, Option<u64>)>;

fn open_path(root: &Path) -> Result<PathBuf, ExecError> {
    Ok(nasaq_storage::local_dir(root, "reviews").map_err(|e| ExecError::io(root, e))?.join("open.json"))
}

fn key(run: &str, brick: &str, gate: &str) -> String {
    format!("{run}/{brick}/{gate}")
}

fn open_map(root: &Path) -> Open {
    open_path(root)
        .ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// Records that the review of `gate` (opened at `gate_opened`) was looked at now, unless it was
/// already since it opened; returns when it was first looked at.
pub fn mark_open(root: &Path, run: &str, brick: &str, gate: &str, gate_opened: Option<u64>) -> u64 {
    let mut m = open_map(root);
    let k = key(run, brick, gate);
    if let Some((first, g)) = m.get(&k)
        && *g == gate_opened
    {
        return *first;
    }
    let t = now();
    m.insert(k, (t, gate_opened));
    if let (Ok(p), Ok(text)) = (open_path(root), serde_json::to_string(&m)) {
        let _ = nasaq_storage::write_atomic(&p, text.as_bytes());
    }
    t
}

/// When the review of `gate` (opened at `gate_opened`) was first looked at, if it was; the record
/// is removed (the decision is being made).
pub fn take_open(root: &Path, run: &str, brick: &str, gate: &str, gate_opened: Option<u64>) -> Option<u64> {
    let mut m = open_map(root);
    let (first, g) = m.remove(&key(run, brick, gate))?;
    if let (Ok(p), Ok(text)) = (open_path(root), serde_json::to_string(&m)) {
        let _ = nasaq_storage::write_atomic(&p, text.as_bytes());
    }
    (g == gate_opened).then_some(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_days() {
        assert_eq!(day(0), "1970-01-01");
        assert_eq!(day(951_782_400), "2000-02-29");
        assert_eq!(day(1_766_361_600), "2025-12-22");
        assert_eq!(day(1_766_361_599), "2025-12-21");
    }

    #[test]
    fn minutes_are_reported_measured_or_estimated() {
        assert_eq!(minutes(Some(12), Some(0), 100, 5), (12, "reported"));
        assert_eq!(minutes(Some(9999), None, 100, 5), (REPORTED_MAX, "reported"));
        assert_eq!(minutes(None, Some(1000), 1000 + 61, 5), (2, "measured"));
        assert_eq!(minutes(None, Some(1000), 1000, 5), (1, "measured"));
        assert_eq!(minutes(None, Some(1000), 1000 + 4 * 3600, 5), (5, "estimate"), "left open too long");
        assert_eq!(minutes(None, None, 100, 5), (5, "estimate"));
        assert_eq!(minutes(Some(0), None, 100, 0), (0, "estimate"));
    }

    #[test]
    fn decisions_are_recorded_and_today_is_counted() {
        let d = tempfile::tempdir().unwrap();
        let rec = |m, unix| ReviewRecord {
            run: "RUN-0001".into(),
            brick: "1.1.1.1".into(),
            gate: "review".into(),
            decision: "approve".into(),
            by: "user:local".into(),
            minutes: m,
            source: "reported".into(),
            decided_unix: unix,
            ..Default::default()
        };
        append(d.path(), rec(7, now())).unwrap();
        append(d.path(), rec(30, 86_400)).unwrap();
        assert_eq!(reviewed_today(d.path()), 7);
        assert_eq!(load(d.path()).reviews, REVIEWS_SCHEMA);
        let c = Capacity::new(90, 7, 100);
        assert_eq!((c.left_min, c.over), (83, true));
    }

    #[test]
    fn a_review_is_opened_once_until_its_gate_opens_again() {
        let d = tempfile::tempdir().unwrap();
        let first = mark_open(d.path(), "RUN-0001", "1.1.1.1", "review", Some(10));
        assert_eq!(mark_open(d.path(), "RUN-0001", "1.1.1.1", "review", Some(10)), first);
        assert_eq!(take_open(d.path(), "RUN-0001", "1.1.1.1", "review", Some(10)), Some(first));
        assert_eq!(take_open(d.path(), "RUN-0001", "1.1.1.1", "review", Some(10)), None, "taken");
        mark_open(d.path(), "RUN-0001", "1.1.1.1", "review", Some(10));
        assert_eq!(take_open(d.path(), "RUN-0001", "1.1.1.1", "review", Some(99)), None, "the gate opened again");
    }
}
