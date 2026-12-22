//! The run's budget (execution.md §8; ADR 0025), pure code: the thresholds and the options a person
//! has at a budget pause. Every model call is metered ([`nasaq_banna::meter::Meter`]); at
//! `pause_at` (80 %) no new brick starts, at `stop_at` (100 %) builders stop after their current
//! step and the run waits for `decide_run_budget`.

use nasaq_banna::run::{CapRaise, RunBudget, now};

/// A threshold the spend crossed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Threshold {
    /// `pause_80`: no new brick starts until `run_resume`.
    Pause,
    /// `stop_100`: builders stop; a person decides.
    Stop,
}

impl Threshold {
    /// The protocol's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Pause => "pause_80",
            Self::Stop => "stop_100",
        }
    }

    /// The pause reason.
    pub fn reason(self) -> &'static str {
        match self {
            Self::Pause => "budget_80",
            Self::Stop => "budget_100",
        }
    }

    /// What a person can do now.
    pub fn options(self) -> Vec<String> {
        match self {
            Self::Pause => vec!["resume".into(), "raise_cap".into(), "stop".into()],
            Self::Stop => vec!["raise_cap".into(), "cheap_only".into(), "stop".into()],
        }
    }
}

/// Updates `b` with the spend now; returns a threshold crossed for the first time.
pub fn meter(b: &mut RunBudget, spent: f64, live: f64) -> Option<Threshold> {
    b.spent_usd = round(spent - live);
    b.live_usd = round(live);
    let cap = b.cap_usd.filter(|c| *c > 0.0)?;
    let ratio = spent / cap;
    b.ratio = Some((ratio * 1000.0).round() / 1000.0);
    if ratio >= b.stop_at && b.state != "exhausted" {
        b.state = "exhausted".into();
        return Some(Threshold::Stop);
    }
    if ratio >= b.pause_at && !b.acknowledged && b.state == "ok" {
        b.state = "paused".into();
        return Some(Threshold::Pause);
    }
    None
}

/// `run_resume` after an 80 % pause: the run goes on to the cap without pausing again.
pub fn acknowledge(b: &mut RunBudget) {
    if b.state == "paused" {
        b.state = "ok".into();
        b.acknowledged = true;
    }
}

/// `raise_cap`: a new cap above what is spent. The 80 % pause applies to the new cap.
pub fn raise(b: &mut RunBudget, to: f64, by: &str) -> Result<(), String> {
    let spent = b.spent_usd + b.live_usd;
    if !to.is_finite() || to <= spent {
        return Err(format!("the new cap must be above what is spent (${spent:.2})"));
    }
    b.raised.push(CapRaise { from: b.cap_usd, to: round(to), by: by.into(), unix: now() });
    b.cap_usd = Some(round(to));
    b.state = "ok".into();
    b.acknowledged = (spent / to) >= b.pause_at;
    b.cheap_only = false;
    b.cheap_bricks.clear();
    Ok(())
}

/// A brick left to build, for `cheap_only`.
#[derive(Debug, Clone, PartialEq)]
pub struct Left {
    pub code: String,
    /// Its builder's route rank: 0 for the cheapest route (`fast`), higher for dearer ones.
    pub rank: u32,
    pub estimate_usd: f64,
}

/// The rank of `route` (`fast` 0, `balanced` 1, `smart` 2, others 3).
pub fn route_rank(route: Option<&str>) -> u32 {
    match route {
        Some("fast") => 0,
        Some("balanced") => 1,
        Some("smart") => 2,
        _ => 3,
    }
}

/// `cheap_only`: the bricks on the cheapest route left, and the cap raised by exactly their
/// estimates. `Err` when no brick is left to build.
pub fn cheap_only(b: &mut RunBudget, left: &[Left], by: &str) -> Result<Vec<String>, String> {
    let Some(min) = left.iter().map(|l| l.rank).min() else {
        return Err("no brick is left to build".into());
    };
    let pick: Vec<&Left> = left.iter().filter(|l| l.rank == min).collect();
    let extra: f64 = pick.iter().map(|l| l.estimate_usd.max(0.0)).sum();
    let spent = b.spent_usd + b.live_usd;
    let to = round(spent + extra.max(0.01));
    b.raised.push(CapRaise { from: b.cap_usd, to, by: by.into(), unix: now() });
    b.cap_usd = Some(to);
    b.state = "ok".into();
    b.acknowledged = true;
    b.cheap_only = true;
    b.cheap_bricks = pick.iter().map(|l| l.code.clone()).collect();
    Ok(b.cheap_bricks.clone())
}

fn round(x: f64) -> f64 {
    (x * 1_000_000.0).round() / 1_000_000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn budget(cap: f64) -> RunBudget {
        RunBudget { cap_usd: Some(cap), ..RunBudget::default() }
    }

    #[test]
    fn pause_at_80_then_stop_at_100_once_each() {
        let mut b = budget(1.0);
        assert_eq!(meter(&mut b, 0.5, 0.1), None);
        assert_eq!((b.spent_usd, b.live_usd), (0.4, 0.1));
        assert_eq!(meter(&mut b, 0.81, 0.0), Some(Threshold::Pause));
        assert_eq!(meter(&mut b, 0.85, 0.0), None, "once");
        acknowledge(&mut b);
        assert_eq!(meter(&mut b, 0.9, 0.0), None, "resumed: no second pause");
        assert_eq!(meter(&mut b, 1.0, 0.0), Some(Threshold::Stop));
        assert_eq!(meter(&mut b, 1.2, 0.0), None);
        assert_eq!(Threshold::Stop.options(), ["raise_cap", "cheap_only", "stop"]);
        let mut none = RunBudget::default();
        assert_eq!(meter(&mut none, 100.0, 0.0), None, "no cap, no threshold");
    }

    #[test]
    fn raising_the_cap_and_cheap_only() {
        let mut b = budget(1.0);
        meter(&mut b, 1.0, 0.0);
        assert!(raise(&mut b, 0.5, "user:local").is_err());
        raise(&mut b, 2.0, "user:local").unwrap();
        assert_eq!((b.cap_usd, b.state.as_str(), b.acknowledged), (Some(2.0), "ok", false));
        assert_eq!(meter(&mut b, 1.7, 0.0), Some(Threshold::Pause), "80 % of the new cap");
        let left = vec![
            Left { code: "a".into(), rank: 1, estimate_usd: 0.2 },
            Left { code: "b".into(), rank: 0, estimate_usd: 0.05 },
            Left { code: "c".into(), rank: 0, estimate_usd: 0.1 },
        ];
        assert_eq!(cheap_only(&mut b, &left, "user:local").unwrap(), ["b", "c"]);
        assert!((b.cap_usd.unwrap() - 1.85).abs() < 1e-9, "raised by exactly their estimates");
        assert!(cheap_only(&mut b, &[], "user:local").is_err());
    }
}
