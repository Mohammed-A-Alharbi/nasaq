//! MIMAR+ for people: a Markdown document (`get_assignment` with `format: markdown`,
//! `nasaq assign show --md`) built from the MIMAR+ and the plan it was made for.

use std::fmt::Write;

use nasaq_mimar::Plan;

use crate::model::*;

fn money(x: Option<f64>) -> String {
    x.map(|v| format!("${v:.2}")).unwrap_or_else(|| "$?".into())
}

/// The readable MIMAR+.
pub fn markdown(plus: &MimarPlus, plan: Option<&Plan>) -> String {
    let m = &plus.meta;
    let b = &plus.budget;
    let mut s = String::new();
    let title = plan.map(|p| p.project.title.as_str()).unwrap_or("");
    let _ = writeln!(s, "# MIMAR+ {title}\n");
    let _ = writeln!(
        s,
        "Assignment revision {} for plan revision {} ({}) · {} · {}: {}\n",
        m.rev,
        m.plan_rev,
        m.request,
        m.state.name(),
        m.cause.kind.name(),
        m.cause.summary
    );
    let cap = b.ai_cost_usd_cap.map(|c| format!("${c:.2}")).unwrap_or_else(|| "no cap".into());
    let _ = writeln!(
        s,
        "**Budget:** ${:.2} estimated{} against {cap}{} · {} review minutes{} · up to {} agents at once\n",
        b.estimated_usd,
        if b.complete { String::new() } else { format!(" (no price for {})", b.unpriced.join(", ")) },
        if b.over { " · **over the cap**" } else { "" },
        b.review_min,
        b.review_capacity_min.map(|c| format!(" of {c}")).unwrap_or_default(),
        b.max_parallel_agents
    );
    for o in &b.options {
        let _ = writeln!(s, "- {} {}: ${:.2} (saves ${:.2})", o.id, o.summary, o.estimated_usd, o.saves_usd);
    }
    let c = &plus.coordinator;
    let _ = writeln!(s, "\n**Coordinator:** {} · {}\n", c.resolved.as_deref().unwrap_or("none"), c.reason);
    let _ = writeln!(s, "## Waves\n");
    for w in &plus.waves {
        let _ = writeln!(s, "- **{}** ({:?}, {} review min): {}", w.id, w.kind, w.review_min, w.bricks.join(", "));
        for r in &w.reasons {
            let _ = writeln!(s, "  - {r}");
        }
    }
    if !plus.deferred.is_empty() {
        let _ = writeln!(s, "- Deferred: {}", plus.deferred.join(", "));
    }
    let _ = writeln!(s, "\n## Bricks\n");
    let _ = writeln!(s, "| Brick | Title | Score | Route | Model | Agent | Hiraf | Cost |");
    let _ = writeln!(s, "|---|---|---|---|---|---|---|---|");
    let mut codes: Vec<&String> = plus.assignments.keys().collect();
    codes.sort_by_key(|c| code_key(c));
    for code in codes {
        let a = &plus.assignments[code];
        let t = plan.and_then(|p| p.find(code)).map(|n| n.title.as_str()).unwrap_or("");
        let pin = if a.model.pin.is_some() { " (pinned)" } else { "" };
        let stale = if a.stale { " · stale" } else { "" };
        let _ = writeln!(
            s,
            "| {code} | {} | {}{} | {}{pin} | {} | {} | {} | {}{stale} |",
            t.replace('|', "\\|"),
            a.difficulty.score,
            a.difficulty.adjusted.as_ref().map(|x| format!(" ({:+})", x.by)).unwrap_or_default(),
            a.model.route.as_deref().unwrap_or("-"),
            a.model.resolved.as_deref().unwrap_or("-"),
            a.agent.trim_start_matches("hirfa:core-agents/"),
            if a.hiraf.is_empty() { "-".into() } else { a.hiraf.join(", ") },
            money(a.estimate.ai_cost_usd)
        );
    }
    let r = &plus.requirements;
    let _ = writeln!(s, "\n## Requirements\n");
    let _ = writeln!(s, "- Isolation: {:?} ({})", r.isolation, r.isolation_reason);
    let runtimes: Vec<String> = r.runtimes.iter().map(|(k, v)| format!("{k} {v}")).collect();
    for (label, list) in [
        ("Runtimes", runtimes),
        ("System tools", r.system_tools.clone()),
        ("Hiraf", r.hiraf.clone()),
        ("MCP servers", r.mcp_servers.clone()),
        ("Connections", r.connections.clone()),
        ("To connect", r.to_connect.clone()),
        ("Services", r.services.clone()),
    ] {
        if !list.is_empty() {
            let _ = writeln!(s, "- {label}: {}", list.join(", "));
        }
    }
    if !plus.unassignable.is_empty() {
        let _ = writeln!(s, "\n## Can't be assigned yet\n");
        for u in &plus.unassignable {
            let acts: Vec<&str> = u.actions.iter().map(|a| a.label.as_str()).collect();
            let _ = writeln!(s, "- {} ({}): {} — {}", u.brick, u.problem.name(), u.reason, acts.join("; "));
        }
    }
    if !plus.warnings.is_empty() {
        let _ = writeln!(s, "\n## Warnings\n");
        for w in &plus.warnings {
            let _ = writeln!(s, "- {w}");
        }
    }
    s
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_document_lists_waves_bricks_and_budget() {
        let plus = crate::testkit::plus();
        let md = super::markdown(&plus, Some(&crate::testkit::plan()));
        assert!(md.contains("## Waves") && md.contains("| 1.1.1.1 |") && md.contains("**Budget:**"), "{md}");
    }
}
