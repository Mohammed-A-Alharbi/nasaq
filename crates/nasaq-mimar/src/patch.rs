//! Patches (pipeline.md §13): every edit, by a person or the AI, is a list of operations against
//! the live revision. Nothing is deleted, codes are never reused, and a moved node keeps its code
//! (§9.3). Applying a patch gives the next revision's content; the store validates and saves it.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::model::*;

/// Schema version of a patch.
pub const PATCH_SCHEMA: u32 = 1;

fn one() -> u32 {
    PATCH_SCHEMA
}

/// A set of operations against one revision.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Patch {
    #[serde(default = "one")]
    pub patch: u32,
    /// The live revision it was made against; `None`: whatever is live.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_rev: Option<u32>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub summary: String,
    pub ops: Vec<Op>,
}

/// One change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Op {
    /// A new node (with any children) under `parent` (`None`: a pillar).
    Add {
        #[serde(default)]
        parent: Option<String>,
        node: Value,
        /// A name later ops in the patch use as `@<ref>`.
        #[serde(default, rename = "ref", skip_serializing_if = "Option::is_none")]
        key: Option<String>,
    },
    /// Replace fields of a node, of `project`, or the `cycles`.
    Update { code: String, set: Map<String, Value> },
    /// Move a node under another parent of the right level.
    Move { code: String, to: String },
    /// Mark a node and everything under it superseded.
    Supersede { code: String, reason: String },
}

/// Why a patch can't apply. Nothing is saved.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PatchError {
    #[error("patch schema {0} isn't supported")]
    Schema(u32),
    #[error("op {index} ({op}): {message}")]
    Op { index: usize, op: &'static str, message: String },
    #[error("unknown reference @{0}")]
    UnknownRef(String),
}

fn op_name(op: &Op) -> &'static str {
    match op {
        Op::Add { .. } => "add",
        Op::Update { .. } => "update",
        Op::Move { .. } => "move",
        Op::Supersede { .. } => "supersede",
    }
}

/// Every code in `plan`.
pub fn codes(plan: &Plan) -> BTreeSet<String> {
    plan.walk().iter().map(|w| w.node.id.clone()).collect()
}

/// The next free code under `parent` (`None`: a pillar), never one in `used`.
pub fn next_code(parent: Option<&str>, used: &BTreeSet<String>) -> String {
    let prefix = parent.map(|p| format!("{p}.")).unwrap_or_default();
    let depth = parent.map(|p| p.split('.').count() + 1).unwrap_or(1);
    let top = used
        .iter()
        .filter(|c| c.starts_with(&prefix) && c.split('.').count() == depth)
        .filter_map(|c| c[prefix.len()..].parse::<u64>().ok())
        .max()
        .unwrap_or(0);
    format!("{prefix}{}", top + 1)
}

fn remove_node(nodes: &mut Vec<Node>, code: &str) -> Option<Node> {
    if let Some(i) = nodes.iter().position(|n| n.id == code) {
        return Some(nodes.remove(i));
    }
    nodes.iter_mut().find_map(|n| remove_node(&mut n.children, code))
}

fn parent_of(plan: &Plan, code: &str) -> Option<String> {
    plan.walk().into_iter().find(|w| w.node.id == code).and_then(|w| w.parent.map(String::from))
}

/// Marks `n` and everything under it superseded, except bricks that are frozen (dispatched or
/// later): their record never changes (pipeline.md §9.3); they stay under the superseded branch.
fn supersede_all(n: &mut Node) {
    if n.node_type == NodeType::Brick && n.status.frozen() {
        return;
    }
    n.status = Status::Superseded;
    for c in &mut n.children {
        supersede_all(c);
    }
}

/// Gives `node` (JSON, maybe without ids) code `code`, and its children the next codes under it.
/// The gate names a model writes in other spellings (`approve-before`, `"approve_before + review"`,
/// `null`), in the form `Gates` reads; a name that is no gate is an error the fix round can act on.
fn tidy_gates(obj: &mut Map<String, Value>, code: &str) -> Result<(), String> {
    let names: Vec<String> = match obj.get("human_gate") {
        None => return Ok(()),
        Some(Value::Null) => {
            obj.remove("human_gate");
            return Ok(());
        }
        Some(Value::String(s)) => s.split(['+', ',', '&']).map(str::to_string).collect(),
        Some(Value::Array(a)) => a.iter().map(|v| v.as_str().unwrap_or("?").to_string()).collect(),
        Some(other) => return Err(format!("{code}: human_gate {other} isn't a gate name or a list of them")),
    };
    let mut gates = Vec::new();
    for raw in names {
        let name = raw.trim().to_lowercase().replace(['-', ' '], "_");
        if name.is_empty() {
            continue;
        }
        if !["none", "review", "approve_before", "approve_after"].contains(&name.as_str()) {
            return Err(format!(
                "{code}: human_gate `{}` isn't a gate: use none, review, approve_before or approve_after",
                raw.trim()
            ));
        }
        if !gates.contains(&name) {
            gates.push(name);
        }
    }
    if gates.len() > 1 {
        gates.retain(|g| g != "none");
    }
    match gates.len() {
        0 => obj.remove("human_gate"),
        _ => obj.insert("human_gate".into(), Value::Array(gates.into_iter().map(Value::String).collect())),
    };
    Ok(())
}

/// Text, from a model that wrote a list or a number for it.
fn as_text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Array(a) => Some(a.iter().filter_map(as_text).collect::<Vec<_>>().join("; ")),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

/// A list of strings, from a model that wrote one string (`"a, b"`) for it.
fn as_list(v: &Value) -> Option<Value> {
    match v {
        Value::Array(a) => Some(Value::Array(a.iter().filter_map(as_text).map(Value::String).collect())),
        Value::String(s) => Some(Value::Array(
            s.split(',').map(str::trim).filter(|x| !x.is_empty()).map(|x| Value::String(x.into())).collect(),
        )),
        _ => None,
    }
}

/// An added node's fields in the forms `Node` reads, the way the first draft's lenient reader takes
/// them (A56): text written as a list, a list written as one string, acceptance items written as
/// plain text, empty values, and fields no node has (dropped, so one stray key doesn't lose the
/// whole patch).
fn tidy_fields(obj: &mut Map<String, Value>) {
    const TEXT: [&str; 9] = [
        "title",
        "description",
        "deliverable",
        "value",
        "statement",
        "deferred",
        "superseded_reason",
        "moved_from",
        "follows",
    ];
    const LISTS: [&str; 3] = ["touches", "depends_on", "outcomes"];
    const KNOWN: [&str; 25] = [
        "id",
        "type",
        "title",
        "status",
        "description",
        "superseded_reason",
        "moved_from",
        "rolling_wave",
        "deferred",
        "asas",
        "outcomes",
        "priority",
        "value",
        "statement",
        "acceptance",
        "kind",
        "deliverable",
        "context",
        "touches",
        "depends_on",
        "follows",
        "hints",
        "risk",
        "human_gate",
        "estimate",
    ];
    obj.retain(|k, v| (KNOWN.contains(&k.as_str()) || k == "children") && !v.is_null());
    for k in TEXT {
        if let Some(v) = obj.get(k).filter(|v| !v.is_string()).and_then(as_text) {
            obj.insert(k.into(), Value::String(v));
        }
    }
    for k in LISTS {
        if let Some(v) = obj.get(k).filter(|v| !v.is_array()).and_then(as_list) {
            obj.insert(k.into(), v);
        }
    }
    for k in ["type", "kind", "risk", "priority", "status"] {
        if let Some(Value::String(s)) = obj.get(k) {
            let tidy = s.trim().to_lowercase();
            obj.insert(k.into(), Value::String(tidy));
        }
    }
    let item = |v: &Value| match v {
        Value::Object(o) => {
            let mut o = o.clone();
            o.retain(|k, v| matches!(k.as_str(), "text" | "check") && !v.is_null());
            if let Some(t) = o.get("text").filter(|t| !t.is_string()).and_then(as_text) {
                o.insert("text".into(), Value::String(t));
            }
            Value::Object(o)
        }
        other => json!({ "text": as_text(other).unwrap_or_default() }),
    };
    if let Some(a) = obj.get("acceptance") {
        let items: Vec<Value> = match a {
            Value::Array(xs) => xs.iter().map(item).collect(),
            other => vec![item(other)],
        };
        obj.insert("acceptance".into(), Value::Array(items));
    }
    if let Some(Value::Object(c)) = obj.get_mut("context") {
        c.retain(|k, v| matches!(k.as_str(), "files" | "sources" | "contracts" | "notes") && !v.is_null());
        for k in ["files", "sources", "contracts"] {
            if let Some(v) = c.get(k).filter(|v| !v.is_array()).and_then(as_list) {
                c.insert(k.into(), v);
            }
        }
        if let Some(n) = c.get("notes").filter(|v| !v.is_string()).and_then(as_text) {
            c.insert("notes".into(), Value::String(n));
        }
    }
}

fn assign(node: &mut Value, code: &str, used: &mut BTreeSet<String>) -> Result<(), String> {
    let obj = node.as_object_mut().ok_or("`node` must be an object")?;
    tidy_fields(obj);
    tidy_gates(obj, code)?;
    obj.insert("id".into(), Value::String(code.to_string()));
    used.insert(code.to_string());
    if let Some(Value::Array(children)) = obj.get_mut("children") {
        for c in children {
            let next = next_code(Some(code), used);
            assign(c, &next, used)?;
        }
    }
    Ok(())
}

fn update_node(n: &mut Node, set: &Map<String, Value>) -> Result<(), String> {
    for k in set.keys() {
        if matches!(k.as_str(), "id" | "type" | "children") {
            return Err(format!("`{k}` can't be changed (use add, move or supersede)"));
        }
    }
    let children = std::mem::take(&mut n.children);
    let mut v = serde_json::to_value(&*n).map_err(|e| e.to_string())?;
    let obj = v.as_object_mut().ok_or("node isn't an object")?;
    for (k, val) in set {
        if val.is_null() {
            obj.remove(k);
        } else {
            obj.insert(k.clone(), val.clone());
        }
    }
    let mut updated: Node = serde_json::from_value(v).map_err(|e| e.to_string())?;
    updated.children = children;
    *n = updated;
    Ok(())
}

/// Applies `patch` to `plan`. `used`: every code in earlier revisions (never reused). Returns the
/// changed plan (its `meta` untouched) and the codes `add` gave, by `ref`.
pub fn apply(
    plan: &Plan,
    patch: &Patch,
    used: &BTreeSet<String>,
) -> Result<(Plan, BTreeMap<String, String>), PatchError> {
    if patch.patch != PATCH_SCHEMA {
        return Err(PatchError::Schema(patch.patch));
    }
    let mut out = plan.clone();
    let mut used: BTreeSet<String> = used.iter().cloned().chain(codes(plan)).collect();
    let mut refs: BTreeMap<String, String> = BTreeMap::new();
    for (index, op) in patch.ops.iter().enumerate() {
        let fail = |message: String| PatchError::Op { index, op: op_name(op), message };
        let resolve = |s: &str, refs: &BTreeMap<String, String>| -> Result<String, PatchError> {
            match s.strip_prefix('@') {
                Some(r) => refs.get(r).cloned().ok_or_else(|| PatchError::UnknownRef(r.to_string())),
                None => Ok(s.to_string()),
            }
        };
        match op {
            Op::Add { parent, node, key } => {
                let parent = parent.as_deref().map(|p| resolve(p, &refs)).transpose()?;
                let want = match &parent {
                    None => NodeType::Pillar,
                    Some(p) => {
                        let pn = out.find(p).ok_or_else(|| fail(format!("no node {p}")))?;
                        pn.node_type.child().ok_or_else(|| fail(format!("{p} is a brick: nothing goes under it")))?
                    }
                };
                let ty = node.get("type").and_then(Value::as_str).unwrap_or(want.name());
                if ty != want.name() {
                    return Err(fail(format!("a {ty} can't go there: a {} is expected", want.name())));
                }
                let mut node = node.clone();
                if let Some(o) = node.as_object_mut() {
                    o.insert("type".into(), Value::String(want.name().into()));
                }
                let asas = node.get("asas").and_then(Value::as_bool).unwrap_or(false);
                let code = if parent.is_none() && asas {
                    if used.contains("0") {
                        return Err(fail("pillar 0 (Asas) exists already".into()));
                    }
                    "0".to_string()
                } else {
                    next_code(parent.as_deref(), &used)
                };
                assign(&mut node, &code, &mut used).map_err(fail)?;
                let n: Node = serde_json::from_value(node).map_err(|e| fail(format!("bad node: {e}")))?;
                match &parent {
                    None => {
                        out.tree.push(n);
                        out.tree.sort_by_key(|p| crate::validate::code_key(&p.id));
                    }
                    Some(p) => out.find_mut(p).ok_or_else(|| fail(format!("no node {p}")))?.children.push(n),
                }
                if let Some(k) = key {
                    refs.insert(k.clone(), code);
                }
            }
            Op::Update { code, set } => {
                let code = resolve(code, &refs)?;
                match code.as_str() {
                    "project" => {
                        let mut v = serde_json::to_value(&out.project).map_err(|e| fail(e.to_string()))?;
                        for (k, val) in set {
                            if val.is_null() {
                                v.as_object_mut().map(|o| o.remove(k));
                            } else {
                                v[k] = val.clone();
                            }
                        }
                        out.project = serde_json::from_value(v).map_err(|e| fail(format!("bad project: {e}")))?;
                    }
                    "cycles" => {
                        let c = set.get("cycles").ok_or_else(|| fail("set `cycles` to the new list".into()))?;
                        out.cycles = serde_json::from_value(c.clone()).map_err(|e| fail(format!("bad cycles: {e}")))?;
                    }
                    _ => {
                        let n = out.find_mut(&code).ok_or_else(|| fail(format!("no node {code}")))?;
                        update_node(n, set).map_err(fail)?;
                    }
                }
            }
            Op::Move { code, to } => {
                let (code, to) = (resolve(code, &refs)?, resolve(to, &refs)?);
                let ty = out.find(&code).ok_or_else(|| fail(format!("no node {code}")))?.node_type;
                let target = out.find(&to).ok_or_else(|| fail(format!("no node {to}")))?.node_type;
                if target.child() != Some(ty) {
                    return Err(fail(format!("a {} can't go under a {}", ty.name(), target.name())));
                }
                if to == code || to.starts_with(&format!("{code}.")) {
                    return Err(fail("a node can't move under itself".into()));
                }
                let old = parent_of(&out, &code).ok_or_else(|| fail(format!("{code} is a pillar: it can't move")))?;
                if old == to {
                    continue;
                }
                let mut n = remove_node(&mut out.tree, &code).ok_or_else(|| fail(format!("no node {code}")))?;
                n.moved_from = if Node::parent_code(&code) == Some(to.as_str()) { None } else { Some(old) };
                out.find_mut(&to).ok_or_else(|| fail(format!("no node {to}")))?.children.push(n);
            }
            Op::Supersede { code, reason } => {
                let code = resolve(code, &refs)?;
                if reason.trim().is_empty() {
                    return Err(fail("say why (`reason`)".into()));
                }
                let n = out.find_mut(&code).ok_or_else(|| fail(format!("no node {code}")))?;
                supersede_all(n);
                n.superseded_reason = Some(reason.clone());
            }
        }
    }
    // `@ref`s in dependencies and cycles, now that every add has its code.
    fn fix(nodes: &mut [Node], refs: &BTreeMap<String, String>) -> Result<(), PatchError> {
        for n in nodes {
            for d in n.depends_on.iter_mut().chain(n.follows.iter_mut()) {
                if let Some(r) = d.strip_prefix('@') {
                    *d = refs.get(r).cloned().ok_or_else(|| PatchError::UnknownRef(r.to_string()))?;
                }
            }
            fix(&mut n.children, refs)?;
        }
        Ok(())
    }
    fix(&mut out.tree, &refs)?;
    for c in &mut out.cycles {
        for b in &mut c.bricks {
            if let Some(r) = b.strip_prefix('@') {
                *b = refs.get(r).cloned().ok_or_else(|| PatchError::UnknownRef(r.to_string()))?;
            }
        }
    }
    Ok((out, refs))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::validate::{Check, validate};
    use serde_json::json;

    fn plan() -> Plan {
        crate::validate::tests::good()
    }

    fn patch(ops: Value) -> Patch {
        serde_json::from_value(json!({ "ops": ops })).unwrap()
    }

    fn brick_json(title: &str) -> Value {
        json!({ "type": "brick", "title": title, "kind": "code", "deliverable": title,
                "acceptance": [{ "text": "ok", "check": "cargo test" }], "touches": ["src/new.rs"],
                "risk": "low", "human_gate": "none",
                "estimate": { "ai_turns": 10, "review_min": 10, "human_hours": 0, "confidence": "high" } })
    }

    #[test]
    fn add_takes_the_next_free_code_never_a_used_one() {
        let used: BTreeSet<String> = ["1.1.1.3".to_string()].into();
        let p = patch(json!([{ "op": "add", "parent": "1.1.1", "ref": "a", "node": brick_json("Lockout notice") },
                              { "op": "update", "code": "@a", "set": { "depends_on": ["1.1.1.1"] } }]));
        let (out, refs) = apply(&plan(), &p, &used).unwrap();
        assert_eq!(refs["a"], "1.1.1.4", "1.1.1.3 was used in an earlier revision");
        assert_eq!(out.find("1.1.1.4").unwrap().depends_on, ["1.1.1.1"]);
        assert!(validate(&out, Check::default()).ok());
    }

    #[test]
    fn add_a_story_with_bricks_and_a_new_pillar() {
        let p = patch(json!([
            { "op": "add", "parent": "1.1", "node": { "title": "Unlock by email", "statement": "As a user…",
              "acceptance": [{ "text": "Given…" }], "children": [brick_json("Unlock link"), brick_json("Unlock mail")] } },
            { "op": "add", "parent": null, "node": { "title": "Reports", "outcomes": ["O1"] } },
        ]));
        let (out, _) = apply(&plan(), &p, &BTreeSet::new()).unwrap();
        let s = out.find("1.1.2").unwrap();
        assert_eq!(s.node_type, NodeType::Story);
        let kids: Vec<_> = s.children.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(kids, ["1.1.2.1", "1.1.2.2"]);
        assert_eq!(out.tree.last().unwrap().id, "2");
        let err = apply(
            &plan(),
            &patch(json!([{ "op": "add", "parent": "1.1", "node": brick_json("x") }])),
            &BTreeSet::new(),
        );
        assert!(err.unwrap_err().to_string().contains("a story is expected"));
        let err = apply(
            &plan(),
            &patch(json!([{ "op": "add", "parent": null, "node": { "title": "A", "asas": true } }])),
            &BTreeSet::new(),
        );
        assert!(err.unwrap_err().to_string().contains("exists already"));
    }

    #[test]
    fn added_nodes_are_read_as_leniently_as_a_first_draft() {
        // A56, from the b02 re-plan: "invalid type: sequence, expected a string" lost the patch.
        let mut b = brick_json("Lockout notice");
        b["deliverable"] = json!(["The notice", "its test"]);
        b["touches"] = json!("src/a.rs, src/b.rs");
        b["acceptance"] = json!(["It shows", { "text": "It logs", "check": "cargo test notice", "why": "x" }]);
        b["context"] = json!({ "files": "src/a.rs", "notes": ["one", "two"] });
        b["key"] = json!("stray");
        b["risk"] = json!("Low");
        b["follows"] = Value::Null;
        let (out, refs) = apply(
            &plan(),
            &patch(json!([{ "op": "add", "parent": "1.1.1", "ref": "a", "node": b }])),
            &BTreeSet::new(),
        )
        .unwrap();
        let n = out.find(&refs["a"]).unwrap();
        assert_eq!(n.deliverable, "The notice; its test");
        assert_eq!(n.touches, ["src/a.rs", "src/b.rs"]);
        assert_eq!(n.acceptance[0].text, "It shows");
        assert_eq!(n.acceptance[1].check.as_deref(), Some("cargo test notice"));
        let c = n.context.as_ref().unwrap();
        assert_eq!((c.files.clone(), c.notes.as_str()), (vec!["src/a.rs".to_string()], "one; two"));
        assert_eq!(n.risk, Some(Risk::Low));
    }

    #[test]
    fn added_bricks_take_gates_in_the_spellings_models_write() {
        // From benchmark b01/b02 re-plans: a gate spelled another way failed every fix round with
        // "data did not match any variant of untagged enum OneOrMany".
        let with = |gate: Value| {
            let mut b = brick_json("Lockout notice");
            b["human_gate"] = gate;
            apply(&plan(), &patch(json!([{ "op": "add", "parent": "1.1.1", "ref": "a", "node": b }])), &BTreeSet::new())
        };
        let gates = |gate: Value| {
            let (out, refs) = with(gate).unwrap();
            out.find(&refs["a"]).unwrap().human_gate.clone()
        };
        let both = Some(Gates(vec![Gate::ApproveBefore, Gate::Review]));
        assert_eq!(gates(json!("approve-before + review")), both);
        assert_eq!(gates(json!(["Approve before", "review", "none"])), both);
        assert_eq!(gates(json!(null)), None);
        assert_eq!(gates(json!("review")), Some(Gates(vec![Gate::Review])));
        let err = with(json!("a person signs it")).unwrap_err().to_string();
        assert!(err.contains("isn't a gate: use none, review"), "{err}");
    }

    #[test]
    fn update_fields_project_and_cycles() {
        let p = patch(json!([
            { "op": "update", "code": "1.1.1.2", "set": { "title": "Rate-limit tests in Arabic too", "risk": "high",
              "human_gate": ["approve_before", "review"] } },
            { "op": "update", "code": "project", "set": { "assumptions": ["Redis is available"] } },
            { "op": "update", "code": "cycles", "set": { "cycles": [{ "id": "C1", "goal": "g", "review_capacity_min": 100, "bricks": ["1.1.1.1"] }] } },
        ]));
        let (out, _) = apply(&plan(), &p, &BTreeSet::new()).unwrap();
        assert_eq!(out.find("1.1.1.2").unwrap().risk, Some(Risk::High));
        assert_eq!(out.project.assumptions, ["Redis is available"]);
        assert_eq!(out.cycles[0].bricks, ["1.1.1.1"]);
        let bad =
            apply(&plan(), &patch(json!([{ "op": "update", "code": "1.1", "set": { "id": "9" } }])), &BTreeSet::new());
        assert!(bad.unwrap_err().to_string().contains("can't be changed"));
        let bad = apply(
            &plan(),
            &patch(json!([{ "op": "update", "code": "1.1", "set": { "priority": "maybe" } }])),
            &BTreeSet::new(),
        );
        assert!(bad.is_err(), "enums are checked");
        let removed = apply(
            &plan(),
            &patch(json!([{ "op": "update", "code": "1.1.1.1", "set": { "context": null } }])),
            &BTreeSet::new(),
        );
        assert!(removed.unwrap().0.find("1.1.1.1").unwrap().context.is_none());
    }

    #[test]
    fn move_keeps_the_code_and_records_the_old_parent() {
        let p = patch(json!([
            { "op": "add", "parent": "1.1", "ref": "s", "node": { "title": "Other", "statement": "x", "acceptance": [{ "text": "y" }] } },
            { "op": "move", "code": "1.1.1.2", "to": "@s" },
        ]));
        let (out, _) = apply(&plan(), &p, &BTreeSet::new()).unwrap();
        let moved = out.find("1.1.1.2").unwrap();
        assert_eq!(moved.moved_from.as_deref(), Some("1.1.1"));
        assert_eq!(out.find("1.1.2").unwrap().children[0].id, "1.1.1.2");
        assert!(validate(&out, Check::default()).rule("E02").is_empty(), "a moved node keeps its code");
        let bad = apply(&plan(), &patch(json!([{ "op": "move", "code": "1.1.1.2", "to": "1.1" }])), &BTreeSet::new());
        assert!(bad.unwrap_err().to_string().contains("can't go under"));
    }

    #[test]
    fn supersede_marks_the_branch_and_needs_a_reason() {
        let p = patch(json!([{ "op": "supersede", "code": "1.1.1", "reason": "Dropped" }]));
        let (out, _) = apply(&plan(), &p, &BTreeSet::new()).unwrap();
        assert!(out.find("1.1.1.1").unwrap().status == Status::Superseded);
        assert_eq!(out.find("1.1.1").unwrap().superseded_reason.as_deref(), Some("Dropped"));
        assert!(codes(&out).contains("1.1.1.2"), "nothing is deleted");
        let mut done = plan();
        done.find_mut("1.1.1.1").unwrap().status = Status::Done;
        let (out, _) = apply(&done, &p, &BTreeSet::new()).unwrap();
        assert_eq!(out.find("1.1.1.1").unwrap().status, Status::Done, "a done brick's record never changes");
        assert_eq!(out.find("1.1.1.2").unwrap().status, Status::Superseded);
        assert!(validate(&out, Check { previous: Some(&done), ..Default::default() }).rule("E09").is_empty());
        let bad =
            apply(&plan(), &patch(json!([{ "op": "supersede", "code": "1.1.1", "reason": " " }])), &BTreeSet::new());
        assert!(bad.is_err());
    }

    #[test]
    fn unknown_codes_and_refs_fail_the_whole_patch() {
        let bad = apply(&plan(), &patch(json!([{ "op": "move", "code": "7", "to": "1" }])), &BTreeSet::new());
        assert!(matches!(bad, Err(PatchError::Op { index: 0, .. })));
        let bad = apply(
            &plan(),
            &patch(json!([{ "op": "update", "code": "1.1.1.2", "set": { "depends_on": ["@nope"] } }])),
            &BTreeSet::new(),
        );
        assert_eq!(bad.unwrap_err(), PatchError::UnknownRef("nope".into()));
        assert!(
            serde_json::from_value::<Patch>(json!({ "ops": [{ "op": "delete", "code": "1" }] })).is_err(),
            "no delete op"
        );
    }
}
