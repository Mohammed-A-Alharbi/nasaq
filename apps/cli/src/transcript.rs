//! Saved conversations, so a session can be continued later (`--continue`, `--resume`, `/resume`).
//!
//! Conversations live in the folder's database (see [`crate::store`]), one row each, saved after
//! every request in a transaction. They hold the conversation only: keys never reach them, because
//! keys never enter the conversation. Conversations saved as JSON files by NASAQ 0.1 are imported
//! once, and the files are left where they were.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use nasaq_domain::{Message, Part, Role, Usage};
use nasaq_storage::rusqlite::{OptionalExtension, params};
use nasaq_storage::{Db, Migration};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::store;

const SCHEMA_VERSION: u32 = 1;

/// The component name the conversation tables are tracked under.
pub const COMPONENT: &str = "conversations";

/// Schema of the conversation tables. Versions only ever get appended.
pub const MIGRATIONS: &[Migration] = &[Migration {
    version: 1,
    sql: "CREATE TABLE conversations (
              id           TEXT PRIMARY KEY,
              cwd          TEXT NOT NULL,
              title        TEXT NOT NULL,
              created_unix INTEGER NOT NULL,
              updated_unix INTEGER NOT NULL,
              provider     TEXT NOT NULL,
              model        TEXT NOT NULL,
              requests     INTEGER NOT NULL,
              body         TEXT NOT NULL
          );
          CREATE INDEX conversations_updated ON conversations (updated_unix DESC, id DESC);
          CREATE TABLE conversations_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
}];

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
    /// What the conversation cost; absent in conversations saved before costs were recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<crate::pricing::CostTally>,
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

fn upsert(db: &Db, t: &Transcript) -> Result<()> {
    db.conn().execute(
        "INSERT INTO conversations (id, cwd, title, created_unix, updated_unix, provider, model, requests, body)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT (id) DO UPDATE SET title = ?3, updated_unix = ?5, provider = ?6, model = ?7,
             requests = ?8, body = ?9",
        params![
            t.id,
            t.cwd,
            t.title,
            t.created_unix as i64,
            t.updated_unix as i64,
            t.provider,
            t.model,
            requests(&t.messages) as i64,
            serde_json::to_string(t)?,
        ],
    )?;
    Ok(())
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
            cost: None,
            messages: Vec::new(),
        }
    }

    /// Save into `db`. A conversation with no messages isn't saved.
    pub fn save_in(&mut self, db: &Db) -> Result<()> {
        if self.messages.is_empty() {
            return Ok(());
        }
        self.title = title_of(&self.messages, 80);
        self.updated_unix = now_unix().max(self.created_unix);
        upsert(db, self)
    }

    /// Save into the database of its own folder.
    pub fn save(&mut self) -> Result<()> {
        let db = store::open(Path::new(&self.cwd))?;
        self.save_in(&db)
    }
}

/// Load one conversation by id (or a unique id prefix).
pub fn load_in(db: &Db, id: &str) -> Result<Transcript> {
    let id = id.trim();
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        bail!("`{id}` isn't a conversation id");
    }
    let exact: Option<String> =
        db.conn().query_row("SELECT body FROM conversations WHERE id = ?1", [id], |r| r.get(0)).optional()?;
    let body = match exact {
        Some(body) => body,
        None => {
            // Ids hold only letters, digits and '-', so LIKE needs no escaping.
            let mut stmt = db.conn().prepare("SELECT body FROM conversations WHERE id LIKE ?1 || '%' LIMIT 2")?;
            let found: Vec<String> = stmt.query_map([id], |r| r.get(0))?.collect::<Result<_, _>>()?;
            match <[String; 1]>::try_from(found) {
                Ok([one]) => one,
                Err(v) if v.is_empty() => {
                    bail!("no saved conversation `{id}` in this folder (`nasaq sessions` lists them)")
                }
                Err(_) => bail!("`{id}` matches several conversations; give more of the id"),
            }
        }
    };
    let t: Transcript = serde_json::from_str(&body).context("reading the saved conversation")?;
    if t.schema_version != SCHEMA_VERSION {
        bail!("conversation {id} was saved by another NASAQ version (schema {})", t.schema_version);
    }
    Ok(t)
}

/// Saved conversations, newest first.
pub fn list_in(db: &Db) -> Result<Vec<Summary>> {
    let mut stmt = db
        .conn()
        .prepare("SELECT id, title, updated_unix, requests FROM conversations ORDER BY updated_unix DESC, id DESC")?;
    let rows = stmt.query_map([], |r| {
        Ok(Summary {
            id: r.get(0)?,
            title: r.get(1)?,
            updated_unix: r.get::<_, i64>(2)? as u64,
            requests: r.get::<_, i64>(3)? as usize,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// The most recent conversation.
pub fn latest_in(db: &Db) -> Result<Transcript> {
    let Some(first) = list_in(db)?.into_iter().next() else {
        bail!("no saved conversation in this folder yet");
    };
    load_in(db, &first.id)
}

/// Saved conversations for `cwd`, newest first.
pub fn list(cwd: &Path) -> Result<Vec<Summary>> {
    list_in(&store::open(cwd)?)
}

/// Load a conversation for `cwd` by id.
pub fn load(cwd: &Path, id: &str) -> Result<Transcript> {
    load_in(&store::open(cwd)?, id)
}

/// The most recent conversation for `cwd`.
pub fn latest(cwd: &Path) -> Result<Transcript> {
    latest_in(&store::open(cwd)?)
}

/// Import conversations saved as `<id>.json` files in `dir` by NASAQ 0.1, the first time only.
/// Unreadable files and other schema versions are skipped; the files are left in place.
pub fn import_once(db: &Db, dir: &Path) -> Result<usize> {
    const KEY: &str = "imported_json_v0_1";
    let done: Option<String> =
        db.conn().query_row("SELECT value FROM conversations_meta WHERE key = ?1", [KEY], |r| r.get(0)).optional()?;
    if done.is_some() {
        return Ok(0);
    }
    let mut n = 0;
    if let Ok(rd) = std::fs::read_dir(dir) {
        for path in rd.filter_map(|e| e.ok().map(|e| e.path())) {
            if path.extension().is_none_or(|x| x != "json") {
                continue;
            }
            let Some(t) = std::fs::read_to_string(&path)
                .ok()
                .and_then(|text| serde_json::from_str::<Transcript>(&text).ok())
                .filter(|t| t.schema_version == SCHEMA_VERSION && !t.messages.is_empty())
            else {
                continue;
            };
            let exists: Option<i64> =
                db.conn().query_row("SELECT 1 FROM conversations WHERE id = ?1", [&t.id], |r| r.get(0)).optional()?;
            if exists.is_none() {
                upsert(db, &t)?;
                n += 1;
            }
        }
    }
    db.conn().execute("INSERT INTO conversations_meta (key, value) VALUES (?1, ?2)", params![KEY, n.to_string()])?;
    Ok(n)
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

    fn db() -> Db {
        let mut db = Db::memory().expect("db");
        db.migrate(COMPONENT, MIGRATIONS).expect("migrate");
        db
    }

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
        let db = db();
        let mut t = Transcript::new(Path::new("/work/app"), "anthropic", "m1");
        t.save_in(&db).expect("empty save is a no-op");
        assert!(list_in(&db).expect("list").is_empty(), "empty conversations aren't saved");

        t.messages = convo("  \nRead a.txt and tell me\nwhat it says");
        t.usage = Usage { input_tokens: 10, output_tokens: 3, ..Default::default() };
        t.save_in(&db).expect("saves");
        t.messages.push(Message::assistant("You're welcome."));
        t.save_in(&db).expect("saves again");

        let back = load_in(&db, &t.id).expect("loads");
        assert_eq!(back.messages, t.messages);
        assert_eq!(back.title, "Read a.txt and tell me");
        assert_eq!(back.usage.input_tokens, 10);

        let list = list_in(&db).expect("list");
        assert_eq!(list.len(), 1, "saving again updates the same row");
        assert_eq!(list[0].requests, 2, "tool results don't count as requests");
    }

    #[test]
    fn newest_first_and_prefix_lookup() {
        let db = db();
        let mut a = Transcript::new(Path::new("/w"), "p", "m");
        a.id = "aaa111-0001".into();
        a.messages = convo("first");
        a.save_in(&db).expect("saves a");
        let mut b = Transcript::new(Path::new("/w"), "p", "m");
        b.id = "bbb222-0002".into();
        b.messages = convo("second");
        b.save_in(&db).expect("saves b");
        // Same second: ties break on the id, which grows with time.
        let ids: Vec<String> = list_in(&db).expect("list").into_iter().map(|s| s.id).collect();
        assert_eq!(ids, ["bbb222-0002", "aaa111-0001"]);
        assert_eq!(latest_in(&db).expect("latest").title, "second");

        assert_eq!(load_in(&db, "aaa").expect("prefix").title, "first");
        let mut c = Transcript::new(Path::new("/w"), "p", "m");
        c.id = "aaa999-0003".into();
        c.messages = convo("third");
        c.save_in(&db).expect("saves c");
        assert!(load_in(&db, "aaa").is_err(), "ambiguous prefix");
        assert!(load_in(&db, "../x").is_err(), "path characters refused");
        assert!(load_in(&db, "a%").is_err(), "wildcards refused");
        assert!(load_in(&db, "zzz").is_err());
    }

    #[test]
    fn json_files_from_0_1_are_imported_once() {
        let db = db();
        let dir = tempfile::tempdir().expect("tempdir");
        let mut t = Transcript::new(Path::new("/w"), "p", "m");
        t.messages = convo("old one");
        t.title = "old one".into();
        std::fs::write(dir.path().join(format!("{}.json", t.id)), serde_json::to_vec(&t).expect("json"))
            .expect("write");
        std::fs::write(dir.path().join("broken.json"), "not json").expect("write");
        let mut future = t.clone();
        future.id = "future-1".into();
        future.schema_version = 99;
        std::fs::write(dir.path().join("future-1.json"), serde_json::to_vec(&future).expect("json")).expect("write");

        assert_eq!(import_once(&db, dir.path()).expect("import"), 1);
        assert_eq!(load_in(&db, &t.id).expect("imported").messages, t.messages);
        assert!(dir.path().join(format!("{}.json", t.id)).exists(), "files are left in place");

        let mut later = t.clone();
        later.id = "later-1".into();
        std::fs::write(dir.path().join("later-1.json"), serde_json::to_vec(&later).expect("json")).expect("write");
        assert_eq!(import_once(&db, dir.path()).expect("second run"), 0, "only the first time");
    }

    #[test]
    fn ages() {
        assert_eq!(ago(100, 130), "just now");
        assert_eq!(ago(0, 300), "5m ago");
        assert_eq!(ago(0, 7200), "2h ago");
        assert_eq!(ago(0, 3 * 86_400), "3d ago");
    }
}
