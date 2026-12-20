//! Saved conversations, so a session can be continued later (`--continue`, `--resume`, `/resume`).
//!
//! One JSON file per conversation, grouped by project folder:
//! `<data dir>/nasaq/sessions/<folder>-<hash>/<id>.json` (`NASAQ_DATA` overrides the data dir).
//! Files are written atomically after every request. They hold the conversation only: keys never
//! reach them, because keys never enter the conversation.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use nasaq_domain::{Message, Part, Role, Usage};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const SCHEMA_VERSION: u32 = 1;

/// One saved conversation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Transcript {
    pub schema_version: u32,
    pub id: String,
    /// The folder the conversation ran in.
    pub cwd: String,
    /// The first request, shortened: what the conversation is about.
    pub title: String,
    pub created_unix: u64,
    pub updated_unix: u64,
    pub provider: String,
    pub model: String,
    #[serde(default)]
    pub usage: Usage,
    pub messages: Vec<Message>,
}

/// A saved conversation without its messages, for lists.
#[derive(Debug, Clone)]
pub struct Summary {
    pub id: String,
    pub title: String,
    pub updated_unix: u64,
    /// Requests the user made (tool results not counted).
    pub requests: usize,
}

pub fn now_unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// A new conversation id: sortable by time, unique enough for one user.
pub fn new_id() -> String {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let mut h = Sha256::new();
    h.update(nanos.to_le_bytes());
    h.update(std::process::id().to_le_bytes());
    let tail: String = h.finalize().iter().take(2).map(|b| format!("{b:02x}")).collect();
    format!("{:x}-{tail}", nanos / 1_000_000)
}

/// The folder where conversations for `cwd` are kept.
pub fn folder_for(cwd: &Path) -> Result<PathBuf> {
    let base = match std::env::var_os("NASAQ_DATA") {
        Some(d) => PathBuf::from(d),
        None => dirs::data_local_dir().context("no user data directory")?.join("nasaq"),
    };
    let text = cwd.to_string_lossy();
    let hash: String = Sha256::digest(text.as_bytes()).iter().take(4).map(|b| format!("{b:02x}")).collect();
    let name: String = cwd
        .file_name()
        .map(|n| n.to_string_lossy().chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { '_' }).collect())
        .unwrap_or_else(|| "root".into());
    Ok(base.join("sessions").join(format!("{name}-{hash}")))
}

/// The first line of the first request, at most `max` characters.
pub fn title_of(messages: &[Message], max: usize) -> String {
    let first = messages
        .iter()
        .find(|m| m.role == Role::User && m.parts.iter().any(|p| matches!(p, Part::Text { .. })))
        .map(|m| m.text())
        .unwrap_or_default();
    let line = first.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    let mut out: String = line.chars().take(max).collect();
    if line.chars().count() > max {
        out.push('…');
    }
    out
}

fn requests(messages: &[Message]) -> usize {
    messages.iter().filter(|m| m.role == Role::User && m.parts.iter().any(|p| matches!(p, Part::Text { .. }))).count()
}

impl Transcript {
    /// A new, empty conversation for `cwd`.
    pub fn new(cwd: &Path, provider: &str, model: &str) -> Self {
        let now = now_unix();
        Self {
            schema_version: SCHEMA_VERSION,
            id: new_id(),
            cwd: cwd.to_string_lossy().into_owned(),
            title: String::new(),
            created_unix: now,
            updated_unix: now,
            provider: provider.into(),
            model: model.into(),
            usage: Usage::default(),
            messages: Vec::new(),
        }
    }

    /// Save into `dir`, atomically. A conversation with no messages isn't saved.
    pub fn save_in(&mut self, dir: &Path) -> Result<()> {
        if self.messages.is_empty() {
            return Ok(());
        }
        self.title = title_of(&self.messages, 80);
        self.updated_unix = now_unix();
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        let path = dir.join(format!("{}.json", self.id));
        let tmp = dir.join(format!("{}.json.tmp", self.id));
        std::fs::write(&tmp, serde_json::to_vec(self)?).with_context(|| format!("writing {}", tmp.display()))?;
        std::fs::rename(&tmp, &path).with_context(|| format!("saving {}", path.display()))?;
        Ok(())
    }

    /// Save into the folder for its own `cwd`.
    pub fn save(&mut self) -> Result<()> {
        let dir = folder_for(Path::new(&self.cwd))?;
        self.save_in(&dir)
    }
}

/// Load one conversation by id (or a unique id prefix) from `dir`.
pub fn load_in(dir: &Path, id: &str) -> Result<Transcript> {
    let id = id.trim();
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        bail!("`{id}` isn't a conversation id");
    }
    let exact = dir.join(format!("{id}.json"));
    let path = if exact.is_file() {
        exact
    } else {
        let matches: Vec<PathBuf> = std::fs::read_dir(dir)
            .map(|rd| {
                rd.filter_map(|e| e.ok().map(|e| e.path()))
                    .filter(|p| {
                        p.extension().is_some_and(|x| x == "json")
                            && p.file_stem().is_some_and(|s| s.to_string_lossy().starts_with(id))
                    })
                    .collect()
            })
            .unwrap_or_default();
        match matches.as_slice() {
            [one] => one.clone(),
            [] => bail!("no saved conversation `{id}` in this folder (`nasaq sessions` lists them)"),
            _ => bail!("`{id}` matches several conversations; give more of the id"),
        }
    };
    let text = std::fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    let t: Transcript = serde_json::from_str(&text).with_context(|| format!("reading {}", path.display()))?;
    if t.schema_version != SCHEMA_VERSION {
        bail!("{} was saved by another NASAQ version (schema {})", path.display(), t.schema_version);
    }
    Ok(t)
}

/// Saved conversations in `dir`, newest first. Unreadable files are skipped.
pub fn list_in(dir: &Path) -> Vec<Summary> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<Summary> = rd
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter_map(|p| std::fs::read_to_string(&p).ok())
        .filter_map(|text| serde_json::from_str::<Transcript>(&text).ok())
        .filter(|t| t.schema_version == SCHEMA_VERSION && !t.messages.is_empty())
        .map(|t| Summary { requests: requests(&t.messages), id: t.id, title: t.title, updated_unix: t.updated_unix })
        .collect();
    out.sort_by(|a, b| b.updated_unix.cmp(&a.updated_unix).then_with(|| b.id.cmp(&a.id)));
    out
}

/// Saved conversations for `cwd`, newest first.
pub fn list(cwd: &Path) -> Result<Vec<Summary>> {
    Ok(list_in(&folder_for(cwd)?))
}

/// Load a conversation for `cwd` by id.
pub fn load(cwd: &Path, id: &str) -> Result<Transcript> {
    load_in(&folder_for(cwd)?, id)
}

/// The most recent conversation for `cwd`.
pub fn latest(cwd: &Path) -> Result<Transcript> {
    let dir = folder_for(cwd)?;
    let Some(first) = list_in(&dir).into_iter().next() else {
        bail!("no saved conversation in this folder yet");
    };
    load_in(&dir, &first.id)
}

/// "just now", "5m ago", "3h ago", "2d ago".
pub fn ago(then: u64, now: u64) -> String {
    let s = now.saturating_sub(then);
    match s {
        0..60 => "just now".into(),
        60..3600 => format!("{}m ago", s / 60),
        3600..86_400 => format!("{}h ago", s / 3600),
        _ => format!("{}d ago", s / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn convo(first: &str) -> Vec<Message> {
        vec![
            Message::user(first),
            Message {
                role: Role::Assistant,
                parts: vec![Part::ToolCall {
                    id: "c1".into(),
                    name: "fs_read".into(),
                    arguments: serde_json::json!({ "path": "a.txt" }),
                }],
            },
            Message {
                role: Role::User,
                parts: vec![Part::ToolResult { call_id: "c1".into(), content: "hi".into(), is_error: false }],
            },
            Message::assistant("It says hi."),
            Message::user("thanks"),
        ]
    }

    #[test]
    fn save_load_and_list_round_trip() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut t = Transcript::new(Path::new("/work/app"), "anthropic", "m1");
        t.save_in(dir.path()).expect("empty save is a no-op");
        assert!(list_in(dir.path()).is_empty(), "empty conversations aren't saved");

        t.messages = convo("  \nRead a.txt and tell me\nwhat it says");
        t.usage = Usage { input_tokens: 10, output_tokens: 3, ..Default::default() };
        t.save_in(dir.path()).expect("saves");
        assert!(!dir.path().join(format!("{}.json.tmp", t.id)).exists(), "temp file renamed");

        let back = load_in(dir.path(), &t.id).expect("loads");
        assert_eq!(back.messages, t.messages);
        assert_eq!(back.title, "Read a.txt and tell me");
        assert_eq!(back.usage.input_tokens, 10);

        let list = list_in(dir.path());
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].requests, 2, "tool results don't count as requests");
    }

    #[test]
    fn newest_first_and_prefix_lookup() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut a = Transcript::new(Path::new("/w"), "p", "m");
        a.id = "aaa111-0001".into();
        a.messages = convo("first");
        a.save_in(dir.path()).expect("saves a");
        let mut b = Transcript::new(Path::new("/w"), "p", "m");
        b.id = "bbb222-0002".into();
        b.messages = convo("second");
        b.save_in(dir.path()).expect("saves b");
        // Same second: ties break on the id, which grows with time.
        let ids: Vec<String> = list_in(dir.path()).into_iter().map(|s| s.id).collect();
        assert_eq!(ids, ["bbb222-0002", "aaa111-0001"]);

        assert_eq!(load_in(dir.path(), "aaa").expect("prefix").title, "first");
        std::fs::write(dir.path().join("aaa999-0003.json"), "{}").expect("write");
        assert!(load_in(dir.path(), "aaa").is_err(), "ambiguous prefix");
        assert!(load_in(dir.path(), "../x").is_err(), "path characters refused");
        assert!(load_in(dir.path(), "zzz").is_err());
    }

    #[test]
    fn other_schema_and_broken_files_are_skipped() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("broken.json"), "not json").expect("write");
        let mut t = Transcript::new(Path::new("/w"), "p", "m");
        t.messages = convo("x");
        t.schema_version = 99;
        std::fs::write(dir.path().join("future.json"), serde_json::to_vec(&t).expect("json")).expect("write");
        assert!(list_in(dir.path()).is_empty());
        assert!(load_in(dir.path(), "future").is_err());
    }

    #[test]
    fn folders_differ_by_path_and_are_safe_names() {
        let a = folder_for(Path::new("/home/me/My App")).expect("folder");
        let b = folder_for(Path::new("/srv/My App")).expect("folder");
        assert_ne!(a, b);
        let name = a.file_name().expect("name").to_string_lossy().into_owned();
        assert!(name.starts_with("My_App-"), "{name}");
    }

    #[test]
    fn ages() {
        assert_eq!(ago(100, 130), "just now");
        assert_eq!(ago(0, 300), "5m ago");
        assert_eq!(ago(0, 7200), "2h ago");
        assert_eq!(ago(0, 3 * 86_400), "3d ago");
    }
}
