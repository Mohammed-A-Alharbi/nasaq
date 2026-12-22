//! Single-agent mode (execution.md §8): an XS–S request's bricks are built by one builder in one
//! attempt, against one merged contract, and verified once, with no coordinator, no lanes and no
//! merges between bricks. A small task then costs about what one agent costs, and no brick's check
//! waits on work another brick hasn't built yet.

use std::path::Path;

use nasaq_banna::engine::Preflight;
use nasaq_intake::Size;
use nasaq_mimar::{Acceptance, BrickKind, Confidence, Context, Estimate, Gates, Node, NodeType, Plan, Status};

use crate::settings::SingleAgent;

/// Most bricks one unit builds: an XS–S request planned finely (a test and a fix per bug) is
/// still one small change, whatever its brick count.
pub const UNIT_MAX: usize = 25;

/// The pattern a unit adds to its touch set: the whole project (see [`unit`]).
pub const UNIT_TOUCHES: &str = "**";

/// Why the run's `codes` are built as one unit, or `None` when each brick runs on its own.
pub fn applies(root: &Path, plan: &Plan, codes: &[String], setting: SingleAgent) -> Option<String> {
    if codes.len() < 2 || codes.len() > UNIT_MAX {
        return None;
    }
    match setting {
        SingleAgent::Off => None,
        SingleAgent::On => Some(format!("{} bricks: [run] single_agent is on", codes.len())),
        SingleAgent::Auto => {
            let class = nasaq_intake::Store::new(root).load_classification(&plan.meta.request).ok().flatten()?;
            matches!(class.size, Size::Xs | Size::S).then(|| {
                format!(
                    "{} request with {} bricks: one builder builds them in one attempt",
                    class.size.name(),
                    codes.len()
                )
            })
        }
    }
}

/// The contract of the unit that builds `codes` (in order) of `plan`: their work, acceptance,
/// touch sets and context together, the strictest risk and gates, the summed estimate. Its code is
/// the first brick's.
pub fn unit(plan: &Plan, codes: &[String]) -> Option<Node> {
    let nodes: Vec<&Node> = codes.iter().filter_map(|c| plan.find(c)).collect();
    let first = nodes.first()?;
    let mut n = Node::new(&first.id, NodeType::Brick, "");
    n.status = Status::Ready;
    n.title = if plan.project.title.trim().is_empty() {
        nodes.iter().map(|b| b.title.as_str()).collect::<Vec<_>>().join("; ")
    } else {
        format!("{} ({} bricks in one)", plan.project.title.trim(), nodes.len())
    };
    n.kind = Some(if nodes.iter().any(|b| b.kind == Some(BrickKind::Code)) { BrickKind::Code } else { first.kind? });
    n.deliverable =
        nodes.iter().map(|b| format!("{} {}: {}", b.id, b.title, b.deliverable.trim())).collect::<Vec<_>>().join("\n");
    let mut ctx = Context::default();
    for b in &nodes {
        for a in &b.acceptance {
            n.acceptance.push(Acceptance { text: format!("[{}] {}", b.id, a.text), check: a.check.clone() });
        }
        add_all(&mut n.touches, &b.touches);
        add_all(&mut n.depends_on, b.depends_on.iter().filter(|d| !codes.contains(d)));
        if let Some(c) = &b.context {
            add_all(&mut ctx.files, &c.files);
            add_all(&mut ctx.sources, &c.sources);
            add_all(&mut ctx.contracts, &c.contracts);
            if !c.notes.trim().is_empty() {
                ctx.notes.push_str(&format!(
                    "{}{}: {}",
                    if ctx.notes.is_empty() { "" } else { "\n" },
                    b.id,
                    c.notes.trim()
                ));
            }
        }
        n.risk = n.risk.max(b.risk);
        if let Some(g) = &b.human_gate {
            let gates = n.human_gate.get_or_insert_with(|| Gates(Vec::new()));
            add_all(&mut gates.0, &g.0);
        }
        if let Some(e) = &b.estimate {
            let sum = n.estimate.get_or_insert(Estimate {
                ai_turns: 0,
                review_min: 0,
                human_hours: 0.0,
                confidence: Confidence::High,
            });
            sum.ai_turns += e.ai_turns;
            sum.review_min += e.review_min;
            sum.human_hours += e.human_hours;
            let rank = |c: Confidence| match c {
                Confidence::Low => 0,
                Confidence::Medium => 1,
                Confidence::High => 2,
            };
            if rank(e.confidence) < rank(sum.confidence) {
                sum.confidence = e.confidence;
            }
        }
        if n.hints.is_none() {
            n.hints = b.hints.clone();
        }
    }
    // Touch sets keep parallel bricks apart; one builder has nothing to keep apart from, and a
    // planned set that missed a file (b08: the fix's module; b09: the config the app needs) would
    // block the whole request. The unit may change any project file; NASAQ's records stay
    // protected whatever the touch set, and the reviewer judges the diff against the request's own
    // limits. The planned files stay first, for the builder and the reviewer.
    if !n.touches.is_empty() {
        ctx.notes.push_str(&format!(
            "{}The plan expected changes in: {}. Other project files may change too where the request needs it and allows it.",
            if ctx.notes.is_empty() { "" } else { "\n" },
            n.touches.join(", ")
        ));
    }
    n.touches.push(UNIT_TOUCHES.into());
    n.context = Some(ctx);
    // `none` means no gate: kept only when every brick had none.
    if let Some(g) = n.human_gate.as_mut().filter(|g| g.0.len() > 1) {
        g.0.retain(|x| *x != nasaq_mimar::Gate::None);
    }
    Some(n)
}

fn add_all<'a, T: Clone + PartialEq + 'a>(into: &mut Vec<T>, from: impl IntoIterator<Item = &'a T>) {
    for x in from {
        if !into.contains(x) {
            into.push(x.clone());
        }
    }
}

/// How strong a model route is, for picking the unit's builder: the strongest of its bricks'.
fn route_rank(route: Option<&str>) -> u8 {
    match route {
        Some("fast") => 0,
        Some("balanced") | None => 1,
        Some(_) => 2,
    }
}

/// The preflight whose builder builds the unit: the brick on the strongest route, the first on a tie.
pub fn builder_of(bricks: &[Preflight]) -> Option<&Preflight> {
    let best = bricks.iter().map(|p| route_rank(p.builder.route.as_deref())).max()?;
    bricks.iter().find(|p| route_rank(p.builder.route.as_deref()) == best)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nasaq_mimar::{Gate, Risk};

    fn brick(id: &str, deps: &[&str], risk: Risk, gate: Gate) -> Node {
        let mut b = Node::new(id, NodeType::Brick, &format!("Brick {id}"));
        b.kind = Some(if id.ends_with('2') { BrickKind::Test } else { BrickKind::Code });
        b.deliverable = format!("work {id}");
        b.acceptance = vec![Acceptance { text: format!("ok {id}"), check: Some(format!("test -f {id}")) }];
        b.touches = vec![format!("src/{id}.py"), "README.md".into()];
        b.depends_on = deps.iter().map(|d| d.to_string()).collect();
        b.risk = Some(risk);
        b.human_gate = Some(Gates(vec![gate]));
        b.estimate = Some(Estimate { ai_turns: 10, review_min: 5, human_hours: 0.0, confidence: Confidence::Medium });
        b.context = Some(Context { files: vec!["src/a.py".into()], notes: format!("note {id}"), ..Default::default() });
        b
    }

    #[test]
    fn the_unit_carries_every_bricks_contract() {
        let mut plan = Plan::empty(1, "REQ-0001", "mujaz");
        plan.project.title = "Order export".into();
        let mut story = Node::new("1.1.1", NodeType::Story, "S");
        story.children = vec![
            brick("1.1.1.1", &["0.1.1.1"], Risk::Low, Gate::None),
            brick("1.1.1.2", &["1.1.1.1"], Risk::High, Gate::Review),
        ];
        let mut f = Node::new("1.1", NodeType::Feature, "F");
        f.children = vec![story];
        let mut p = Node::new("1", NodeType::Pillar, "P");
        p.children = vec![f];
        plan.tree = vec![p];
        let codes = vec!["1.1.1.1".to_string(), "1.1.1.2".to_string()];
        let u = unit(&plan, &codes).unwrap();
        assert_eq!((u.id.as_str(), u.title.as_str()), ("1.1.1.1", "Order export (2 bricks in one)"));
        assert_eq!(u.kind, Some(BrickKind::Code));
        assert_eq!(u.acceptance.len(), 2);
        assert!(u.acceptance[1].text.starts_with("[1.1.1.2]"));
        assert_eq!(u.touches, ["src/1.1.1.1.py", "README.md", "src/1.1.1.2.py", UNIT_TOUCHES]);
        assert!(u.context.as_ref().unwrap().notes.contains("expected changes in: src/1.1.1.1.py"));
        let scope = nasaq_tools::TouchSet::new(&u.touches).unwrap();
        assert!(scope.matches("config.json"), "b09: a file the plan missed");
        assert!(nasaq_tools::protected(".nasaq/runs/RUN-0001.json"), "records stay protected");
        assert_eq!(u.depends_on, ["0.1.1.1"], "only dependencies outside the unit stay");
        assert_eq!((u.risk, u.human_gate.as_ref().map(|g| g.0.clone())), (Some(Risk::High), Some(vec![Gate::Review])));
        let e = u.estimate.unwrap();
        assert_eq!((e.ai_turns, e.review_min, e.confidence), (20, 10, Confidence::Medium));
        let c = u.context.unwrap();
        assert_eq!((c.files.len(), c.notes.lines().count()), (1, 3), "two bricks' notes and the planned files");
    }

    #[test]
    fn a_small_request_is_one_unit_whatever_its_brick_count() {
        use nasaq_intake::{ChangeType, Classification, PlanningMode, Risk as IRisk};
        let dir = tempfile::tempdir().unwrap();
        let plan = Plan::empty(1, "REQ-0001", "mufassal");
        let codes: Vec<String> = (1..=11).map(|i| format!("1.1.1.{i}")).collect();
        // No classification on record: each brick runs on its own.
        assert!(applies(dir.path(), &plan, &codes, SingleAgent::Auto).is_none());
        let store = nasaq_intake::Store::new(dir.path());
        let class = |size| Classification::new(size, IRisk::High, ChangeType::Hotfix, PlanningMode::Mufassal, vec![]);
        store.save_classification("REQ-0001", &class(Size::S)).unwrap();
        // b02: four bugs, a test and a fix brick each, 11 bricks, still an S request.
        assert!(applies(dir.path(), &plan, &codes, SingleAgent::Auto).unwrap().contains("11 bricks"));
        assert!(applies(dir.path(), &plan, &codes, SingleAgent::Off).is_none());
        assert!(applies(dir.path(), &plan, &codes[..1], SingleAgent::On).is_none(), "one brick is itself");
        store.save_classification("REQ-0001", &class(Size::M)).unwrap();
        assert!(applies(dir.path(), &plan, &codes, SingleAgent::Auto).is_none());
    }
}
