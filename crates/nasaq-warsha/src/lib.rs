//! Al-Warsha, the workshop: finds the Hiraf (crafts: skills today; tools, MCP servers and more later)
//! available to a project and loads a skill's instructions when a task needs them (pipeline.md §10).
//!
//! A Hirfa is a folder with a `hirfa.toml` manifest and the things it provides:
//!
//! ```text
//! <hirfa-id>/hirfa.toml
//! <hirfa-id>/skills/<skill-name>/SKILL.md      # frontmatter `name`, `description`; Markdown body
//! <hirfa-id>/skills/<skill-name>/scripts/…
//! ```
//!
//! Hiraf are looked up, in this order (the first skill with a name wins):
//! 1. the project's `.nasaq/hiraf/`,
//! 2. folders in `NASAQ_HIRAF` (a path list, like `PATH`),
//! 3. the library: `<data dir>/nasaq/warsha/hiraf/` (`NASAQ_DATA` replaces `<data dir>/nasaq`),
//!    which `scripts/install` fills from the repository's `hiraf/` folder.
//!
//! Nothing is cached: every lookup reads the folders again, so an edited skill is used at once.

use std::path::{Path, PathBuf};

use serde::Deserialize;

pub mod capability;

pub use capability::{
    Capability, Choice, CloudPolicy, ConnectionDef, Cost, Effect, Facts, Field, McpDef, Method, MethodKind, Run, pick,
};

/// Where a Hirfa was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The project's own `.nasaq/hiraf/`.
    Project,
    /// A folder named in `NASAQ_HIRAF`.
    Env,
    /// The user's library (Al-Warsha).
    Library,
}

impl Source {
    /// A short name for lists.
    pub fn name(self) -> &'static str {
        match self {
            Source::Project => "project",
            Source::Env => "NASAQ_HIRAF",
            Source::Library => "library",
        }
    }
}

/// What a Hirfa says it needs; the agent checks and installs these with the user's approval.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Requires {
    #[serde(default)]
    pub runtimes: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub python_packages: Vec<String>,
    #[serde(default)]
    pub node_packages: Vec<String>,
    #[serde(default)]
    pub tools: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct Manifest {
    hirfa: Header,
    #[serde(default)]
    provides: Provides,
    #[serde(default)]
    requires: Requires,
    #[serde(default)]
    connections: Vec<ConnectionDef>,
}

#[derive(Debug, Deserialize)]
struct Header {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    description: String,
}

#[derive(Debug, Default, Deserialize)]
struct Provides {
    #[serde(default)]
    skills: Vec<String>,
    #[serde(default, rename = "capability")]
    capabilities: Vec<capability::CapabilitySpec>,
}

/// One installed Hirfa.
#[derive(Debug, Clone)]
pub struct Hirfa {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub dir: PathBuf,
    pub source: Source,
    pub requires: Requires,
}

/// One skill: instructions (plus scripts) for a kind of job, loaded only when needed.
#[derive(Debug, Clone)]
pub struct Skill {
    pub name: String,
    /// What it does and when to use it: all the agent sees until it loads the skill.
    pub description: String,
    /// The id of the Hirfa that provides it.
    pub hirfa: String,
    pub dir: PathBuf,
    pub source: Source,
}

/// Why a Hirfa or skill was skipped.
#[derive(Debug, thiserror::Error)]
pub enum WarshaError {
    #[error("{path}: {message}")]
    Bad { path: PathBuf, message: String },
    #[error("no skill named `{0}`")]
    NoSkill(String),
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: std::io::Error },
}

/// The Hiraf and skills available to a project.
#[derive(Debug, Default)]
pub struct Catalog {
    pub hiraf: Vec<Hirfa>,
    pub skills: Vec<Skill>,
    /// Capabilities, first Hirfa wins on an id clash (pipeline.md §10.9).
    pub capabilities: Vec<Capability>,
    /// Connections the Hiraf's methods use.
    pub connections: Vec<ConnectionDef>,
    /// Hiraf or skills that couldn't be read, for `nasaq skills` and `doctor`.
    pub problems: Vec<WarshaError>,
}

/// The library folder, `<data dir>/nasaq/warsha/hiraf`.
pub fn library_dir() -> Option<PathBuf> {
    Some(nasaq_platform::paths::data_dir().ok()?.join("warsha").join("hiraf"))
}

/// The folders searched for `project_root`, in order.
pub fn roots(project_root: &Path) -> Vec<(PathBuf, Source)> {
    let mut out = vec![(project_root.join(".nasaq").join("hiraf"), Source::Project)];
    if let Some(list) = std::env::var_os("NASAQ_HIRAF") {
        out.extend(std::env::split_paths(&list).filter(|p| !p.as_os_str().is_empty()).map(|p| (p, Source::Env)));
    }
    if let Some(lib) = library_dir() {
        out.push((lib, Source::Library));
    }
    out
}

/// Split `---` frontmatter from a SKILL.md: (`name`, `description`, body).
fn frontmatter(text: &str) -> Option<(String, String, &str)> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let rest = text.strip_prefix("---")?.trim_start_matches(['\r', '\n']);
    let end = rest.find("\n---")?;
    let (head, body) = (&rest[..end], &rest[end + 4..]);
    let body = body.trim_start_matches(['-']).trim_start_matches(['\r', '\n']);
    let mut name = String::new();
    let mut description = String::new();
    for line in head.lines() {
        if let Some((k, v)) = line.split_once(':') {
            let v = v.trim().trim_matches('"').trim_matches('\'').to_string();
            match k.trim() {
                "name" => name = v,
                "description" => description = v,
                _ => {}
            }
        }
    }
    (!name.is_empty() && !description.is_empty()).then_some((name, description, body))
}

fn valid_name(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

impl Catalog {
    /// Everything available to the project at `project_root`.
    pub fn discover(project_root: &Path) -> Self {
        Self::from_roots(&roots(project_root))
    }

    /// Everything in the given folders, earlier folders winning on name clashes.
    pub fn from_roots(roots: &[(PathBuf, Source)]) -> Self {
        let mut cat = Catalog::default();
        for (root, source) in roots {
            let Ok(rd) = std::fs::read_dir(root) else { continue };
            let mut dirs: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.is_dir()).collect();
            dirs.sort();
            for dir in dirs {
                if dir.join("hirfa.toml").is_file() {
                    cat.add_hirfa(&dir, *source);
                }
            }
        }
        cat
    }

    fn add_hirfa(&mut self, dir: &Path, source: Source) {
        let path = dir.join("hirfa.toml");
        let manifest: Manifest = match std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|t| toml::from_str(&t).map_err(|e| e.to_string()))
        {
            Ok(m) => m,
            Err(message) => return self.problems.push(WarshaError::Bad { path, message }),
        };
        if !valid_name(&manifest.hirfa.id) {
            return self.problems.push(WarshaError::Bad {
                path,
                message: format!("id `{}` must be lowercase letters, digits and '-'", manifest.hirfa.id),
            });
        }
        if self.hiraf.iter().any(|h| h.id == manifest.hirfa.id) {
            return; // An earlier folder already provides this Hirfa.
        }
        for rel in &manifest.provides.skills {
            let skill_dir = dir.join(rel);
            let md = skill_dir.join("SKILL.md");
            let parsed = std::fs::read_to_string(&md).ok().and_then(|t| frontmatter(&t).map(|(n, d, _)| (n, d)));
            match parsed {
                Some((name, description)) if valid_name(&name) => {
                    if !self.skills.iter().any(|s| s.name == name) {
                        self.skills.push(Skill {
                            name,
                            description,
                            hirfa: manifest.hirfa.id.clone(),
                            dir: skill_dir,
                            source,
                        });
                    }
                }
                _ => self.problems.push(WarshaError::Bad {
                    path: md,
                    message: "needs frontmatter with `name` (lowercase, digits, '-') and `description`".into(),
                }),
            }
        }
        for spec in manifest.provides.capabilities {
            if self.capabilities.iter().any(|c| c.id == spec.id) {
                continue;
            }
            match capability::build(spec, &manifest.hirfa.id, dir) {
                Ok(c) => self.capabilities.push(c),
                Err(message) => self.problems.push(WarshaError::Bad { path: path.clone(), message }),
            }
        }
        for mut c in manifest.connections {
            if !self.connections.iter().any(|o| o.id == c.id) {
                c.hirfa = manifest.hirfa.id.clone();
                self.connections.push(c);
            }
        }
        let h = manifest.hirfa;
        self.hiraf.push(Hirfa {
            name: if h.name.is_empty() { h.id.clone() } else { h.name },
            id: h.id,
            version: h.version,
            description: h.description,
            dir: dir.to_path_buf(),
            source,
            requires: manifest.requires,
        });
    }

    /// The capability with this id, or whose tool name is this (`image_create`).
    pub fn capability(&self, id_or_tool: &str) -> Option<&Capability> {
        self.capabilities.iter().find(|c| c.id == id_or_tool || c.tool_name() == id_or_tool)
    }

    /// The connection definition with this id.
    pub fn connection(&self, id: &str) -> Option<&ConnectionDef> {
        self.connections.iter().find(|c| c.id == id)
    }

    /// The skill called `name`.
    pub fn skill(&self, name: &str) -> Option<&Skill> {
        self.skills.iter().find(|s| s.name == name)
    }

    /// The Hirfa with id `id`.
    pub fn hirfa(&self, id: &str) -> Option<&Hirfa> {
        self.hiraf.iter().find(|h| h.id == id)
    }

    /// A skill's full instructions for the agent: where it lives, what it needs, its files, and its
    /// body with `{skill_dir}` replaced by the skill's folder.
    pub fn load(&self, name: &str) -> Result<String, WarshaError> {
        let skill = self.skill(name).ok_or_else(|| WarshaError::NoSkill(name.into()))?;
        let md = skill.dir.join("SKILL.md");
        let text = std::fs::read_to_string(&md).map_err(|source| WarshaError::Io { path: md.clone(), source })?;
        let (_, _, body) = frontmatter(&text)
            .ok_or_else(|| WarshaError::Bad { path: md.clone(), message: "frontmatter missing".into() })?;
        let dir = skill.dir.to_string_lossy().replace('\\', "/");
        let mut out = format!("# Skill: {}\n", skill.name);
        if let Some(h) = self.hirfa(&skill.hirfa) {
            out.push_str(&format!("From Hirfa `{}` {} ({}).\n", h.id, h.version, skill.source.name()));
            let r = &h.requires;
            let mut needs: Vec<String> = r.runtimes.iter().map(|(k, v)| format!("{k} {v}")).collect();
            if !r.python_packages.is_empty() {
                needs.push(format!("Python packages: {}", r.python_packages.join(", ")));
            }
            if !r.node_packages.is_empty() {
                needs.push(format!("Node packages: {}", r.node_packages.join(", ")));
            }
            if !r.tools.is_empty() {
                needs.push(format!("tools on PATH: {}", r.tools.join(", ")));
            }
            if !needs.is_empty() {
                out.push_str(&format!(
                    "Needs: {}. Check before use; installing anything goes through the user's approval.\n",
                    needs.join("; ")
                ));
            }
        }
        out.push_str(&format!("Folder: {dir}\n"));
        let files = list_files(&skill.dir);
        if !files.is_empty() {
            out.push_str(&format!("Files: {}\n", files.join(", ")));
        }
        out.push_str("\n---\n\n");
        out.push_str(&body.replace("{skill_dir}", &dir));
        Ok(out)
    }
}

/// Files under `dir` other than SKILL.md, relative, `/`-separated, at most 50.
fn list_files(dir: &Path) -> Vec<String> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        let mut entries: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
        entries.sort();
        for p in entries {
            if out.len() >= 50 {
                return;
            }
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if name.starts_with('.') || name == "__pycache__" {
                continue;
            }
            if p.is_dir() {
                walk(base, &p, out);
            } else if let Ok(rel) = p.strip_prefix(base) {
                let rel = rel.to_string_lossy().replace('\\', "/");
                if rel != "SKILL.md" {
                    out.push(rel);
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hirfa(root: &Path, id: &str, skills: &[(&str, &str)]) {
        let dir = root.join(id);
        let list: Vec<String> = skills.iter().map(|(n, _)| format!("\"skills/{n}\"")).collect();
        std::fs::create_dir_all(&dir).expect("dir");
        std::fs::write(
            dir.join("hirfa.toml"),
            format!(
                "[hirfa]\nid = \"{id}\"\nversion = \"0.1.0\"\n[provides]\nskills = [{}]\n[requires]\nruntimes = {{ python = \">=3.10\" }}\npython_packages = [\"pypdf\"]\n",
                list.join(", ")
            ),
        )
        .expect("manifest");
        for (name, body) in skills {
            let sd = dir.join("skills").join(name);
            std::fs::create_dir_all(sd.join("scripts")).expect("skill dir");
            std::fs::write(sd.join("SKILL.md"), format!("---\nname: {name}\ndescription: Does {name}.\n---\n{body}"))
                .expect("skill");
            std::fs::write(sd.join("scripts").join("run.py"), "print(1)").expect("script");
        }
    }

    #[test]
    fn finds_skills_and_earlier_roots_win() {
        let a = tempfile::tempdir().expect("a");
        let b = tempfile::tempdir().expect("b");
        hirfa(a.path(), "docs", &[("read-pdf", "project version")]);
        hirfa(b.path(), "docs", &[("read-pdf", "library version")]);
        hirfa(b.path(), "git", &[("github", "use gh")]);
        let cat = Catalog::from_roots(&[
            (a.path().to_path_buf(), Source::Project),
            (PathBuf::from("/no/such/folder"), Source::Env),
            (b.path().to_path_buf(), Source::Library),
        ]);
        let names: Vec<&str> = cat.skills.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["read-pdf", "github"]);
        assert_eq!(cat.skill("read-pdf").expect("skill").source, Source::Project);
        assert!(cat.problems.is_empty(), "{:?}", cat.problems);
    }

    #[test]
    fn load_fills_in_the_folder_and_lists_needs_and_files() {
        let a = tempfile::tempdir().expect("a");
        hirfa(a.path(), "docs", &[("read-pdf", "Run python \"{skill_dir}/scripts/run.py\" file.pdf")]);
        let cat = Catalog::from_roots(&[(a.path().to_path_buf(), Source::Library)]);
        let text = cat.load("read-pdf").expect("load");
        let dir = a.path().join("docs").join("skills").join("read-pdf").to_string_lossy().replace('\\', "/");
        assert!(text.contains(&format!("python \"{dir}/scripts/run.py\"")), "{text}");
        assert!(text.contains("python >=3.10") && text.contains("Python packages: pypdf"), "{text}");
        assert!(text.contains("Files: scripts/run.py"), "{text}");
        assert!(!text.contains("description:"), "frontmatter isn't repeated");
        assert!(matches!(cat.load("nope"), Err(WarshaError::NoSkill(_))));
    }

    #[test]
    fn bad_manifests_and_skills_are_reported_not_fatal() {
        let a = tempfile::tempdir().expect("a");
        std::fs::create_dir_all(a.path().join("broken")).expect("dir");
        std::fs::write(a.path().join("broken").join("hirfa.toml"), "not = [toml").expect("write");
        std::fs::create_dir_all(a.path().join("Bad_Id")).expect("dir");
        std::fs::write(a.path().join("Bad_Id").join("hirfa.toml"), "[hirfa]\nid = \"Bad_Id\"\n").expect("write");
        hirfa(a.path(), "ok", &[("fine", "x")]);
        std::fs::write(a.path().join("ok").join("skills").join("fine").join("SKILL.md"), "no frontmatter").expect("w");
        let cat = Catalog::from_roots(&[(a.path().to_path_buf(), Source::Library)]);
        assert!(cat.skills.is_empty());
        assert_eq!(cat.problems.len(), 3, "{:?}", cat.problems);
    }

    #[test]
    fn frontmatter_parsing() {
        let (n, d, body) =
            frontmatter("\u{feff}---\r\nname: a-b\r\ndescription: \"Says hi.\"\r\n---\r\nBody\n").expect("fm");
        assert_eq!((n.as_str(), d.as_str(), body.trim()), ("a-b", "Says hi.", "Body"));
        assert!(frontmatter("no").is_none());
        assert!(frontmatter("---\nname: x\n---\n").is_none(), "description required");
    }
}
