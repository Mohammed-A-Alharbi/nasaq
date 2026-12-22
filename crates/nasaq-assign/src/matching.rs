//! Hiraf, tools, MCP servers and connections per brick (pipeline.md §7.2, 4–5), matched from the
//! brick's kind, `hints.needs`, touch set and text against the catalog. An explicit need nothing
//! provides makes the brick unassignable with the Hiraf that would provide it; a connection that
//! isn't set up goes to the requirements instead.

use std::collections::BTreeSet;

use nasaq_mimar::{BrickKind, Node};
use serde_json::json;

use crate::inputs::Catalog;
use crate::model::{Action, ActionKind, Problem, Unassignable};

/// Hiraf that ship with NASAQ (`hiraf/` in the repository), with what they provide: suggestions
/// for a need nothing installed provides.
const STARTER: &[(&str, &[&str])] = &[
    ("documents", &["document.read", "document.write.pdf", "document.write.docx", "docx", "pdf"]),
    ("images", &["image.read", "image.create", "image"]),
    ("web", &["web.search", "web.search.site", "web.fetch", "web.page.create", "search"]),
    ("github", &["github", "gh"]),
    ("supabase", &["supabase", "postgres-migrations"]),
    ("cloudflare", &["cloudflare", "workers", "wrangler"]),
    ("fullstack-web", &["fullstack-web"]),
];

/// Model capabilities a brick may need.
const MODEL_NEEDS: [&str; 2] = ["vision", "embed"];

/// Runtimes a need may name, as `requirements.runtimes` keys.
const RUNTIMES: [&str; 7] = ["rust", "node", "python", "flutter", "dart", "go", "java"];

/// Services a need may name (`requirements.services`).
const SERVICES: [&str; 6] = ["postgres", "mysql", "redis", "docker", "sqlite", "mongodb"];

/// Image files: a brick whose context has one needs a model that can read images.
const IMAGES: [&str; 6] = [".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp"];

/// What a brick gets from the catalog.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Matched {
    /// `id@version`.
    pub hiraf: BTreeSet<String>,
    /// Hirfa ids, for requirements.
    pub hirfa_ids: BTreeSet<String>,
    /// Capability tools (`web_search`).
    pub tools: BTreeSet<String>,
    pub mcp: BTreeSet<String>,
    pub connections: BTreeSet<String>,
    /// Model capabilities (`vision`).
    pub needs: BTreeSet<String>,
    pub runtimes: BTreeSet<String>,
    pub services: BTreeSet<String>,
    pub reasons: Vec<String>,
    pub unassignable: Vec<Unassignable>,
}

fn words(text: &str) -> BTreeSet<String> {
    text.to_lowercase()
        .split(|c: char| !(c.is_alphanumeric() || c == '-' || c == '.'))
        .map(|w| w.trim_matches(['.', '-']).to_string())
        .filter(|w| w.len() > 1)
        .collect()
}

/// The ids the starter Hiraf would cover `need` with.
fn starter_for(need: &str) -> Option<&'static str> {
    STARTER.iter().find(|(id, covers)| *id == need || covers.contains(&need)).map(|(id, _)| *id)
}

fn human_action(code: &str) -> Action {
    Action {
        kind: ActionKind::MarkHuman,
        label: "Give this brick to a person".into(),
        hirfa: None,
        route: None,
        command: Some(format!("nasaq assign pin {code} human")),
        cmd: Some(json!({ "cmd": "pin_assign_model", "brick": code, "binding": "human" })),
    }
}

fn install_action(hirfa: &str) -> Action {
    Action {
        kind: ActionKind::InstallHirfa,
        label: format!("Install the {hirfa} Hirfa"),
        hirfa: Some(hirfa.to_string()),
        route: None,
        command: Some(format!("nasaq hirfa install {hirfa}")),
        cmd: None,
    }
}

impl Matched {
    fn use_hirfa(&mut self, cat: &Catalog, id: &str, why: String) {
        if let Some(h) = cat.hirfa(id) {
            if self.hirfa_ids.insert(h.id.clone()) {
                self.reasons.push(why);
            }
            self.hiraf.insert(h.label());
        }
    }

    fn use_connection(&mut self, cat: &Catalog, id: &str, why: String) {
        if self.connections.insert(id.to_string()) {
            self.reasons.push(why);
        }
        if let Some((h, c)) = cat.connection(id) {
            if c.mcp {
                self.mcp.insert(id.to_string());
            }
            let hid = h.id.clone();
            self.use_hirfa(cat, &hid, format!("connection {id}: Hirfa {hid}"));
        }
    }

    fn use_capability(&mut self, cat: &Catalog, id: &str, why: &str) -> bool {
        let Some((h, c)) = cat.capability(id) else { return false };
        let (hid, tool, conn) = (h.id.clone(), c.tool.clone(), c.required_connection().map(String::from));
        self.tools.insert(tool);
        self.use_hirfa(cat, &hid, format!("{why}: capability {id} from Hirfa {hid}"));
        if let Some(conn) = conn {
            self.use_connection(cat, &conn, format!("capability {id} runs through connection {conn}"));
        }
        true
    }
}

/// Matches `brick` against `cat`.
pub fn matched(brick: &Node, cat: &Catalog) -> Matched {
    let mut m = Matched::default();
    let code = brick.id.as_str();
    let hints = brick.hints.clone().unwrap_or_default();
    let ctx = brick.context.clone().unwrap_or_default();

    // 1. Explicit needs: requests to Al-Muwazzi (mimar.md §3.3).
    for raw in &hints.needs {
        let need = raw.trim().to_lowercase();
        let need = need.strip_prefix("hirfa:").unwrap_or(&need).to_string();
        if need.is_empty() {
            continue;
        }
        let why = format!("hints.needs {need}");
        if MODEL_NEEDS.contains(&need.as_str()) || need == "image.read" && cat.capability("image.read").is_none() {
            m.needs.insert(if need == "image.read" { "vision".into() } else { need.clone() });
            m.reasons.push(format!("{why}: a model that can do it"));
        } else if m.use_capability(cat, &need, &why) {
        } else if cat.hirfa(&need).is_some() {
            m.use_hirfa(cat, &need, format!("{why}: Hirfa {need}"));
        } else if let Some(h) = cat.skill(&need) {
            let hid = h.id.clone();
            m.use_hirfa(cat, &hid, format!("{why}: skill {need} from Hirfa {hid}"));
        } else if cat.connection(&need).is_some() {
            m.use_connection(cat, &need, format!("{why}: connection {need}"));
        } else if RUNTIMES.contains(&need.as_str()) {
            m.runtimes.insert(if need == "dart" { "flutter".into() } else { need.clone() });
        } else if SERVICES.contains(&need.as_str()) {
            m.services.insert(need.clone());
            m.reasons.push(format!("{why}: service for Stage 3"));
        } else if need == "image" && m.use_capability(cat, "image.create", &why) {
        } else if need.contains('.') && !need.contains(char::is_whitespace) || starter_for(&need).is_some() {
            // A capability id (one word, like `image.create`), or a Hirfa NASAQ ships: nothing
            // installed provides it. A sentence that ends in a full stop is a note, not an id.
            let mut actions: Vec<Action> = starter_for(&need).map(install_action).into_iter().collect();
            actions.push(human_action(code));
            m.unassignable.push(Unassignable {
                brick: code.to_string(),
                problem: Problem::Capability,
                reason: format!("No installed Hirfa provides `{need}`"),
                actions,
            });
        } else {
            m.reasons.push(format!("{why}: nothing to match; left to the agent's general tools"));
        }
    }

    // 2. The brick's own text and paths: Hiraf and connections it names.
    let mut text = format!("{} {} {}", brick.title, brick.deliverable, ctx.notes);
    for t in brick.touches.iter().chain(&ctx.files) {
        text.push(' ');
        text.push_str(&t.replace(['/', '\\', '*'], " "));
    }
    let w = words(&text);
    for h in &cat.hiraf {
        if w.contains(&h.id.to_lowercase()) && !m.hirfa_ids.contains(&h.id) {
            let id = h.id.clone();
            m.use_hirfa(cat, &id, format!("the brick names {id}: Hirfa {id}"));
        }
        for c in &h.connections {
            if w.contains(&c.id.to_lowercase()) && !m.connections.contains(&c.id) {
                let id = c.id.clone();
                m.use_connection(cat, &id, format!("the brick names {id}: connection {id}"));
            }
        }
    }

    // 3. Files it makes: document and image capabilities when installed.
    let ends = |exts: &[&str]| brick.touches.iter().any(|t| exts.iter().any(|e| t.to_lowercase().ends_with(e)));
    if ends(&[".pdf"]) {
        m.use_capability(cat, "document.write.pdf", "touches a PDF");
    }
    if ends(&[".docx"]) {
        m.use_capability(cat, "document.write.docx", "touches a Word file");
    }
    if ends(&IMAGES) && brick.kind == Some(BrickKind::Design) {
        m.use_capability(cat, "image.create", "makes an image");
    }

    // 4. Images to look at.
    if ctx.files.iter().any(|f| IMAGES.iter().any(|e| f.to_lowercase().ends_with(e))) && m.needs.insert("vision".into())
    {
        m.reasons.push("the context has images: a model that can read them".into());
    }
    m
}

/// The agent for a brick: its `suggested_role` when that is a known role, else by kind.
pub fn agent(brick: &Node) -> String {
    const ROLES: [&str; 6] = ["implementer", "tester", "writer", "designer", "researcher", "reviewer"];
    let suggested = brick.hints.as_ref().and_then(|h| h.suggested_role.as_deref()).map(str::to_lowercase);
    let role = match suggested {
        Some(r) if ROLES.contains(&r.as_str()) => r,
        _ => match brick.kind.unwrap_or(BrickKind::Code) {
            BrickKind::Test => "tester".into(),
            BrickKind::Doc => "writer".into(),
            BrickKind::Design => "designer".into(),
            BrickKind::Research | BrickKind::Spike => "researcher".into(),
            BrickKind::Review => "reviewer".into(),
            BrickKind::Code | BrickKind::Infra | BrickKind::Data => "implementer".into(),
        },
    };
    format!("hirfa:core-agents/{role}@1")
}

/// Whether a brick of `kind` changes files (and so gets its own worktree and the write tools).
pub fn writes(kind: BrickKind) -> bool {
    !matches!(kind, BrickKind::Research | BrickKind::Review)
}

/// The general tools for a brick, plus its capability tools, sorted.
pub fn tools(brick: &Node, m: &Matched) -> Vec<String> {
    let kind = brick.kind.unwrap_or(BrickKind::Code);
    let mut t: BTreeSet<String> =
        ["fs_read", "search_glob", "search_grep", "skill_read", "todo_write"].map(String::from).into();
    if writes(kind) {
        t.extend(["fs_write", "fs_edit"].map(String::from));
    }
    if matches!(kind, BrickKind::Code | BrickKind::Test | BrickKind::Infra | BrickKind::Data | BrickKind::Spike) {
        t.insert("shell_run".into());
    }
    if brick.context.as_ref().is_some_and(|c| !c.sources.is_empty()) {
        t.extend(["source_read", "source_search"].map(String::from));
    }
    if m.needs.contains("vision") {
        t.insert("image_view".into());
    }
    t.extend(m.tools.iter().cloned());
    t.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inputs::{CapabilityInfo, ConnectionInfo, HirfaInfo, MethodInfo};
    use crate::testkit::brick;
    use nasaq_mimar::Hints;

    fn catalog() -> Catalog {
        Catalog {
            hiraf: vec![
                HirfaInfo {
                    id: "web".into(),
                    version: "0.2.0".into(),
                    capabilities: vec![CapabilityInfo {
                        id: "web.search".into(),
                        tool: "web_search".into(),
                        methods: vec![MethodInfo { kind: "mcp".into(), connection: Some("tavily".into()) }],
                        ..Default::default()
                    }],
                    connections: vec![ConnectionInfo { id: "tavily".into(), mcp: true }],
                    ..Default::default()
                },
                HirfaInfo {
                    id: "supabase".into(),
                    version: "0.1.0".into(),
                    skills: vec!["supabase".into()],
                    ..Default::default()
                },
            ],
            connected: BTreeSet::new(),
        }
    }

    #[test]
    fn needs_match_capabilities_with_their_connection_and_mcp_server() {
        let mut b = brick("1.1.1.1", &["src/search.rs"]);
        b.hints =
            Some(Hints { needs: vec!["web.search".into(), "vision".into(), "postgres".into()], suggested_role: None });
        let m = matched(&b, &catalog());
        assert_eq!(m.hiraf, BTreeSet::from(["web@0.2.0".to_string()]));
        assert_eq!(m.tools, BTreeSet::from(["web_search".to_string()]));
        assert_eq!(m.connections, BTreeSet::from(["tavily".to_string()]));
        assert_eq!(m.mcp, BTreeSet::from(["tavily".to_string()]));
        assert_eq!(m.needs, BTreeSet::from(["vision".to_string()]));
        assert_eq!(m.services, BTreeSet::from(["postgres".to_string()]));
        assert!(m.unassignable.is_empty());
        let t = tools(&b, &m);
        assert!(
            t.contains(&"web_search".to_string())
                && t.contains(&"image_view".to_string())
                && t.contains(&"shell_run".to_string())
        );
    }

    #[test]
    fn a_need_nothing_provides_is_unassignable_with_the_hirfa_to_install() {
        let mut b = brick("1.1.1.2", &["docs/logo.png"]);
        b.hints = Some(Hints { needs: vec!["image.create".into(), "a steady hand".into()], suggested_role: None });
        let m = matched(&b, &catalog());
        assert_eq!(m.unassignable.len(), 1);
        let u = &m.unassignable[0];
        assert_eq!(u.problem, Problem::Capability);
        assert_eq!(u.actions[0].hirfa.as_deref(), Some("images"));
        assert_eq!(u.actions[1].kind, ActionKind::MarkHuman);
        assert!(m.reasons.iter().any(|r| r.contains("left to the agent")));
    }

    #[test]
    fn a_sentence_in_needs_is_a_note_not_a_capability() {
        // From benchmark b06: a planner wrote a rule into `hints.needs`, and its full stop made
        // it look like a capability id nothing provides, which held G2.
        let mut b = brick("1.1.1.4", &["docs/findings.md"]);
        b.hints = Some(Hints {
            needs: vec!["Spike B3 findings must be approved before implementation.".into()],
            suggested_role: None,
        });
        let m = matched(&b, &catalog());
        assert!(m.unassignable.is_empty(), "{:?}", m.unassignable);
        assert!(m.reasons.iter().any(|r| r.contains("left to the agent")));
    }

    #[test]
    fn the_brick_text_and_paths_name_hiraf() {
        let b = brick("1.1.1.3", &["supabase/migrations/0001_init.sql"]);
        let m = matched(&b, &catalog());
        assert!(m.hiraf.contains("supabase@0.1.0"), "{:?}", m.reasons);
        assert_eq!(agent(&b), "hirfa:core-agents/implementer@1");
        let mut t = b.clone();
        t.kind = Some(BrickKind::Test);
        assert_eq!(agent(&t), "hirfa:core-agents/tester@1");
    }
}
