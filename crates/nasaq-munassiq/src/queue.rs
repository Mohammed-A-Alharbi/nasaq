//! The queue and the dispatch rules (ADR 0025), pure code over the run: which brick starts next.
//!
//! Order: wave order (MIMAR+ `waves`), then WSJF-lite (mimar.md §6.4: priority and risk over review
//! minutes), then code. A brick is **dispatchable** when it is `ready` or `rework` with attempts
//! left, every dependency is `done`, its `approve_before` gate is approved, no brick in flight has
//! a touch set that overlaps its own (glob-aware), a lane is free, and its review fits the day.

use std::collections::HashMap;

use nasaq_banna::run::{GateKind, GateStatus};
use nasaq_banna::{BrickState, Run};
use nasaq_mimar::validate::overlaps;
use nasaq_mimar::{Node, Priority, Risk};

/// What the queue knows of a brick besides its state in the run.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Item {
    pub code: String,
    /// Bricks of the run it waits for (merged first).
    pub depends_on: Vec<String>,
    pub touches: Vec<String>,
    pub review_min: u32,
    /// Its place in the queue: wave index, then WSJF-lite (higher first), then code.
    pub wave: usize,
    pub score: f64,
}

/// The queue of a run.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Queue {
    /// In queue order.
    pub items: Vec<Item>,
}

/// WSJF-lite (mimar.md §6.4): priority and risk over review minutes.
pub fn score(node: &Node) -> f64 {
    let value = match node.priority {
        Some(Priority::Must) => 8.0,
        Some(Priority::Should) => 5.0,
        Some(Priority::Could) => 3.0,
        Some(Priority::Wont) => 1.0,
        None => 4.0,
    };
    let risk = match node.risk {
        Some(Risk::Critical) => 4.0,
        Some(Risk::High) => 3.0,
        Some(Risk::Medium) => 2.0,
        Some(Risk::Low) | None => 1.0,
    };
    let review = node.estimate.as_ref().map_or(10, |e| e.review_min).max(1);
    (value + risk) / f64::from(review)
}

/// Code order: `1.1.10` after `1.1.2`.
fn code_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let key = |s: &str| s.split(['.', '-']).map(|p| p.parse::<u64>().unwrap_or(u64::MAX)).collect::<Vec<_>>();
    key(a).cmp(&key(b)).then_with(|| a.cmp(b))
}

impl Queue {
    /// The queue for `run`: its bricks' contracts come from `nodes` (the live plan's, or an
    /// integration brick's own); `waves` are the run's, in order.
    pub fn build(run: &Run, nodes: &HashMap<String, Node>) -> Self {
        let wave_of = |code: &str| run.waves.iter().position(|w| w.bricks.iter().any(|b| b == code));
        let in_run = |code: &String| run.bricks.iter().any(|b| &b.brick == code);
        let mut items: Vec<Item> = run
            .bricks
            .iter()
            .map(|b| {
                let node = b.contract.as_ref().or_else(|| nodes.get(&b.brick));
                // An integration brick goes where the brick it integrates is.
                let anchor = b.integrates.as_ref().map_or(b.brick.as_str(), |i| i.brick.as_str());
                Item {
                    code: b.brick.clone(),
                    depends_on: node
                        .map(|n| n.depends_on.iter().filter(|d| in_run(d)).cloned().collect())
                        .unwrap_or_default(),
                    touches: node.map(|n| n.touches.clone()).unwrap_or_default(),
                    review_min: node.and_then(|n| n.estimate.as_ref()).map_or(0, |e| e.review_min),
                    wave: wave_of(anchor).unwrap_or(run.waves.len()),
                    score: node.map_or(0.0, score),
                }
            })
            .collect();
        items.sort_by(|a, b| {
            a.wave
                .cmp(&b.wave)
                .then_with(|| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal))
                .then_with(|| code_cmp(&a.code, &b.code))
        });
        Self { items }
    }

    /// Item `code`.
    pub fn get(&self, code: &str) -> Option<&Item> {
        self.items.iter().find(|i| i.code == code)
    }

    /// The position of `code` in the queue (the end when it isn't there).
    pub fn rank(&self, code: &str) -> usize {
        self.items.iter().position(|i| i.code == code).unwrap_or(self.items.len())
    }
}

/// A brick holds a lane and its touch set: it is building or verifying.
pub fn in_flight(s: BrickState) -> bool {
    matches!(s, BrickState::Dispatched | BrickState::Building | BrickState::Verifying)
}

/// What else limits dispatch now.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Limits {
    pub free_lanes: u32,
    /// `[review] minutes_per_day`.
    pub minutes_per_day: u32,
    /// Review minutes already decided today.
    pub reviewed_today: u32,
    /// After `cheap_only`: only these bricks start.
    pub only: Option<Vec<String>>,
    /// The brick being merged now (its touch set is held as well).
    pub merging: Option<String>,
    /// Bricks whose attempt was handed to a lane and hasn't moved yet: in flight.
    pub running: Vec<String>,
}

/// Why a brick doesn't start now (for `review.held` and tests).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hold {
    NotReady,
    Dependencies,
    Gate,
    Overlap(String),
    Review,
    Budget,
}

/// Review minutes of bricks waiting for or heading to a person (a review gate not decided yet).
pub fn pending_review(run: &Run, q: &Queue) -> u32 {
    run.bricks
        .iter()
        .filter(|b| {
            // A gate where a person looks at the work (`review`, `approve_after`) still to be decided.
            let open = b.gates.iter().any(|g| {
                g.gate.reviews_work()
                    && matches!(g.status, GateStatus::Pending | GateStatus::Awaiting | GateStatus::SentBack)
            });
            open && (in_flight(b.state) || b.state == BrickState::InReview)
        })
        .map(|b| q.get(&b.brick).map_or(0, |i| i.review_min))
        .sum()
}

/// Whether brick `code` can start now, and why not.
pub fn check(run: &Run, q: &Queue, lim: &Limits, code: &str) -> Result<(), Hold> {
    let Some(b) = run.brick(code) else { return Err(Hold::NotReady) };
    let Some(item) = q.get(code) else { return Err(Hold::NotReady) };
    let startable = match b.state {
        BrickState::Ready => true,
        BrickState::Rework => b.attempt < b.max_attempts,
        _ => false,
    };
    if !startable {
        return Err(Hold::NotReady);
    }
    if let Some(only) = &lim.only
        && !only.iter().any(|c| c == code)
    {
        return Err(Hold::Budget);
    }
    if item.depends_on.iter().any(|d| run.brick(d).is_some_and(|x| x.state != BrickState::Done)) {
        return Err(Hold::Dependencies);
    }
    if b.gate(GateKind::ApproveBefore).is_some_and(|g| g.status != GateStatus::Approved) {
        return Err(Hold::Gate);
    }
    for other in &run.bricks {
        if other.brick == code {
            continue;
        }
        let holds = in_flight(other.state) || lim.merging.as_deref() == Some(other.brick.as_str());
        if !holds {
            continue;
        }
        let theirs = q.get(&other.brick).map(|i| i.touches.as_slice()).unwrap_or(&[]);
        if item.touches.iter().any(|a| theirs.iter().any(|t| overlaps(a, t))) {
            return Err(Hold::Overlap(other.brick.clone()));
        }
    }
    if b.reviewed_by_person() && item.review_min > 0 {
        let pending = pending_review(run, q);
        let left = lim.minutes_per_day.saturating_sub(lim.reviewed_today);
        // A brick larger than a day still runs when nothing else waits for a person.
        if pending > 0 && pending + item.review_min > left {
            return Err(Hold::Review);
        }
        if pending == 0 && left == 0 {
            return Err(Hold::Review);
        }
    }
    Ok(())
}

/// Bricks whose `approve_before` gate should open now: ready, every dependency done, and the
/// gate not opened yet. Without this a waves run never asks and leaves them stuck.
pub fn start_gates(run: &Run, q: &Queue) -> Vec<String> {
    q.items
        .iter()
        .filter(|item| {
            run.brick(&item.code).is_some_and(|b| {
                b.state == BrickState::Ready
                    && b.gate(GateKind::ApproveBefore)
                        .is_some_and(|g| matches!(g.status, GateStatus::Pending | GateStatus::SentBack))
                    && !item.depends_on.iter().any(|d| run.brick(d).is_some_and(|x| x.state != BrickState::Done))
            })
        })
        .map(|item| item.code.clone())
        .collect()
}

/// The bricks to start now, at most `lim.free_lanes`, in queue order; and the bricks held only
/// by review capacity. Bricks picked together never overlap each other either.
pub fn next(run: &Run, q: &Queue, lim: &Limits) -> (Vec<String>, Vec<String>) {
    let mut picked: Vec<String> = Vec::new();
    let mut held = Vec::new();
    let mut view = run.clone();
    for c in &lim.running {
        if let Some(b) = view.brick_mut(c) {
            b.state = BrickState::Dispatched;
        }
    }
    for item in &q.items {
        if picked.len() as u32 >= lim.free_lanes {
            break;
        }
        match check(&view, q, lim, &item.code) {
            Ok(()) => {
                picked.push(item.code.clone());
                if let Some(b) = view.brick_mut(&item.code) {
                    b.state = BrickState::Dispatched;
                }
            }
            Err(Hold::Review) => held.push(item.code.clone()),
            Err(_) => {}
        }
    }
    (picked, held)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nasaq_banna::run::{BrickRun, Gate, GateSource, WaveRun};
    use nasaq_mimar::{Confidence, Estimate, NodeType};

    fn node(code: &str, touches: &[&str], deps: &[&str]) -> Node {
        let mut n = Node::new(code, NodeType::Brick, code);
        n.touches = touches.iter().map(|s| s.to_string()).collect();
        n.depends_on = deps.iter().map(|s| s.to_string()).collect();
        n.estimate = Some(Estimate { ai_turns: 5, review_min: 10, human_hours: 0.0, confidence: Confidence::High });
        n
    }

    fn brick(code: &str) -> BrickRun {
        BrickRun { brick: code.into(), state: BrickState::Ready, max_attempts: 3, ..BrickRun::default() }
    }

    fn setup(nodes: &[Node], waves: &[&[&str]]) -> (Run, HashMap<String, Node>) {
        let run = Run {
            mode: "waves".into(),
            bricks: nodes.iter().map(|n| brick(&n.id)).collect(),
            waves: waves
                .iter()
                .enumerate()
                .map(|(i, w)| WaveRun {
                    id: format!("W{}", i + 1),
                    bricks: w.iter().map(|s| s.to_string()).collect(),
                    ..WaveRun::default()
                })
                .collect(),
            ..Run::default()
        };
        (run, nodes.iter().map(|n| (n.id.clone(), n.clone())).collect())
    }

    fn lim(lanes: u32) -> Limits {
        Limits { free_lanes: lanes, minutes_per_day: 90, ..Limits::default() }
    }

    #[test]
    fn waves_order_then_dependencies_and_lanes() {
        let (mut run, nodes) = setup(
            &[node("1.1", &["a.rs"], &[]), node("1.2", &["b.rs"], &[]), node("2.1", &["c.rs"], &["1.1"])],
            &[&["1.1", "1.2"], &["2.1"]],
        );
        let q = Queue::build(&run, &nodes);
        assert_eq!(q.items.iter().map(|i| i.code.as_str()).collect::<Vec<_>>(), ["1.1", "1.2", "2.1"]);
        assert_eq!(next(&run, &q, &lim(4)).0, ["1.1", "1.2"], "2.1 waits for 1.1");
        assert_eq!(next(&run, &q, &lim(1)).0, ["1.1"]);
        run.brick_mut("1.1").unwrap().state = BrickState::Done;
        run.brick_mut("1.2").unwrap().state = BrickState::Building;
        assert_eq!(next(&run, &q, &lim(1)).0, ["2.1"], "waves roll");
    }

    #[test]
    fn overlapping_touch_sets_never_run_together_even_across_waves() {
        let (mut run, nodes) = setup(
            &[node("1.1", &["src/**"], &[]), node("1.2", &["src/lib.rs"], &[]), node("2.1", &["docs/a.md"], &[])],
            &[&["1.1"], &["1.2", "2.1"]],
        );
        let q = Queue::build(&run, &nodes);
        assert_eq!(next(&run, &q, &lim(3)).0, ["1.1", "2.1"], "1.2 overlaps 1.1 (a glob)");
        run.brick_mut("1.1").unwrap().state = BrickState::Verifying;
        assert_eq!(check(&run, &q, &lim(3), "1.2"), Err(Hold::Overlap("1.1".into())));
        run.brick_mut("1.1").unwrap().state = BrickState::InReview;
        assert_eq!(check(&run, &q, &lim(3), "1.2"), Ok(()), "a brick waiting for a person holds no touch set");
        let mut l = lim(3);
        l.merging = Some("1.1".into());
        assert!(matches!(check(&run, &q, &l, "1.2"), Err(Hold::Overlap(_))), "nor while it merges");
    }

    #[test]
    fn reviews_must_fit_the_day_and_gates_hold() {
        let mut ns = vec![node("1.1", &["a"], &[]), node("1.2", &["b"], &[]), node("1.3", &["c"], &[])];
        for n in &mut ns {
            n.estimate = Some(Estimate { ai_turns: 5, review_min: 50, human_hours: 0.0, confidence: Confidence::High });
        }
        let (mut run, nodes) = setup(&ns, &[&["1.1", "1.2", "1.3"]]);
        for b in &mut run.bricks {
            b.gates.push(Gate {
                gate: GateKind::Review,
                status: GateStatus::Pending,
                source: GateSource::Plan,
                reason: None,
                opened_unix: None,
                decisions: vec![],
            });
        }
        let q = Queue::build(&run, &nodes);
        let (go, held) = next(&run, &q, &lim(3));
        assert_eq!((go, held), (vec!["1.1".to_string()], vec!["1.2".to_string(), "1.3".to_string()]), "50 + 50 > 90");
        let mut l = lim(3);
        l.minutes_per_day = 30;
        assert_eq!(next(&run, &q, &l).0, ["1.1"], "a brick larger than the day runs alone");
        l.reviewed_today = 30;
        assert!(next(&run, &q, &l).0.is_empty(), "the day is used up");
        run.brick_mut("1.1").unwrap().gates.push(Gate {
            gate: GateKind::ApproveBefore,
            status: GateStatus::Awaiting,
            source: GateSource::Plan,
            reason: None,
            opened_unix: None,
            decisions: vec![],
        });
        assert_eq!(check(&run, &q, &lim(3), "1.1"), Err(Hold::Gate));
    }

    #[test]
    fn a_start_gate_opens_once_its_dependencies_are_done() {
        let (mut run, nodes) = setup(
            &[node("1.1", &["a"], &[]), node("1.2", &["b"], &["1.1"]), node("1.3", &["c"], &[])],
            &[&["1.1", "1.2", "1.3"]],
        );
        for code in ["1.2", "1.3"] {
            run.brick_mut(code).unwrap().gates.push(Gate {
                gate: GateKind::ApproveBefore,
                status: GateStatus::Pending,
                source: GateSource::Risk,
                reason: None,
                opened_unix: None,
                decisions: vec![],
            });
        }
        let q = Queue::build(&run, &nodes);
        assert_eq!(start_gates(&run, &q), ["1.3"], "1.2 waits for 1.1 first");
        assert_eq!(next(&run, &q, &lim(3)).0, ["1.1"], "a pending start gate holds the brick");
        run.brick_mut("1.1").unwrap().state = BrickState::Done;
        assert_eq!(start_gates(&run, &q), ["1.2", "1.3"]);
        run.brick_mut("1.3").unwrap().gates[0].status = GateStatus::Awaiting;
        assert_eq!(start_gates(&run, &q), ["1.2"], "an open gate isn't opened again");
    }

    #[test]
    fn attempts_used_up_and_cheap_only_hold() {
        let (mut run, nodes) = setup(&[node("1.1", &["a"], &[]), node("1.2", &["b"], &[])], &[&["1.1", "1.2"]]);
        let q = Queue::build(&run, &nodes);
        let b = run.brick_mut("1.1").unwrap();
        b.state = BrickState::Rework;
        b.attempt = 3;
        let mut l = lim(2);
        assert_eq!(next(&run, &q, &l).0, ["1.2"]);
        l.only = Some(vec![]);
        assert!(next(&run, &q, &l).0.is_empty());
        assert_eq!(code_cmp("1.1.10", "1.1.2"), std::cmp::Ordering::Greater);
    }
}
