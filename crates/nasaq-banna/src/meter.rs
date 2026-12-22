//! The run's live spend in a waves run (ADR 0025): the bricks in flight report every model call
//! here, so the coordinator meters the run's budget per call, not per attempt, and a builder stops
//! after its current step once the run's cap is reached.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// Spend shared by the coordinator and the bricks it runs at once.
#[derive(Debug, Default)]
pub struct Meter {
    /// Each attempt in flight: what its calls cost so far (not yet in the run's `cost_usd`).
    inflight: Mutex<HashMap<String, f64>>,
    /// What the run has spent apart from the attempts in flight (set by the coordinator).
    committed: Mutex<f64>,
    exhausted: AtomicBool,
}

impl Meter {
    /// A meter with nothing spent.
    pub fn new() -> Self {
        Self::default()
    }

    /// Brick `brick`'s attempt has spent `usd` so far.
    pub fn set(&self, brick: &str, usd: f64) {
        if let Ok(mut m) = self.inflight.lock() {
            m.insert(brick.to_string(), usd);
        }
    }

    /// Brick `brick`'s attempt ended: its spend is in the run's cost now.
    pub fn clear(&self, brick: &str) {
        if let Ok(mut m) = self.inflight.lock() {
            m.remove(brick);
        }
    }

    /// The spend of the attempts in flight.
    pub fn live(&self) -> f64 {
        self.inflight.lock().map(|m| m.values().sum()).unwrap_or(0.0)
    }

    /// Sets what the run has spent apart from the attempts in flight.
    pub fn set_committed(&self, usd: f64) {
        if let Ok(mut c) = self.committed.lock() {
            *c = usd;
        }
    }

    /// The run's spend now: committed and in flight.
    pub fn total(&self) -> f64 {
        self.committed.lock().map(|c| *c).unwrap_or(0.0) + self.live()
    }

    /// Marks the run's cap as reached (`true`): builders stop after their current step.
    pub fn exhaust(&self, on: bool) {
        self.exhausted.store(on, Ordering::SeqCst);
    }

    /// Whether the run's cap is reached.
    pub fn exhausted(&self) -> bool {
        self.exhausted.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spend_adds_up_and_clears() {
        let m = Meter::new();
        m.set_committed(1.0);
        m.set("a", 0.25);
        m.set("b", 0.5);
        m.set("a", 0.3);
        assert!((m.total() - 1.8).abs() < 1e-9);
        m.clear("a");
        assert!((m.live() - 0.5).abs() < 1e-9);
        assert!(!m.exhausted());
        m.exhaust(true);
        assert!(m.exhausted());
    }
}
