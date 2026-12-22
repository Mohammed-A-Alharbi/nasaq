//! Runs across days (ADR 0028): a waves run whose bricks wait only for review time it doesn't have
//! today waits for the next UTC day (`cycle.state: next_day`), and the engine service hosts it
//! again when that day starts ([`due`]), so nobody has to restart it. Pure code over the run.

use nasaq_banna::RunStatus;
use nasaq_banna::run::{Cycle, Run};
use nasaq_banna::{RunStore, reviews};

/// Seconds in a day.
const DAY: u64 = 86_400;

/// When the UTC day after the one of `unix` starts.
pub fn next_day_start(unix: u64) -> u64 {
    (unix / DAY + 1) * DAY
}

/// The cycle of a run that starts working at `now`: active, today, its first day.
pub fn fresh(now: u64) -> Cycle {
    Cycle {
        state: "active".into(),
        day: reviews::day(now),
        days: 1,
        resume_unix: None,
        held: Vec::new(),
        since_unix: now,
    }
}

/// `c` waiting for the next day from `now`, with `held` waiting for review time.
pub fn wait_for_next_day(c: &mut Cycle, now: u64, held: Vec<String>) {
    c.state = "next_day".into();
    c.resume_unix = Some(next_day_start(now));
    c.held = held;
    c.since_unix = now;
}

/// Brings `c` to today; `true` when a new UTC day began for the run (its `days` grew).
pub fn turn(c: &mut Cycle, now: u64) -> bool {
    let today = reviews::day(now);
    let waiting_done = c.state == "next_day" && c.resume_unix.is_none_or(|r| r <= now);
    let new_day = c.day != today;
    if new_day {
        c.day = today;
        c.days += 1;
    }
    if waiting_done {
        c.state = "active".into();
        c.resume_unix = None;
        c.held.clear();
        c.since_unix = now;
    }
    new_day
}

/// Whether `run` waits for a day that has begun by `now`.
pub fn ready_to_resume(run: &Run, now: u64) -> bool {
    run.waves_mode()
        && run.status == RunStatus::Waiting
        && run.cycle.as_ref().is_some_and(|c| c.state == "next_day" && c.resume_unix.is_some_and(|r| r <= now))
}

/// What the engine service's minute check hosts again: waves runs whose next day has begun, and
/// runs whose host died (its host file is there, its process gone). A run its host left on
/// purpose (paused, or stuck until a person acts) has no host file and isn't picked up, so the
/// check never hosts the same idle run every minute.
pub fn due_now(store: &RunStore, now: u64) -> Vec<String> {
    store
        .all()
        .into_iter()
        .filter(|r| {
            r.waves_mode()
                && (ready_to_resume(r, now)
                    || (matches!(r.status, RunStatus::Running | RunStatus::Paused)
                        && crate::live::host(store, &r.id).is_some_and(|h| !h.alive())))
                && crate::live::live_host(store, &r.id).is_none()
        })
        .map(|r| r.id)
        .collect()
}

/// What an engine or the service hosts again when it starts: [`due_now`]'s runs, and every run left
/// `running` or `paused` with no live host (after a crash, a kill or a reboot).
pub fn due(store: &RunStore, now: u64) -> Vec<String> {
    store
        .all()
        .into_iter()
        .filter(|r| {
            r.waves_mode()
                && (ready_to_resume(r, now) || matches!(r.status, RunStatus::Running | RunStatus::Paused))
                && crate::live::live_host(store, &r.id).is_none()
        })
        .map(|r| r.id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_waits_for_the_next_utc_day_and_turns_once_it_begins() {
        // 2025-12-22 20:00 UTC.
        let evening = 1_766_433_600;
        assert_eq!(next_day_start(evening), 1_766_448_000, "2025-12-23 00:00 UTC");
        let mut c = fresh(evening - 3600);
        assert_eq!((c.day.as_str(), c.days), ("2025-12-22", 1));
        wait_for_next_day(&mut c, evening, vec!["1.1.1.2".into()]);
        assert_eq!((c.state.as_str(), c.resume_unix), ("next_day", Some(1_766_448_000)));
        let mut run =
            Run { mode: "waves".into(), status: RunStatus::Waiting, cycle: Some(c.clone()), ..Run::default() };
        assert!(!ready_to_resume(&run, evening + 60), "still today");
        assert!(ready_to_resume(&run, 1_766_448_000 + 5));
        run.status = RunStatus::Running;
        assert!(!ready_to_resume(&run, 1_766_448_000 + 5), "only a waiting run");
        assert!(!turn(&mut c.clone(), evening + 60), "the same day");
        let mut before = c.clone();
        assert!(!turn(&mut before, evening + 60));
        assert_eq!(before.state, "next_day", "not yet");
        assert!(turn(&mut c, 1_766_448_000 + 30));
        assert_eq!((c.state.as_str(), c.day.as_str(), c.days, c.resume_unix), ("active", "2025-12-23", 2, None));
        assert!(c.held.is_empty());
    }

    #[test]
    fn the_minute_check_takes_only_new_days_and_dead_hosts_never_a_run_left_on_purpose() {
        let d = tempfile::tempdir().unwrap();
        let store = RunStore::new(d.path());
        let save = |id: &str, status: RunStatus, cycle: Option<Cycle>| {
            let mut r = Run { id: id.into(), mode: "waves".into(), status, cycle, ..Run::default() };
            store.save(&mut r).unwrap();
        };
        let now = 1_766_448_100;
        let mut waiting = fresh(now - 90_000);
        wait_for_next_day(&mut waiting, now - 90_000, vec!["1.1.1.2".into()]);
        save("RUN-0001", RunStatus::Waiting, Some(waiting));
        save("RUN-0002", RunStatus::Paused, None); // its host left: paused until a person decides
        save("RUN-0003", RunStatus::Running, None); // its host died: the host file stays
        let dead = crate::live::HostFile { kind: "engine".into(), pid: u32::MAX - 7, since_unix: 1, beat_unix: 1 };
        std::fs::write(store.local("RUN-0003").unwrap().join("host.json"), serde_json::to_string(&dead).unwrap())
            .unwrap();
        let sorted = |mut v: Vec<String>| {
            v.sort();
            v
        };
        assert_eq!(sorted(due_now(&store, now)), ["RUN-0001", "RUN-0003"]);
        assert_eq!(sorted(due(&store, now)), ["RUN-0001", "RUN-0002", "RUN-0003"], "at start, every orphan");
    }
}
