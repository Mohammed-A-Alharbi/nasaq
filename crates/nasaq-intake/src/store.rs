//! Where intake keeps things (pipeline.md §5.4, ADR 0017):
//!
//! - `.nasaq/requests/REQ-NNNN/request.yaml` and `classification.yaml` (committed);
//! - `.nasaq/sources/index.yaml`: every source with its digest and how it was read (committed);
//! - `.nasaq/local/sources/SRCn/`: the copy (`original.<ext>`), the extracted text (`text.md`,
//!   with `===== page N =====` markers), `chunks.json` and page images (never committed: they can
//!   be large or private).
//!
//! Every write is atomic. The index is changed under a lock file, so two engines in one folder
//! don't lose each other's sources.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::chunk::{self, Chunk, Page};
use crate::model::{Classification, Request, SourceIndex, SourceRecord};
use crate::search::{self, Hit};
use crate::{IntakeError, Result};

/// Schema version of `chunks.json`.
pub const CHUNKS_SCHEMA: u32 = 1;
/// The most text `read` returns by default, in characters.
pub const DEFAULT_MAX_CHARS: usize = 20_000;
/// The most text `read` ever returns.
pub const MAX_CHARS: usize = 200_000;

#[derive(Debug, Serialize, Deserialize)]
struct ChunkFile {
    chunks: u32,
    items: Vec<Chunk>,
}

/// Text read from a source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadText {
    pub id: String,
    /// The pages returned (`4-6`).
    pub pages: String,
    pub text: String,
    pub truncated: bool,
}

/// Seconds since 1970.
pub fn now_unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> IntakeError + '_ {
    move |source| IntakeError::Io { path: path.to_path_buf(), source }
}

/// A project's intake files.
#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
}

impl Store {
    /// The store of the project in `root`.
    pub fn new(root: &Path) -> Self {
        Self { root: root.to_path_buf() }
    }

    /// The project folder.
    pub fn root(&self) -> &Path {
        &self.root
    }

    fn requests_dir(&self) -> PathBuf {
        self.root.join(".nasaq").join("requests")
    }

    /// `.nasaq/requests/<id>/`.
    pub fn request_dir(&self, id: &str) -> PathBuf {
        self.requests_dir().join(id)
    }

    /// Saves the project's state as intake saw it for `request` (`state.yaml`).
    pub fn save_state(&self, request: &str, s: &crate::state::ProjectState) -> Result<()> {
        let path = self.request_dir(request).join("state.yaml");
        self.write_yaml(&path, "# The project's state when this request came in (reconcile, pipeline.md §9.1).", s)
    }

    /// The project's state saved for `request`, if any.
    pub fn load_state(&self, request: &str) -> Result<Option<crate::state::ProjectState>> {
        self.read_yaml(&self.request_dir(request).join("state.yaml"))
    }

    /// `.nasaq/sources/index.yaml`.
    pub fn index_path(&self) -> PathBuf {
        self.root.join(".nasaq").join("sources").join("index.yaml")
    }

    /// `.nasaq/local/sources/<id>/`, created (with the `.gitignore` that keeps `.nasaq/local/` out
    /// of git).
    pub fn local_dir(&self, id: &str) -> Result<PathBuf> {
        let path = self.root.join(".nasaq").join("local").join("sources").join(id);
        nasaq_storage::local_dir(&self.root, &format!("sources/{id}")).map_err(io(&path))
    }

    /// Reserves the next request id (`REQ-0001`, `REQ-0002`…) by creating its folder, so two
    /// submissions at once never get the same id.
    pub fn reserve_request_id(&self) -> Result<String> {
        let dir = self.requests_dir();
        std::fs::create_dir_all(&dir).map_err(io(&dir))?;
        let mut n =
            self.request_ids()?.iter().filter_map(|id| id.strip_prefix("REQ-")?.parse::<u32>().ok()).max().unwrap_or(0);
        loop {
            n += 1;
            let id = format!("REQ-{n:04}");
            let path = dir.join(&id);
            match std::fs::create_dir(&path) {
                Ok(()) => return Ok(id),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(IntakeError::Io { path, source: e }),
            }
        }
    }

    /// The ids of the requests in this project, in order.
    pub fn request_ids(&self) -> Result<Vec<String>> {
        let dir = self.requests_dir();
        let mut ids: Vec<String> = match std::fs::read_dir(&dir) {
            Ok(rd) => rd
                .filter_map(|e| e.ok())
                .filter(|e| e.path().is_dir())
                .map(|e| e.file_name().to_string_lossy().to_string())
                .filter(|n| {
                    n.strip_prefix("REQ-").is_some_and(|d| !d.is_empty() && d.chars().all(|c| c.is_ascii_digit()))
                })
                .collect(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(IntakeError::Io { path: dir, source: e }),
        };
        ids.sort_by_key(|id| id[4..].parse::<u64>().unwrap_or(0));
        Ok(ids)
    }

    fn write_yaml<T: Serialize>(&self, path: &Path, header: &str, value: &T) -> Result<()> {
        let text = serde_yaml::to_string(value)
            .map_err(|e| IntakeError::Yaml { path: path.to_path_buf(), message: e.to_string() })?;
        nasaq_storage::write_atomic(path, format!("{header}\n{text}").as_bytes())?;
        Ok(())
    }

    fn read_yaml<T: for<'de> Deserialize<'de>>(&self, path: &Path) -> Result<Option<T>> {
        match std::fs::read_to_string(path) {
            Ok(t) => serde_yaml::from_str(&t)
                .map(Some)
                .map_err(|e| IntakeError::Yaml { path: path.to_path_buf(), message: e.to_string() }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(IntakeError::Io { path: path.to_path_buf(), source: e }),
        }
    }

    /// Writes `request.yaml`.
    pub fn save_request(&self, r: &Request) -> Result<()> {
        let path = self.request_dir(&r.id).join("request.yaml");
        self.write_yaml(&path, "# NASAQ request (pipeline.md §5.1). Written by intake; edit through NASAQ.", r)
    }

    /// Reads a request (`REQ-0003`, `req-3` and `3` all name it).
    pub fn load_request(&self, id: &str) -> Result<Request> {
        let id = normalize_request_id(id);
        let path = self.request_dir(&id).join("request.yaml");
        self.read_yaml(&path)?.ok_or(IntakeError::UnknownRequest(id))
    }

    /// Every request with a `request.yaml`, oldest first. Unreadable ones are skipped.
    pub fn requests(&self) -> Result<Vec<Request>> {
        Ok(self.request_ids()?.iter().filter_map(|id| self.load_request(id).ok()).collect())
    }

    /// Writes `classification.yaml`.
    pub fn save_classification(&self, request: &str, c: &Classification) -> Result<()> {
        let path = self.request_dir(request).join("classification.yaml");
        self.write_yaml(&path, "# How intake classified this request (pipeline.md §9.2).", c)
    }

    /// A request's classification, if it has one.
    pub fn load_classification(&self, request: &str) -> Result<Option<Classification>> {
        self.read_yaml(&self.request_dir(&normalize_request_id(request)).join("classification.yaml"))
    }

    /// The source index (empty when there's none yet).
    pub fn index(&self) -> Result<SourceIndex> {
        Ok(self.read_yaml(&self.index_path())?.unwrap_or_default())
    }

    /// One source's record.
    pub fn source(&self, id: &str) -> Result<SourceRecord> {
        self.index()?.get(id).cloned().ok_or_else(|| IntakeError::UnknownSource(id.to_string()))
    }

    /// Changes the index under its lock and writes it back.
    pub fn update_index<T>(&self, f: impl FnOnce(&mut SourceIndex) -> T) -> Result<T> {
        let _lock = IndexLock::take(&self.root)?;
        let mut idx = self.index()?;
        let out = f(&mut idx);
        self.write_yaml(
            &self.index_path(),
            "# NASAQ sources (pipeline.md §5.3, §5.5): digests and how each was read. The copies and\n\
             # the extracted text are in .nasaq/local/sources/ on the computer that read them.",
            &idx,
        )?;
        Ok(out)
    }

    /// Saves a source's pages: `text.md` and `chunks.json`.
    pub fn write_pages(&self, id: &str, pages: &[Page]) -> Result<()> {
        let dir = self.local_dir(id)?;
        nasaq_storage::write_atomic(&dir.join("text.md"), chunk::to_markdown(pages).as_bytes())?;
        let file = ChunkFile { chunks: CHUNKS_SCHEMA, items: chunk::chunks(pages) };
        let text = serde_json::to_string(&file)
            .map_err(|e| IntakeError::Yaml { path: dir.join("chunks.json"), message: e.to_string() })?;
        nasaq_storage::write_atomic(&dir.join("chunks.json"), text.as_bytes())?;
        Ok(())
    }

    /// Whether this computer has a source's extracted text.
    pub fn has_text(&self, id: &str) -> bool {
        self.root.join(".nasaq/local/sources").join(id).join("text.md").is_file()
    }

    /// A source's pages, from `text.md`.
    pub fn pages(&self, id: &str) -> Result<Vec<Page>> {
        let path = self.root.join(".nasaq/local/sources").join(id).join("text.md");
        match std::fs::read_to_string(&path) {
            Ok(t) => Ok(chunk::from_markdown(&t)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(IntakeError::NotHere(id.to_string())),
            Err(e) => Err(IntakeError::Io { path, source: e }),
        }
    }

    fn chunks(&self, id: &str) -> Vec<Chunk> {
        let path = self.root.join(".nasaq/local/sources").join(id).join("chunks.json");
        std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str::<ChunkFile>(&t).ok())
            .map(|f| f.items)
            .or_else(|| self.pages(id).ok().map(|p| chunk::chunks(&p)))
            .unwrap_or_default()
    }

    /// The text of a source's pages (`4-6`; all when `None`), at most `max_chars` characters.
    /// Paged sources keep their `===== page N =====` markers.
    pub fn read(&self, id: &str, pages: Option<&str>, max_chars: Option<usize>) -> Result<ReadText> {
        let rec = self.source(id)?;
        if !self.has_text(&rec.id) && matches!(rec.method.as_str(), "refused" | "unread") {
            let why = rec.flags.first().cloned().unwrap_or_else(|| "it couldn't be read".into());
            return Err(IntakeError::Input(format!("{} has no text: {why}", rec.id)));
        }
        let all = self.pages(&rec.id)?;
        let count = rec.pages.max(all.iter().map(|p| p.page).max().unwrap_or(1));
        let wanted = match pages.map(str::trim).filter(|p| !p.is_empty()) {
            Some(spec) => chunk::parse_pages(spec, count).map_err(IntakeError::Pages)?,
            None => (1..=count).collect(),
        };
        let max = max_chars.unwrap_or(DEFAULT_MAX_CHARS).clamp(1, MAX_CHARS);
        let mut text = String::new();
        for p in all.iter().filter(|p| wanted.contains(&p.page)) {
            if count > 1 {
                text.push_str(&format!("===== page {} =====\n", p.page));
            }
            text.push_str(p.text.trim_end());
            text.push_str("\n\n");
        }
        let text = text.trim_end().to_string();
        let truncated = text.chars().count() > max;
        let text = if truncated { text.chars().take(max).collect() } else { text };
        Ok(ReadText { id: rec.id, pages: chunk::pages_spec(&wanted), text, truncated })
    }

    /// Keyword search over the sources' chunks (one source when `source` is given).
    pub fn search(&self, query: &str, source: Option<&str>, limit: usize) -> Result<Vec<Hit>> {
        let idx = self.index()?;
        let ids: Vec<String> = match source {
            Some(s) => vec![idx.get(s).ok_or_else(|| IntakeError::UnknownSource(s.to_string()))?.id.clone()],
            None => idx.items.iter().map(|s| s.id.clone()).collect(),
        };
        let mut all = Vec::new();
        for id in ids {
            all.extend(self.chunks(&id).into_iter().map(|c| (id.clone(), c)));
        }
        Ok(search::rank(&all, query, limit.clamp(1, 100)))
    }

    /// The sources of a request (all sources when `None`), as front ends list them.
    pub fn source_summaries(&self, request: Option<&str>) -> Result<Vec<Value>> {
        let idx = self.index()?;
        let req = request.map(normalize_request_id);
        Ok(idx
            .items
            .iter()
            .filter(|s| req.as_ref().is_none_or(|r| s.requests.contains(r)))
            .map(SourceRecord::summary)
            .collect())
    }

    /// The requests as `list_tasks` shows them, newest first.
    pub fn task_items(&self) -> Result<Vec<Value>> {
        let idx = self.index()?;
        let mut out = Vec::new();
        for r in self.requests()?.iter().rev() {
            let c = self.load_classification(&r.id)?;
            let mine: Vec<&SourceRecord> = r.sources.iter().filter_map(|s| idx.get(s)).collect();
            out.push(json!({
                "id": r.id, "text": r.text, "created_unix": r.created_unix, "status": r.status.name(),
                "classification": c.map(|c| c.short()),
                "sources": mine.len(), "flagged": mine.iter().filter(|s| s.flagged()).count(),
            }));
        }
        Ok(out)
    }

    /// One request as `get_task` shows it: its fields, its classification and its sources.
    pub fn task(&self, id: &str) -> Result<Value> {
        let r = self.load_request(id)?;
        let idx = self.index()?;
        let mut v = serde_json::to_value(&r).unwrap_or(Value::Null);
        v["status"] = json!(r.status.name());
        v["classification"] = self.load_classification(&r.id)?.map(|c| c.full()).unwrap_or(Value::Null);
        v["sources"] =
            json!(r.sources.iter().filter_map(|s| idx.get(s)).map(SourceRecord::summary).collect::<Vec<_>>());
        Ok(v)
    }
}

/// `REQ-0003` from `REQ-0003`, `req-3` or `3`.
pub fn normalize_request_id(id: &str) -> String {
    let t = id.trim();
    let digits = t.strip_prefix("REQ-").or_else(|| t.strip_prefix("req-")).unwrap_or(t);
    match digits.parse::<u32>() {
        Ok(n) => format!("REQ-{n:04}"),
        Err(_) => t.to_string(),
    }
}

/// A lock file next to the local sources, held while the index is rewritten.
struct IndexLock(PathBuf);

impl IndexLock {
    fn take(root: &Path) -> Result<Self> {
        let dir = root.join(".nasaq").join("local");
        nasaq_storage::local_dir(root, "").map_err(io(&dir))?;
        let path = dir.join("sources-index.lock");
        for _ in 0..200 {
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(_) => return Ok(Self(path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    // A lock older than a minute was left by a process that died.
                    let stale = std::fs::metadata(&path)
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| t.elapsed().ok())
                        .is_some_and(|age| age > Duration::from_secs(60));
                    if stale {
                        let _ = std::fs::remove_file(&path);
                    } else {
                        std::thread::sleep(Duration::from_millis(25));
                    }
                }
                Err(e) => return Err(IntakeError::Io { path, source: e }),
            }
        }
        Err(IntakeError::Busy)
    }
}

impl Drop for IndexLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::*;

    pub(crate) fn request(id: &str) -> Request {
        Request {
            request: REQUEST_SCHEMA,
            id: id.into(),
            submitter: Submitter::human("me"),
            project: "p".into(),
            text: "Add spend caps".into(),
            attachments: vec!["spec.md".into()],
            sources: vec!["SRC1".into()],
            preferences: Preferences::default(),
            created_unix: 1,
            status: RequestStatus::Ready,
            error: None,
        }
    }

    #[test]
    fn request_ids_are_sequential_and_reserved() {
        let d = tempfile::tempdir().unwrap();
        let s = Store::new(d.path());
        assert_eq!(s.reserve_request_id().unwrap(), "REQ-0001");
        assert_eq!(s.reserve_request_id().unwrap(), "REQ-0002");
        std::fs::create_dir_all(d.path().join(".nasaq/requests/REQ-0010")).unwrap();
        std::fs::create_dir_all(d.path().join(".nasaq/requests/notes")).unwrap();
        assert_eq!(s.reserve_request_id().unwrap(), "REQ-0011");
        assert_eq!(s.request_ids().unwrap(), ["REQ-0001", "REQ-0002", "REQ-0010", "REQ-0011"]);
        assert_eq!(normalize_request_id("req-3"), "REQ-0003");
        assert_eq!(normalize_request_id("12"), "REQ-0012");
    }

    #[test]
    fn requests_and_classifications_round_trip() {
        let d = tempfile::tempdir().unwrap();
        let s = Store::new(d.path());
        let id = s.reserve_request_id().unwrap();
        let mut r = request(&id);
        r.submitter =
            Submitter { kind: SubmitterKind::Agent, id: "agent:ci".into(), on_behalf_of: Some("user:me".into()) };
        r.preferences.sources_cloud = Some(SourcesCloud::Never);
        r.preferences.budget = Some(Budget { ai_cost_usd_cap: 2.5 });
        s.save_request(&r).unwrap();
        assert_eq!(s.load_request("1").unwrap(), r);
        let text = std::fs::read_to_string(d.path().join(".nasaq/requests/REQ-0001/request.yaml")).unwrap();
        assert!(text.contains("request: 1\nid: REQ-0001"), "{text}");
        assert!(text.contains("on_behalf_of: user:me"));
        let c = crate::classify::classify("Fix typo", PlanningMode::Auto, Default::default());
        s.save_classification(&id, &c).unwrap();
        assert_eq!(s.load_classification(&id).unwrap(), Some(c));
        assert!(matches!(s.load_request("REQ-0099"), Err(IntakeError::UnknownRequest(_))));
    }

    #[test]
    fn pages_are_read_by_range_and_cut_to_max_chars() {
        let d = tempfile::tempdir().unwrap();
        let s = Store::new(d.path());
        s.update_index(|idx| {
            let mut rec = crate::testing::record("SRC1", "spec.pdf");
            rec.pages = 3;
            idx.items.push(rec);
        })
        .unwrap();
        let pages: Vec<Page> = (1..=3).map(|n| Page { page: n, text: format!("page {n} text\n") }).collect();
        s.write_pages("SRC1", &pages).unwrap();
        let r = s.read("src1", Some("2-3"), None).unwrap();
        assert_eq!(r.pages, "2-3");
        assert_eq!(r.text, "===== page 2 =====\npage 2 text\n\n===== page 3 =====\npage 3 text");
        assert!(!r.truncated);
        let cut = s.read("SRC1", None, Some(50)).unwrap();
        assert!(cut.truncated && cut.text.chars().count() == 50, "{cut:?}");
        assert!(matches!(s.read("SRC1", Some("9"), None), Err(IntakeError::Pages(_))));
        assert!(matches!(s.read("SRC2", None, None), Err(IntakeError::UnknownSource(_))));
        let hits = s.search("page 3", None, 5).unwrap();
        assert_eq!(hits[0].page, 3);
        let ignore = std::fs::read_to_string(d.path().join(".nasaq/local/.gitignore")).unwrap();
        assert!(ignore.lines().any(|l| l == "*"), "local copies are never committed");
        assert!(!d.path().join(".nasaq/local/sources-index.lock").exists(), "the lock is released");
    }
}
