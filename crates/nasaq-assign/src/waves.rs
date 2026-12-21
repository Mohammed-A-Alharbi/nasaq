//! Waves (pipeline.md §7.2, 6; mimar.md §6.5), computed by code, never by the model: Wave 0 holds
//! the Asas bricks; the rest follow the topological layers of `depends_on`; bricks whose touch sets
//! overlap never share a wave (the later one is ordered after the other, and the order is
//! recorded); each wave is capped by the parallel agents and, when set, by review minutes.

use std::collections::{BTreeMap, BTreeSet};

use nasaq_mimar::validate::overlaps;

use crate::model::{AddedDependency, Wave, WaveKind, code_key};

/// One brick to schedule.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub code: String,
    pub asas: bool,
    /// Bricks it waits for (only those being scheduled count).
    pub depends_on: Vec<String>,
    pub touches: Vec<String>,
    pub review_min: u32,
}

/// The caps on one wave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Caps {
    pub max_parallel: u32,
    pub review_min: Option<u32>,
}

/// The waves, the orders they added, and problems (dependency cycles).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Schedule {
    pub waves: Vec<Wave>,
    pub added: Vec<AddedDependency>,
    pub warnings: Vec<String>,
    /// Bricks caught in a dependency cycle (scheduled last, in code order).
    pub cyclic: Vec<String>,
}

fn by_code(a: &str, b: &str) -> std::cmp::Ordering {
    code_key(a).cmp(&code_key(b))
}

/// Topological order of `items` (codes), smallest code first among the ready ones; bricks left in a
/// cycle come last, in code order.
fn topo(items: &[&Item]) -> (Vec<String>, Vec<String>) {
    let known: BTreeSet<&str> = items.iter().map(|i| i.code.as_str()).collect();
    let mut indeg: BTreeMap<&str, usize> = BTreeMap::new();
    let mut out_edges: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for i in items {
        let deps: BTreeSet<&str> =
            i.depends_on.iter().map(String::as_str).filter(|d| known.contains(d) && *d != i.code).collect();
        indeg.insert(&i.code, deps.len());
        for d in deps {
            out_edges.entry(d).or_default().push(&i.code);
        }
    }
    let mut ready: Vec<&str> = indeg.iter().filter(|(_, n)| **n == 0).map(|(c, _)| *c).collect();
    let mut order = Vec::new();
    while !ready.is_empty() {
        ready.sort_by(|a, b| by_code(b, a));
        let c = ready.pop().unwrap_or_default();
        order.push(c.to_string());
        for n in out_edges.get(c).cloned().unwrap_or_default() {
            if let Some(d) = indeg.get_mut(n) {
                *d -= 1;
                if *d == 0 {
                    ready.push(n);
                }
            }
        }
    }
    let done: BTreeSet<&str> = order.iter().map(String::as_str).collect();
    let mut rest: Vec<String> = known.iter().filter(|c| !done.contains(*c)).map(|c| c.to_string()).collect();
    rest.sort_by(|a, b| by_code(a, b));
    (order, rest)
}

struct Slot {
    bricks: Vec<String>,
    review: u32,
    foundation: bool,
    reasons: Vec<String>,
}

/// The first overlapping pair of touch-set entries.
fn clash(a: &Item, b: &Item) -> Option<String> {
    a.touches.iter().find_map(|ta| {
        b.touches
            .iter()
            .find(|tb| overlaps(ta, tb))
            .map(|tb| if ta == tb { ta.clone() } else { format!("{ta} / {tb}") })
    })
}

/// Schedules `items` into waves.
pub fn compute(items: &[Item], caps: Caps) -> Schedule {
    let by: BTreeMap<&str, &Item> = items.iter().map(|i| (i.code.as_str(), i)).collect();
    let mut out = Schedule::default();
    let mut slots: Vec<Slot> = Vec::new();
    let mut wave_of: BTreeMap<String, usize> = BTreeMap::new();
    let cap_n = caps.max_parallel.max(1) as usize;

    let place = |code: &str, earliest: usize, foundation: bool, slots: &mut Vec<Slot>, out: &mut Schedule| {
        let item = by[code];
        let mut w = earliest;
        loop {
            if w == slots.len() {
                slots.push(Slot { bricks: Vec::new(), review: 0, foundation, reasons: Vec::new() });
            }
            let s = &slots[w];
            let conflict = s.bricks.iter().find_map(|o| clash(item, by[o.as_str()]).map(|t| (o.clone(), t)));
            let full = s.bricks.len() >= cap_n;
            let over_review = caps.review_min.is_some_and(|r| !s.bricks.is_empty() && s.review + item.review_min > r);
            if s.foundation != foundation {
                w += 1;
                continue;
            }
            if let Some((other, t)) = conflict {
                let reason = format!("touch sets overlap on {t}");
                if !item.depends_on.contains(&other) && !out.added.iter().any(|a| a.brick == code && a.after == other) {
                    out.added.push(AddedDependency {
                        brick: code.to_string(),
                        after: other.clone(),
                        reason: reason.clone(),
                    });
                }
                let note = format!("{code} after {other}: {reason}");
                slots[w].reasons.push(note);
                w += 1;
                continue;
            }
            if full {
                slots[w].reasons.push(format!("{code} moved on: the wave has {cap_n} bricks (max_parallel_agents)"));
                w += 1;
                continue;
            }
            if over_review {
                slots[w].reasons.push(format!(
                    "{code} moved on: the wave would pass {} review minutes",
                    caps.review_min.unwrap_or(0)
                ));
                w += 1;
                continue;
            }
            let s = &mut slots[w];
            s.bricks.push(code.to_string());
            s.review += item.review_min;
            return w;
        }
    };

    // Asas first, among themselves.
    let asas: Vec<&Item> = items.iter().filter(|i| i.asas).collect();
    let rest: Vec<&Item> = items.iter().filter(|i| !i.asas).collect();
    for (group, foundation) in [(asas, true), (rest, false)] {
        let base = slots.len();
        let (order, cyclic) = topo(&group);
        if !cyclic.is_empty() {
            out.warnings
                .push(format!("dependency cycle among {}: scheduled last, one after another", cyclic.join(", ")));
            out.cyclic.extend(cyclic.iter().cloned());
        }
        for code in order {
            let item = by[code.as_str()];
            let earliest =
                item.depends_on.iter().filter_map(|d| wave_of.get(d)).map(|w| w + 1).max().unwrap_or(0).max(base);
            let w = place(&code, earliest, foundation, &mut slots, &mut out);
            wave_of.insert(code, w);
        }
        for code in cyclic {
            let earliest = slots.len();
            let w = place(&code, earliest, foundation, &mut slots, &mut out);
            wave_of.insert(code, w);
        }
    }

    let first = if slots.first().is_some_and(|s| s.foundation) { 0 } else { 1 };
    out.waves = slots
        .into_iter()
        .filter(|s| !s.bricks.is_empty())
        .enumerate()
        .map(|(i, s)| Wave {
            id: format!("W{}", i + first),
            kind: if s.foundation {
                WaveKind::Foundation
            } else if s.bricks.len() > 1 {
                WaveKind::Parallel
            } else {
                WaveKind::Serial
            },
            bricks: s.bricks,
            review_min: s.review,
            reasons: s.reasons,
        })
        .collect();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(code: &str, deps: &[&str], touches: &[&str]) -> Item {
        Item {
            code: code.into(),
            asas: code.starts_with("0."),
            depends_on: deps.iter().map(|s| s.to_string()).collect(),
            touches: touches.iter().map(|s| s.to_string()).collect(),
            review_min: 10,
        }
    }

    fn ids(s: &Schedule) -> Vec<(String, Vec<String>)> {
        s.waves.iter().map(|w| (w.id.clone(), w.bricks.clone())).collect()
    }

    const CAPS: Caps = Caps { max_parallel: 4, review_min: None };

    #[test]
    fn asas_first_then_dependency_layers() {
        let s = compute(
            &[
                item("1.1.1.2", &["1.1.1.1"], &["b.rs"]),
                item("0.1.1.1", &[], &["NASAQ.md"]),
                item("1.1.1.1", &[], &["a.rs"]),
                item("2.1.1.1", &[], &["c.rs"]),
            ],
            CAPS,
        );
        assert_eq!(
            ids(&s),
            [
                ("W0".to_string(), vec!["0.1.1.1".to_string()]),
                ("W1".into(), vec!["1.1.1.1".into(), "2.1.1.1".into()]),
                ("W2".into(), vec!["1.1.1.2".into()]),
            ]
        );
        assert_eq!(s.waves[0].kind, WaveKind::Foundation);
        assert_eq!(s.waves[1].kind, WaveKind::Parallel);
        assert_eq!(s.waves[2].kind, WaveKind::Serial);
        assert!(s.added.is_empty());
    }

    #[test]
    fn overlapping_touch_sets_split_and_add_an_order() {
        let s = compute(
            &[
                item("1.1.1.1", &[], &["src/auth/**"]),
                item("1.2.1.1", &[], &["src/auth/login.rs"]),
                item("1.3.1.1", &[], &["docs/x.md"]),
            ],
            CAPS,
        );
        assert_eq!(
            ids(&s),
            [("W1".to_string(), vec!["1.1.1.1".to_string(), "1.3.1.1".into()]), ("W2".into(), vec!["1.2.1.1".into()])]
        );
        assert_eq!(
            s.added,
            [AddedDependency {
                brick: "1.2.1.1".into(),
                after: "1.1.1.1".into(),
                reason: "touch sets overlap on src/auth/login.rs / src/auth/**".into()
            }]
        );
        // A brick after the pushed one comes after it, not before.
        let s = compute(
            &[
                item("1.1.1.1", &[], &["a.rs"]),
                item("1.2.1.1", &[], &["a.rs"]),
                item("1.2.1.2", &["1.2.1.1"], &["z.rs"]),
            ],
            CAPS,
        );
        assert_eq!(s.waves.iter().position(|w| w.bricks.contains(&"1.2.1.2".to_string())), Some(2));
    }

    #[test]
    fn waves_are_capped_by_agents_and_review_minutes() {
        let many: Vec<Item> = (1..=5).map(|i| item(&format!("1.1.1.{i}"), &[], &[&format!("f{i}.rs")])).collect();
        let s = compute(&many, Caps { max_parallel: 2, review_min: None });
        let sizes: Vec<usize> = s.waves.iter().map(|w| w.bricks.len()).collect();
        assert_eq!(sizes, [2, 2, 1]);
        let s = compute(&many, Caps { max_parallel: 10, review_min: Some(25) });
        let sizes: Vec<usize> = s.waves.iter().map(|w| w.bricks.len()).collect();
        assert_eq!(sizes, [2, 2, 1]);
        let mut big = item("1.1.1.9", &[], &["big.rs"]);
        big.review_min = 90;
        let s = compute(&[big], Caps { max_parallel: 2, review_min: Some(25) });
        assert_eq!(s.waves.len(), 1, "one brick always fits");
    }

    #[test]
    fn cycles_are_scheduled_last_with_a_warning() {
        let s = compute(
            &[
                item("1.1.1.1", &["1.1.1.2"], &["a.rs"]),
                item("1.1.1.2", &["1.1.1.1"], &["b.rs"]),
                item("1.2.1.1", &[], &["c.rs"]),
            ],
            CAPS,
        );
        assert_eq!(s.cyclic, ["1.1.1.1", "1.1.1.2"]);
        assert!(s.warnings[0].contains("cycle"));
        assert_eq!(s.waves[0].bricks, ["1.2.1.1"]);
        assert!(s.scheduled_all(3));
    }

    #[test]
    fn the_same_input_gives_the_same_waves() {
        let items = vec![
            item("1.2.1.1", &[], &["x/**"]),
            item("1.1.1.1", &[], &["x/a.rs"]),
            item("1.10.1.1", &["1.1.1.1"], &["y"]),
        ];
        let mut rev = items.clone();
        rev.reverse();
        assert_eq!(compute(&items, CAPS), compute(&rev, CAPS));
    }

    impl Schedule {
        fn scheduled_all(&self, n: usize) -> bool {
            self.waves.iter().map(|w| w.bricks.len()).sum::<usize>() == n
        }
    }
}
