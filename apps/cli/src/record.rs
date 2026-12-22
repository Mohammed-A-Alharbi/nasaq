//! Records what a session does into the folder's event log (`nasaq events` shows it).
//!
//! Recording never gets in the way: if the log can't be opened or written, the session carries on
//! and the problem is reported once.

use std::path::Path;
use std::sync::Mutex;

use futures_util::future::BoxFuture;
use nasaq_agent_runtime::{AgentEvent, AgentIo, Approval, ApprovalRequest};
use nasaq_domain::{NewEvent, Subject};
use nasaq_events::EventLog;
use serde_json::{Value, json};

use crate::store;

/// Writes events for one folder, or nothing when recording is off.
pub(crate) struct Recorder {
    log: Option<EventLog>,
    project: String,
    /// The first failure, until it has been reported.
    problem: Mutex<Option<String>>,
}

impl Recorder {
    /// Record into the event log of `cwd`, or nothing when `enabled` is false.
    pub(crate) fn open(cwd: &Path, enabled: bool) -> Self {
        let project = store::project_key(cwd);
        if !enabled {
            return Self { log: None, project, problem: Mutex::new(None) };
        }
        match store::events(cwd) {
            Ok(log) => Self { log: Some(log), project, problem: Mutex::new(None) },
            Err(e) => Self { log: None, project, problem: Mutex::new(Some(format!("{e:#}"))) },
        }
    }

    /// Record `kind` for `conversation` with the fields in `payload` (an object).
    pub(crate) fn record(&self, kind: &str, conversation: &str, mut payload: Value) {
        let Some(log) = &self.log else { return };
        if let Value::Object(map) = &mut payload {
            map.insert("conversation".into(), Value::String(conversation.into()));
        }
        let ev = NewEvent::new(kind).project(self.project.clone()).payload(payload);
        if let Err(e) = log.append(ev)
            && let Ok(mut p) = self.problem.lock()
            && p.is_none()
        {
            *p = Some(e.to_string());
        }
    }

    /// A problem to show the user, once.
    pub(crate) fn take_warning(&self) -> Option<String> {
        let problem = self.problem.lock().ok()?.take()?;
        Some(format!("Couldn't record this session's events (`nasaq events`): {problem}"))
    }
}

fn subject_text(subject: &Subject) -> String {
    let text = match subject {
        Subject::None => return String::new(),
        Subject::Path(p) => p.as_str(),
        Subject::Command(c) => c.as_str(),
    };
    let first = text.lines().next().unwrap_or("").trim();
    let mut out: String = first.chars().take(200).collect();
    if first.chars().count() > 200 || text.lines().nth(1).is_some() {
        out.push('…');
    }
    out
}

/// Passes everything to the session's own UI and records tool steps and approvals on the way.
pub(crate) struct Recording<'a> {
    pub(crate) inner: &'a mut dyn AgentIo,
    pub(crate) rec: &'a Recorder,
    pub(crate) conversation: String,
    /// When saving is on: a copy of the conversation, saved after every finished step.
    pub(crate) saver: Option<crate::transcript::Transcript>,
}

impl AgentIo for Recording<'_> {
    fn event(&mut self, ev: &AgentEvent) {
        match ev {
            AgentEvent::ToolStart { name, subject, .. } => self.rec.record(
                "tool.started",
                &self.conversation,
                json!({ "tool": name, "subject": subject_text(subject) }),
            ),
            AgentEvent::ToolEnd { name, is_error, output, .. } => self.rec.record(
                "tool.finished",
                &self.conversation,
                json!({ "tool": name, "ok": !is_error, "lines": output.lines().count() }),
            ),
            AgentEvent::Notice { notice } if notice.kind.security() => self.rec.record(
                "tool.guard",
                &self.conversation,
                json!({ "kind": notice.kind, "tool": notice.tool, "subject": notice.subject, "detail": notice.detail }),
            ),
            AgentEvent::Retry { attempt, wait_secs, .. } => self.rec.record(
                "request.retry",
                &self.conversation,
                json!({ "attempt": attempt, "wait_secs": wait_secs }),
            ),
            _ => {}
        }
        self.inner.event(ev);
    }

    fn checkpoint(&mut self, messages: &[nasaq_domain::Message], usage: nasaq_domain::Usage) {
        if let Some(t) = &mut self.saver {
            t.messages = messages.to_vec();
            t.usage = usage;
            // A failed save shows when the request ends (Session::persist); don't stop the work.
            let _ = t.save();
        }
        self.inner.checkpoint(messages, usage);
    }

    fn approve<'a>(&'a mut self, req: &'a ApprovalRequest) -> BoxFuture<'a, Approval> {
        Box::pin(async move {
            let answer = self.inner.approve(req).await;
            let decision = match &answer {
                Approval::Once => "once",
                Approval::Always => "always",
                Approval::Deny { feedback: None } => "deny",
                Approval::Deny { feedback: Some(_) } => "deny_with_feedback",
            };
            self.rec.record(
                "approval.decided",
                &self.conversation,
                json!({ "tool": req.tool, "subject": subject_text(&req.subject), "decision": decision }),
            );
            answer
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_and_multi_line_subjects_are_shortened() {
        assert_eq!(subject_text(&Subject::Command("cargo test".into())), "cargo test");
        assert_eq!(subject_text(&Subject::Command("a\nb".into())), "a…");
        assert_eq!(subject_text(&Subject::Path("x".repeat(300))).chars().count(), 201);
        assert_eq!(subject_text(&Subject::None), "");
    }

    #[test]
    fn off_records_nothing_and_never_warns() {
        let rec = Recorder::open(Path::new("/nowhere"), false);
        rec.record("tool.started", "c1", json!({}));
        assert!(rec.take_warning().is_none());
    }
}
