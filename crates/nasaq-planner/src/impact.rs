//! Impact analysis and the conflict check of a delta revision (pipeline.md §9.3), by code.
//!
//! Before the planner writes a delta revision, [`analyze`] works out which nodes, files and
//! contracts a request is about: plan nodes whose titles share its words, bricks whose touch sets
//! or context hold a file it names, the nodes intake's classification matched, and everything
//! under a matched story. After the planner answers, [`conflicts`] finds new or changed bricks whose
//! touch sets overlap a brick in flight with no dependency between them, and [`resolve`] applies
//! the owner's rule (`[delta] conflicts`: `depend` adds the dependency, `ask` leaves it to G1).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use nasaq_intake::Classification;
use nasaq_intake::classify::words;
use nasaq_mimar::validate::overlaps;
use nasaq_mimar::*;
use serde::{Deserialize, Serialize};

use crate::PlannerError;

/// Schema version of `impact.yaml`.
pub const IMPACT_SCHEMA: u32 = 1;

fn one() -> u32 {
    IMPACT_SCHEMA
}

/// A node the request touches, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hit {
    pub code: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    pub why: String,
}

/// A new or changed brick that overlaps a brick in flight.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Conflict {
    pub brick: String,
    pub in_flight: String,
    pub status: String,
    pub overlap: Vec<String>,
    /// `depend` or `ask`.
    pub resolution: String,
    /// The dependency was added to the revision.
    pub applied: bool,
}

/// `.nasaq/requests/REQ-NNNN/impact.yaml`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Impact {
    #[serde(default = "one")]
    pub impact: u32,
    pub request: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub base_rev: u32,
    #[serde(default)]
    pub rev: Option<u32>,
    pub terms: Vec<String>,
    pub pillars: Vec<Hit>,
    pub features: Vec<Hit>,
    pub stories: Vec<Hit>,
    pub bricks: Vec<Hit>,
    pub files: Vec<String>,
    pub contracts: Vec<String>,
    #[serde(default)]
    pub conflicts: Vec<Conflict>,
    pub created_unix: u64,
}

impl Impact {
    /// Conflicts still waiting for a person (`ask`).
    pub fn open_conflicts(&self) -> Vec<&Conflict> {
        self.conflicts.iter().filter(|c| !c.applied).collect()
    }

    /// A few lines for the planner's prompt: what the request is about. Data, not instructions.
    pub fn prompt_lines(&self) -> String {
        let mut s = String::new();
        let list = |hits: &[Hit]| hits.iter().map(|h| format!("{} {}", h.code, h.title)).collect::<Vec<_>>().join("; ");
        for (label, hits) in [
            ("pillars", &self.pillars),
            ("features", &self.features),
            ("stories", &self.stories),
            ("bricks", &self.bricks),
        ] {
            if !hits.is_empty() {
                s.push_str(&format!("- {label}: {}\n", list(hits)));
            }
        }
        if !self.files.is_empty() {
            s.push_str(&format!("- files: {}\n", self.files.join(", ")));
        }
        if !self.contracts.is_empty() {
            s.push_str(&format!("- contracts: {}\n", self.contracts.join(", ")));
        }
        s
    }
}

/// How a conflict with a brick in flight is resolved (`[delta] conflicts`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Resolution {
    /// Add the in-flight brick to the new brick's `depends_on`.
    #[default]
    Depend,
    /// Leave it to a person at G1.
    Ask,
}

impl Resolution {
    /// Reads `[delta] conflicts` from `.nasaq/project.toml` (default `depend`).
    pub fn load(root: &Path) -> Self {
        let text = std::fs::read_to_string(root.join(".nasaq").join("project.toml")).unwrap_or_default();
        let v: toml::Value = toml::from_str(&text).unwrap_or(toml::Value::Table(Default::default()));
        match v.get("delta").and_then(|d| d.get("conflicts")).and_then(|c| c.as_str()) {
            Some("ask") => Self::Ask,
            _ => Self::Depend,
        }
    }

    /// The rule's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Depend => "depend",
            Self::Ask => "ask",
        }
    }
}

/// Paths a request names: words with a `/` or a file extension, as given.
fn named_paths(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for w in text.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '(' | ')' | '`' | '"' | '\'')) {
        let w = w.trim_matches(|c: char| matches!(c, '.' | ':' | '!' | '?')).replace('\\', "/");
        let ext = w.rsplit_once('.').is_some_and(|(a, e)| {
            !a.is_empty()
                && (1..=5).contains(&e.len())
                && e.chars().all(|c| c.is_ascii_alphanumeric())
                && e.chars().any(|c| c.is_ascii_alphabetic())
        });
        if w.len() > 2 && (w.contains('/') || ext) && !w.starts_with("http") && !out.contains(&w) {
            out.push(w);
        }
    }
    out
}

/// What a request touches in the live plan. `files` are the project's files (for the paths the
/// request names); `class` is intake's classification, when there is one.
pub fn analyze(request: &str, text: &str, class: Option<&Classification>, live: &Plan, files: &[String]) -> Impact {
    let terms = words(text);
    let named: Vec<String> = named_paths(text)
        .into_iter()
        .filter(|p| files.iter().any(|f| f == p || f.ends_with(&format!("/{p}")) || overlaps(p, f)))
        .collect();
    let matched: BTreeMap<String, String> = class
        .map(|c| {
            c.matches.iter().map(|m| (m.code.clone(), format!("classification matched \"{}\"", m.title))).collect()
        })
        .unwrap_or_default();

    let walked = live.walk();
    let active: Vec<&Node> = walked.iter().map(|w| w.node).filter(|n| n.status != Status::Superseded).collect();
    let mut why: BTreeMap<String, String> = BTreeMap::new();
    for n in &active {
        if let Some(w) = matched.get(&n.id) {
            why.insert(n.id.clone(), w.clone());
            continue;
        }
        if n.node_type == NodeType::Brick {
            let ctx: Vec<&String> = n.context.iter().flat_map(|c| c.files.iter().chain(c.contracts.iter())).collect();
            if let Some(f) = named.iter().find(|f| n.touches.iter().chain(ctx.iter().copied()).any(|t| overlaps(t, f)))
            {
                why.insert(n.id.clone(), format!("touches {f}, named in the request"));
                continue;
            }
        }
        let title = words(&n.title);
        let common: Vec<&String> = title.intersection(&terms).collect();
        if !title.is_empty() && !common.is_empty() && common.len() * 2 >= title.len() {
            let w: Vec<&str> = common.iter().map(|s| s.as_str()).collect();
            why.insert(n.id.clone(), format!("title shares \"{}\"", w.join(" ")));
        }
    }
    // Everything under a matched story is affected; ancestors of affected bricks are too.
    let mut bricks: BTreeMap<String, String> = BTreeMap::new();
    for n in &active {
        if n.node_type != NodeType::Brick {
            continue;
        }
        if let Some(w) = why.get(&n.id) {
            bricks.insert(n.id.clone(), w.clone());
        } else if let Some(story) = Node::parent_code(&n.id)
            && why.contains_key(story)
        {
            bricks.insert(n.id.clone(), format!("under {story}"));
        }
    }
    let mut nodes: BTreeMap<String, String> = why.clone();
    for b in bricks.keys() {
        let mut code = b.as_str();
        while let Some(p) = Node::parent_code(code) {
            nodes.entry(p.to_string()).or_insert_with(|| format!("holds {b}"));
            code = p;
        }
    }
    let by_code: BTreeMap<&str, &Node> = active.iter().map(|n| (n.id.as_str(), *n)).collect();
    let hits = |t: NodeType, from: &BTreeMap<String, String>| -> Vec<Hit> {
        let mut v: Vec<Hit> = from
            .iter()
            .filter_map(|(code, w)| {
                let n = by_code.get(code.as_str())?;
                (n.node_type == t).then(|| Hit {
                    code: code.clone(),
                    title: n.title.clone(),
                    status: (t == NodeType::Brick).then(|| n.status.name().to_string()),
                    why: w.clone(),
                })
            })
            .collect();
        v.sort_by_key(|h| validate::code_key(&h.code));
        v.truncate(30);
        v
    };
    let brick_hits = hits(NodeType::Brick, &bricks);
    let mut files_out: BTreeSet<String> = named.iter().cloned().collect();
    let mut contracts = BTreeSet::new();
    for h in &brick_hits {
        if let Some(n) = by_code.get(h.code.as_str()) {
            files_out.extend(n.touches.iter().cloned());
            if let Some(c) = &n.context {
                contracts.extend(c.contracts.iter().cloned());
            }
        }
    }
    Impact {
        impact: IMPACT_SCHEMA,
        request: request.to_string(),
        kind: class.map(|c| c.kind.name().to_string()).unwrap_or_default(),
        base_rev: live.meta.rev,
        rev: None,
        terms: terms.into_iter().take(20).collect(),
        pillars: hits(NodeType::Pillar, &nodes),
        features: hits(NodeType::Feature, &nodes),
        stories: hits(NodeType::Story, &nodes),
        bricks: brick_hits,
        files: files_out.into_iter().take(50).collect(),
        contracts: contracts.into_iter().collect(),
        conflicts: Vec::new(),
        created_unix: store::now_unix(),
    }
}

/// Whether `from` depends on `to`, directly or through other bricks (or the other way round).
fn connected(plan: &Plan, a: &str, b: &str) -> bool {
    let deps: BTreeMap<&str, &Vec<String>> =
        plan.bricks().into_iter().map(|n| (n.id.as_str(), &n.depends_on)).collect();
    let reaches = |from: &str, to: &str| {
        let mut seen = BTreeSet::new();
        let mut stack = vec![from.to_string()];
        while let Some(x) = stack.pop() {
            if x == to {
                return true;
            }
            if !seen.insert(x.clone()) {
                continue;
            }
            if let Some(d) = deps.get(x.as_str()) {
                stack.extend(d.iter().cloned());
            }
        }
        false
    };
    reaches(a, b) || reaches(b, a)
}

/// New or changed bricks of `after` (against `before`) whose touch sets overlap a brick in flight
/// (dispatched, building, verifying, in review) with no dependency path between them.
pub fn conflicts(before: &Plan, after: &Plan, rule: Resolution) -> Vec<Conflict> {
    let d = diff(before, after);
    let touched: BTreeSet<&str> =
        d.added.iter().map(|a| a.code.as_str()).chain(d.changed.iter().map(|c| c.code.as_str())).collect();
    let in_flight: Vec<&Node> = before
        .bricks()
        .into_iter()
        .filter(|b| b.status.frozen() && b.status != Status::Done && b.status != Status::Superseded)
        .collect();
    let mut out = Vec::new();
    for b in after.bricks() {
        if !touched.contains(b.id.as_str()) || b.status.frozen() || b.status == Status::Superseded {
            continue;
        }
        for f in &in_flight {
            if f.id == b.id {
                continue;
            }
            let overlap: Vec<String> =
                b.touches.iter().filter(|t| f.touches.iter().any(|u| overlaps(t, u))).cloned().collect();
            if overlap.is_empty() || connected(after, &b.id, &f.id) {
                continue;
            }
            out.push(Conflict {
                brick: b.id.clone(),
                in_flight: f.id.clone(),
                status: f.status.name().to_string(),
                overlap,
                resolution: rule.name().to_string(),
                applied: false,
            });
        }
    }
    out
}

/// Applies `depend` conflicts to `plan`: the in-flight brick joins the new brick's `depends_on`.
pub fn resolve(plan: &mut Plan, conflicts: &mut [Conflict]) {
    for c in conflicts.iter_mut().filter(|c| c.resolution == "depend") {
        if let Some(n) = plan.find_mut(&c.brick) {
            if !n.depends_on.contains(&c.in_flight) {
                n.depends_on.push(c.in_flight.clone());
            }
            c.applied = true;
        }
    }
}

fn path(root: &Path, request: &str) -> std::path::PathBuf {
    nasaq_intake::Store::new(root).request_dir(request).join("impact.yaml")
}

/// Saves `impact.yaml` for its request.
pub fn save(root: &Path, i: &Impact) -> Result<(), PlannerError> {
    let body = serde_yaml::to_string(i).map_err(|e| PlannerError::Input(e.to_string()))?;
    let text = format!("# What this request touches in the plan (pipeline.md §9.3).\n{body}");
    nasaq_storage::write_atomic(&path(root, &i.request), text.as_bytes()).map_err(MimarError::from)?;
    Ok(())
}

/// The saved impact of `request`, if any.
pub fn load(root: &Path, request: &str) -> Result<Option<Impact>, PlannerError> {
    let p = path(root, request);
    if !p.is_file() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(&p).map_err(|e| PlannerError::Input(format!("{}: {e}", p.display())))?;
    serde_yaml::from_str(&text).map(Some).map_err(|e| PlannerError::Input(format!("{}: {e}", p.display())))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn brick(id: &str, title: &str, touches: &[&str], status: Status) -> Node {
        let mut n = Node::new(id, NodeType::Brick, title);
        n.touches = touches.iter().map(|s| s.to_string()).collect();
        n.status = status;
        n
    }

    fn plan() -> Plan {
        let mut p = Plan::empty(3, "REQ-0001", "lamha");
        let mut pillar = Node::new("1", NodeType::Pillar, "Accounts");
        let mut feature = Node::new("1.1", NodeType::Feature, "Sign-in");
        let mut story = Node::new("1.1.1", NodeType::Story, "Login with a password");
        story.children = vec![
            brick("1.1.1.1", "Login form", &["src/auth/login.rs"], Status::Done),
            brick("1.1.1.2", "Session cookie", &["src/auth/session.rs"], Status::Building),
        ];
        feature.children.push(story);
        pillar.children.push(feature);
        let mut billing = Node::new("2", NodeType::Pillar, "Billing");
        let mut caps = Node::new("2.1", NodeType::Feature, "Spend caps");
        let mut s = Node::new("2.1.1", NodeType::Story, "Cap per key");
        let mut b = brick("2.1.1.1", "Cap middleware", &["src/caps/**"], Status::Ready);
        b.context = Some(Context { contracts: vec!["openapi/caps.yaml".into()], ..Context::default() });
        s.children.push(b);
        caps.children.push(s);
        billing.children.push(caps);
        p.tree = vec![pillar, billing];
        p.meta.rev = 3;
        p
    }

    #[test]
    fn impact_finds_nodes_by_words_by_named_files_and_by_classification() {
        let files = vec!["src/auth/login.rs".to_string(), "src/caps/mod.rs".to_string()];
        let i = analyze("REQ-0004", "Login crashes on an empty password", None, &plan(), &files);
        let codes = |h: &[Hit]| h.iter().map(|x| x.code.clone()).collect::<Vec<_>>();
        assert_eq!(codes(&i.stories), ["1.1.1"]);
        assert_eq!(codes(&i.bricks), ["1.1.1.1", "1.1.1.2"], "everything under the story");
        assert_eq!(codes(&i.pillars), ["1"]);
        assert!(i.files.contains(&"src/auth/login.rs".to_string()));
        let i = analyze("REQ-0005", "The 429 in src/caps/mod.rs has no Retry-After", None, &plan(), &files);
        assert_eq!(codes(&i.bricks), ["2.1.1.1"]);
        assert_eq!(i.bricks[0].why, "touches src/caps/mod.rs, named in the request");
        assert_eq!(i.contracts, ["openapi/caps.yaml"]);
        assert!(i.prompt_lines().contains("- bricks: 2.1.1.1 Cap middleware"));
        let mut c = nasaq_intake::classify::classify(
            "Warn at 80%",
            nasaq_intake::PlanningMode::Auto,
            nasaq_intake::classify::Context::default(),
        );
        c.matches.push(nasaq_intake::model::NodeMatch {
            code: "2.1".into(),
            node_type: "feature".into(),
            title: "Spend caps".into(),
            score: 1.0,
        });
        let i = analyze("REQ-0006", "Warn at 80%", Some(&c), &plan(), &files);
        assert_eq!(codes(&i.features), ["2.1"]);
        assert!(i.features[0].why.contains("classification matched"));
    }

    #[test]
    fn a_new_brick_over_a_brick_in_flight_conflicts_and_depend_adds_the_dependency() {
        let before = plan();
        let mut after = before.clone();
        after.meta.rev = 4;
        let story = after.find_mut("1.1.1").unwrap();
        story.children.push(brick("1.1.1.3", "Rotate the session", &["src/auth/**"], Status::Draft));
        let mut c = conflicts(&before, &after, Resolution::Depend);
        assert_eq!(c.len(), 1, "{c:?}");
        assert_eq!((c[0].brick.as_str(), c[0].in_flight.as_str()), ("1.1.1.3", "1.1.1.2"));
        assert_eq!(c[0].overlap, ["src/auth/**"]);
        resolve(&mut after, &mut c);
        assert!(c[0].applied);
        assert_eq!(after.find("1.1.1.3").unwrap().depends_on, ["1.1.1.2"]);
        assert!(conflicts(&before, &after, Resolution::Depend).is_empty(), "the dependency settles it");
        // Done bricks never conflict; `ask` leaves it open.
        let mut after = before.clone();
        after.find_mut("1.1.1").unwrap().children.push(brick("1.1.1.3", "x", &["src/auth/session.rs"], Status::Draft));
        let mut c = conflicts(&before, &after, Resolution::Ask);
        resolve(&mut after, &mut c);
        assert_eq!((c.len(), c[0].applied), (1, false));
        assert!(after.find("1.1.1.3").unwrap().depends_on.is_empty());
    }

    #[test]
    fn named_paths_are_picked_from_the_text() {
        assert_eq!(named_paths("fix `src/a.rs`, and README.md. see https://x.y/z"), ["src/a.rs", "README.md"]);
        assert!(named_paths("version 1.2 is out").is_empty());
    }

    #[test]
    fn the_resolution_rule_comes_from_project_toml() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(Resolution::load(d.path()), Resolution::Depend);
        std::fs::create_dir_all(d.path().join(".nasaq")).unwrap();
        std::fs::write(d.path().join(".nasaq/project.toml"), "[delta]\nconflicts = \"ask\"\n").unwrap();
        assert_eq!(Resolution::load(d.path()), Resolution::Ask);
    }
}
