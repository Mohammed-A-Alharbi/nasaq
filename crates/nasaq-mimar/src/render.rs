//! Renderers: the readable plan document (`MIMAR.md`, mimar.md §8 Step 8), an outline for the
//! terminal, and JSON for the engine protocol (the same keys as `mimar.yaml`).

use std::fmt::Write as _;

use serde_json::Value;

use crate::model::*;
use crate::validate::{Report, Severity};

/// The plan as JSON, as the protocol sends it.
pub fn json(plan: &Plan) -> Value {
    serde_json::to_value(plan).unwrap_or(Value::Null)
}

fn gate_label(n: &Node) -> String {
    n.human_gate.as_ref().map(|g| g.label()).unwrap_or_else(|| "—".into())
}

fn kind_name(n: &Node) -> String {
    n.kind
        .map(|k| serde_json::to_value(k).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default())
        .unwrap_or_default()
}

fn priority_name(p: Option<Priority>) -> String {
    p.and_then(|p| serde_json::to_value(p).ok()).and_then(|v| v.as_str().map(String::from)).unwrap_or_default()
}

/// Totals over the active bricks: (bricks, ai turns, review minutes, human hours).
pub fn totals(plan: &Plan) -> (usize, u64, u64, f64) {
    let b = plan.bricks();
    let est = b.iter().filter_map(|n| n.estimate.as_ref());
    let (mut turns, mut review, mut hours) = (0u64, 0u64, 0f64);
    for e in est {
        turns += e.ai_turns as u64;
        review += e.review_min as u64;
        hours += e.human_hours;
    }
    (b.len(), turns, review, hours)
}

fn md_escape(s: &str) -> String {
    s.replace('|', "\\|").replace('\n', " ")
}

/// The plan as a Markdown document, with the validator's findings when given.
pub fn markdown(plan: &Plan, report: Option<&Report>) -> String {
    let mut s = String::new();
    let m = &plan.meta;
    let p = &plan.project;
    let _ = writeln!(s, "# {}\n", p.title);
    let parent = m.parent_rev.map(|r| format!(" (from rev {r})")).unwrap_or_default();
    let _ = writeln!(
        s,
        "Revision {}{parent} · {} · mode {} · {} · {} errors, {} warnings\n",
        m.rev,
        m.request,
        m.mode,
        m.state.name(),
        m.validator.errors,
        m.validator.warnings
    );
    if let Some(pl) = &m.planner {
        let cost = pl.cost_usd.map(|c| format!("${c:.4}")).unwrap_or_else(|| "cost unknown".into());
        let _ = writeln!(s, "Planned by {} on `{}` · {} calls · {cost}\n", pl.role, pl.model, pl.calls);
    }
    if !m.cause.summary.is_empty() {
        let _ = writeln!(s, "Why this revision: {} ({})\n", m.cause.summary, m.cause.by);
    }
    let (bricks, turns, review, hours) = totals(plan);
    let _ =
        writeln!(s, "**{bricks} bricks** · {turns} agent turns · **{review} review minutes** · {hours} human hours\n");
    if !p.vision.is_empty() {
        let _ = writeln!(s, "## Vision\n\n{}\n", p.vision);
    }
    if !p.outcomes.is_empty() {
        let _ = writeln!(s, "## Outcomes\n\n| Id | Outcome | Metric |\n|---|---|---|");
        for o in &p.outcomes {
            let _ = writeln!(s, "| {} | {} | {} |", o.id, md_escape(&o.text), md_escape(&o.metric));
        }
        s.push('\n');
    }
    for (title, items) in [
        ("Constraints", &p.constraints),
        ("Non-goals", &p.non_goals),
        ("Assumptions", &p.assumptions),
        ("Open questions", &p.open_questions),
    ] {
        if !items.is_empty() {
            let _ = writeln!(s, "## {title}\n");
            for i in items {
                let _ = writeln!(s, "- {i}");
            }
            s.push('\n');
        }
    }
    if !p.risks.is_empty() {
        let _ = writeln!(s, "## Risks\n\n| Risk | Mitigation |\n|---|---|");
        for r in &p.risks {
            let _ = writeln!(s, "| {} | {} |", md_escape(&r.text), md_escape(&r.mitigation));
        }
        s.push('\n');
    }
    if !p.sources.is_empty() {
        let _ = writeln!(s, "## Sources\n\n| Id | File | Gives |\n|---|---|---|");
        for r in &p.sources {
            let _ = writeln!(s, "| {} | `{}` | {} |", r.id, r.path, md_escape(&r.gives));
        }
        s.push('\n');
    }
    let _ = writeln!(s, "## Plan\n");
    for n in &plan.tree {
        node_md(&mut s, n, false);
    }
    if !plan.cycles.is_empty() {
        let _ =
            writeln!(s, "## Cycles\n\n| Cycle | Goal | Bricks | Review min (planned / capacity) |\n|---|---|---|---|");
        for c in &plan.cycles {
            let planned: u32 = c
                .bricks
                .iter()
                .filter_map(|b| plan.find(b))
                .filter_map(|n| n.estimate.as_ref())
                .map(|e| e.review_min)
                .sum();
            let _ = writeln!(
                s,
                "| {} | {} | {} | {planned} / {} |",
                c.id,
                md_escape(&c.goal),
                c.bricks.join(", "),
                c.review_capacity_min
            );
        }
        s.push('\n');
    }
    if let Some(r) = report {
        let _ = writeln!(s, "## Validator\n");
        if r.findings.is_empty() {
            let _ = writeln!(s, "No findings.\n");
        }
        for f in &r.findings {
            let sev = if f.severity == Severity::Error { "error" } else { "warning" };
            let at = f.node.as_deref().map(|n| format!(" `{n}`")).unwrap_or_default();
            let _ = writeln!(s, "- **{}** {sev}{at}: {}", f.rule, f.message);
        }
        s.push('\n');
    }
    s
}

fn node_md(s: &mut String, n: &Node, gone: bool) {
    let gone = gone || n.status == Status::Superseded;
    let title = if gone { format!("~~{}~~ (superseded)", n.title) } else { n.title.clone() };
    let reason = n.superseded_reason.as_deref().map(|r| format!("\n\nSuperseded: {r}")).unwrap_or_default();
    let moved = n.moved_from.as_deref().map(|r| format!(" · moved from {r}")).unwrap_or_default();
    match n.node_type {
        NodeType::Pillar => {
            let tag = if n.asas { " · Asas, Wave 0".to_string() } else { format!(" · {}", n.outcomes.join(", ")) };
            let _ = writeln!(s, "### {} {title}{tag}{reason}\n", n.id);
        }
        NodeType::Feature => {
            let _ = writeln!(s, "#### {} {title} · {}{moved}{reason}\n", n.id, priority_name(n.priority));
            if !n.value.is_empty() {
                let _ = writeln!(s, "{}\n", n.value);
            }
        }
        NodeType::Story => {
            let rw = if n.rolling_wave { " · rolling wave" } else { "" };
            let _ = writeln!(s, "##### {} {title}{rw}{moved}{reason}\n", n.id);
            if !n.statement.is_empty() {
                let _ = writeln!(s, "{}\n", n.statement);
            }
            for a in &n.acceptance {
                let _ = writeln!(s, "- {}", a.text);
            }
            if !n.acceptance.is_empty() {
                s.push('\n');
            }
        }
        NodeType::Brick => {
            let est = n
                .estimate
                .as_ref()
                .map(|e| format!(" · {} turns · {} min review", e.ai_turns, e.review_min))
                .unwrap_or_default();
            let risk = n.risk.map(|r| r.name()).unwrap_or("—");
            let _ = writeln!(
                s,
                "- **{} {title}** · {} · risk {risk} · gate {}{est}{moved}",
                n.id,
                kind_name(n),
                gate_label(n)
            );
            if !n.deliverable.is_empty() {
                let _ = writeln!(s, "  - Deliverable: {}", n.deliverable);
            }
            for a in &n.acceptance {
                let check = a.check.as_deref().map(|c| format!(" — `{c}`")).unwrap_or_default();
                let _ = writeln!(s, "  - [ ] {}{check}", a.text);
            }
            if !n.touches.is_empty() {
                let t: Vec<String> = n.touches.iter().map(|t| format!("`{t}`")).collect();
                let _ = writeln!(s, "  - Touches: {}", t.join(", "));
            }
            if !n.depends_on.is_empty() {
                let _ = writeln!(s, "  - Depends on: {}", n.depends_on.join(", "));
            }
            if let Some(c) = &n.context {
                let mut parts: Vec<String> = Vec::new();
                parts.extend(c.files.iter().map(|f| format!("`{f}`")));
                parts.extend(c.sources.iter().cloned());
                parts.extend(c.contracts.iter().map(|f| format!("`{f}`")));
                if !parts.is_empty() {
                    let _ = writeln!(s, "  - Context: {}", parts.join(", "));
                }
                if !c.notes.is_empty() {
                    let _ = writeln!(s, "  - Notes: {}", c.notes);
                }
            }
            if let Some(h) = &n.hints
                && (!h.needs.is_empty() || h.suggested_role.is_some())
            {
                let role = h.suggested_role.as_deref().map(|r| format!(" · role {r}")).unwrap_or_default();
                let _ = writeln!(s, "  - Hints: {}{role}", h.needs.join(", "));
            }
            if let Some(r) = &n.superseded_reason {
                let _ = writeln!(s, "  - Superseded: {r}");
            }
        }
    }
    for c in &n.children {
        node_md(s, c, gone);
    }
    if n.node_type == NodeType::Story && !n.children.is_empty() {
        s.push('\n');
    }
}

/// The plan as an indented outline for a terminal.
pub fn tree(plan: &Plan) -> String {
    let mut s = String::new();
    let m = &plan.meta;
    let (bricks, _, review, _) = totals(plan);
    let _ = writeln!(
        s,
        "{} · rev {} · {} · {} · {} errors · {} warnings · {bricks} bricks · {review} review min",
        m.request,
        m.rev,
        m.mode,
        m.state.name(),
        m.validator.errors,
        m.validator.warnings
    );
    let _ = writeln!(s, "{}", plan.project.title);
    let n = plan.tree.len();
    for (i, p) in plan.tree.iter().enumerate() {
        node_tree(&mut s, p, "", i + 1 == n);
    }
    s
}

fn node_tree(s: &mut String, n: &Node, prefix: &str, last: bool) {
    let branch = if last { "└─ " } else { "├─ " };
    let mut line = format!("{} {}", n.id, n.title);
    match n.node_type {
        NodeType::Pillar if n.asas => line.push_str(" · Asas"),
        NodeType::Pillar if !n.outcomes.is_empty() => line.push_str(&format!(" · {}", n.outcomes.join(", "))),
        NodeType::Feature => line.push_str(&format!(" · {}", priority_name(n.priority))),
        NodeType::Brick => {
            let risk = n.risk.map(|r| r.name()).unwrap_or("—");
            let review = n.estimate.as_ref().map(|e| format!(" · {}m", e.review_min)).unwrap_or_default();
            line = format!("{} [{}] {} · {risk} · {}{review}", n.id, kind_name(n), n.title, gate_label(n));
            if !n.depends_on.is_empty() {
                line.push_str(&format!(" · after {}", n.depends_on.join(", ")));
            }
        }
        _ => {}
    }
    if n.rolling_wave {
        line.push_str(" · rolling wave");
    }
    if n.status == Status::Superseded {
        line.push_str(" · superseded");
    } else if n.node_type == NodeType::Brick && n.status != Status::Draft {
        line.push_str(&format!(" · {}", n.status.name()));
    }
    let _ = writeln!(s, "{prefix}{branch}{line}");
    let child_prefix = format!("{prefix}{}", if last { "   " } else { "│  " });
    let k = n.children.len();
    for (i, c) in n.children.iter().enumerate() {
        node_tree(s, c, &child_prefix, i + 1 == k);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::validate::{Check, validate};

    #[test]
    fn markdown_has_the_sections_and_every_brick() {
        let mut p = crate::validate::tests::good();
        p.project.assumptions.push("Redis is available".into());
        p.find_mut("1.1.1.2").unwrap().status = Status::Superseded;
        p.find_mut("1.1.1.2").unwrap().superseded_reason = Some("Covered by 1.1.1.1".into());
        let r = validate(&p, Check::default());
        let md = markdown(&p, Some(&r));
        for want in [
            "# Shop auth",
            "## Vision",
            "## Outcomes",
            "| O1 | No brute force | 0 incidents |",
            "## Assumptions",
            "- Redis is available",
            "### 0 Asas · Asas, Wave 0",
            "- **1.1.1.1 Rate-limit middleware** · code · risk medium · gate review · 20 turns · 15 min review",
            "  - [ ] It works — `cargo test b1_1_1_1`",
            "~~Rate-limit tests~~ (superseded)",
            "## Cycles",
            "## Validator",
        ] {
            assert!(md.contains(want), "missing {want:?} in\n{md}");
        }
        assert!(md.contains("**2 bricks**"), "superseded bricks don't count");
    }

    #[test]
    fn the_outline_draws_the_tree() {
        let p = crate::validate::tests::good();
        let t = tree(&p);
        assert!(t.starts_with("REQ-0001 · rev 1 · mujaz · valid"), "{t}");
        assert!(t.contains("├─ 0 Asas · Asas"), "{t}");
        assert!(t.contains("└─ 1 Authentication · O1"), "{t}");
        assert!(t.contains("      └─ 1.1.1.2 [test] Rate-limit tests · medium · review · 15m · after 1.1.1.1"), "{t}");
        assert_eq!(json(&p)["tree"][1]["children"][0]["id"], "1.1");
    }
}
