//! The coordinator's settings in `.nasaq/project.toml`:
//!
//! ```toml
//! [review]
//! minutes_per_day = 90   # review capacity (execution.md §14): bricks waiting for review fit in it
//!
//! [run]
//! max_parallel = 2       # builders at once (default: MIMAR+ budget.max_parallel_agents)
//! single_agent = "auto"  # XS–S requests run as one builder (execution.md §8): auto, on or off
//! ```

use std::path::Path;

/// Review minutes a day by default (execution.md §14, owner decision A22).
pub const MINUTES_PER_DAY: u32 = 90;

/// Plans up to this many bricks (XS–S) run without a coordinator model (execution.md §3.1).
pub const SMALL_PLAN: usize = 10;

/// The most builders at once.
pub const MAX_PARALLEL: u32 = 16;

/// When a run's bricks are built by one builder in one attempt (execution.md §8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SingleAgent {
    /// For a request intake sized XS or S (up to [`crate::single::UNIT_MAX`] bricks).
    #[default]
    Auto,
    /// For every run of up to [`crate::single::UNIT_MAX`] bricks.
    On,
    /// Never: each brick is built and verified on its own.
    Off,
}

/// The `[review]` and `[run]` settings the coordinator reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub minutes_per_day: u32,
    pub max_parallel: Option<u32>,
    pub single_agent: SingleAgent,
}

impl Default for Settings {
    fn default() -> Self {
        Self { minutes_per_day: MINUTES_PER_DAY, max_parallel: None, single_agent: SingleAgent::Auto }
    }
}

/// The settings of the project at `root`.
pub fn load(root: &Path) -> Settings {
    let mut s = Settings::default();
    let table: toml::Table = std::fs::read_to_string(root.join(".nasaq").join("project.toml"))
        .ok()
        .and_then(|t| toml::from_str(&t).ok())
        .unwrap_or_default();
    let int = |sec: &str, key: &str| table.get(sec).and_then(|t| t.get(key)).and_then(|v| v.as_integer());
    if let Some(v) = int("review", "minutes_per_day") {
        s.minutes_per_day = v.clamp(0, 24 * 60) as u32;
    }
    s.max_parallel = int("run", "max_parallel").map(|v| v.clamp(1, i64::from(MAX_PARALLEL)) as u32);
    s.single_agent = match table.get("run").and_then(|t| t.get("single_agent")) {
        Some(toml::Value::Boolean(true)) => SingleAgent::On,
        Some(toml::Value::Boolean(false)) => SingleAgent::Off,
        Some(toml::Value::String(v)) if v == "on" => SingleAgent::On,
        Some(toml::Value::String(v)) if v == "off" => SingleAgent::Off,
        _ => SingleAgent::Auto,
    };
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_project_settings() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load(dir.path()), Settings::default());
        std::fs::create_dir_all(dir.path().join(".nasaq")).unwrap();
        std::fs::write(
            dir.path().join(".nasaq/project.toml"),
            "[review]\nminutes_per_day = 30\n[run]\nmax_parallel = 40\nsingle_agent = \"off\"\n",
        )
        .unwrap();
        let s = load(dir.path());
        assert_eq!((s.minutes_per_day, s.max_parallel, s.single_agent), (30, Some(MAX_PARALLEL), SingleAgent::Off));
    }
}
