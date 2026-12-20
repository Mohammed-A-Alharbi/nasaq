//! Events: the append-only record of everything that happens (pipeline.md §12.5).
//!
//! Every state change is an event, so live views, replay and audit all read the same history.
//! Event kinds are dotted names (`request.started`, `tool.finished`, `gate.decided`); the payload
//! is free-form JSON owned by whoever emits the kind.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Schema version of the event record. Bumped when the fields below change meaning.
pub const EVENT_SCHEMA: u32 = 1;

/// An event to record. The log assigns its sequence number and time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewEvent {
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    #[serde(default)]
    pub payload: Value,
}

impl NewEvent {
    /// An event of `kind` with an empty payload.
    pub fn new(kind: impl Into<String>) -> Self {
        Self { kind: kind.into(), project: None, request: None, stage: None, node: None, payload: Value::Null }
    }

    /// Set the project the event belongs to.
    pub fn project(mut self, id: impl Into<String>) -> Self {
        self.project = Some(id.into());
        self
    }

    /// Set the request the event belongs to.
    pub fn request(mut self, id: impl Into<String>) -> Self {
        self.request = Some(id.into());
        self
    }

    /// Set the pipeline stage the event belongs to.
    pub fn stage(mut self, id: impl Into<String>) -> Self {
        self.stage = Some(id.into());
        self
    }

    /// Set the plan node the event is about.
    pub fn node(mut self, id: impl Into<String>) -> Self {
        self.node = Some(id.into());
        self
    }

    /// Set the payload.
    pub fn payload(mut self, payload: Value) -> Self {
        self.payload = payload;
        self
    }
}

/// A recorded event.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    /// Position in the log: strictly increasing, never reused.
    pub seq: u64,
    /// When it was recorded, in milliseconds since the Unix epoch.
    pub ts_ms: i64,
    pub schema: u32,
    #[serde(flatten)]
    pub body: NewEvent,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builder_and_flat_json() {
        let ev = Event {
            seq: 7,
            ts_ms: 1,
            schema: EVENT_SCHEMA,
            body: NewEvent::new("tool.finished").project("app-1a2b").payload(serde_json::json!({ "ok": true })),
        };
        let json = serde_json::to_value(&ev).expect("json");
        assert_eq!(json["kind"], "tool.finished");
        assert_eq!(json["project"], "app-1a2b");
        assert!(json.get("request").is_none(), "empty fields are left out");
        let back: Event = serde_json::from_value(json).expect("back");
        assert_eq!(back, ev);
    }
}
