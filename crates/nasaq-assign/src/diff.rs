//! What changed between two MIMAR+ revisions: assignments added, removed and changed (by dotted
//! field path), the waves, the estimate, and the rest (coordinator, requirements, deferred, added
//! dependencies).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::{MimarPlus, code_key};

/// One changed field.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FieldChange {
    /// `model.resolved`, `difficulty.score`…
    pub field: String,
    pub from: Value,
    pub to: Value,
}

/// A brick whose assignment changed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Changed {
    pub brick: String,
    pub fields: Vec<FieldChange>,
}

/// A before and after.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FromTo<T> {
    pub from: T,
    pub to: T,
}

/// The diff between two revisions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Diff {
    pub from: u32,
    pub to: u32,
    pub plan_rev: FromTo<u32>,
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub changed: Vec<Changed>,
    pub waves: Option<FromTo<Value>>,
    pub budget: FromTo<f64>,
    pub other: Vec<FieldChange>,
}

/// Leaves of `v` by dotted path (arrays are leaves).
fn flatten(prefix: &str, v: &Value, out: &mut BTreeMap<String, Value>) {
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                let p = if prefix.is_empty() { k.clone() } else { format!("{prefix}.{k}") };
                flatten(&p, x, out);
            }
        }
        _ => {
            out.insert(prefix.to_string(), v.clone());
        }
    }
}

fn changes(a: &Value, b: &Value, prefix: &str) -> Vec<FieldChange> {
    let (mut x, mut y) = (BTreeMap::new(), BTreeMap::new());
    flatten(prefix, a, &mut x);
    flatten(prefix, b, &mut y);
    let mut keys: Vec<&String> = x.keys().chain(y.keys()).collect();
    keys.sort();
    keys.dedup();
    keys.into_iter()
        .filter_map(|k| {
            let (f, t) = (x.get(k).cloned().unwrap_or(Value::Null), y.get(k).cloned().unwrap_or(Value::Null));
            (f != t).then(|| FieldChange { field: k.clone(), from: f, to: t })
        })
        .collect()
}

/// What changed from `a` to `b`.
pub fn diff(a: &MimarPlus, b: &MimarPlus) -> Diff {
    let mut added: Vec<String> = b.assignments.keys().filter(|k| !a.assignments.contains_key(*k)).cloned().collect();
    let mut removed: Vec<String> = a.assignments.keys().filter(|k| !b.assignments.contains_key(*k)).cloned().collect();
    added.sort_by_key(|c| code_key(c));
    removed.sort_by_key(|c| code_key(c));
    let mut changed: Vec<Changed> = a
        .assignments
        .iter()
        .filter_map(|(code, x)| {
            let y = b.assignments.get(code)?;
            let (mut vx, mut vy) = (serde_json::to_value(x).ok()?, serde_json::to_value(y).ok()?);
            for v in [&mut vx, &mut vy] {
                if let Some(o) = v.as_object_mut() {
                    o.remove("stale");
                }
            }
            let fields = changes(&vx, &vy, "");
            (!fields.is_empty()).then(|| Changed { brick: code.clone(), fields })
        })
        .collect();
    changed.sort_by_key(|c| code_key(&c.brick));
    let wv = |m: &MimarPlus| serde_json::to_value(&m.waves).unwrap_or(Value::Null);
    let waves = (a.waves != b.waves).then(|| FromTo { from: wv(a), to: wv(b) });
    let part = |m: &MimarPlus| {
        serde_json::json!({
            "coordinator": m.coordinator, "requirements": m.requirements, "deferred": m.deferred,
            "added_dependencies": m.added_dependencies, "budget": {
                "ai_cost_usd_cap": m.budget.ai_cost_usd_cap, "cap_source": m.budget.cap_source,
            },
        })
    };
    Diff {
        from: a.meta.rev,
        to: b.meta.rev,
        plan_rev: FromTo { from: a.meta.plan_rev, to: b.meta.plan_rev },
        added,
        removed,
        changed,
        waves,
        budget: FromTo { from: a.budget.estimated_usd, to: b.budget.estimated_usd },
        other: changes(&part(a), &part(b), ""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_changed_model_shows_as_its_dotted_field() {
        let a = crate::testkit::plus();
        let mut b = a.clone();
        let x = b.assignments.get_mut("1.1.1.1").unwrap();
        x.model.resolved = Some("anthropic:claude-opus-5-5".into());
        x.stale = true;
        b.assignments.remove("1.1.1.2");
        b.deferred = vec!["1.1.1.3".into()];
        let d = diff(&a, &b);
        assert_eq!(d.changed.len(), 1);
        assert_eq!(d.changed[0].fields.len(), 1, "stale is not a change: {:?}", d.changed[0].fields);
        assert_eq!(d.changed[0].fields[0].field, "model.resolved");
        assert_eq!(d.removed, ["1.1.1.2"]);
        assert_eq!(d.other[0].field, "deferred");
        assert!(d.waves.is_none());
    }
}
