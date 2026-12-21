//! Reconcile (pipeline.md §9.1): the project as it is now, read-only. Git (branch, `HEAD`,
//! uncommitted changes), the plan, the bricks in flight with their touch sets, the assignment and
//! its stale bricks, the environment, its last readiness report and its drift against `env.lock`.
//!
//! Git is asked with `--no-optional-locks` (no index refresh is written) and with the file-system
//! monitor off, so a repository's own configuration can't make a read run a program.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use futures_util::future::BoxFuture;
use nasaq_intake::state::*;
use nasaq_mimar::{NodeType, PlanStore, RevState, Status};
use nasaq_muassis::{Cmd, EnvStore, Host};

use crate::ExistingError;

/// The most uncommitted paths listed.
const MAX_CHANGED: usize = 200;

fn git(root: &Path, args: &[&str]) -> Cmd {
    let mut all = vec!["--no-optional-locks", "-c", "core.fsmonitor=false", "-c", "core.untrackedCache=false"];
    all.extend_from_slice(args);
    Cmd::new("git", &all).cwd(root).timeout(30)
}

fn status_name(xy: &str) -> &'static str {
    let (x, y) = (xy.chars().next().unwrap_or(' '), xy.chars().nth(1).unwrap_or(' '));
    match (x, y) {
        ('?', '?') => "untracked",
        ('U', _) | (_, 'U') | ('A', 'A') | ('D', 'D') => "conflicted",
        ('R', _) | (_, 'R') => "renamed",
        ('D', _) | (_, 'D') => "deleted",
        ('A', _) => "added",
        _ => "modified",
    }
}

/// Parses `git status --porcelain=v1 --branch`.
pub fn parse_status(text: &str) -> GitState {
    let mut g = GitState { repo: true, ..GitState::default() };
    for line in text.lines() {
        if let Some(head) = line.strip_prefix("## ") {
            if let Some(b) = head.strip_prefix("No commits yet on ").or_else(|| head.strip_prefix("Initial commit on "))
            {
                g.branch = Some(b.trim().to_string());
            } else if head.starts_with("HEAD (no branch)") {
                g.detached = true;
            } else {
                let (names, track) = match head.split_once(" [") {
                    Some((n, t)) => (n, Some(t.trim_end_matches(']'))),
                    None => (head, None),
                };
                match names.split_once("...") {
                    Some((b, u)) => {
                        g.branch = Some(b.to_string());
                        g.upstream = Some(u.to_string());
                    }
                    None => g.branch = Some(names.trim().to_string()),
                }
                for part in track.unwrap_or_default().split(", ") {
                    if let Some(n) = part.strip_prefix("ahead ") {
                        g.ahead = n.trim().parse().unwrap_or(0);
                    } else if let Some(n) = part.strip_prefix("behind ") {
                        g.behind = n.trim().parse().unwrap_or(0);
                    }
                }
            }
            continue;
        }
        if line.len() < 4 {
            continue;
        }
        let (xy, path) = line.split_at(2);
        let path = path.trim_start();
        let path = path.rsplit_once(" -> ").map(|(_, b)| b).unwrap_or(path).trim_matches('"');
        g.uncommitted_count += 1;
        if g.uncommitted.len() < MAX_CHANGED {
            g.uncommitted.push(Changed { path: path.replace('\\', "/"), status: status_name(xy).into() });
        } else {
            g.truncated = true;
        }
    }
    g
}

/// The Git state of the folder at `root` (`repo: false` when it isn't in a repository or Git
/// isn't installed).
pub async fn git_state(root: &Path, host: &dyn Host) -> GitState {
    let inside = host.run(&git(root, &["rev-parse", "--is-inside-work-tree"])).await;
    if !inside.is_ok_and(|o| o.ok() && o.stdout.trim() == "true") {
        return GitState::default();
    }
    let status =
        host.run(&git(root, &["status", "--porcelain=v1", "--branch", "--untracked-files=normal", "--", "."])).await;
    let mut g = match status {
        Ok(o) if o.ok() => parse_status(&o.stdout),
        _ => GitState { repo: true, ..GitState::default() },
    };
    if let Ok(o) = host.run(&git(root, &["rev-parse", "HEAD"])).await
        && o.ok()
    {
        g.head = Some(o.stdout.trim().to_string()).filter(|h| !h.is_empty());
    }
    g
}

/// The plan's state, the bricks in flight and the outline.
type PlanParts = (Option<PlanState>, Vec<InFlight>, Vec<OutlineNode>);

fn plan_state(root: &Path) -> Result<PlanParts, ExistingError> {
    let store = PlanStore::new(root);
    let live = store.live()?;
    let latest = store.latest()?;
    let Some(live) = live else {
        let state = latest.map(|l| PlanState {
            live_rev: None,
            latest_rev: Some(l.meta.rev),
            draft_rev: (l.meta.state == RevState::Draft).then_some(l.meta.rev),
            request: Some(l.meta.request.clone()),
            gate: "none".into(),
            bricks: 0,
            by_status: BTreeMap::new(),
        });
        return Ok((state, Vec::new(), Vec::new()));
    };
    let (gate, _, _) = store.gate_status(&live.meta.request)?;
    let bricks = live.bricks();
    let mut by_status = BTreeMap::new();
    for b in &bricks {
        *by_status.entry(b.status.name().to_string()).or_insert(0u32) += 1;
    }
    let in_flight = bricks
        .iter()
        .filter(|b| b.status.frozen() && b.status != Status::Done)
        .map(|b| InFlight {
            code: b.id.clone(),
            title: b.title.clone(),
            status: b.status.name().into(),
            touches: b.touches.clone(),
            depends_on: b.depends_on.clone(),
        })
        .collect();
    let outline = live
        .walk()
        .into_iter()
        .filter(|w| w.node.node_type != NodeType::Brick && !w.superseded)
        .map(|w| OutlineNode {
            code: w.node.id.clone(),
            node_type: w.node.node_type.name().into(),
            title: w.node.title.clone(),
            status: w.node.status.name().into(),
        })
        .collect();
    let draft_rev = latest.as_ref().filter(|l| l.meta.state == RevState::Draft && l.meta.rev > live.meta.rev);
    Ok((
        Some(PlanState {
            live_rev: Some(live.meta.rev),
            latest_rev: latest.as_ref().map(|l| l.meta.rev),
            draft_rev: draft_rev.map(|l| l.meta.rev),
            request: Some(live.meta.request.clone()),
            gate: gate.name().into(),
            bricks: bricks.len() as u32,
            by_status,
        }),
        in_flight,
        outline,
    ))
}

fn assign_state(
    root: &Path,
    pool: Option<&dyn nasaq_assign::Environment>,
) -> Result<Option<AssignState>, ExistingError> {
    let Some(cur) = nasaq_assign::AssignStore::new(root).current()? else { return Ok(None) };
    let gate = nasaq_assign::gate::view(root, Vec::new())?.status.name().to_string();
    let (stale, removed) = match pool.map(|p| nasaq_assign::edit::stale_list(root, p)) {
        Some(Ok(l)) => {
            (l.items.into_iter().map(|i| StaleBrick { brick: i.brick, reasons: i.reasons }).collect(), l.removed)
        }
        _ => (Vec::new(), Vec::new()),
    };
    Ok(Some(AssignState { rev: cur.meta.rev, plan_rev: cur.meta.plan_rev, gate, stale, removed }))
}

async fn env_state(root: &Path, host: &dyn Host) -> Result<Option<EnvState>, ExistingError> {
    let store = EnvStore::new(root);
    let plan = store.current()?;
    let lock = store.lock()?;
    let report = store.report(None)?;
    if plan.is_none() && lock.is_none() && report.is_none() {
        return Ok(None);
    }
    let gate = match &plan {
        Some(p) => nasaq_muassis::gate::status(root, p)?.0.name().to_string(),
        None => "none".into(),
    };
    let drift = nasaq_muassis::drift::check(root, host).await?;
    Ok(Some(EnvState {
        plan: plan.as_ref().map(|p| p.id),
        gate,
        locked: lock.is_some(),
        readiness: report.as_ref().map(|r| r.n),
        ready: report.as_ref().is_some_and(|r| r.ready),
        drift: drift
            .items
            .into_iter()
            .map(|i| DriftItem { what: i.what, kind: i.kind, lock: i.lock, now: i.now })
            .collect(),
    }))
}

fn issues(s: &ProjectState) -> Vec<Issue> {
    let mut out = Vec::new();
    let mut add = |kind: &str, message: String| out.push(Issue { kind: kind.into(), message });
    if let Some(e) = &s.env {
        for d in &e.drift {
            add(
                "drift",
                format!(
                    "{}: {} here, env.lock says {} (the next environment plan fixes it first)",
                    d.what, d.now, d.lock
                ),
            );
        }
    }
    if s.project == ProjectKind::Existing && !s.ready && s.env.as_ref().is_none_or(|e| e.drift.is_empty()) {
        add("not_ready", "the environment has no ready readiness report yet (`nasaq env apply`)".into());
    }
    if !s.git.repo {
        add("no_git", "not a Git repository".into());
    } else {
        if s.git.uncommitted_count > 0 {
            let first: Vec<&str> = s.git.uncommitted.iter().take(3).map(|c| c.path.as_str()).collect();
            add("uncommitted", format!("{} uncommitted change(s) ({})", s.git.uncommitted_count, first.join(", ")));
        }
        if s.git.behind > 0 {
            add(
                "behind",
                format!("{} commit(s) behind {}", s.git.behind, s.git.upstream.as_deref().unwrap_or("upstream")),
            );
        }
    }
    if !s.in_flight.is_empty() {
        let codes: Vec<&str> = s.in_flight.iter().map(|b| b.code.as_str()).collect();
        add("in_flight", format!("{} brick(s) in flight: {}", codes.len(), codes.join(", ")));
    }
    if let Some(a) = &s.assignment
        && !a.stale.is_empty()
    {
        add("stale", format!("{} stale assignment(s); `nasaq assign` assigns them again", a.stale.len()));
    }
    if let Some(p) = &s.plan {
        if let Some(d) = p.draft_rev {
            add("plan_draft", format!("plan rev {d} is a draft with validator errors"));
        }
        if p.gate == "awaiting" {
            add("gate_waiting", format!("G1 waits for {}", p.request.as_deref().unwrap_or("the plan")));
        }
    }
    if s.assignment.as_ref().is_some_and(|a| a.gate == "awaiting") {
        add("gate_waiting", "G2 waits".into());
    }
    if s.env.as_ref().is_some_and(|e| e.gate == "awaiting") {
        add("gate_waiting", "G3 waits".into());
    }
    out
}

/// The project at `root` now. Reads only. `pool` lets the stale check see the model pool; without
/// it stale assignments aren't listed.
pub async fn reconcile(
    root: &Path,
    host: &dyn Host,
    pool: Option<&dyn nasaq_assign::Environment>,
) -> Result<ProjectState, ExistingError> {
    let git = git_state(root, host).await;
    let shell = root.join(".nasaq").is_dir();
    if !shell {
        let mut s = ProjectState {
            state: STATE_SCHEMA,
            project: ProjectKind::Unknown,
            git,
            checked_unix: nasaq_mimar::store::now_unix(),
            ..ProjectState::default()
        };
        s.issues =
            vec![Issue { kind: "not_ready".into(), message: "not a NASAQ project: adopt it (`nasaq adopt`)".into() }];
        return Ok(s);
    }
    let (plan, in_flight, outline) = plan_state(root)?;
    let project =
        if plan.as_ref().is_some_and(|p| p.live_rev.is_some()) { ProjectKind::Existing } else { ProjectKind::New };
    let assignment = assign_state(root, pool)?;
    let env = env_state(root, host).await?;
    let ready = project == ProjectKind::Existing && env.as_ref().is_some_and(|e| e.ready && e.drift.is_empty());
    let mut s = ProjectState {
        state: STATE_SCHEMA,
        project,
        git,
        plan,
        in_flight,
        assignment,
        env,
        outline,
        issues: Vec::new(),
        ready,
        checked_unix: nasaq_mimar::store::now_unix(),
    };
    s.issues = issues(&s);
    Ok(s)
}

/// Reconcile as intake's [`Snapshot`].
pub struct Reconciler {
    pub host: Arc<dyn Host>,
    pub pool: Option<Arc<dyn nasaq_assign::Environment>>,
}

impl Snapshot for Reconciler {
    fn snapshot<'a>(&'a self, root: &'a Path) -> BoxFuture<'a, Result<ProjectState, String>> {
        Box::pin(
            async move { reconcile(root, self.host.as_ref(), self.pool.as_deref()).await.map_err(|e| e.to_string()) },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_status_lines_become_the_state() {
        let g = parse_status(
            "## main...origin/main [ahead 1, behind 2]\n M src/a.rs\n?? notes.txt\nR  old.rs -> new.rs\nUU x.rs\nD  gone.rs\nA  added.rs\n",
        );
        assert_eq!(
            (g.branch.as_deref(), g.upstream.as_deref(), g.ahead, g.behind),
            (Some("main"), Some("origin/main"), 1, 2)
        );
        let st: Vec<(&str, &str)> = g.uncommitted.iter().map(|c| (c.path.as_str(), c.status.as_str())).collect();
        assert_eq!(
            st,
            [
                ("src/a.rs", "modified"),
                ("notes.txt", "untracked"),
                ("new.rs", "renamed"),
                ("x.rs", "conflicted"),
                ("gone.rs", "deleted"),
                ("added.rs", "added")
            ]
        );
        assert_eq!(parse_status("## No commits yet on main\n").branch.as_deref(), Some("main"));
        assert!(parse_status("## HEAD (no branch)\n").detached);
        assert_eq!(parse_status("## feat/x\n").upstream, None);
    }
}
