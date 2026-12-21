//! The readiness report (pipeline.md §8.6) and `env.lock` (§8.3): every requirement checked
//! again, with its status and its evidence (a version line, a connection test, a step's result).

use std::collections::BTreeSet;

use crate::desired::Desired;
use crate::model::*;
use crate::steps::{Ctx, fresh};
use crate::store::{EnvLock, LockedCheck, LockedHirfa, LockedReadiness, LockedService, LockedTool};
use crate::version::satisfies;

fn item(
    requirement: impl Into<String>,
    want: Option<&str>,
    status: ItemStatus,
    evidence: impl Into<String>,
) -> ReadinessItem {
    ReadinessItem { requirement: requirement.into(), want: want.map(String::from), status, evidence: evidence.into() }
}

fn waived(r: &StepRecord) -> String {
    format!(
        "skipped: \"{}\" ({})",
        r.reason.clone().unwrap_or_default(),
        r.by.clone().unwrap_or_else(|| "user:local".into())
    )
}

/// The item for a requirement settled by step `id`: its journal state, or `fallback` when the plan
/// has no such step (the requirement was met already).
fn by_step(cx: &Ctx<'_>, id: &str, want: Option<&str>, fallback: (ItemStatus, String)) -> ReadinessItem {
    let in_plan = cx.plan.step(id).is_some();
    match cx.journal.get(id) {
        Some(r) if in_plan && r.state == StepState::Skipped => item(id, want, ItemStatus::Waived, waived(r)),
        Some(r) if in_plan && r.state == StepState::Done => {
            item(id, want, ItemStatus::Ok, r.evidence.clone().unwrap_or_default())
        }
        Some(r) if in_plan && r.state == StepState::Failed => {
            item(id, want, ItemStatus::Failed, r.error.clone().unwrap_or_else(|| "failed".into()))
        }
        Some(_) if in_plan => item(id, want, ItemStatus::Missing, "its step hasn't finished"),
        _ => item(id, want, fallback.0, fallback.1),
    }
}

/// Checks every requirement of the plan's desired state now.
pub async fn check(cx: &Ctx<'_>) -> Readiness {
    let d: &Desired = cx.desired;
    let mut items = Vec::new();
    items.push(by_step(cx, "workspace", None, (ItemStatus::Ok, "checked".into())));
    let git_ok = crate::plan::git_todo(cx.root).is_empty();
    items.push(by_step(
        cx,
        "git",
        None,
        if git_ok {
            (ItemStatus::Ok, "repository set up".into())
        } else {
            (ItemStatus::Missing, "no repository".into())
        },
    ));
    items.push(by_step(
        cx,
        "isolation",
        Some(crate::isolation::name(cx.plan.isolation.tier)),
        (ItemStatus::Ok, "checked".into()),
    ));
    for (name, want) in &d.runtimes {
        let id = format!("runtime:{name}");
        if let Some(r) = cx.journal.get(&id).filter(|r| r.state == StepState::Skipped && cx.plan.step(&id).is_some()) {
            items.push(item(&id, Some(want), ItemStatus::Waived, waived(r)));
            continue;
        }
        if cx.plan.isolation.tier == Isolation::Container {
            items.push(by_step(cx, &id, Some(want), (ItemStatus::Missing, "not checked in the container".into())));
            continue;
        }
        let (tool, _) = crate::detect::runtime_tools(name);
        let t = fresh(cx.host, tool).await;
        let status = match &t.version {
            Some(v) if t.found && satisfies(v, want) => {
                (ItemStatus::Ok, format!("{} ({})", t.raw.clone().unwrap_or_else(|| v.clone()), t.source.name()))
            }
            Some(v) if t.found => (ItemStatus::Failed, format!("{v} is installed; {want} is needed")),
            _ => (ItemStatus::Missing, format!("{tool} isn't installed")),
        };
        items.push(item(&id, Some(want), status.0, status.1));
    }
    let covered: BTreeSet<&str> = d
        .runtimes
        .keys()
        .flat_map(|r| {
            let (a, b) = crate::detect::runtime_tools(r);
            [Some(a), b]
        })
        .flatten()
        .collect();
    if cx.plan.isolation.tier == Isolation::Host {
        for tool in d.tools.required.iter().filter(|t| !covered.contains(t.as_str())) {
            let id = format!("tool:{tool}");
            if let Some(r) =
                cx.journal.get(&id).filter(|r| r.state == StepState::Skipped && cx.plan.step(&id).is_some())
            {
                items.push(item(&id, None, ItemStatus::Waived, waived(r)));
                continue;
            }
            let t = fresh(cx.host, tool).await;
            let found = t.found || cx.host.locate(tool).is_some();
            let ev = if found {
                t.raw.clone().unwrap_or_else(|| format!("{tool} on PATH"))
            } else {
                format!("{tool} isn't on PATH")
            };
            items.push(item(&id, None, if found { ItemStatus::Ok } else { ItemStatus::Missing }, ev));
        }
    }
    for spec in &d.hiraf.required {
        let (id, want) = crate::plan::split_hirfa(spec);
        let sid = format!("hirfa:{id}");
        if let Some(r) = cx.journal.get(&sid).filter(|r| r.state == StepState::Skipped && cx.plan.step(&sid).is_some())
        {
            items.push(item(&sid, want, ItemStatus::Waived, waived(r)));
            continue;
        }
        let h = cx.host.hirfa(cx.root, id);
        let (status, ev) = match &h.pinned {
            Some((v, _)) if h.installed.contains(v) && want.is_none_or(|w| satisfies(v, w)) => {
                (ItemStatus::Ok, format!("{id} {v} installed and pinned"))
            }
            Some((v, _)) => {
                (ItemStatus::Failed, format!("pinned {v}, which isn't installed or doesn't meet the requirement"))
            }
            None if !h.installed.is_empty() => (ItemStatus::Missing, format!("{id} is installed but not pinned")),
            None => (ItemStatus::Missing, format!("{id} isn't installed")),
        };
        items.push(item(&sid, want, status, ev));
    }
    let lock = cx.store.lock().ok().flatten();
    for id in &d.connections.required {
        let sid = format!("connection:{id}");
        let before = lock.as_ref().and_then(|l| l.connections.get(id.as_str())).filter(|c| c.status == "ok");
        let fallback = match before {
            Some(c) => (ItemStatus::Ok, format!("tested {}", c.checked_at)),
            None => (ItemStatus::Missing, "not set up".into()),
        };
        items.push(by_step(cx, &sid, None, fallback));
    }
    for id in &d.mcp.servers {
        let sid = format!("mcp:{id}");
        let before = lock.as_ref().and_then(|l| l.mcp.get(id.as_str())).filter(|c| c.status == "ok");
        let fallback = match before {
            Some(c) => (ItemStatus::Ok, format!("healthy {} ({} tools)", c.checked_at, c.tools.unwrap_or(0))),
            None => (ItemStatus::Missing, "not started".into()),
        };
        items.push(by_step(cx, &sid, None, fallback));
    }
    for name in d.services.keys() {
        let sid = format!("service:{name}");
        let before = lock.as_ref().and_then(|l| l.services.get(name.as_str())).filter(|s| s.status == "running");
        let fallback = match before {
            Some(s) => (ItemStatus::Ok, format!("running ({})", s.image)),
            None => (ItemStatus::Missing, "not running".into()),
        };
        items.push(by_step(cx, &sid, None, fallback));
    }
    let mapped: BTreeSet<u16> = d
        .services
        .values()
        .flat_map(|s| s.ports.iter())
        .filter_map(|p| p.split(':').next().and_then(|h| h.parse().ok()))
        .collect();
    for port in &d.ports.required {
        let free = std::net::TcpListener::bind(("127.0.0.1", *port)).is_ok();
        let (status, ev) = if free {
            (ItemStatus::Ok, format!("{port} is free on this computer"))
        } else if mapped.contains(port) {
            (ItemStatus::Ok, format!("{port} is served by a project service"))
        } else {
            (ItemStatus::Failed, format!("{port} is in use by another program"))
        };
        items.push(item(format!("port:{port}"), None, status, ev));
    }
    let asas = crate::plan::asas_missing(cx.root);
    items.push(by_step(
        cx,
        "asas",
        None,
        if asas.is_empty() {
            (ItemStatus::Ok, "NASAQ.md and the Asas placeholders".into())
        } else {
            (ItemStatus::Missing, asas.join(", "))
        },
    ));
    let ready = items.iter().all(|i| matches!(i.status, ItemStatus::Ok | ItemStatus::Waived));
    Readiness {
        readiness: READINESS_SCHEMA,
        n: 0,
        plan: cx.plan.id,
        request: cx.plan.request.clone(),
        ready,
        items,
        path: String::new(),
        created_unix: crate::now_unix(),
    }
}

/// The report as Markdown.
pub fn markdown(r: &Readiness) -> String {
    let mut out = format!(
        "# Readiness report {}\n\nEnvironment plan {}{} · {} · **{}**\n\n| Requirement | Wanted | Status | Evidence |\n|---|---|---|---|\n",
        r.n,
        r.plan,
        r.request.as_ref().map(|q| format!(" for {q}")).unwrap_or_default(),
        crate::iso_time(r.created_unix),
        if r.ready { "ready" } else { "not ready" }
    );
    for i in &r.items {
        out.push_str(&format!(
            "| `{}` | {} | {} | {} |\n",
            i.requirement,
            i.want.clone().unwrap_or_default(),
            i.status.name(),
            i.evidence.replace('|', "\\|").replace('\n', " ")
        ));
    }
    out.push_str("\nWritten by Al-Muassis (pipeline.md §8.6).\n");
    out
}

/// `env.lock` for what the apply set up: the previous lock, updated with what the journal and a
/// fresh look say now.
pub async fn lock(cx: &Ctx<'_>) -> EnvLock {
    let mut l = cx.store.lock().ok().flatten().unwrap_or_default();
    l.plan = cx.plan.id;
    l.isolation = cx.plan.isolation.tier;
    let d = cx.desired;
    if cx.plan.isolation.tier == Isolation::Host {
        for name in d.runtimes.keys() {
            let (tool, _) = crate::detect::runtime_tools(name);
            let t = fresh(cx.host, tool).await;
            match t.version {
                Some(v) if t.found => {
                    l.runtimes.insert(name.clone(), LockedTool { version: v, path_ref: t.source.name().into() });
                }
                _ => {
                    l.runtimes.remove(name);
                }
            }
        }
        for tool in &d.tools.required {
            let t = fresh(cx.host, tool).await;
            if let (true, Some(v)) = (t.found, t.version) {
                l.tools.insert(tool.clone(), LockedTool { version: v, path_ref: t.source.name().into() });
            }
        }
    }
    for spec in &d.hiraf.required {
        let (id, _) = crate::plan::split_hirfa(spec);
        if let Some((v, sha)) = cx.host.hirfa(cx.root, id).pinned {
            l.hiraf.insert(id.into(), LockedHirfa { version: v, hash: sha });
        }
    }
    let checked =
        |r: &StepRecord| crate::iso_time(r.data.get("checked_unix").and_then(|v| v.as_u64()).unwrap_or(r.updated_unix));
    for id in &d.connections.required {
        if let Some(r) = cx.journal.get(&format!("connection:{id}")).filter(|r| r.state == StepState::Done) {
            l.connections.insert(id.clone(), LockedCheck { status: "ok".into(), checked_at: checked(r), tools: None });
        }
    }
    for id in &d.mcp.servers {
        if let Some(r) = cx.journal.get(&format!("mcp:{id}")).filter(|r| r.state == StepState::Done) {
            let tools = r.data.get("tools").and_then(|v| v.as_u64()).map(|n| n as u32);
            l.mcp.insert(id.clone(), LockedCheck { status: "ok".into(), checked_at: checked(r), tools });
        }
    }
    for (name, svc) in &d.services {
        if cx.journal.get(&format!("service:{name}")).is_some_and(|r| r.state == StepState::Done) {
            l.services.insert(name.clone(), LockedService { image: svc.image.clone(), status: "running".into() });
        }
    }
    if let Ok(Some(r)) = cx.store.report(None) {
        l.readiness = LockedReadiness { ok: r.ready, report: r.path.trim_start_matches(".nasaq/env/").to_string() };
    }
    l.written_at = crate::iso_time(crate::now_unix());
    l
}
