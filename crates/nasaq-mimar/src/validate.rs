//! The MIMAR validator (mimar.md §9): every rule has a stable id, a severity, a message and the
//! node it is about. Deterministic: the same plan and history give the same findings, in the same
//! order (errors first, then by rule, then by code).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::*;
use crate::modes::Mode;

/// How serious a finding is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
}

/// One broken rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    /// `E01`…`E12`, `W01`…`W11`.
    pub rule: String,
    pub severity: Severity,
    /// A node code, `project`, a cycle id, or `None` for the whole plan.
    pub node: Option<String>,
    pub message: String,
    /// A W01 above 60 review minutes: split the brick.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hard: bool,
}

/// The validator's result.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Report {
    pub errors: u32,
    pub warnings: u32,
    pub findings: Vec<Finding>,
}

impl Report {
    /// True when there is no error.
    pub fn ok(&self) -> bool {
        self.errors == 0
    }

    /// The counts, for `meta.validator`.
    pub fn counts(&self) -> Counts {
        Counts { errors: self.errors, warnings: self.warnings }
    }

    /// The findings with `rule`.
    pub fn rule(&self, rule: &str) -> Vec<&Finding> {
        self.findings.iter().filter(|f| f.rule == rule).collect()
    }

    /// Errors as short lines, for feeding back to a model.
    pub fn error_lines(&self) -> Vec<String> {
        self.findings
            .iter()
            .filter(|f| f.severity == Severity::Error)
            .map(|f| format!("{} {}: {}", f.rule, f.node.as_deref().unwrap_or("plan"), f.message))
            .collect()
    }

    /// Warnings as short lines.
    pub fn warning_lines(&self) -> Vec<String> {
        self.findings
            .iter()
            .filter(|f| f.severity == Severity::Warning)
            .map(|f| format!("{} {}: {}", f.rule, f.node.as_deref().unwrap_or("plan"), f.message))
            .collect()
    }
}

/// What the validator compares the plan with.
#[derive(Debug, Clone, Copy, Default)]
pub struct Check<'a> {
    /// Earlier revisions, for code stability (E02).
    pub history: &'a [Plan],
    /// The revision a patch was applied to, for frozen bricks (E09).
    pub previous: Option<&'a Plan>,
    /// The planning mode, for proportionality (W09).
    pub mode: Option<&'a Mode>,
}

/// Sort key for a code: `1.10` after `1.9`.
pub fn code_key(code: &str) -> Vec<u64> {
    code.split('.').map(|p| p.parse().unwrap_or(u64::MAX)).collect()
}

struct Out(Vec<Finding>);

impl Out {
    fn err(&mut self, rule: &str, node: Option<&str>, message: impl Into<String>) {
        self.0.push(Finding {
            rule: rule.into(),
            severity: Severity::Error,
            node: node.map(String::from),
            message: message.into(),
            hard: false,
        });
    }

    fn warn(&mut self, rule: &str, node: Option<&str>, message: impl Into<String>) {
        self.0.push(Finding {
            rule: rule.into(),
            severity: Severity::Warning,
            node: node.map(String::from),
            message: message.into(),
            hard: false,
        });
    }
}

/// Validates a plan given as JSON (a file, a front end's object): a value that isn't a plan at all
/// is one E01 finding.
pub fn validate_value(v: &Value, check: Check<'_>) -> (Option<Plan>, Report) {
    match serde_json::from_value::<Plan>(v.clone()) {
        Ok(p) => {
            let r = validate(&p, check);
            (Some(p), r)
        }
        Err(e) => {
            let mut out = Out(Vec::new());
            out.err("E01", None, format!("not a MIMAR plan: {e}"));
            (None, finish(out))
        }
    }
}

/// Runs every rule on `plan`.
pub fn validate(plan: &Plan, check: Check<'_>) -> Report {
    let mut out = Out(Vec::new());
    let walked = plan.walk();
    e01_schema(plan, &walked, &mut out);
    e02_codes(plan, &walked, check.history, &mut out);
    e03_leaves(&walked, &mut out);
    e04_refs(plan, &walked, &mut out);
    let graph = Graph::new(plan);
    e05_cycles(&graph, &mut out);
    e06_bricks(&walked, &mut out);
    e07_gates(&walked, &mut out);
    e08_outcomes(plan, &walked, &mut out);
    if let Some(prev) = check.previous {
        e09_frozen(plan, prev, &mut out);
        e10_delta(plan, prev, &mut out);
    }
    e11_checks(&walked, &mut out);
    e12_deferred(&walked, &mut out);
    w01_w02_w03_w05(&walked, &graph, &mut out);
    w04_w06_cycles(plan, &graph, &mut out);
    w07_sources(plan, &walked, &mut out);
    w08_titles(&walked, &mut out);
    if let Some(mode) = check.mode {
        w09_size(plan, mode, &mut out);
    }
    w10_w11_scoped_checks(&walked, &graph, &mut out);
    finish(out)
}

fn finish(out: Out) -> Report {
    let mut findings = out.0;
    findings.sort_by(|a, b| {
        (a.severity, &a.rule, a.node.as_deref().map(code_key), &a.message).cmp(&(
            b.severity,
            &b.rule,
            b.node.as_deref().map(code_key),
            &b.message,
        ))
    });
    findings.dedup();
    let errors = findings.iter().filter(|f| f.severity == Severity::Error).count() as u32;
    Report { errors, warnings: findings.len() as u32 - errors, findings }
}

fn active<'a>(walked: &'a [Walked<'a>]) -> impl Iterator<Item = &'a Node> + 'a {
    walked.iter().filter(|w| !w.superseded).map(|w| w.node)
}

fn active_bricks<'a>(walked: &'a [Walked<'a>]) -> impl Iterator<Item = &'a Node> + 'a {
    active(walked).filter(|n| n.node_type == NodeType::Brick)
}

/// E01: schema version, required fields, levels in the right places.
fn e01_schema(plan: &Plan, walked: &[Walked<'_>], out: &mut Out) {
    if plan.mimar != MIMAR_SCHEMA {
        out.err("E01", None, format!("`mimar` must be {MIMAR_SCHEMA}, not {}", plan.mimar));
    }
    if plan.meta.rev == 0 {
        out.err("E01", None, "meta.rev starts at 1");
    }
    if plan.meta.request.trim().is_empty() {
        out.err("E01", None, "meta.request is missing");
    }
    if plan.meta.mode.trim().is_empty() {
        out.err("E01", None, "meta.mode is missing");
    }
    let p = &plan.project;
    if p.title.trim().is_empty() {
        out.err("E01", Some("project"), "the project needs a title");
    }
    if p.vision.trim().is_empty() {
        out.err("E01", Some("project"), "the project needs a vision");
    }
    if p.outcomes.is_empty() {
        out.err("E01", Some("project"), "the project needs at least one measurable outcome");
    }
    let mut seen = BTreeSet::new();
    for o in &p.outcomes {
        if !seen.insert(o.id.as_str()) {
            out.err("E01", Some("project"), format!("outcome id {} is used twice", o.id));
        }
        if o.text.trim().is_empty() {
            out.err("E01", Some("project"), format!("outcome {} has no text", o.id));
        }
    }
    let mut seen = BTreeSet::new();
    for s in &p.sources {
        if !seen.insert(s.id.as_str()) {
            out.err("E01", Some("project"), format!("source id {} is listed twice", s.id));
        }
    }
    let mut seen = BTreeSet::new();
    for c in &plan.cycles {
        if !seen.insert(c.id.as_str()) {
            out.err("E01", Some(&c.id), format!("cycle id {} is used twice", c.id));
        }
    }
    for n in &plan.tree {
        if n.node_type != NodeType::Pillar {
            out.err("E01", Some(&n.id), format!("the tree's top level holds pillars, not a {}", n.node_type.name()));
        }
    }
    for w in walked {
        let n = w.node;
        let id = Some(n.id.as_str());
        if n.title.trim().is_empty() {
            out.err("E01", id, format!("the {} has no title", n.node_type.name()));
        }
        for c in &n.children {
            if Some(c.node_type) != n.node_type.child() {
                out.err(
                    "E01",
                    Some(&c.id),
                    format!("a {} can't sit under a {}", c.node_type.name(), n.node_type.name()),
                );
            }
        }
        if w.superseded {
            continue;
        }
        match n.node_type {
            NodeType::Feature if n.priority.is_none() => {
                out.err("E01", id, "a feature needs a priority (must, should, could, wont)")
            }
            NodeType::Feature if n.value.trim().is_empty() => out.err("E01", id, "a feature needs a value statement"),
            NodeType::Story if n.statement.trim().is_empty() => {
                out.err("E01", id, "a story needs a user story or enabler statement")
            }
            NodeType::Story if n.acceptance.is_empty() => {
                out.err("E01", id, "a story needs story-level acceptance (Given/When/Then)")
            }
            NodeType::Brick => {
                if n.kind.is_none() {
                    out.err("E01", id, "a brick needs a kind");
                }
                if n.risk.is_none() {
                    out.err("E01", id, "a brick needs a risk");
                }
                if n.human_gate.is_none() {
                    out.err("E01", id, "a brick needs a human_gate");
                }
            }
            _ => {}
        }
    }
}

fn valid_code(code: &str) -> bool {
    !code.is_empty() && code.split('.').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// E02: codes unique, hierarchical, at the right depth, Pillar 0 is Asas, never deleted or reused.
fn e02_codes(plan: &Plan, walked: &[Walked<'_>], history: &[Plan], out: &mut Out) {
    let mut seen: BTreeMap<&str, NodeType> = BTreeMap::new();
    for w in walked {
        let n = w.node;
        let id = Some(n.id.as_str());
        if !valid_code(&n.id) {
            out.err("E02", id, format!("`{}` isn't a WBS code (numbers joined by dots)", n.id));
            continue;
        }
        if seen.insert(&n.id, n.node_type).is_some() {
            out.err("E02", id, format!("code {} is used by more than one node", n.id));
        }
        let depth = n.id.split('.').count();
        if depth != n.node_type.depth() {
            out.err(
                "E02",
                id,
                format!("a {}'s code has {} part(s), not {depth}", n.node_type.name(), n.node_type.depth()),
            );
        }
        if let Some(parent) = w.parent
            && n.moved_from.is_none()
            && Node::parent_code(&n.id) != Some(parent)
        {
            out.err("E02", id, format!("code {} doesn't extend its parent's code {parent}", n.id));
        }
        if n.node_type == NodeType::Pillar {
            match (n.id == "0", n.asas) {
                (true, false) => out.err("E02", id, "pillar 0 is Asas: mark it `asas: true`"),
                (false, true) => out.err("E02", id, "only pillar 0 can be Asas"),
                _ => {}
            }
        }
        if n.asas && n.node_type != NodeType::Pillar {
            out.err("E02", id, "only a pillar can be Asas");
        }
    }
    // Codes are permanent: nothing in an earlier revision may be gone or change level.
    let mut before: BTreeMap<String, (NodeType, u32)> = BTreeMap::new();
    for h in history {
        if h.meta.rev >= plan.meta.rev {
            continue;
        }
        for w in h.walk() {
            before.entry(w.node.id.clone()).or_insert((w.node.node_type, h.meta.rev));
        }
    }
    for (code, (ty, rev)) in before {
        match seen.get(code.as_str()) {
            None => out.err(
                "E02",
                Some(&code),
                format!("{} {code} from rev {rev} is gone: supersede nodes, never delete them", ty.name()),
            ),
            Some(now) if *now != ty => out.err(
                "E02",
                Some(&code),
                format!("code {code} was a {} in rev {rev}; codes are never reused", ty.name()),
            ),
            _ => {}
        }
    }
}

/// E03: only bricks carry work; every active branch ends in bricks unless it's rolling wave.
fn e03_leaves(walked: &[Walked<'_>], out: &mut Out) {
    let mut rolling: BTreeSet<&str> = BTreeSet::new();
    for w in walked {
        let n = w.node;
        let inherited = w.parent.is_some_and(|p| rolling.contains(p));
        if n.rolling_wave || inherited {
            rolling.insert(&n.id);
        }
        if w.superseded {
            continue;
        }
        let id = Some(n.id.as_str());
        if n.node_type != NodeType::Brick {
            if !n.deliverable.is_empty() || !n.touches.is_empty() || n.estimate.is_some() || n.kind.is_some() {
                out.err(
                    "E03",
                    id,
                    format!(
                        "a {} can't carry work (deliverable, kind, touches, estimate): put it in a brick",
                        n.node_type.name()
                    ),
                );
            }
            let has_active = n.children.iter().any(|c| c.status != Status::Superseded);
            if !has_active && !rolling.contains(n.id.as_str()) {
                let what = if n.node_type == NodeType::Story {
                    "a story needs at least one brick"
                } else {
                    "has nothing under it"
                };
                out.err("E03", id, format!("{what} (or mark the branch `rolling_wave`)"));
            }
        }
    }
}

/// E04: references go to things that exist.
fn e04_refs(plan: &Plan, walked: &[Walked<'_>], out: &mut Out) {
    let nodes: BTreeMap<&str, &Walked<'_>> = walked.iter().map(|w| (w.node.id.as_str(), w)).collect();
    let sources: BTreeSet<&str> = plan.project.sources.iter().map(|s| s.id.as_str()).collect();
    let outcomes: BTreeSet<&str> = plan.project.outcomes.iter().map(|o| o.id.as_str()).collect();
    for w in walked.iter().filter(|w| !w.superseded) {
        let n = w.node;
        let id = Some(n.id.as_str());
        for d in &n.depends_on {
            match nodes.get(d.as_str()) {
                None => out.err("E04", id, format!("depends on {d}, which doesn't exist")),
                Some(t) if t.node.node_type != NodeType::Brick => {
                    out.err("E04", id, format!("depends on {d}, a {}: depend on bricks", t.node.node_type.name()))
                }
                Some(t) if t.superseded => out.err("E04", id, format!("depends on {d}, which is superseded")),
                Some(_) if d == &n.id => out.err("E04", id, "depends on itself"),
                _ => {}
            }
        }
        if let Some(f) = &n.follows
            && !nodes.contains_key(f.as_str())
        {
            out.err("E04", id, format!("follows {f}, which doesn't exist"));
        }
        for s in n.context.iter().flat_map(|c| &c.sources) {
            if !sources.contains(s.as_str()) {
                out.err("E04", id, format!("uses source {s}, which isn't in project.sources"));
            }
        }
        for o in &n.outcomes {
            if !outcomes.contains(o.as_str()) {
                out.err("E04", id, format!("links outcome {o}, which isn't in project.outcomes"));
            }
        }
    }
    for c in &plan.cycles {
        for b in &c.bricks {
            match nodes.get(b.as_str()) {
                None => out.err("E04", Some(&c.id), format!("cycle {} lists {b}, which doesn't exist", c.id)),
                Some(t) if t.node.node_type != NodeType::Brick => {
                    out.err("E04", Some(&c.id), format!("cycle {} lists {b}, which isn't a brick", c.id))
                }
                _ => {}
            }
        }
    }
}

/// The active bricks and their dependencies, explicit plus the implicit one on every Asas brick.
struct Graph<'a> {
    bricks: BTreeMap<&'a str, &'a Node>,
    /// Explicit `depends_on`, to active bricks only.
    deps: BTreeMap<&'a str, Vec<&'a str>>,
    asas: BTreeSet<&'a str>,
}

impl<'a> Graph<'a> {
    fn new(plan: &'a Plan) -> Self {
        let mut bricks = BTreeMap::new();
        let mut asas = BTreeSet::new();
        for w in plan.walk() {
            if w.node.node_type == NodeType::Brick && !w.superseded {
                bricks.insert(w.node.id.as_str(), w.node);
                if w.node.id.split('.').next() == Some("0") {
                    asas.insert(w.node.id.as_str());
                }
            }
        }
        let deps = bricks
            .iter()
            .map(|(id, n)| {
                let d: Vec<&str> =
                    n.depends_on.iter().map(String::as_str).filter(|d| bricks.contains_key(d) && d != id).collect();
                (*id, d)
            })
            .collect();
        Self { bricks, deps, asas }
    }

    /// Everything `id` depends on, directly or not, the implicit Asas dependency included.
    fn ancestors(&self, id: &str) -> BTreeSet<&'a str> {
        let mut seen = BTreeSet::new();
        let mut stack: Vec<&str> = self.deps.get(id).cloned().unwrap_or_default();
        if !self.asas.contains(id) {
            stack.extend(self.asas.iter().copied());
        }
        while let Some(d) = stack.pop() {
            if let Some((k, _)) = self.bricks.get_key_value(d)
                && seen.insert(*k)
            {
                stack.extend(self.deps.get(d).cloned().unwrap_or_default());
                if !self.asas.contains(d) {
                    stack.extend(self.asas.iter().copied());
                }
            }
        }
        seen
    }

    fn path(&self, a: &str, b: &str) -> bool {
        self.ancestors(a).contains(b) || self.ancestors(b).contains(a)
    }
}

/// E05: no dependency cycles (explicit `depends_on` only; Asas runs first by rule).
fn e05_cycles(g: &Graph<'_>, out: &mut Out) {
    // Iterative DFS with colours; each cycle reported once at its smallest code.
    #[derive(Clone, Copy, PartialEq)]
    enum C {
        White,
        Grey,
        Black,
    }
    let mut colour: BTreeMap<&str, C> = g.bricks.keys().map(|k| (*k, C::White)).collect();
    let mut reported: BTreeSet<Vec<String>> = BTreeSet::new();
    let mut order: Vec<&str> = g.bricks.keys().copied().collect();
    order.sort_by_key(|c| code_key(c));
    for start in order {
        if colour[start] != C::White {
            continue;
        }
        let mut stack: Vec<(&str, usize)> = vec![(start, 0)];
        let mut path: Vec<&str> = vec![start];
        colour.insert(start, C::Grey);
        while let Some((node, i)) = stack.pop() {
            let next = g.deps.get(node).and_then(|d| d.get(i)).copied();
            match next {
                Some(n) => {
                    stack.push((node, i + 1));
                    match colour[n] {
                        C::White => {
                            colour.insert(n, C::Grey);
                            stack.push((n, 0));
                            path.push(n);
                        }
                        C::Grey => {
                            let from = path.iter().position(|p| *p == n).unwrap_or(0);
                            let mut cyc: Vec<String> = path[from..].iter().map(|s| s.to_string()).collect();
                            let first =
                                cyc.iter().enumerate().min_by_key(|(_, c)| code_key(c)).map(|(i, _)| i).unwrap_or(0);
                            cyc.rotate_left(first);
                            if reported.insert(cyc.clone()) {
                                let mut ring = cyc.clone();
                                ring.push(cyc[0].clone());
                                out.err("E05", Some(&cyc[0]), format!("dependency cycle: {}", ring.join(" → ")));
                            }
                        }
                        C::Black => {}
                    }
                }
                None => {
                    colour.insert(node, C::Black);
                    path.pop();
                }
            }
        }
    }
}

/// E06: every brick has a deliverable, acceptance, a touch set and an estimate.
fn e06_bricks(walked: &[Walked<'_>], out: &mut Out) {
    for b in active_bricks(walked) {
        let id = Some(b.id.as_str());
        if b.deliverable.trim().is_empty() {
            out.err("E06", id, "no deliverable");
        }
        if b.acceptance.is_empty() {
            out.err("E06", id, "no acceptance items");
        }
        if b.touches.is_empty() {
            out.err("E06", id, "no touch set (the files and areas it may change)");
        }
        if b.estimate.is_none() {
            out.err("E06", id, "no estimate (ai_turns, review_min, human_hours, confidence)");
        }
    }
}

/// E07: the gate is at least the minimum for the risk (mimar.md §4); Asas bricks get a review.
fn e07_gates(walked: &[Walked<'_>], out: &mut Out) {
    for b in active_bricks(walked) {
        let (Some(risk), Some(g)) = (b.risk, b.human_gate.as_ref()) else { continue };
        let id = Some(b.id.as_str());
        let need = match risk {
            Risk::Low => None,
            Risk::Medium if g.is_none() => Some("review"),
            Risk::High if !(g.has(Gate::ApproveBefore) && g.has(Gate::Review)) => Some("approve_before + review"),
            Risk::Critical if !(g.has(Gate::ApproveBefore) && g.has(Gate::ApproveAfter)) => {
                Some("approve_before + approve_after")
            }
            _ => None,
        };
        if let Some(need) = need {
            out.err("E07", id, format!("{} risk needs at least {need}; it has {}", risk.name(), g.label()));
        } else if b.id.starts_with("0.") && g.is_none() {
            out.err("E07", id, "Asas bricks need at least a review gate: every later brick inherits them");
        }
    }
}

/// E08: every pillar but Asas links an outcome, and every outcome is linked.
fn e08_outcomes(plan: &Plan, walked: &[Walked<'_>], out: &mut Out) {
    let mut linked = BTreeSet::new();
    for n in active(walked).filter(|n| n.node_type == NodeType::Pillar) {
        if !n.asas && n.outcomes.is_empty() {
            out.err("E08", Some(&n.id), "the pillar links no outcome");
        }
        linked.extend(n.outcomes.iter().map(String::as_str));
    }
    for o in &plan.project.outcomes {
        if !linked.contains(o.id.as_str()) {
            out.err("E08", Some("project"), format!("outcome {} isn't linked by any pillar", o.id));
        }
    }
}

/// E09: frozen bricks (dispatched or later) are unchanged.
fn e09_frozen(plan: &Plan, prev: &Plan, out: &mut Out) {
    for w in prev.walk() {
        let b = w.node;
        if b.node_type != NodeType::Brick || !b.status.frozen() {
            continue;
        }
        match plan.find(&b.id) {
            None => {
                out.err("E09", Some(&b.id), format!("the brick is {} and frozen; it can't be removed", b.status.name()))
            }
            Some(now) if now != b => out.err(
                "E09",
                Some(&b.id),
                format!(
                    "the brick is {} and frozen; change its result with a new brick that `follows` it",
                    b.status.name()
                ),
            ),
            _ => {}
        }
    }
}

/// E10: the rules of a delta revision (pipeline.md §9.3). A node newly superseded says why (the top
/// of a superseded branch; its children inherit the reason); a superseded node never comes back;
/// `follows` names a brick that was frozen in the previous revision.
fn e10_delta(plan: &Plan, prev: &Plan, out: &mut Out) {
    let before: BTreeMap<&str, &Node> = prev.walk().into_iter().map(|w| (w.node.id.as_str(), w.node)).collect();
    let walked = plan.walk();
    let superseded: BTreeSet<&str> =
        walked.iter().filter(|w| w.node.status == Status::Superseded).map(|w| w.node.id.as_str()).collect();
    for w in &walked {
        let n = w.node;
        let id = Some(n.id.as_str());
        let old = before.get(n.id.as_str()).copied();
        let was = old.is_some_and(|o| o.status == Status::Superseded);
        if n.status == Status::Superseded
            && !was
            && n.superseded_reason.as_deref().is_none_or(|r| r.trim().is_empty())
            && !w.parent.is_some_and(|p| superseded.contains(p))
        {
            out.err("E10", id, "superseded without a reason: say why (`supersede` with `reason`)");
        }
        if was && n.status != Status::Superseded {
            out.err("E10", id, "a superseded node can't come back; add a new node instead (codes are never reused)");
        }
        if let Some(f) = &n.follows
            && old.and_then(|o| o.follows.as_ref()) != Some(f)
        {
            match before.get(f.as_str()) {
                Some(t) if t.node_type == NodeType::Brick && t.status.frozen() => {}
                Some(t) if t.node_type == NodeType::Brick => out.err(
                    "E10",
                    id,
                    format!(
                        "follows {f}, which is {}: edit unfinished work directly, follow only frozen bricks",
                        t.status.name()
                    ),
                ),
                _ => out.err("E10", id, format!("follows {f}, which wasn't a brick in the previous revision")),
            }
        }
    }
}

/// The text of a check written for the reviewer (`review: …`), which verification doesn't run.
pub fn review_check(check: &str) -> Option<&str> {
    let c = check.trim();
    let head = c.get(..7)?;
    head.eq_ignore_ascii_case("review:").then(|| c[7..].trim())
}

/// Why a check command can never fail, if it can't: it ends by discarding the exit status.
pub fn masked_check(check: &str) -> Option<&'static str> {
    let c = check.trim().trim_end_matches(';').trim_end();
    if review_check(c).is_some() {
        return None;
    }
    let squash = c.split_whitespace().collect::<Vec<_>>().join(" ");
    for (sep, why) in
        [(";", "it runs another command after the check"), ("||", "a failure falls through to another command")]
    {
        if let Some(i) = squash.rfind(sep) {
            let tail = squash[i + sep.len()..].trim();
            let masks = [
                "true",
                ":",
                "exit 0",
                "exit",
                "echo $?",
                "echo $LASTEXITCODE",
                "$LASTEXITCODE",
                "echo done",
                "echo ok",
            ]
            .iter()
            .any(|t| tail.eq_ignore_ascii_case(t))
                || (tail.starts_with("echo ") && sep == ";");
            if masks {
                return Some(why);
            }
        }
    }
    None
}

/// E11: every acceptance check can fail. A command that ends by discarding its exit status
/// (`cargo test; echo $?`, `npm test || true`) always passes, so verification could never trust it.
fn e11_checks(walked: &[Walked<'_>], out: &mut Out) {
    for b in active_bricks(walked) {
        for (i, a) in b.acceptance.iter().enumerate() {
            let Some(c) = a.check.as_deref() else { continue };
            if let Some(why) = masked_check(c) {
                out.err(
                    "E11",
                    Some(b.id.as_str()),
                    format!(
                        "acceptance {} check `{}` can't fail ({why}): write a command that exits non-zero when the item isn't met, or `review: …` for the reviewer",
                        i + 1,
                        c.trim()
                    ),
                );
            }
        }
    }
}

/// E12: a rolling-wave branch with no bricks says why it waits (`deferred`), so the plan covers
/// the whole request now or says what it leaves for later and why (A42).
fn e12_deferred(walked: &[Walked<'_>], out: &mut Out) {
    fn has_brick(n: &Node) -> bool {
        n.children.iter().any(|c| c.status != Status::Superseded && (c.node_type == NodeType::Brick || has_brick(c)))
    }
    for w in walked {
        let n = w.node;
        if w.superseded || !n.rolling_wave || n.node_type == NodeType::Brick || has_brick(n) {
            continue;
        }
        if n.deferred.trim().is_empty() {
            out.err(
                "E12",
                Some(n.id.as_str()),
                format!(
                    "this rolling-wave {} has no bricks and doesn't say why: plan its bricks now, or give `deferred`, \
                     why the request's part it holds waits for a later cycle",
                    n.node_type.name()
                ),
            );
        }
    }
}

/// Whether brick `code`'s whole-suite checks have to wait for other bricks: some brick of `run`
/// (other than `code`, not done) isn't one it depends on, directly or not, so the suite can
/// still fail on work that brick hasn't built yet (A50).
pub fn suite_waits(plan: &Plan, code: &str, run: &[String]) -> bool {
    let g = Graph::new(plan);
    let before = g.ancestors(code);
    run.iter().any(|b| {
        b != code && !before.contains(b.as_str()) && g.bricks.get(b.as_str()).is_some_and(|n| n.status != Status::Done)
    })
}

/// W10: a whole-suite check on a brick that other bricks don't come before can't pass until
/// they are built; it doesn't hold the brick, and only blocks on a brick every other one comes
/// before. W11: a check judged by filtering the command's output, not by its exit status.
fn w10_w11_scoped_checks(walked: &[Walked<'_>], g: &Graph<'_>, out: &mut Out) {
    let active: Vec<&Node> = active_bricks(walked).filter(|b| b.status != Status::Done).collect();
    for b in &active {
        let before = g.ancestors(&b.id);
        let waits = active.iter().any(|o| o.id != b.id && !before.contains(o.id.as_str()));
        for (i, a) in b.acceptance.iter().enumerate() {
            let Some(c) = a.check.as_deref().filter(|c| review_check(c).is_none()) else { continue };
            if waits && crate::checks::whole_suite(c) {
                out.warn(
                    "W10",
                    Some(b.id.as_str()),
                    format!(
                        "acceptance {} check `{}` runs the whole test suite, which other bricks of the plan can still \
                         break: it won't hold this brick. Check this brick's own tests, and put the whole suite on \
                         the brick that depends on all the others",
                        i + 1,
                        c.trim()
                    ),
                );
            }
            if let Some(f) = crate::checks::output_filter(c) {
                out.warn(
                    "W11",
                    Some(b.id.as_str()),
                    format!(
                        "acceptance {} check `{}` judges the output with `{f}`: use the command's own exit status \
                         (output lines end in \\r\\n on Windows)",
                        i + 1,
                        c.trim()
                    ),
                );
            }
        }
    }
}

/// W01, W02, W03, W05: brick sizing, checks, spikes.
fn w01_w02_w03_w05(walked: &[Walked<'_>], g: &Graph<'_>, out: &mut Out) {
    for b in active_bricks(walked) {
        let id = Some(b.id.as_str());
        if let Some(e) = &b.estimate {
            if e.review_min > 60 {
                out.warn(
                    "W01",
                    id,
                    format!("{} review minutes is more than one sitting: split the brick", e.review_min),
                );
                if let Some(f) = out.0.last_mut() {
                    f.hard = true;
                }
            } else if e.review_min > 45 {
                out.warn("W01", id, format!("{} review minutes is above the 45-minute guide", e.review_min));
            }
            if e.ai_turns > 100 {
                out.warn("W02", id, format!("{} agent turns is more than one session (guide: 100)", e.ai_turns));
            }
            if e.confidence == Confidence::Low && b.kind != Some(BrickKind::Spike) {
                let spike = g
                    .ancestors(&b.id)
                    .iter()
                    .any(|a| g.bricks.get(a).is_some_and(|n| n.kind == Some(BrickKind::Spike)));
                if !spike {
                    out.warn("W05", id, "low-confidence estimate with no spike before it");
                }
            }
        }
        let missing = b.acceptance.iter().filter(|a| a.check.as_deref().is_none_or(|c| c.trim().is_empty())).count();
        if missing > 0 {
            out.warn("W03", id, format!("{missing} acceptance item(s) without a check"));
        }
    }
}

fn has_wild(p: &str) -> bool {
    p.contains(['*', '?', '[', '{'])
}

fn normal(p: &str) -> String {
    let p = p.trim().replace('\\', "/");
    let p = p.trim_start_matches("./").to_string();
    if p.ends_with('/') { format!("{p}**") } else { p }
}

/// Whether two touch-set entries can name the same file.
pub fn overlaps(a: &str, b: &str) -> bool {
    let (a, b) = (normal(a), normal(b));
    if a == b {
        return true;
    }
    let matches = |pat: &str, path: &str| {
        globset::GlobBuilder::new(pat)
            .literal_separator(true)
            .build()
            .map(|g| g.compile_matcher().is_match(path))
            .unwrap_or(false)
    };
    if (has_wild(&a) && matches(&a, &b)) || (has_wild(&b) && matches(&b, &a)) {
        return true;
    }
    if has_wild(&a) && has_wild(&b) {
        let lit = |p: &str| p[..p.find(['*', '?', '[', '{']).unwrap_or(p.len())].to_string();
        let (la, lb) = (lit(&a), lit(&b));
        return la.starts_with(&lb) || lb.starts_with(&la);
    }
    false
}

/// W04 and W06: touch-set conflicts and review capacity per cycle.
fn w04_w06_cycles(plan: &Plan, g: &Graph<'_>, out: &mut Out) {
    for c in &plan.cycles {
        let mut members: Vec<&Node> = c.bricks.iter().filter_map(|b| g.bricks.get(b.as_str()).copied()).collect();
        members.sort_by_key(|n| code_key(&n.id));
        members.dedup_by(|a, b| a.id == b.id);
        for (i, a) in members.iter().enumerate() {
            for b in &members[i + 1..] {
                let clash = a.touches.iter().find(|ta| b.touches.iter().any(|tb| overlaps(ta, tb)));
                if let Some(t) = clash
                    && !g.path(&a.id, &b.id)
                {
                    out.warn(
                        "W04",
                        Some(&a.id),
                        format!("{} and {} in {} both touch `{t}` with no dependency between them", a.id, b.id, c.id),
                    );
                }
            }
        }
        let planned: u32 = members.iter().filter_map(|n| n.estimate.as_ref()).map(|e| e.review_min).sum();
        if c.review_capacity_min > 0 && planned > c.review_capacity_min {
            out.warn(
                "W06",
                Some(&c.id),
                format!(
                    "{planned} review minutes planned, capacity {}: the cycle is over-committed",
                    c.review_capacity_min
                ),
            );
        }
    }
}

/// W07: every registered source is used by a brick.
fn w07_sources(plan: &Plan, walked: &[Walked<'_>], out: &mut Out) {
    let used: BTreeSet<&str> = active_bricks(walked)
        .flat_map(|b| b.context.iter().flat_map(|c| c.sources.iter().map(String::as_str)))
        .collect();
    for s in &plan.project.sources {
        if !used.contains(s.id.as_str()) {
            out.warn("W07", Some("project"), format!("source {} is registered but no brick uses it", s.id));
        }
    }
}

const ACTIVITY: [&str; 14] = [
    "work on",
    "working on",
    "handle",
    "deal with",
    "look into",
    "investigate",
    "misc",
    "various",
    "stuff",
    "etc",
    "العمل على",
    "التعامل مع",
    "معالجة",
    "النظر في",
];

/// W08: titles name a deliverable, not an activity.
fn w08_titles(walked: &[Walked<'_>], out: &mut Out) {
    for n in active(walked) {
        let t = n.title.trim().to_lowercase();
        let hit = ACTIVITY.iter().find(|a| {
            t == **a
                || t.starts_with(&format!("{a} "))
                || (a.len() <= 5 && t.split(|c: char| !c.is_alphanumeric()).any(|w| w == **a))
        });
        if let Some(a) = hit {
            out.warn("W08", Some(&n.id), format!("“{}” reads as an activity (“{a}…”): name the deliverable", n.title));
        }
    }
}

/// W09: the structure is far from the mode's proportionality guide.
fn w09_size(plan: &Plan, mode: &Mode, out: &mut Out) {
    let bricks = plan.bricks().len() as u32;
    let pillars = plan.tree.iter().filter(|p| !p.asas && p.status != Status::Superseded).count() as u32;
    if !mode.bricks.contains(bricks) {
        out.warn(
            "W09",
            None,
            format!(
                "{bricks} bricks for {} (guide: {}–{}): {}",
                mode.id,
                mode.bricks.min,
                mode.bricks.max,
                if bricks > mode.bricks.max { "too much for this mode" } else { "too little for this mode" }
            ),
        );
    }
    if !mode.pillars.contains(pillars) {
        out.warn(
            "W09",
            None,
            format!(
                "{pillars} pillars besides Asas for {} (guide: {}–{})",
                mode.id, mode.pillars.min, mode.pillars.max
            ),
        );
    }
}

#[cfg(test)]
#[path = "validate_tests.rs"]
pub(crate) mod tests;
