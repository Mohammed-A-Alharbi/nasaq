//! Replaying a waves run's journal (ADR 0025). The journal is
//! `.nasaq/local/runs/RUN-NNNN/journal.jsonl`, written by [`nasaq_banna::RunStore::journal_keyed`]:
//! one JSON object a line, appended and flushed to disk before a step runs (`phase: start`) and
//! after it ends (`phase: end`). A step with a `key` must happen once; a `start` with no `end` was
//! cut off and is checked against Git and the run before it is done again. A torn last line is
//! ignored.

use serde_json::Value;

/// A step the journal started and never ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Open {
    pub activity: String,
    pub key: String,
    pub brick: Option<String>,
}

/// The keyed steps started and not ended, in the order they started.
pub fn open_steps(records: &[Value]) -> Vec<Open> {
    let mut open: Vec<Open> = Vec::new();
    for r in records {
        let Some(key) = r["key"].as_str() else { continue };
        match r["phase"].as_str() {
            Some("start") => {
                open.retain(|o| o.key != key);
                open.push(Open {
                    activity: r["activity"].as_str().unwrap_or("").to_string(),
                    key: key.to_string(),
                    brick: r["brick"].as_str().map(String::from),
                });
            }
            Some("end") => open.retain(|o| o.key != key),
            _ => {}
        }
    }
    open
}

/// The keys of steps that ended with `detail.ok: true`.
pub fn done_keys(records: &[Value]) -> Vec<String> {
    records
        .iter()
        .filter(|r| r["phase"] == "end" && r["detail"]["ok"] == true)
        .filter_map(|r| r["key"].as_str().map(String::from))
        .collect()
}

/// Records `after` (a record number from 1) and up to `limit`, each with `n`.
pub fn page(records: &[Value], after: usize, limit: usize) -> Vec<Value> {
    records
        .iter()
        .enumerate()
        .skip(after)
        .take(limit)
        .map(|(i, r)| {
            let mut r = r.clone();
            if r.is_object() {
                r["n"] = Value::from(i as u64 + 1);
            }
            r
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nasaq_banna::RunStore;
    use serde_json::json;

    #[test]
    fn a_cut_step_is_open_and_a_torn_line_is_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let store = RunStore::new(dir.path());
        let id = "RUN-0001";
        store.journal_keyed(id, "merge", "start", Some("1.1"), Some("merge:1.1@abc"), json!({})).unwrap();
        store.journal_keyed(id, "merge", "end", Some("1.1"), Some("merge:1.1@abc"), json!({ "ok": true })).unwrap();
        store.journal_keyed(id, "merge", "start", Some("1.2"), Some("merge:1.2@def"), json!({})).unwrap();
        // A crash in the middle of a line.
        let path = store.journal_path(id).unwrap();
        let mut text = std::fs::read_to_string(&path).unwrap();
        text.push_str("{\"journal\":1,\"activity\":\"mer");
        std::fs::write(&path, text).unwrap();
        let records = store.read_journal(id);
        assert_eq!(records.len(), 3);
        let open = open_steps(&records);
        assert_eq!(open.len(), 1);
        assert_eq!((open[0].key.as_str(), open[0].brick.as_deref()), ("merge:1.2@def", Some("1.2")));
        assert_eq!(done_keys(&records), ["merge:1.1@abc"]);
        let p = page(&records, 1, 1);
        assert_eq!((p.len(), p[0]["n"].as_u64()), (1, Some(2)));
    }
}
