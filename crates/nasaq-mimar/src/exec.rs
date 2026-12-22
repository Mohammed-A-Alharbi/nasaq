//! Execution statuses of bricks (execution.md §4, ADR 0024): `.nasaq/runs/bricks.yaml`, written by
//! the execution stage and read here, so the live plan shows each brick's status (`dispatched` …
//! `done`) without a plan revision per transition. A revision's own `status` field stays what the
//! planner wrote; [`overlay`] puts the execution status on top whenever the plan is loaded, so the
//! frozen-brick rule (E09) sees bricks in flight.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::MimarError;
use crate::model::{NodeType, Plan, Status};

/// Schema version of `bricks.yaml`.
pub const BRICK_STATES_SCHEMA: u32 = 1;

/// One brick's execution status.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BrickState {
    pub status: Status,
    /// The run it is in (`RUN-0001`).
    pub run: String,
    pub attempt: u32,
    pub updated_unix: u64,
}

/// `.nasaq/runs/bricks.yaml`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BrickStates {
    /// Schema version, [`BRICK_STATES_SCHEMA`].
    pub brick_states: u32,
    #[serde(default)]
    pub bricks: BTreeMap<String, BrickState>,
}

/// Where the statuses live in the project at `root`: `.nasaq/local/bricks.yaml`, this computer's
/// execution state, never committed (ADR 0026; each run's committed `run.yaml` has its bricks' states).
pub fn path(root: &Path) -> PathBuf {
    root.join(".nasaq").join("local").join("bricks.yaml")
}

/// Where M8 and M9 kept them; read when there is nothing at [`path`] yet.
fn legacy(root: &Path) -> PathBuf {
    root.join(".nasaq").join("runs").join("bricks.yaml")
}

/// The statuses in the project at `root` (empty when there are none).
pub fn load(root: &Path) -> Result<BrickStates, MimarError> {
    let p = if path(root).exists() { path(root) } else { legacy(root) };
    match std::fs::read_to_string(&p) {
        Ok(text) => serde_yaml::from_str(&text).map_err(|e| MimarError::Yaml { path: p, message: e.to_string() }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Ok(BrickStates { brick_states: BRICK_STATES_SCHEMA, bricks: BTreeMap::new() })
        }
        Err(e) => Err(MimarError::Io { path: p, source: e }),
    }
}

/// Sets brick `code`'s status (`None` removes it: the plan's own status shows again).
pub fn set(root: &Path, code: &str, state: Option<BrickState>) -> Result<(), MimarError> {
    let mut all = load(root)?;
    all.brick_states = BRICK_STATES_SCHEMA;
    match state {
        Some(s) => all.bricks.insert(code.to_string(), s),
        None => all.bricks.remove(code),
    };
    let text =
        serde_yaml::to_string(&all).map_err(|e| MimarError::Yaml { path: path(root), message: e.to_string() })?;
    nasaq_storage::local_dir(root, "").map_err(|e| MimarError::Io { path: path(root), source: e })?;
    nasaq_storage::write_atomic(&path(root), text.as_bytes()).map_err(MimarError::from)
}

/// Puts the execution statuses on the plan's bricks (superseded bricks keep their status).
pub fn overlay(plan: &mut Plan, states: &BrickStates) {
    if states.bricks.is_empty() {
        return;
    }
    fn go(nodes: &mut [crate::model::Node], states: &BrickStates) {
        for n in nodes {
            if n.node_type == NodeType::Brick
                && n.status != Status::Superseded
                && let Some(s) = states.bricks.get(&n.id)
            {
                n.status = s.status;
            }
            go(&mut n.children, states);
        }
    }
    go(&mut plan.tree, states);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PlanStore;
    use crate::model::Node;

    fn plan() -> Plan {
        let mut p = Plan::empty(1, "REQ-0001", "lamha");
        let mut pillar = Node::new("1", NodeType::Pillar, "P");
        let mut f = Node::new("1.1", NodeType::Feature, "F");
        let mut s = Node::new("1.1.1", NodeType::Story, "S");
        let mut b = Node::new("1.1.1.1", NodeType::Brick, "B");
        b.status = Status::Ready;
        s.children.push(b);
        f.children.push(s);
        pillar.children.push(f);
        p.tree.push(pillar);
        p
    }

    #[test]
    fn statuses_overlay_the_live_plan_and_can_be_removed() {
        let dir = tempfile::tempdir().unwrap();
        let store = PlanStore::new(dir.path());
        let text = serde_yaml::to_string(&plan()).unwrap();
        std::fs::create_dir_all(store.dir()).unwrap();
        std::fs::write(store.live_path(), text).unwrap();
        assert_eq!(store.live().unwrap().unwrap().find("1.1.1.1").unwrap().status, Status::Ready);

        let st = BrickState { status: Status::Building, run: "RUN-0001".into(), attempt: 1, updated_unix: 5 };
        set(dir.path(), "1.1.1.1", Some(st)).unwrap();
        assert_eq!(store.live().unwrap().unwrap().find("1.1.1.1").unwrap().status, Status::Building);
        assert_eq!(load(dir.path()).unwrap().brick_states, BRICK_STATES_SCHEMA);

        set(dir.path(), "1.1.1.1", None).unwrap();
        assert_eq!(store.live().unwrap().unwrap().find("1.1.1.1").unwrap().status, Status::Ready);
    }
}
