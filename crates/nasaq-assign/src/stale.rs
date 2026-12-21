//! Stale tracking (pipeline.md §9.4): which assignments the plan changed under. A brick is stale
//! when it is new, when one of the fields its assignment was made from changed (compared by
//! fingerprint), when a brick it depends on was superseded or removed, when its model left the
//! pool, or when it was unassignable last time. Everything else keeps its assignment.

use std::collections::{BTreeMap, BTreeSet};

use nasaq_mimar::{Node, Plan, Status};
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::inputs::Pool;
use crate::model::MimarPlus;

/// The brick fields an assignment is made from, in a fixed order.
#[derive(Serialize)]
struct Fields<'a> {
    kind: &'a Option<nasaq_mimar::BrickKind>,
    title: &'a str,
    deliverable: &'a str,
    acceptance: &'a [nasaq_mimar::Acceptance],
    context: &'a Option<nasaq_mimar::Context>,
    touches: &'a [String],
    depends_on: &'a [String],
    hints: &'a Option<nasaq_mimar::Hints>,
    risk: &'a Option<nasaq_mimar::Risk>,
    human_gate: &'a Option<nasaq_mimar::Gates>,
    estimate: &'a Option<nasaq_mimar::Estimate>,
}

fn fields(b: &Node) -> Fields<'_> {
    Fields {
        kind: &b.kind,
        title: &b.title,
        deliverable: &b.deliverable,
        acceptance: &b.acceptance,
        context: &b.context,
        touches: &b.touches,
        depends_on: &b.depends_on,
        hints: &b.hints,
        risk: &b.risk,
        human_gate: &b.human_gate,
        estimate: &b.estimate,
    }
}

/// `sha256:<hex>` of the fields `brick`'s assignment depends on.
pub fn fingerprint(brick: &Node) -> String {
    let json = serde_json::to_string(&fields(brick)).unwrap_or_default();
    let digest = Sha256::digest(json.as_bytes());
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    format!("sha256:{hex}")
}

/// The fields in [`Fields`], in order.
const NAMES: [&str; 11] = [
    "kind",
    "title",
    "deliverable",
    "acceptance",
    "context",
    "touches",
    "depends_on",
    "hints",
    "risk",
    "human_gate",
    "estimate",
];

/// The names of the fields that differ between two versions of a brick.
pub fn changed_fields(a: &Node, b: &Node) -> Vec<&'static str> {
    let (x, y) =
        (serde_json::to_value(fields(a)).unwrap_or_default(), serde_json::to_value(fields(b)).unwrap_or_default());
    NAMES.into_iter().filter(|n| x[*n] != y[*n]).collect()
}

/// Stale bricks of `plan` against `previous` (made for `old_plan`), each with its reasons, and the
/// assigned bricks no longer active in `plan`.
pub fn detect(
    plan: &Plan,
    old_plan: Option<&Plan>,
    previous: Option<&MimarPlus>,
    pool: &Pool,
) -> (BTreeMap<String, Vec<String>>, Vec<String>) {
    let active: BTreeMap<&str, &Node> = plan.bricks().into_iter().map(|b| (b.id.as_str(), b)).collect();
    let mut stale: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let Some(prev) = previous else {
        for (code, b) in &active {
            if b.status != Status::Done {
                stale.insert(code.to_string(), vec!["new".into()]);
            }
        }
        return (stale, Vec::new());
    };
    let unassignable: BTreeSet<&str> = prev.unassignable.iter().map(|u| u.brick.as_str()).collect();
    for (code, b) in &active {
        let mut why = Vec::new();
        match prev.assignments.get(*code) {
            None if b.status == Status::Done => continue,
            None => why.push("new".to_string()),
            Some(a) => {
                if a.fingerprint != fingerprint(b) {
                    let fields = old_plan.and_then(|p| p.find(code)).map(|o| changed_fields(o, b)).unwrap_or_default();
                    why.push(if fields.is_empty() {
                        "changed".into()
                    } else {
                        format!("changed: {}", fields.join(", "))
                    });
                }
                for d in &b.depends_on {
                    if !active.contains_key(d.as_str()) {
                        why.push(format!("dependency {d} superseded or removed"));
                    }
                }
                if let Some(m) = &a.model.resolved
                    && pool.get(m).is_none()
                {
                    why.push(format!("model {m} left the pool"));
                }
                if unassignable.contains(code) {
                    why.push("was unassignable".into());
                }
            }
        }
        // A finished brick keeps its record whatever changed (pipeline.md §9.3).
        if !why.is_empty() && b.status != Status::Done {
            stale.insert(code.to_string(), why);
        }
    }
    let removed = prev.assignments.keys().filter(|c| !active.contains_key(c.as_str())).cloned().collect();
    (stale, removed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::brick;

    #[test]
    fn the_fingerprint_follows_the_assignment_fields_only() {
        let a = brick("1.1.1.1", &["a.rs"]);
        let mut b = a.clone();
        b.description = "more words".into();
        b.status = Status::Ready;
        assert_eq!(fingerprint(&a), fingerprint(&b), "status and description don't change an assignment");
        b.risk = Some(nasaq_mimar::Risk::High);
        b.touches.push("b.rs".into());
        assert_ne!(fingerprint(&a), fingerprint(&b));
        assert_eq!(changed_fields(&a, &b), ["touches", "risk"]);
        assert!(fingerprint(&a).starts_with("sha256:") && fingerprint(&a).len() == 71);
    }
}
