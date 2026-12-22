//! What a run's work cost (execution.md §8, ADR 0027): the cost per done brick and the builder's
//! prompt-cache use, kept in `run.yaml` (`costs`) so `nasaq run status` and a dashboard read the
//! same figures without adding them up again.

use nasaq_domain::CacheUse;
use serde::{Deserialize, Serialize};

use crate::run::{BrickState, Run};

/// A run's costs, recomputed whenever the run is saved.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RunCosts {
    /// Bricks done (merged, or verified and waiting to be merged in a waves run).
    pub done_bricks: u32,
    /// What the run spent in all: every brick in every state, and the coordinator.
    pub total_usd: f64,
    /// What the done bricks cost themselves.
    pub done_usd: f64,
    /// `total_usd / done_bricks`: what one done brick cost the run, failed attempts and bricks
    /// that didn't finish included (`None` before the first brick is done).
    pub per_done_brick_usd: Option<f64>,
    pub input_tokens: u64,
    pub output_tokens: u64,
    /// The builders' prompt-cache use, from the calls whose provider reported it (`None`: none
    /// did, unknown rather than zero).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache: Option<CacheUse>,
    /// Of the input of those calls, the share read from the cache.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_hit_ratio: Option<f64>,
    /// A call had no known price: the sums leave it out.
    pub unpriced: bool,
}

fn round(v: f64) -> f64 {
    (v * 1_000_000.0).round() / 1_000_000.0
}

impl RunCosts {
    /// The costs of `run` now.
    pub fn of(run: &Run) -> Self {
        let mut c = RunCosts { total_usd: round(run.cost_usd), unpriced: run.unpriced, ..RunCosts::default() };
        for b in &run.bricks {
            c.input_tokens += b.used.input_tokens;
            c.output_tokens += b.used.output_tokens;
            CacheUse::sum(&mut c.cache, b.used.cache);
            if b.state == BrickState::Done || (b.state == BrickState::Integrating && b.verified) {
                c.done_bricks += 1;
                c.done_usd += b.used.cost_usd;
            }
        }
        c.done_usd = round(c.done_usd);
        c.per_done_brick_usd = (c.done_bricks > 0).then(|| round(run.cost_usd / f64::from(c.done_bricks)));
        c.cache_hit_ratio = c.cache.and_then(|u| u.hit_ratio()).map(|r| (r * 10_000.0).round() / 10_000.0);
        c
    }

    /// One line for people: `$0.0400 per done brick (2 done) · cache 81% of input`.
    pub fn line(&self) -> String {
        let per = match self.per_done_brick_usd {
            Some(p) => format!("${p:.4} per done brick ({} done)", self.done_bricks),
            None => "no brick done yet".to_string(),
        };
        let cache = match self.cache_hit_ratio {
            Some(r) => format!("cache {:.0}% of input", r * 100.0),
            None => "cache not reported".to_string(),
        };
        format!("{per} · {cache}{}", if self.unpriced { " · some calls unpriced" } else { "" })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::{BrickRun, Used};

    fn brick(state: BrickState, usd: f64, cache: Option<CacheUse>) -> BrickRun {
        BrickRun {
            state,
            used: Used { cost_usd: usd, input_tokens: 1000, output_tokens: 100, cache, ..Used::default() },
            ..BrickRun::default()
        }
    }

    #[test]
    fn cost_per_done_brick_counts_what_did_not_finish() {
        let hit = CacheUse { input_tokens: 1000, read_tokens: 800, write_tokens: 100, calls: 3 };
        let mut run = Run {
            bricks: vec![
                brick(BrickState::Done, 0.03, Some(hit)),
                brick(BrickState::Blocked, 0.02, None),
                brick(BrickState::Done, 0.01, None),
            ],
            ..Run::default()
        };
        run.total_cost();
        let c = &run.costs;
        assert_eq!(c.done_bricks, 2);
        assert!((c.total_usd - 0.06).abs() < 1e-9 && (c.done_usd - 0.04).abs() < 1e-9, "{c:?}");
        assert_eq!(c.per_done_brick_usd, Some(0.03));
        assert_eq!(c.cache.map(|u| u.read_tokens), Some(800));
        assert_eq!(c.cache_hit_ratio, Some(0.8));
        assert_eq!(c.line(), "$0.0300 per done brick (2 done) · cache 80% of input");

        let none = Run { bricks: vec![brick(BrickState::Building, 0.01, None)], ..Run::default() };
        let c = RunCosts::of(&none);
        assert_eq!((c.per_done_brick_usd, c.cache, c.cache_hit_ratio), (None, None, None));
        assert_eq!(c.line(), "no brick done yet · cache not reported");
    }
}
