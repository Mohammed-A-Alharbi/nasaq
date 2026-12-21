//! Builders for the tests: a brick, a small plan, a pool of four models.

use nasaq_mimar::*;

use crate::inputs::{Catalog, Facts, Inputs, Pool, PoolModel, Price, Settings};
use crate::model::MimarPlus;

/// A ready code brick with one checked acceptance item, touching `touches`.
pub fn brick(code: &str, touches: &[&str]) -> Node {
    let mut b = Node::new(code, NodeType::Brick, &format!("Brick {code}"));
    b.status = Status::Ready;
    b.kind = Some(BrickKind::Code);
    b.deliverable = format!("Deliverable of {code}");
    b.acceptance = vec![Acceptance { text: "works".into(), check: Some("cargo test".into()) }];
    b.context = Some(Context { files: vec!["src/main.rs".into()], ..Context::default() });
    b.touches = touches.iter().map(|t| t.to_string()).collect();
    b.risk = Some(Risk::Medium);
    b.human_gate = Some(Gates(vec![Gate::Review]));
    b.estimate = Some(Estimate { ai_turns: 10, review_min: 10, human_hours: 0.0, confidence: Confidence::High });
    b
}

fn node(code: &str, ty: NodeType, children: Vec<Node>) -> Node {
    let mut n = Node::new(code, ty, &format!("{} {code}", ty.name()));
    n.children = children;
    n
}

fn feature(code: &str, p: Priority, children: Vec<Node>) -> Node {
    let mut f = node(code, NodeType::Feature, children);
    f.priority = Some(p);
    f
}

/// Asas (0.1.1.1), a must-have feature 1.1 with three bricks (1.1.1.2 after 1.1.1.1; 1.1.1.3 shares
/// a file with 1.1.1.1), and a could-have feature 1.2 with one.
pub fn plan() -> Plan {
    let mut asas = node(
        "0",
        NodeType::Pillar,
        vec![node(
            "0.1",
            NodeType::Feature,
            vec![node("0.1.1", NodeType::Story, vec![brick("0.1.1.1", &["NASAQ.md"])])],
        )],
    );
    asas.asas = true;
    let mut b2 = brick("1.1.1.2", &["src/b.rs"]);
    b2.depends_on = vec!["1.1.1.1".into()];
    let mut low = brick("1.2.1.1", &["docs/guide.md"]);
    low.kind = Some(BrickKind::Doc);
    low.risk = Some(Risk::Low);
    let p1 = node(
        "1",
        NodeType::Pillar,
        vec![
            feature(
                "1.1",
                Priority::Must,
                vec![node(
                    "1.1.1",
                    NodeType::Story,
                    vec![brick("1.1.1.1", &["src/a.rs"]), b2, brick("1.1.1.3", &["src/a.rs", "src/c.rs"])],
                )],
            ),
            feature("1.2", Priority::Could, vec![node("1.2.1", NodeType::Story, vec![low])]),
        ],
    );
    let mut p = Plan::empty(1, "REQ-0001", "mujaz");
    p.project.title = "Test plan".into();
    p.tree = vec![asas, p1];
    p
}

fn model(id: &str, price: Option<(f64, f64, f64)>, local: bool, vision: bool) -> PoolModel {
    let mut caps = vec!["text".to_string(), "tools".to_string()];
    if vision {
        caps.push("vision".into());
    }
    PoolModel {
        id: id.into(),
        local,
        capabilities: caps,
        context_tokens: Some(if local { 32_000 } else { 1_000_000 }),
        price: price.map(|(i, o, c)| Price { input: i, output: o, cached_input: Some(c) }),
    }
}

/// Haiku, Sonnet and Opus (priced, with vision) on the three routes, and a local Qwen with no price.
pub fn pool() -> Pool {
    Pool {
        models: vec![
            model("anthropic:claude-haiku-5-5", Some((0.1, 0.5, 0.01)), false, true),
            model("anthropic:claude-sonnet-5-5", Some((2.0, 10.0, 0.1)), false, true),
            model("anthropic:claude-opus-5-5", Some((4.0, 20.0, 0.2)), false, true),
            model("ollama:qwen3:8b", None, true, false),
        ],
        routes: [
            ("fast", "anthropic:claude-haiku-5-5"),
            ("balanced", "anthropic:claude-sonnet-5-5"),
            ("smart", "anthropic:claude-opus-5-5"),
        ]
        .into_iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect(),
        default_model: Some("anthropic:claude-sonnet-5-5".into()),
    }
}

/// The MIMAR+ of [`plan`] with [`pool`], no Hiraf and default settings.
pub fn plus() -> MimarPlus {
    let (plan, pool, cat, s, f) = (plan(), pool(), Catalog::default(), Settings::default(), Facts::default());
    let inputs = Inputs { plan: &plan, pool: &pool, catalog: &cat, settings: &s, facts: &f };
    crate::assign::run(&crate::assign::Job::new(inputs, None, None)).plus
}
