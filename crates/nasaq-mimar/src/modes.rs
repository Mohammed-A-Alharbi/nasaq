//! Planning modes as data profiles (pipeline.md §6.2): the built-in `modes.toml`, with a project's
//! `.nasaq/planning-modes.toml` on top, key by key. A fifth mode is a new table, not new code.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::MimarError;

/// Schema version of a modes file.
pub const MODES_SCHEMA: u32 = 1;

const BUILTIN: &str = include_str!("../modes.toml");

/// Where a project overrides or adds modes.
pub const PROJECT_FILE: &str = ".nasaq/planning-modes.toml";

/// A mode's name in English and Arabic.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Display {
    pub en: String,
    pub ar: String,
}

/// An inclusive range.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Range {
    pub min: u32,
    pub max: u32,
}

impl Range {
    /// Whether `n` is inside.
    pub fn contains(&self, n: u32) -> bool {
        n >= self.min && n <= self.max
    }
}

/// How deep the decomposition goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Depth {
    /// Everything down to bricks.
    Brick,
    /// Bricks for the first cycles only (rolling wave).
    Rolling,
}

/// The rolling-wave rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RollingWave {
    /// Cycles that get bricks; later work stays at feature or story level.
    pub brick_cycles: u32,
}

/// One planning mode.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mode {
    /// Filled in from the table name.
    #[serde(default)]
    pub id: String,
    pub display: Display,
    /// Task sizes this mode is for (`XS`…`XL`).
    #[serde(default)]
    pub sizes: Vec<String>,
    /// The typical structure, in words, for the planner's prompt.
    #[serde(default)]
    pub guide: String,
    pub questions: u32,
    pub critic: bool,
    pub depth: Depth,
    #[serde(default)]
    pub rolling_wave: Option<RollingWave>,
    pub pillars: Range,
    pub bricks: Range,
    pub route: String,
    #[serde(default)]
    pub critic_route: Option<String>,
    pub max_tokens: u32,
    pub source_chars: usize,
    pub fix_rounds: u32,
    /// `builtin` or `project`.
    #[serde(default)]
    pub source: String,
}

#[derive(Deserialize)]
struct File {
    schema_version: u32,
    #[serde(default)]
    modes: BTreeMap<String, toml::Value>,
}

fn parse_file(name: &str, text: &str) -> Result<File, MimarError> {
    let f: File = toml::from_str(text).map_err(|e| MimarError::Modes(format!("{name}: {e}")))?;
    if f.schema_version != MODES_SCHEMA {
        return Err(MimarError::Modes(format!("{name}: schema_version {} isn't supported", f.schema_version)));
    }
    Ok(f)
}

/// `over`'s keys win over `base`'s, table by table.
fn merge(base: &mut toml::Value, over: toml::Value) {
    match (base, over) {
        (toml::Value::Table(b), toml::Value::Table(o)) => {
            for (k, v) in o {
                match b.get_mut(&k) {
                    Some(existing) => merge(existing, v),
                    None => {
                        b.insert(k, v);
                    }
                }
            }
        }
        (b, o) => *b = o,
    }
}

/// The modes in force: the built-in ones with `project_text` (a `planning-modes.toml`) on top.
pub fn load_with(project_text: Option<&str>) -> Result<Vec<Mode>, MimarError> {
    let mut tables = parse_file("modes.toml", BUILTIN)?.modes;
    let mut from_project = Vec::new();
    if let Some(text) = project_text {
        for (id, v) in parse_file(PROJECT_FILE, text)?.modes {
            from_project.push(id.clone());
            match tables.get_mut(&id) {
                Some(base) => merge(base, v),
                None => {
                    tables.insert(id, v);
                }
            }
        }
    }
    let order = ["lamha", "mujaz", "mufassal", "shamil"];
    let mut out = Vec::new();
    for (id, v) in tables {
        let mut m: Mode = v.try_into().map_err(|e| MimarError::Modes(format!("mode `{id}`: {e}")))?;
        if m.depth == Depth::Rolling && m.rolling_wave.is_none() {
            return Err(MimarError::Modes(format!("mode `{id}`: depth = \"rolling\" needs rolling_wave.brick_cycles")));
        }
        m.source = if from_project.contains(&id) { "project".into() } else { "builtin".into() };
        m.id = id;
        out.push(m);
    }
    out.sort_by_key(|m| (order.iter().position(|o| *o == m.id).unwrap_or(order.len()), m.id.clone()));
    Ok(out)
}

/// The modes in force in the project at `root`.
pub fn load(root: &Path) -> Result<Vec<Mode>, MimarError> {
    match std::fs::read_to_string(root.join(PROJECT_FILE)) {
        Ok(text) => load_with(Some(&text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => load_with(None),
        Err(e) => Err(MimarError::Io { path: root.join(PROJECT_FILE), source: e }),
    }
}

/// Mode `id` among `modes`.
pub fn find<'a>(modes: &'a [Mode], id: &str) -> Option<&'a Mode> {
    modes.iter().find(|m| m.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_four_modes_ship_in_order_with_the_spec_limits() {
        let modes = load_with(None).unwrap();
        let ids: Vec<_> = modes.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["lamha", "mujaz", "mufassal", "shamil"]);
        let lamha = find(&modes, "lamha").unwrap();
        assert_eq!((lamha.questions, lamha.critic), (0, false));
        assert_eq!(find(&modes, "mujaz").unwrap().questions, 2);
        assert!(find(&modes, "mufassal").unwrap().critic);
        let shamil = find(&modes, "shamil").unwrap();
        assert_eq!(shamil.depth, Depth::Rolling);
        assert_eq!(shamil.rolling_wave.unwrap().brick_cycles, 2);
        assert!(modes.iter().all(|m| m.source == "builtin"));
    }

    #[test]
    fn a_project_changes_one_key_and_adds_a_mode() {
        let text = r#"
schema_version = 1
[modes.lamha]
max_tokens = 3000
[modes.tiny]
display = { en = "Tiny", ar = "صغير" }
questions = 0
critic = false
depth = "brick"
pillars = { min = 1, max = 1 }
bricks = { min = 1, max = 1 }
route = "fast"
max_tokens = 2000
source_chars = 1000
fix_rounds = 0
"#;
        let modes = load_with(Some(text)).unwrap();
        let lamha = find(&modes, "lamha").unwrap();
        assert_eq!(lamha.max_tokens, 3000);
        assert_eq!(lamha.route, "fast", "other keys stay");
        assert_eq!(lamha.source, "project");
        assert_eq!(modes.last().unwrap().id, "tiny");
        assert!(load_with(Some("schema_version = 2")).is_err());
        let broken = "schema_version = 1\n[modes.lamha]\ndepth = \"rolling\"\n";
        assert!(load_with(Some(broken)).unwrap_err().to_string().contains("brick_cycles"));
    }
}
