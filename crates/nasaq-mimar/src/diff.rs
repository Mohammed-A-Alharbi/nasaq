//! What changed between two revisions (pipeline.md §9.1: "G1 shows a diff of the tree"): nodes
//! added, changed field by field, moved, superseded; the project block and cycles as dotted paths.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::*;
use crate::validate::code_key;

/// A node that's new in the later revision.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Added {
    pub code: String,
    #[serde(rename = "type")]
    pub node_type: NodeType,
    pub title: String,
    pub parent: Option<String>,
}

/// One field's old and new value (`null` when absent).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FieldChange {
    pub field: String,
    pub from: Value,
    pub to: Value,
}

/// A node whose fields changed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Changed {
    pub code: String,
    pub fields: Vec<FieldChange>,
}

/// A node under another parent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Moved {
    pub code: String,
    pub from: Option<String>,
    pub to: Option<String>,
}

/// A node that became superseded.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Superseded {
    pub code: String,
    pub reason: Option<String>,
}

/// The difference between revision `from` and revision `to`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Diff {
    pub from: u32,
    pub to: u32,
    pub added: Vec<Added>,
    pub changed: Vec<Changed>,
    pub moved: Vec<Moved>,
    pub superseded: Vec<Superseded>,
    /// The project block and cycles: `project.vision`, `cycles.C1.goal`.
    pub other: Vec<FieldChange>,
}

impl Diff {
    /// True when nothing changed.
    pub fn is_empty(&self) -> bool {
        self.added.is_empty()
            && self.changed.is_empty()
            && self.moved.is_empty()
            && self.superseded.is_empty()
            && self.other.is_empty()
    }
}

/// A node's own fields, without its children.
fn fields(n: &Node) -> BTreeMap<String, Value> {
    let mut n = n.clone();
    n.children.clear();
    match serde_json::to_value(&n) {
        Ok(Value::Object(m)) => m.into_iter().collect(),
        _ => BTreeMap::new(),
    }
}

fn compare(prefix: &str, a: &BTreeMap<String, Value>, b: &BTreeMap<String, Value>, out: &mut Vec<FieldChange>) {
    let keys: std::collections::BTreeSet<&String> = a.keys().chain(b.keys()).collect();
    for k in keys {
        let (x, y) = (a.get(k).cloned().unwrap_or(Value::Null), b.get(k).cloned().unwrap_or(Value::Null));
        if x != y {
            out.push(FieldChange { field: format!("{prefix}{k}"), from: x, to: y });
        }
    }
}

fn object(v: Value) -> BTreeMap<String, Value> {
    match v {
        Value::Object(m) => m.into_iter().collect(),
        _ => BTreeMap::new(),
    }
}

/// The diff from `a` to `b`.
pub fn diff(a: &Plan, b: &Plan) -> Diff {
    let before: BTreeMap<String, (Option<String>, &Node)> =
        a.walk().into_iter().map(|w| (w.node.id.clone(), (w.parent.map(String::from), w.node))).collect();
    let mut d = Diff { from: a.meta.rev, to: b.meta.rev, ..Default::default() };
    let mut after: Vec<_> = b.walk();
    after.sort_by_key(|w| code_key(&w.node.id));
    for w in after {
        let n = w.node;
        let parent = w.parent.map(String::from);
        let Some((old_parent, old)) = before.get(&n.id) else {
            d.added.push(Added { code: n.id.clone(), node_type: n.node_type, title: n.title.clone(), parent });
            continue;
        };
        let mut skip = vec!["moved_from"];
        if *old_parent != parent {
            d.moved.push(Moved { code: n.id.clone(), from: old_parent.clone(), to: parent });
        }
        if n.status == Status::Superseded && old.status != Status::Superseded {
            d.superseded.push(Superseded { code: n.id.clone(), reason: n.superseded_reason.clone() });
            skip.extend(["status", "superseded_reason"]);
        }
        let mut changes = Vec::new();
        compare("", &fields(old), &fields(n), &mut changes);
        changes.retain(|c| !skip.contains(&c.field.as_str()));
        if !changes.is_empty() {
            d.changed.push(Changed { code: n.id.clone(), fields: changes });
        }
    }
    compare(
        "project.",
        &object(serde_json::to_value(&a.project).unwrap_or(Value::Null)),
        &object(serde_json::to_value(&b.project).unwrap_or(Value::Null)),
        &mut d.other,
    );
    let cyc = |p: &Plan| -> BTreeMap<String, Value> {
        p.cycles.iter().map(|c| (c.id.clone(), serde_json::to_value(c).unwrap_or(Value::Null))).collect()
    };
    let (ca, cb) = (cyc(a), cyc(b));
    for id in ca.keys().chain(cb.keys()).collect::<std::collections::BTreeSet<_>>() {
        match (ca.get(id), cb.get(id)) {
            (Some(x), Some(y)) => {
                compare(&format!("cycles.{id}."), &object(x.clone()), &object(y.clone()), &mut d.other)
            }
            (x, y) => d.other.push(FieldChange {
                field: format!("cycles.{id}"),
                from: x.cloned().unwrap_or(Value::Null),
                to: y.cloned().unwrap_or(Value::Null),
            }),
        }
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patch::{Patch, apply};
    use serde_json::json;

    #[test]
    fn a_patch_shows_up_as_added_changed_moved_and_superseded() {
        let a = crate::validate::tests::good();
        let patch: Patch = serde_json::from_value(json!({ "ops": [
            { "op": "add", "parent": "1.1", "ref": "s", "node": { "title": "Unlock", "statement": "x", "acceptance": [{ "text": "y" }] } },
            { "op": "move", "code": "1.1.1.2", "to": "@s" },
            { "op": "update", "code": "1.1.1.1", "set": { "title": "Rate-limit middleware v2" } },
            { "op": "supersede", "code": "0.1.1.1", "reason": "Exists already" },
            { "op": "update", "code": "project", "set": { "vision": "Safer sign-in" } },
            { "op": "update", "code": "cycles", "set": { "cycles": [{ "id": "C1", "goal": "Ship", "review_capacity_min": 600, "bricks": [] }] } },
        ] }))
        .unwrap();
        let (mut b, _) = apply(&a, &patch, &Default::default()).unwrap();
        b.meta.rev = 2;
        let d = diff(&a, &b);
        assert_eq!((d.from, d.to), (1, 2));
        assert_eq!(d.added.len(), 1);
        assert_eq!(d.added[0].code, "1.1.2");
        assert_eq!(d.moved, [Moved { code: "1.1.1.2".into(), from: Some("1.1.1".into()), to: Some("1.1.2".into()) }]);
        assert_eq!(d.superseded[0].reason.as_deref(), Some("Exists already"));
        let c = d.changed.iter().find(|c| c.code == "1.1.1.1").unwrap();
        assert_eq!(
            c.fields,
            [FieldChange {
                field: "title".into(),
                from: json!("Rate-limit middleware"),
                to: json!("Rate-limit middleware v2")
            }]
        );
        assert!(!d.changed.iter().any(|c| c.code == "1.1.1.2"), "a move alone is not a field change");
        let fields: Vec<_> = d.other.iter().map(|f| f.field.as_str()).collect();
        assert_eq!(fields, ["project.vision", "cycles.C1.bricks", "cycles.C1.goal"]);
        assert!(diff(&a, &a).is_empty());
    }
}
