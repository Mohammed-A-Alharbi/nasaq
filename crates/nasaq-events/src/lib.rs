//! The event log (pipeline.md §12.4–12.5): append-only, ordered by sequence number.
//!
//! - [`EventLog::append`] records an event and hands it to in-process subscribers.
//! - [`EventLog::since`] reads everything after a sequence number, which is how another process
//!   (a viewer, the hub, the daemon after a restart) catches up and then follows.
//! - The table refuses updates and deletes, so history can't be rewritten by accident.

use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use nasaq_domain::{EVENT_SCHEMA, Event, NewEvent};
use nasaq_storage::rusqlite::{self, params};
use nasaq_storage::{Db, Migration, StorageError, now_ms};
use tokio::sync::broadcast;

/// Schema of the `events` table. Versions only ever get appended.
pub const MIGRATIONS: &[Migration] = &[Migration {
    version: 1,
    sql: "CREATE TABLE events (
              seq     INTEGER PRIMARY KEY AUTOINCREMENT,
              ts_ms   INTEGER NOT NULL,
              schema  INTEGER NOT NULL,
              kind    TEXT NOT NULL,
              project TEXT,
              request TEXT,
              stage   TEXT,
              node    TEXT,
              payload TEXT NOT NULL
          );
          CREATE INDEX events_request ON events (request, seq);
          CREATE INDEX events_kind ON events (kind, seq);
          CREATE TRIGGER events_no_update BEFORE UPDATE ON events
              BEGIN SELECT RAISE(ABORT, 'events are append-only'); END;
          CREATE TRIGGER events_no_delete BEFORE DELETE ON events
              BEGIN SELECT RAISE(ABORT, 'events are append-only'); END;",
}];

/// The component name the event schema is tracked under.
pub const COMPONENT: &str = "events";

/// Why an event-log operation failed.
#[derive(Debug, thiserror::Error)]
pub enum EventError {
    #[error(transparent)]
    Storage(#[from] StorageError),
    #[error("event log: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("event payload: {0}")]
    Json(#[from] serde_json::Error),
    #[error("event log lock poisoned")]
    Poisoned,
}

/// Result type for this crate.
pub type Result<T> = std::result::Result<T, EventError>;

/// An append-only event log over one database.
pub struct EventLog {
    db: Mutex<Db>,
    live: broadcast::Sender<Event>,
}

impl std::fmt::Debug for EventLog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EventLog").finish_non_exhaustive()
    }
}

impl EventLog {
    /// Open the log in the database at `path`, creating it if needed.
    pub fn open(path: &Path) -> Result<Self> {
        Self::with(Db::open(path)?)
    }

    /// Use an already open database (its `events` schema is brought up to date).
    pub fn with(mut db: Db) -> Result<Self> {
        db.migrate(COMPONENT, MIGRATIONS)?;
        let (live, _) = broadcast::channel(1024);
        Ok(Self { db: Mutex::new(db), live })
    }

    fn db(&self) -> Result<MutexGuard<'_, Db>> {
        self.db.lock().map_err(|_| EventError::Poisoned)
    }

    /// Record an event; returns it with its sequence number and time.
    pub fn append(&self, ev: NewEvent) -> Result<Event> {
        let ts_ms = now_ms();
        let payload = serde_json::to_string(&ev.payload)?;
        let seq = {
            let db = self.db()?;
            db.conn().execute(
                "INSERT INTO events (ts_ms, schema, kind, project, request, stage, node, payload)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![ts_ms, EVENT_SCHEMA, ev.kind, ev.project, ev.request, ev.stage, ev.node, payload],
            )?;
            db.conn().last_insert_rowid() as u64
        };
        let event = Event { seq, ts_ms, schema: EVENT_SCHEMA, body: ev };
        // No subscribers is fine: the event is in the log either way.
        let _ = self.live.send(event.clone());
        Ok(event)
    }

    /// Up to `limit` events after `after`, oldest first.
    pub fn since(&self, after: u64, limit: usize) -> Result<Vec<Event>> {
        self.query(
            "SELECT seq, ts_ms, schema, kind, project, request, stage, node, payload FROM events
             WHERE seq > ?1 ORDER BY seq LIMIT ?2",
            params![after as i64, limit as i64],
        )
    }

    /// The last `n` events, oldest first.
    pub fn tail(&self, n: usize) -> Result<Vec<Event>> {
        let mut out = self.query(
            "SELECT seq, ts_ms, schema, kind, project, request, stage, node, payload FROM events
             ORDER BY seq DESC LIMIT ?1",
            params![n as i64],
        )?;
        out.reverse();
        Ok(out)
    }

    /// The sequence number of the newest event (0 when the log is empty).
    pub fn latest_seq(&self) -> Result<u64> {
        let db = self.db()?;
        let seq: Option<i64> = db.conn().query_row("SELECT MAX(seq) FROM events", [], |r| r.get(0))?;
        Ok(seq.unwrap_or(0) as u64)
    }

    /// Events appended through this log from now on (in this process). Other processes follow
    /// with [`EventLog::since`].
    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.live.subscribe()
    }

    fn query(&self, sql: &str, args: impl rusqlite::Params) -> Result<Vec<Event>> {
        let db = self.db()?;
        let mut stmt = db.conn().prepare(sql)?;
        let rows = stmt.query_map(args, |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, u32>(2)?,
                NewEvent {
                    kind: r.get(3)?,
                    project: r.get(4)?,
                    request: r.get(5)?,
                    stage: r.get(6)?,
                    node: r.get(7)?,
                    payload: serde_json::Value::Null,
                },
                r.get::<_, String>(8)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (seq, ts_ms, schema, mut body, payload) = row?;
            body.payload = serde_json::from_str(&payload)?;
            out.push(Event { seq: seq as u64, ts_ms, schema, body });
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn log() -> EventLog {
        EventLog::with(Db::memory().expect("db")).expect("log")
    }

    #[test]
    fn append_assigns_increasing_sequence_numbers() {
        let log = log();
        assert_eq!(log.latest_seq().expect("seq"), 0);
        let a = log.append(NewEvent::new("request.started").project("p")).expect("a");
        let b = log.append(NewEvent::new("tool.finished").payload(json!({ "ok": true }))).expect("b");
        assert!(b.seq > a.seq);
        assert_eq!(log.latest_seq().expect("seq"), b.seq);
        let all = log.since(0, 100).expect("since");
        assert_eq!(all, vec![a.clone(), b.clone()]);
        assert_eq!(log.since(a.seq, 100).expect("since").len(), 1);
        assert_eq!(all[1].body.payload["ok"], true);
    }

    #[test]
    fn tail_returns_the_newest_in_order() {
        let log = log();
        for i in 0..5 {
            log.append(NewEvent::new(format!("k{i}"))).expect("append");
        }
        let kinds: Vec<String> = log.tail(2).expect("tail").into_iter().map(|e| e.body.kind).collect();
        assert_eq!(kinds, ["k3", "k4"]);
    }

    #[test]
    fn history_cannot_be_rewritten() {
        let log = log();
        log.append(NewEvent::new("a")).expect("append");
        let db = log.db().expect("db");
        assert!(db.conn().execute("UPDATE events SET kind = 'b'", []).is_err());
        assert!(db.conn().execute("DELETE FROM events", []).is_err());
    }

    #[test]
    fn subscribers_see_new_events() {
        let log = log();
        let mut rx = log.subscribe();
        let ev = log.append(NewEvent::new("gate.opened")).expect("append");
        assert_eq!(rx.try_recv().expect("received"), ev);
    }

    #[test]
    fn another_connection_catches_up_and_follows() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("p.sqlite");
        let writer = EventLog::open(&path).expect("writer");
        let reader = EventLog::open(&path).expect("reader");
        writer.append(NewEvent::new("one")).expect("append");
        let seen = reader.since(0, 10).expect("catch up");
        assert_eq!(seen.len(), 1);
        writer.append(NewEvent::new("two")).expect("append");
        let next = reader.since(seen[0].seq, 10).expect("follow");
        assert_eq!(next.len(), 1);
        assert_eq!(next[0].body.kind, "two");
    }
}
