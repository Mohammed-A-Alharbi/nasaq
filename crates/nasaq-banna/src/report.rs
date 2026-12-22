//! The run report and its metrics (Reflection: execution.md §6, §8; mimar.md §10; ADR 0026). When a
//! run ends, code computes each brick's actuals against its estimates (first-pass yield, cost,
//! review minutes, attempts, escapes, touch-set violations), writes them to
//! `.nasaq/runs/RUN-NNNN/metrics.yaml` and `report.md`, and adds each brick's result to
//! `.nasaq/runs/history.yaml`, which Al-Muwazzi reads when it routes.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use nasaq_assign::history::{self, PastResult};
use nasaq_mimar::Node;
use serde::{Deserialize, Serialize};

use crate::ExecError;
use crate::reviews;
use crate::run::{BrickKindRun, BrickRun, BrickState, Run, now};

/// Schema version of `metrics.yaml`.
pub const METRICS_SCHEMA: u32 = 1;

/// One brick's actuals against its estimates.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct BrickMetrics {
    pub brick: String,
    pub title: String,
    pub kind: String,
    pub risk: Option<String>,
    pub state: String,
    /// Done on its first attempt: never reworked, sent back or out of its touch set.
    pub first_pass: bool,
    pub attempts: u32,
    pub rework: u32,
    pub start_route: Option<String>,
    pub route: Option<String>,
    pub model: String,
    pub failed_on: Vec<String>,
    pub escalated: bool,
    pub cost_usd: f64,
    pub estimate_usd: Option<f64>,
    pub turns: u32,
    pub estimate_turns: Option<u32>,
    pub review_min: u32,
    pub estimate_review_min: u32,
    pub gate_wait_secs: u64,
    pub touch_set_violations: u32,
    pub escaped: bool,
    pub same_model_review: bool,
    pub unpriced: bool,
    /// Where its evidence is.
    pub evidence: String,
}

/// The run's totals.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Totals {
    pub bricks: u32,
    pub done: u32,
    pub blocked: u32,
    pub skipped: u32,
    /// First-pass bricks over done bricks; `None` with none done.
    pub first_pass_yield: Option<f64>,
    pub attempts: u32,
    pub cost_usd: f64,
    pub estimate_usd: f64,
    pub cost_ratio: Option<f64>,
    pub review_min: u32,
    pub estimate_review_min: u32,
    pub review_ratio: Option<f64>,
    pub escaped: u32,
    pub escape_rate: Option<f64>,
    pub touch_set_violations: u32,
    pub gate_wait_secs: u64,
    pub builder_usd: f64,
    pub verifier_usd: f64,
    pub coordinator_usd: f64,
    pub planner_usd: f64,
    pub secs: u64,
    pub unpriced: bool,
}

/// `metrics.yaml`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RunMetrics {
    /// Schema version, [`METRICS_SCHEMA`].
    pub run_metrics: u32,
    pub run: String,
    pub status: String,
    pub plan_rev: u32,
    pub assign_rev: u32,
    pub bricks: Vec<BrickMetrics>,
    pub totals: Totals,
    pub created_unix: u64,
}

/// `.nasaq/runs/<id>/metrics.yaml`.
pub fn metrics_path(root: &Path, id: &str) -> PathBuf {
    nasaq_storage::record(root, &format!(".nasaq/runs/{id}/metrics.yaml"))
}

/// `.nasaq/runs/<id>/report.md`.
pub fn report_path(root: &Path, id: &str) -> PathBuf {
    nasaq_storage::record(root, &format!(".nasaq/runs/{id}/report.md"))
}

/// The report's path relative to the project, with `/`.
pub fn report_rel(id: &str) -> String {
    format!(".nasaq/runs/{id}/report.md")
}

/// Run `id`'s metrics, if they were written.
pub fn load(root: &Path, id: &str) -> Option<RunMetrics> {
    std::fs::read_to_string(metrics_path(root, id)).ok().and_then(|t| serde_yaml::from_str(&t).ok())
}

/// Run `id`'s report, or `""`.
pub fn markdown_of(root: &Path, id: &str) -> String {
    std::fs::read_to_string(report_path(root, id)).unwrap_or_default()
}

fn ratio(a: f64, b: f64) -> Option<f64> {
    (b > 0.0).then(|| ((a / b) * 1000.0).round() / 1000.0)
}

/// What metrics need besides the run: the bricks' contracts, estimates and the review records.
struct Context {
    nodes: BTreeMap<String, Node>,
    estimate_usd: BTreeMap<String, f64>,
    /// Bricks a later plan brick `follows`: defects found after they were done.
    followed: BTreeSet<String>,
    reviews: Vec<reviews::ReviewRecord>,
    plan_title: String,
}

fn context(root: &Path, run: &Run) -> Context {
    let plan = nasaq_mimar::PlanStore::new(root).live().ok().flatten();
    let mut nodes: BTreeMap<String, Node> = BTreeMap::new();
    let mut followed = BTreeSet::new();
    if let Some(p) = &plan {
        for n in p.bricks() {
            if let Some(f) = &n.follows {
                followed.insert(f.clone());
            }
            nodes.insert(n.id.clone(), n.clone());
        }
    }
    for b in &run.bricks {
        if let Some(c) = &b.contract {
            nodes.insert(b.brick.clone(), c.clone());
        }
    }
    let estimate_usd = nasaq_assign::AssignStore::new(root)
        .current()
        .ok()
        .flatten()
        .map(|m| m.assignments.iter().filter_map(|(k, a)| a.estimate.ai_cost_usd.map(|c| (k.clone(), c))).collect())
        .unwrap_or_default();
    let reviews = reviews::load(root).items.into_iter().filter(|r| r.run == run.id).collect();
    Context { nodes, estimate_usd, followed, reviews, plan_title: plan.map(|p| p.project.title).unwrap_or_default() }
}

fn brick_metrics(b: &BrickRun, cx: &Context) -> BrickMetrics {
    let node = cx.nodes.get(&b.brick);
    let est = node.and_then(|n| n.estimate.as_ref());
    let mine: Vec<&reviews::ReviewRecord> = cx.reviews.iter().filter(|r| r.brick == b.brick).collect();
    let review_min = mine.iter().filter(|r| r.gate != "approve_before").map(|r| r.minutes).sum();
    let gate_wait_secs = mine.iter().filter_map(|r| r.waited_secs).sum();
    let done = b.state == BrickState::Done;
    let escaped = done && (b.escaped || cx.followed.contains(&b.brick));
    BrickMetrics {
        brick: b.brick.clone(),
        title: b.title.clone(),
        kind: history::kind_name(node.and_then(|n| n.kind)),
        risk: node.and_then(|n| n.risk).map(|r| r.name().to_string()),
        state: b.state.name().to_string(),
        first_pass: done && b.reworks == 0 && b.touch_violations == 0 && !b.escaped,
        attempts: b.attempt,
        rework: b.reworks,
        start_route: b.start_route.clone().or(b.builder.route.clone()),
        route: b.builder.route.clone(),
        model: b.builder.model.clone(),
        failed_on: b.failed_on.clone(),
        escalated: b.escalated.is_some(),
        cost_usd: b.used.cost_usd,
        estimate_usd: cx.estimate_usd.get(&b.brick).copied(),
        turns: b.used.turns,
        estimate_turns: est.map(|e| e.ai_turns),
        review_min,
        estimate_review_min: if b.reviewed_by_person() { est.map_or(0, |e| e.review_min) } else { 0 },
        gate_wait_secs,
        touch_set_violations: b.touch_violations,
        escaped,
        same_model_review: b.verifier.same_model,
        unpriced: b.used.unpriced,
        evidence: b.evidence.clone(),
    }
}

/// The metrics of `run` now.
pub fn compute(root: &Path, run: &Run) -> RunMetrics {
    let cx = context(root, run);
    let bricks: Vec<BrickMetrics> = run.bricks.iter().map(|b| brick_metrics(b, &cx)).collect();
    let count = |s: &str| bricks.iter().filter(|b| b.state == s).count() as u32;
    let done = count("done");
    let first = bricks.iter().filter(|b| b.first_pass).count() as u32;
    let escaped = bricks.iter().filter(|b| b.escaped).count() as u32;
    let cost: f64 = bricks.iter().map(|b| b.cost_usd).sum();
    let est: f64 = bricks.iter().filter_map(|b| b.estimate_usd).sum();
    let review: u32 = bricks.iter().map(|b| b.review_min).sum();
    let est_review: u32 = bricks.iter().map(|b| b.estimate_review_min).sum();
    let end = run.finished_unix.unwrap_or_else(now);
    let totals = Totals {
        bricks: bricks.len() as u32,
        done,
        blocked: count("blocked"),
        skipped: count("skipped"),
        first_pass_yield: (done > 0).then(|| ((f64::from(first) / f64::from(done)) * 1000.0).round() / 1000.0),
        attempts: bricks.iter().map(|b| b.attempts).sum(),
        cost_usd: run.cost_usd,
        estimate_usd: est,
        cost_ratio: ratio(cost, est),
        review_min: review,
        estimate_review_min: est_review,
        review_ratio: ratio(f64::from(review), f64::from(est_review)),
        escaped,
        escape_rate: (done > 0).then(|| ((f64::from(escaped) / f64::from(done)) * 1000.0).round() / 1000.0),
        touch_set_violations: bricks.iter().map(|b| b.touch_set_violations).sum(),
        gate_wait_secs: bricks.iter().map(|b| b.gate_wait_secs).sum(),
        builder_usd: run.bricks.iter().map(|b| b.used.builder_usd).sum(),
        verifier_usd: run.bricks.iter().map(|b| b.used.verifier_usd).sum(),
        coordinator_usd: run.coordinator.cost_usd,
        planner_usd: run.planner.cost_usd,
        secs: end.saturating_sub(run.started_unix),
        unpriced: run.unpriced,
    };
    RunMetrics {
        run_metrics: METRICS_SCHEMA,
        run: run.id.clone(),
        status: run.status.name().to_string(),
        plan_rev: run.snapshot.plan_rev,
        assign_rev: run.snapshot.assign_rev,
        bricks,
        totals,
        created_unix: now(),
    }
}

fn usd(v: f64) -> String {
    format!("${v:.4}")
}

fn pct(v: Option<f64>) -> String {
    v.map(|x| format!("{:.0} %", x * 100.0)).unwrap_or_else(|| "–".into())
}

fn est_usd(v: Option<f64>) -> String {
    v.map(usd).unwrap_or_else(|| "–".into())
}

/// The run report in Markdown: also the pull request's body, so it names no local path.
pub fn markdown(run: &Run, m: &RunMetrics, plan_title: &str) -> String {
    let t = &m.totals;
    let mut s = String::new();
    let title = if plan_title.is_empty() { String::new() } else { format!(": {plan_title}") };
    s.push_str(&format!("# {}{title}\n\n", run.id));
    s.push_str(&format!(
        "Run `{}` of request {} (plan revision {}, assignment revision {}), from `{}` at `{}` on branch `{}`. Status: **{}**.\n\n",
        run.mode,
        if run.snapshot.request.is_empty() { "–" } else { &run.snapshot.request },
        run.snapshot.plan_rev,
        run.snapshot.assign_rev,
        run.snapshot.target,
        run.snapshot.base.get(..10).unwrap_or(&run.snapshot.base),
        run.snapshot.branch,
        run.status.name()
    ));
    s.push_str("## Bricks\n\n");
    s.push_str(
        "| Brick | Title | State | Attempts | First pass | Cost (estimate) | Review min (estimate) | Evidence |\n",
    );
    s.push_str("|---|---|---|---|---|---|---|---|\n");
    for b in &m.bricks {
        s.push_str(&format!(
            "| `{}` | {} | {} | {} | {} | {} ({}) | {} ({}) | `{}` |\n",
            b.brick,
            b.title.replace('|', "\\|"),
            b.state,
            b.attempts,
            if b.first_pass { "yes" } else { "no" },
            usd(b.cost_usd),
            est_usd(b.estimate_usd),
            b.review_min,
            b.estimate_review_min,
            b.evidence
        ));
    }
    s.push_str("\n## Metrics\n\n");
    s.push_str(&format!(
        "- First-pass yield: {} ({} of {} done bricks)\n",
        pct(t.first_pass_yield),
        m.bricks.iter().filter(|b| b.first_pass).count(),
        t.done
    ));
    s.push_str(&format!(
        "- Cost: {} against an estimate of {} ({}){}\n",
        usd(t.cost_usd),
        usd(t.estimate_usd),
        pct(t.cost_ratio),
        if t.unpriced { "; some calls had no known price" } else { "" }
    ));
    s.push_str(&format!(
        "  - builders {}, reviewers {}, coordinator {}, planner {}\n",
        usd(t.builder_usd),
        usd(t.verifier_usd),
        usd(t.coordinator_usd),
        usd(t.planner_usd)
    ));
    s.push_str(&format!(
        "- Review minutes: {} against an estimate of {} ({})\n",
        t.review_min,
        t.estimate_review_min,
        pct(t.review_ratio)
    ));
    s.push_str(&format!("- Attempts: {} for {} bricks\n", t.attempts, t.bricks));
    s.push_str(&format!("- Escape rate: {} ({} escaped)\n", pct(t.escape_rate), t.escaped));
    s.push_str(&format!("- Touch-set violations: {}\n", t.touch_set_violations));
    s.push_str(&format!("- Time waiting for a person: {} min\n", t.gate_wait_secs.div_ceil(60)));
    s.push_str(&format!("- Duration: {} min\n", t.secs.div_ceil(60)));
    let mut open = Vec::new();
    for b in &run.bricks {
        match b.state {
            BrickState::Blocked | BrickState::Skipped => open.push(format!(
                "- `{}` is {}: {}",
                b.brick,
                b.state.name(),
                b.reason.as_deref().unwrap_or("no reason recorded").lines().next().unwrap_or("")
            )),
            _ => {}
        }
        if b.verifier.same_model {
            open.push(format!("- `{}` was reviewed on its builder's own model; a person reviewed it", b.brick));
        }
        if b.kind == BrickKindRun::Integration {
            open.push(format!("- `{}` is an integration brick the coordinator added", b.brick));
        }
    }
    for sb in &run.send_backs {
        open.push(format!(
            "- `{}` was sent back to the planner: {}",
            sb.brick,
            sb.proposal
                .as_deref()
                .map(|p| format!("proposal {p} waits at G1"))
                .unwrap_or_else(|| "the planner failed".into())
        ));
    }
    if !open.is_empty() {
        s.push_str("\n## Open items\n\n");
        s.push_str(&open.join("\n"));
        s.push('\n');
    }
    if let Some(d) = &run.delivery {
        s.push_str("\n## Delivery\n\n");
        match (d.status.as_str(), d.method.as_deref()) {
            ("delivered", Some("merge")) => s.push_str(&format!(
                "Merged into `{}`{}.\n",
                d.target,
                d.merge.as_deref().map(|m| format!(" ({})", m.get(..10).unwrap_or(m))).unwrap_or_default()
            )),
            ("delivered", Some("pr")) => s.push_str(&format!(
                "Pull request into `{}`{}.\n",
                d.target,
                d.pr.as_ref().map(|p| format!(": {}", p.url)).unwrap_or_default()
            )),
            (st, _) => s.push_str(&format!("G4: {st}.\n")),
        }
        if d.sync.as_ref().is_some_and(|x| x.moved) {
            s.push_str(&format!(
                "`{}` had moved since the run started; it was merged into `{}` first.\n",
                d.target, run.snapshot.branch
            ));
        }
    }
    s.push_str("\n---\nWritten by NASAQ from the run's records; every brick was verified by checks and reviewed on another model unless noted above.\n");
    s
}

/// Computes the metrics of `run`, writes `metrics.yaml` and `report.md`, and records each brick's
/// result in the history.
pub fn write(root: &Path, run: &Run) -> Result<RunMetrics, ExecError> {
    let m = compute(root, run);
    let cx = context(root, run);
    let text = serde_yaml::to_string(&m)
        .map_err(|e| ExecError::Parse { path: metrics_path(root, &run.id), message: e.to_string() })?;
    nasaq_storage::write_atomic(&metrics_path(root, &run.id), text.as_bytes())?;
    nasaq_storage::write_atomic(&report_path(root, &run.id), markdown(run, &m, &cx.plan_title).as_bytes())?;
    // The run's own review records, committed with it (the ledger in `.nasaq/local/` is this computer's).
    let own = reviews::Ledger { reviews: reviews::REVIEWS_SCHEMA, items: cx.reviews.clone() };
    if !own.items.is_empty() {
        let p = nasaq_storage::record(root, &format!(".nasaq/runs/{}/reviews.yaml", run.id));
        let text =
            serde_yaml::to_string(&own).map_err(|e| ExecError::Parse { path: p.clone(), message: e.to_string() })?;
        nasaq_storage::write_atomic(&p, text.as_bytes())?;
    }
    let results: Vec<PastResult> = m
        .bricks
        .iter()
        .filter(|b| b.attempts > 0)
        .map(|b| PastResult {
            run: run.id.clone(),
            brick: b.brick.clone(),
            kind: b.kind.clone(),
            risk: b.risk.clone(),
            areas: cx.nodes.get(&b.brick).map(|n| history::areas(&n.touches)).unwrap_or_default(),
            start_route: b.start_route.clone(),
            route: b.route.clone(),
            failed_on: b.failed_on.clone(),
            first_pass: b.first_pass,
            state: b.state.clone(),
            attempts: b.attempts,
            escaped: b.escaped,
            cost_usd: b.cost_usd,
            estimate_usd: b.estimate_usd,
            unix: m.created_unix,
        })
        .collect();
    let mut escaped = cx.followed.clone();
    escaped.extend(run.bricks.iter().filter(|b| b.escaped).map(|b| b.brick.clone()));
    history::record(root, results, &escaped).map_err(|e| ExecError::Failed(e.to_string()))?;
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::{Builder, GateKind, RunStatus, Used};

    fn brick(code: &str, state: BrickState, attempt: u32, reworks: u32, cost: f64) -> BrickRun {
        BrickRun {
            brick: code.into(),
            title: format!("Brick {code}"),
            state,
            attempt,
            reworks,
            builder: Builder { model: "a:m".into(), route: Some("fast".into()), autonomy: 3, mode: "auto".into() },
            used: Used { cost_usd: cost, builder_usd: cost, turns: 4, ..Default::default() },
            evidence: format!(".nasaq/evidence/{code}/"),
            ..Default::default()
        }
    }

    #[test]
    fn metrics_count_first_pass_rework_escapes_and_violations() {
        let d = tempfile::tempdir().unwrap();
        let mut b2 = brick("1.1.1.2", BrickState::Done, 2, 1, 0.2);
        b2.failed_on = vec!["fast".into()];
        let mut b3 = brick("1.1.1.3", BrickState::Done, 1, 0, 0.1);
        b3.escaped = true;
        b3.gates.push(crate::run::Gate {
            gate: GateKind::ApproveAfter,
            status: crate::run::GateStatus::Approved,
            source: crate::run::GateSource::Plan,
            reason: None,
            opened_unix: None,
            decisions: Vec::new(),
        });
        let mut b4 = brick("1.1.1.4", BrickState::Blocked, 3, 3, 0.3);
        b4.touch_violations = 1;
        let mut run = Run {
            id: "RUN-0001".into(),
            mode: "waves".into(),
            status: RunStatus::Blocked,
            bricks: vec![brick("1.1.1.1", BrickState::Done, 1, 0, 0.1), b2, b3, b4],
            started_unix: 100,
            finished_unix: Some(400),
            ..Default::default()
        };
        run.planner.cost_usd = 0.05;
        run.total_cost();
        reviews::append(
            d.path(),
            reviews::ReviewRecord {
                run: "RUN-0001".into(),
                brick: "1.1.1.3".into(),
                gate: "approve_after".into(),
                decision: "send_back".into(),
                minutes: 9,
                waited_secs: Some(120),
                decided_unix: 300,
                ..Default::default()
            },
        )
        .unwrap();
        let m = write(d.path(), &run).unwrap();
        let t = &m.totals;
        assert_eq!((t.done, t.blocked, t.escaped, t.touch_set_violations), (3, 1, 1, 1));
        assert_eq!(t.first_pass_yield, Some(0.333), "only 1.1.1.1 is first pass: {m:#?}");
        assert_eq!(t.escape_rate, Some(0.333));
        assert_eq!((t.review_min, t.gate_wait_secs, t.secs), (9, 120, 300));
        assert!((t.cost_usd - 0.75).abs() < 1e-9 && (t.planner_usd - 0.05).abs() < 1e-9, "{t:#?}");
        assert_eq!(load(d.path(), "RUN-0001").unwrap(), m);
        let md = markdown_of(d.path(), "RUN-0001");
        assert!(md.starts_with("# RUN-0001") && md.contains("| `1.1.1.4` |") && md.contains("Open items"), "{md}");
        let h = nasaq_assign::history::load(d.path());
        assert_eq!(h.items.len(), 4);
        let b2h = h.items.iter().find(|x| x.brick == "1.1.1.2").unwrap();
        assert_eq!((b2h.first_pass, b2h.failed_on.clone()), (false, vec!["fast".to_string()]));
        assert!(h.items.iter().find(|x| x.brick == "1.1.1.3").unwrap().escaped);
    }
}
