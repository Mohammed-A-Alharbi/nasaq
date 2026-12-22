//! How a waves run talks to the engines around it (ADR 0025), all in
//! `.nasaq/local/runs/RUN-NNNN/`:
//!
//! ```text
//! live.jsonl   every live message of the run, numbered (`live_seq`), written by its host only
//! inbox/       commands for the host from any engine, one file each, removed once applied
//! host.json    the host: kind, pid, since, and a heartbeat; created atomically to claim the run
//! ```
//!
//! A front end attaches by tailing `live.jsonl` ([`Tail`]); a command reaches the host through
//! [`post`]; [`claim`] makes sure only one live process hosts a run.

use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use nasaq_banna::RunStore;
use nasaq_banna::run::{HostInfo, now};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::MunassiqError;

/// How often a host writes its heartbeat.
pub const BEAT_SECS: u64 = 5;
/// A host whose heartbeat is older than this is dead, whatever its pid says (a pid can be reused
/// after a reboot).
pub const STALE_SECS: u64 = 30;

fn dir(store: &RunStore, id: &str) -> Result<PathBuf, MunassiqError> {
    Ok(store.local(id)?)
}

/// `live.jsonl` of run `id`.
pub fn live_path(store: &RunStore, id: &str) -> Result<PathBuf, MunassiqError> {
    Ok(dir(store, id)?.join("live.jsonl"))
}

/// What a host adds after a message: a `run_notice` when the message needs a person.
pub type Listener = Box<dyn Fn(&Value) -> Option<Value> + Send + Sync>;

/// The run's live log, written by its host.
pub struct LiveLog {
    path: PathBuf,
    seq: AtomicU64,
    file: Mutex<std::fs::File>,
    listener: std::sync::OnceLock<Listener>,
}

impl std::fmt::Debug for LiveLog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LiveLog").field("path", &self.path).field("seq", &self.seq).finish()
    }
}

impl LiveLog {
    /// Opens run `id`'s live log for appending; numbering continues after what is there.
    pub fn open(store: &RunStore, id: &str) -> Result<Self, MunassiqError> {
        let path = live_path(store, id)?;
        let seq = std::fs::read_to_string(&path).map(|t| t.lines().count() as u64).unwrap_or(0);
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|e| MunassiqError::io(&path, e))?;
        Ok(Self { path, seq: AtomicU64::new(seq), file: Mutex::new(file), listener: std::sync::OnceLock::new() })
    }

    /// Calls `f` after each message; what it returns is appended after that message (once set,
    /// it stays).
    pub fn listen(&self, f: Listener) {
        let _ = self.listener.set(f);
    }

    /// Appends `msg` with the next `live_seq`, then what the listener adds; returns `msg`'s.
    pub fn emit(&self, mut msg: Value) -> u64 {
        let n = {
            let Ok(mut f) = self.file.lock() else { return 0 };
            let n = self.seq.fetch_add(1, Ordering::SeqCst) + 1;
            if msg.is_object() {
                msg["live_seq"] = json!(n);
            }
            let _ = f.write_all(format!("{msg}\n").as_bytes());
            let _ = f.flush();
            n
        };
        if let Some(extra) = self.listener.get().and_then(|l| l(&msg)) {
            self.emit(extra);
        }
        n
    }

    /// The newest `live_seq` written.
    pub fn seq(&self) -> u64 {
        self.seq.load(Ordering::SeqCst)
    }

    /// The file.
    pub fn path(&self) -> &std::path::Path {
        &self.path
    }
}

/// Reads a run's live log as it grows.
#[derive(Debug)]
pub struct Tail {
    path: PathBuf,
    pos: u64,
    partial: String,
    /// The newest `live_seq` read.
    pub seq: u64,
}

impl Tail {
    /// A tail of run `id`'s live log, and the messages after `after` (none when `None`: only new
    /// messages follow).
    pub fn open(store: &RunStore, id: &str, after: Option<u64>) -> Result<(Self, Vec<Value>), MunassiqError> {
        let path = live_path(store, id)?;
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let complete = text.rfind('\n').map_or(0, |i| i + 1);
        let all: Vec<Value> = text[..complete].lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
        let seq = all.last().and_then(|m| m["live_seq"].as_u64()).unwrap_or(0);
        let replay = match after {
            Some(a) => all.into_iter().filter(|m| m["live_seq"].as_u64().is_some_and(|n| n > a)).collect(),
            None => Vec::new(),
        };
        Ok((Self { path, pos: complete as u64, partial: String::new(), seq }, replay))
    }

    /// The messages written since the last poll.
    pub fn poll(&mut self) -> Vec<Value> {
        let Ok(mut f) = std::fs::File::open(&self.path) else { return Vec::new() };
        let len = f.metadata().map(|m| m.len()).unwrap_or(0);
        if len < self.pos {
            // The file was replaced: read it again from the start.
            self.pos = 0;
            self.partial.clear();
        }
        if len == self.pos || f.seek(SeekFrom::Start(self.pos)).is_err() {
            return Vec::new();
        }
        let mut buf = Vec::new();
        if f.read_to_end(&mut buf).is_err() {
            return Vec::new();
        }
        self.pos += buf.len() as u64;
        self.partial.push_str(&String::from_utf8_lossy(&buf));
        let Some(end) = self.partial.rfind('\n') else { return Vec::new() };
        let lines: String = self.partial.drain(..=end).collect();
        let out: Vec<Value> = lines.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
        if let Some(n) = out.last().and_then(|m| m["live_seq"].as_u64()) {
            self.seq = n;
        }
        out
    }
}

/// Posts a command to run `id`'s host.
pub fn post(store: &RunStore, id: &str, cmd: &Value) -> Result<(), MunassiqError> {
    let inbox = dir(store, id)?.join("inbox");
    std::fs::create_dir_all(&inbox).map_err(|e| MunassiqError::io(&inbox, e))?;
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let mut n = 0;
    let path = loop {
        let p = inbox.join(format!("{nanos:024}-{:010}-{n}.json", std::process::id()));
        if !p.exists() {
            break p;
        }
        n += 1;
    };
    nasaq_storage::write_atomic(&path, cmd.to_string().as_bytes())?;
    Ok(())
}

/// Whether commands wait in run `id`'s inbox.
pub fn pending(store: &RunStore, id: &str) -> bool {
    let Ok(d) = dir(store, id) else { return false };
    std::fs::read_dir(d.join("inbox"))
        .map(|rd| rd.filter_map(Result::ok).any(|e| e.path().extension().is_some_and(|x| x == "json")))
        .unwrap_or(false)
}

/// The commands waiting in run `id`'s inbox, oldest first, with their files. They stay there until
/// [`done`] removes each one after it is applied, so a host killed in between leaves the command
/// for the next host (a repeat is harmless: decisions are checked against the state).
pub fn waiting(store: &RunStore, id: &str) -> Vec<(PathBuf, Value)> {
    let Ok(d) = dir(store, id) else { return Vec::new() };
    let Ok(rd) = std::fs::read_dir(d.join("inbox")) else { return Vec::new() };
    let mut files: Vec<PathBuf> =
        rd.filter_map(Result::ok).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
    files.sort();
    let mut out = Vec::new();
    for f in files {
        match std::fs::read_to_string(&f).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
            Some(v) => out.push((f, v)),
            // Not a command (written atomically, so never half a one): nothing to apply.
            None => {
                let _ = std::fs::remove_file(&f);
            }
        }
    }
    out
}

/// Removes a command from the inbox once it has been applied.
pub fn done(file: &Path) {
    let _ = std::fs::remove_file(file);
}

/// `host.json`: the process hosting a run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HostFile {
    pub kind: String,
    pub pid: u32,
    pub since_unix: u64,
    pub beat_unix: u64,
}

impl HostFile {
    /// Whether the host is alive: its process runs and its heartbeat is fresh.
    pub fn alive(&self) -> bool {
        now().saturating_sub(self.beat_unix) <= STALE_SECS && nasaq_platform::process::is_running(self.pid)
    }

    /// As the run shows it.
    pub fn info(&self) -> HostInfo {
        HostInfo { kind: self.kind.clone(), pid: self.pid, since_unix: self.since_unix, alive: self.alive() }
    }
}

fn host_path(store: &RunStore, id: &str) -> Result<PathBuf, MunassiqError> {
    Ok(dir(store, id)?.join("host.json"))
}

/// Run `id`'s host, alive or not.
pub fn host(store: &RunStore, id: &str) -> Option<HostFile> {
    let p = host_path(store, id).ok()?;
    serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()
}

/// Run `id`'s host if it is alive.
pub fn live_host(store: &RunStore, id: &str) -> Option<HostFile> {
    host(store, id).filter(HostFile::alive)
}

/// This process hosts a run until the claim is dropped.
#[derive(Debug)]
pub struct Claim {
    path: PathBuf,
    file: HostFile,
}

impl Claim {
    /// Writes the heartbeat.
    pub fn beat(&mut self) {
        self.file.beat_unix = now();
        if let Ok(t) = serde_json::to_string(&self.file) {
            let _ = nasaq_storage::write_atomic(&self.path, t.as_bytes());
        }
    }

    /// The host as the run shows it.
    pub fn info(&self) -> HostInfo {
        HostInfo { kind: self.file.kind.clone(), pid: self.file.pid, since_unix: self.file.since_unix, alive: true }
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        // Only our own claim is removed.
        let ours = std::fs::read_to_string(&self.path)
            .ok()
            .and_then(|t| serde_json::from_str::<HostFile>(&t).ok())
            .is_some_and(|h| h.pid == self.file.pid && h.since_unix == self.file.since_unix);
        if ours {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// Claims run `id` for this process as a host of `kind`. Fails with `busy` when another live
/// process hosts it; a dead host's claim is taken over. The file is created atomically (a hard
/// link of a finished temporary file), so two processes can't both claim it.
pub fn claim(store: &RunStore, id: &str, kind: &str) -> Result<Claim, MunassiqError> {
    let path = host_path(store, id)?;
    let me = std::process::id();
    let file = HostFile { kind: kind.to_string(), pid: me, since_unix: now(), beat_unix: now() };
    let text = serde_json::to_string(&file).map_err(|e| MunassiqError::io(&path, std::io::Error::other(e)))?;
    let tmp = path.with_extension(format!("{me}.tmp"));
    for _ in 0..2 {
        if let Some(h) = host(store, id) {
            // This process too: one host a run, even within a process.
            if h.alive() {
                return Err(nasaq_banna::ExecError::Busy(format!(
                    "run {id} is hosted by another NASAQ ({} {})",
                    h.kind, h.pid
                ))
                .into());
            }
            let _ = std::fs::remove_file(&path);
        }
        std::fs::write(&tmp, text.as_bytes()).map_err(|e| MunassiqError::io(&tmp, e))?;
        let linked = std::fs::hard_link(&tmp, &path);
        let _ = std::fs::remove_file(&tmp);
        if linked.is_ok() {
            return Ok(Claim { path, file });
        }
    }
    Err(nasaq_banna::ExecError::Busy(format!("run {id} is being claimed by another NASAQ; try again")).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_live_log_numbers_messages_and_a_tail_follows_it() {
        let dir = tempfile::tempdir().unwrap();
        let store = RunStore::new(dir.path());
        let log = LiveLog::open(&store, "RUN-0001").unwrap();
        assert_eq!(log.emit(json!({ "type": "a" })), 1);
        assert_eq!(log.emit(json!({ "type": "b" })), 2);
        let (mut tail, replay) = Tail::open(&store, "RUN-0001", Some(1)).unwrap();
        assert_eq!(replay.len(), 1);
        assert_eq!(replay[0]["type"], "b");
        assert!(tail.poll().is_empty());
        log.emit(json!({ "type": "c" }));
        let got = tail.poll();
        assert_eq!((got.len(), got[0]["live_seq"].as_u64(), tail.seq), (1, Some(3), 3));
        drop(log);
        let again = LiveLog::open(&store, "RUN-0001").unwrap();
        assert_eq!(again.emit(json!({ "type": "d" })), 4, "numbering continues after a restart");
        let (_, none) = Tail::open(&store, "RUN-0001", None).unwrap();
        assert!(none.is_empty());
    }

    #[test]
    fn commands_wait_in_the_inbox_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let store = RunStore::new(dir.path());
        post(&store, "RUN-0001", &json!({ "cmd": "run_pause" })).unwrap();
        post(&store, "RUN-0001", &json!({ "cmd": "run_resume" })).unwrap();
        let got = waiting(&store, "RUN-0001");
        assert_eq!(
            got.iter().map(|(_, c)| c["cmd"].as_str().unwrap()).collect::<Vec<_>>(),
            ["run_pause", "run_resume"]
        );
        // A host that dies before applying a command leaves it for the next host.
        assert_eq!(waiting(&store, "RUN-0001").len(), 2, "still there until applied");
        done(&got[0].0);
        let left = waiting(&store, "RUN-0001");
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].1["cmd"], "run_resume");
        done(&left[0].0);
        assert!(waiting(&store, "RUN-0001").is_empty() && !pending(&store, "RUN-0001"));
    }

    #[test]
    fn one_live_host_at_a_time() {
        let dir = tempfile::tempdir().unwrap();
        let store = RunStore::new(dir.path());
        let mut c = claim(&store, "RUN-0001", "engine").unwrap();
        c.beat();
        assert!(live_host(&store, "RUN-0001").is_some());
        assert!(claim(&store, "RUN-0001", "engine").is_err(), "one host, even in this process");
        drop(c);
        assert!(claim(&store, "RUN-0001", "engine").is_ok());
        // A dead host (an old heartbeat) is taken over.
        let stale = HostFile { kind: "engine".into(), pid: u32::MAX - 7, since_unix: 1, beat_unix: 1 };
        std::fs::write(host_path(&store, "RUN-0001").unwrap(), serde_json::to_string(&stale).unwrap()).unwrap();
        assert!(live_host(&store, "RUN-0001").is_none());
        let c = claim(&store, "RUN-0001", "service").unwrap();
        assert_eq!(host(&store, "RUN-0001").unwrap().kind, "service");
        drop(c);
        assert!(host(&store, "RUN-0001").is_none(), "released");
    }
}
