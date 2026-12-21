//! The hotfix fast lane (pipeline.md §9.2): a hotfix on a ready project may go through G1 and G2 by
//! policy. Whether a request may take it is decided here, at intake, by fixed rules and the
//! owner's `[fast_lane]` settings; the gates check their own part again when they open. A model
//! never decides it.

use std::path::Path;

use serde::Deserialize;

use crate::model::{ChangeType, Classification, Lane, PlanningMode, Risk, Submitter, SubmitterKind};
use crate::state::{ProjectKind, ProjectState};

/// `[fast_lane]` in `.nasaq/project.toml`.
#[derive(Debug, Clone, PartialEq)]
pub struct FastLaneSettings {
    pub enabled: bool,
    /// Most bricks a fast-lane revision may add or change.
    pub max_bricks: u32,
    /// Most added AI cost (USD) G2 approves on its own for a fast-lane request.
    pub max_usd: f64,
    /// Agent-submitted hotfixes may take the lane too.
    pub agents: bool,
}

impl Default for FastLaneSettings {
    fn default() -> Self {
        Self { enabled: true, max_bricks: 3, max_usd: 0.5, agents: false }
    }
}

impl FastLaneSettings {
    /// Reads them from the project at `root` (defaults when missing).
    pub fn load(root: &Path) -> Self {
        #[derive(Deserialize, Default)]
        struct Table {
            enabled: Option<bool>,
            max_bricks: Option<u32>,
            max_usd: Option<f64>,
            agents: Option<bool>,
        }
        #[derive(Deserialize, Default)]
        struct File {
            #[serde(default)]
            fast_lane: Table,
        }
        let f: File = std::fs::read_to_string(root.join(".nasaq").join("project.toml"))
            .ok()
            .and_then(|t| toml::from_str(&t).ok())
            .unwrap_or_default();
        let d = Self::default();
        Self {
            enabled: f.fast_lane.enabled.unwrap_or(d.enabled),
            max_bricks: f.fast_lane.max_bricks.unwrap_or(d.max_bricks),
            max_usd: f.fast_lane.max_usd.filter(|u| *u >= 0.0).unwrap_or(d.max_usd),
            agents: f.fast_lane.agents.unwrap_or(d.agents),
        }
    }
}

/// The lane for a classified request, with one line per check (all of them, so a person sees what
/// kept a request out).
pub fn decide(
    c: &Classification,
    state: Option<&ProjectState>,
    submitter: &Submitter,
    settings: &FastLaneSettings,
) -> (Lane, Vec<String>) {
    let mut why = Vec::new();
    let mut ok = true;
    let mut check = |pass: bool, yes: String, no: String| {
        ok &= pass;
        why.push(if pass { yes } else { no });
    };
    check(
        c.kind == ChangeType::Hotfix,
        "type hotfix".into(),
        format!("type {}: only hotfixes take the fast lane", c.kind.name()),
    );
    check(c.risk != Risk::High, format!("risk {}", c.risk.name()), "risk high".into());
    check(
        c.mode == PlanningMode::Lamha,
        "mode lamha".into(),
        format!("mode {}: the fast lane plans in lamha", c.mode.name()),
    );
    let (existing, ready) = match state {
        Some(s) => (s.project == ProjectKind::Existing, s.ready),
        None => (false, false),
    };
    check(existing, "an existing project".into(), "the project has no plan yet".into());
    let drift = state.and_then(|s| s.env.as_ref()).map(|e| e.drift.len()).unwrap_or(0);
    check(
        ready,
        "the project is ready".into(),
        if drift > 0 {
            format!("the environment has drifted ({drift} item(s))")
        } else {
            "the project isn't ready (no ready readiness report)".into()
        },
    );
    check(settings.enabled, "[fast_lane] enabled".into(), "[fast_lane] enabled = false".into());
    let agent = submitter.kind == SubmitterKind::Agent;
    check(
        !agent || settings.agents,
        if agent { "an agent, and [fast_lane] agents = true".into() } else { "submitted by a person".into() },
        "submitted by an agent ([fast_lane] agents = false)".into(),
    );
    (if ok { Lane::Fast } else { Lane::Normal }, why)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classify::{Context, classify};
    use crate::state::EnvState;

    fn ready() -> ProjectState {
        ProjectState {
            project: ProjectKind::Existing,
            ready: true,
            env: Some(EnvState { ready: true, ..EnvState::default() }),
            ..ProjectState::default()
        }
    }

    #[test]
    fn a_hotfix_on_a_ready_project_takes_the_fast_lane_and_everything_else_doesnt() {
        let s = FastLaneSettings::default();
        let me = Submitter::human("local");
        let hot = classify("Login crashes on empty password", PlanningMode::Auto, Context::default());
        let (lane, why) = decide(&hot, Some(&ready()), &me, &s);
        assert_eq!(lane, Lane::Fast, "{why:?}");
        assert_eq!(why.len(), 7);
        assert_eq!(decide(&hot, None, &me, &s).0, Lane::Normal, "no plan yet");
        let mut drifted = ready();
        drifted.ready = false;
        drifted.env.as_mut().unwrap().drift.push(crate::state::DriftItem {
            what: "runtime:node".into(),
            kind: "changed".into(),
            lock: "22.11".into(),
            now: "22.3".into(),
        });
        let (lane, why) = decide(&hot, Some(&drifted), &me, &s);
        assert_eq!(lane, Lane::Normal);
        assert!(why.iter().any(|w| w.contains("drifted")), "{why:?}");
        let feature = classify("Add spend caps per key", PlanningMode::Auto, Context::default());
        assert_eq!(decide(&feature, Some(&ready()), &me, &s).0, Lane::Normal);
        let risky = classify("Fix the production payment crash", PlanningMode::Auto, Context::default());
        assert_eq!(decide(&risky, Some(&ready()), &me, &s).0, Lane::Normal);
        let off = FastLaneSettings { enabled: false, ..s.clone() };
        assert_eq!(decide(&hot, Some(&ready()), &me, &off).0, Lane::Normal);
        let bot = Submitter { kind: SubmitterKind::Agent, id: "agent:ci".into(), on_behalf_of: None };
        assert_eq!(decide(&hot, Some(&ready()), &bot, &s).0, Lane::Normal);
        let agents = FastLaneSettings { agents: true, ..s };
        assert_eq!(decide(&hot, Some(&ready()), &bot, &agents).0, Lane::Fast);
    }

    #[test]
    fn settings_come_from_project_toml() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(FastLaneSettings::load(d.path()), FastLaneSettings::default());
        std::fs::create_dir_all(d.path().join(".nasaq")).unwrap();
        std::fs::write(
            d.path().join(".nasaq/project.toml"),
            "[fast_lane]\nenabled = false\nmax_bricks = 1\nmax_usd = 0.1\nagents = true\n",
        )
        .unwrap();
        let s = FastLaneSettings::load(d.path());
        assert_eq!((s.enabled, s.max_bricks, s.max_usd, s.agents), (false, 1, 0.1, true));
    }
}
