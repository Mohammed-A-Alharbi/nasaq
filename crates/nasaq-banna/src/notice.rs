//! When a run needs a person (ADR 0028): the protocol messages that mean so become a
//! [`Notice`], sent as `run_notice` and, when the person's settings allow it, shown by the OS
//! ([`crate::ExecHost::notify`]). Pure code over the messages; nothing here shows anything.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures_util::future::BoxFuture;
use nasaq_domain::NewEvent;
use nasaq_intake::state::ProjectState;
use nasaq_policy::{Mode, Policy};
use serde::Serialize;
use serde_json::{Value, json};

use crate::run::now;
use crate::{Approval, ApprovalRequest, BuilderModel, ExecHost, ReviewAnswer};

/// The kinds of notice, in the order the settings list them.
pub const KINDS: [&str; 10] =
    ["gate", "review", "approval", "budget", "blocked", "paused", "review_day", "delivery", "finished", "failed"];

/// Something a person should know about a run now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Notice {
    /// Stable across replays: `<run>:<kind>:<brick or ->:<n>`, `n` the cause's `live_seq` or `unix`.
    pub id: String,
    pub run: String,
    pub brick: Option<String>,
    /// One of [`KINDS`].
    pub kind: String,
    /// The `type` of the message that caused it (`run` or `delivery` for `failed`).
    pub source: String,
    pub title: String,
    pub body: String,
    pub unix: u64,
}

fn one_line(s: &str, max: usize) -> String {
    let first = s.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    let red = nasaq_mudaqqiq::secrets::redact(first);
    let mut out: String = red.chars().take(max).collect();
    if red.chars().count() > max {
        out.push('…');
    }
    out
}

/// The notice `msg` (a live or engine message) calls for, if any.
pub fn from_message(msg: &Value) -> Option<Notice> {
    let run = msg["run"].as_str().or_else(|| msg["run"]["id"].as_str())?.to_string();
    let brick = msg["brick"].as_str().map(String::from);
    let b = brick.clone().unwrap_or_default();
    let (kind, title, body) = match msg["type"].as_str()? {
        "brick_gate" if msg["gate"]["status"] == "awaiting" => match msg["gate"]["gate"].as_str()? {
            "review" => ("review", format!("NASAQ · {run} needs a review"), format!("{b} waits for your review.")),
            g => (
                "gate",
                format!("NASAQ · {run} needs your approval"),
                format!("{b} waits for you at {}.", g.replace('_', " ")),
            ),
        },
        "build_step" if msg["step"]["kind"] == "approval" => (
            "approval",
            format!("NASAQ · {run} asks before a step"),
            format!(
                "{b}: the builder asks to run {} ({}).",
                msg["step"]["tool"].as_str().unwrap_or("a tool"),
                one_line(msg["step"]["subject"].as_str().unwrap_or(""), 80)
            ),
        ),
        "run_budget" if matches!(msg["threshold"].as_str(), Some("pause_80" | "stop_100")) => {
            let spent =
                msg["budget"]["spent_usd"].as_f64().unwrap_or(0.0) + msg["budget"]["live_usd"].as_f64().unwrap_or(0.0);
            let cap = msg["budget"]["cap_usd"].as_f64().unwrap_or(0.0);
            let what = if msg["threshold"] == "stop_100" { "is spent" } else { "is 80 % spent" };
            (
                "budget",
                format!("NASAQ · {run} budget"),
                format!("The ${cap:.2} cap {what} (${spent:.2}): decide how to go on."),
            )
        }
        "brick_state" if msg["to"] == "blocked" => (
            "blocked",
            format!("NASAQ · {run}: a brick is blocked"),
            format!("{b} is blocked: {}", one_line(msg["reason"].as_str().unwrap_or("see the run"), 160)),
        ),
        "run" => {
            let r = &msg["run"];
            match msg["change"].as_str()? {
                "paused" if r["pause"]["by"] == "code" && r["pause"]["reason"] == "provider" => (
                    "paused",
                    format!("NASAQ · {run} paused"),
                    one_line(r["pause"]["note"].as_str().unwrap_or("the run paused"), 160),
                ),
                "next_day" => {
                    let held = r["cycle"]["held"].as_array().map_or(0, Vec::len);
                    let per_day = r["review"]["minutes_per_day"].as_u64().unwrap_or(0);
                    let at = r["cycle"]["resume_unix"].as_u64().map(crate::reviews::day).unwrap_or_default();
                    (
                        "review_day",
                        format!("NASAQ · {run} goes on tomorrow"),
                        format!(
                            "Today's {per_day} review minutes are used: {held} brick{} wait{} for {at} 00:00 UTC.",
                            if held == 1 { "" } else { "s" },
                            if held == 1 { "s" } else { "" }
                        ),
                    )
                }
                "finished" => match r["status"].as_str()? {
                    "done" => ("finished", format!("NASAQ · {run} finished"), "Every brick is done.".to_string()),
                    s @ ("blocked" | "failed") => {
                        ("failed", format!("NASAQ · {run} ended {s}"), "Some bricks need you: see the run.".to_string())
                    }
                    _ => return None,
                },
                _ => return None,
            }
        }
        "delivery" => match msg["change"].as_str()? {
            "opened" if msg["delivery"]["status"] == "awaiting" => (
                "delivery",
                format!("NASAQ · {run} is ready to deliver"),
                format!(
                    "Merge it into {} or open a pull request.",
                    msg["delivery"]["target"].as_str().unwrap_or("its target")
                ),
            ),
            c @ ("conflict" | "failed") => (
                "failed",
                format!("NASAQ · {run} delivery {c}"),
                one_line(msg["delivery"]["error"].as_str().unwrap_or("see the delivery"), 160),
            ),
            _ => return None,
        },
        _ => return None,
    };
    let unix = now();
    let n = msg["live_seq"].as_u64().unwrap_or(unix);
    let id = format!("{run}:{kind}:{}:{n}", brick.as_deref().unwrap_or("-"));
    let source = msg["type"].as_str().unwrap_or_default().to_string();
    Some(Notice { id, run, brick, kind: kind.into(), source, title, body, unix })
}

/// The `run_notice` message for `n`; `os` is what the OS notification did (`shown`, `off`,
/// `unavailable`).
pub fn message(n: &Notice, os: &str) -> Value {
    json!({ "type": "run_notice", "id": n.id, "source": n.source, "run": n.run, "brick": n.brick, "kind": n.kind, "title": n.title,
            "body": n.body, "unix": n.unix, "os": os })
}

/// Whether `kind` is on for the `notify` setting `setting` (`on`, `off`, or kinds separated by
/// commas: only those).
pub fn enabled(setting: Option<&str>, kind: &str) -> bool {
    match setting.map(|s| s.trim().to_ascii_lowercase()) {
        None => true,
        Some(s) if s.is_empty() || s == "on" || s == "all" => true,
        Some(s) if s == "off" || s == "none" => false,
        Some(s) => s.split(',').any(|k| k.trim() == kind),
    }
}

/// Whether `value` is a valid `notify` setting.
pub fn valid(value: &str) -> bool {
    let v = value.trim().to_ascii_lowercase();
    matches!(v.as_str(), "on" | "off" | "all" | "none") || v.split(',').all(|k| KINDS.contains(&k.trim()))
}

/// The interface sound a run message calls for (brand/sounds/README.md): `approval_needed` when
/// a brick or gate waits for the person, `run_complete` when the run is done or ready to deliver,
/// `error` when it failed, `warning` for the budget and other pauses, `checkpoint` when a brick is
/// merged (`brick_state` to `done`).
pub fn sound_for(msg: &Value, notice: Option<&Notice>) -> Option<&'static str> {
    if let Some(n) = notice {
        return match n.kind.as_str() {
            "gate" | "review" | "approval" => Some("approval_needed"),
            "delivery" | "finished" => Some("run_complete"),
            "failed" => Some("error"),
            "budget" | "blocked" | "paused" => Some("warning"),
            _ => None,
        };
    }
    (msg["type"] == "brick_state" && msg["to"] == "done").then_some("checkpoint")
}

/// Sends `run_notice` (and an OS notification through `host`) for `msg` when it needs a person,
/// recorded as `run.notice`, and plays the sound it calls for through `host`; returns the
/// `run_notice` message, if any.
pub fn handle(host: &dyn ExecHost, root: &Path, msg: &Value) -> Option<Value> {
    let n = from_message(msg);
    if let Some(name) = sound_for(msg, n.as_ref()) {
        host.sound(root, name);
    }
    let n = n?;
    let os = host.notify(root, &n);
    let mut ev = NewEvent::new("run.notice")
        .payload(json!({ "id": n.id, "run": n.run, "brick": n.brick, "kind": n.kind, "os": os }));
    if let Some(b) = &n.brick {
        ev = ev.node(b.clone());
    }
    host.log(root, ev);
    Some(message(&n, &os))
}

/// `host` with notices: every message that needs a person is followed by its `run_notice`. For
/// runs advanced in this process (single runs, deliveries decided here); a waves run's host sends
/// them from its live log instead.
pub fn noticing(root: &Path, host: Arc<dyn ExecHost>) -> Arc<dyn ExecHost> {
    Arc::new(Noticing { root: root.to_path_buf(), inner: host })
}

struct Noticing {
    root: PathBuf,
    inner: Arc<dyn ExecHost>,
}

impl ExecHost for Noticing {
    fn snapshot<'a>(&'a self, root: &'a Path) -> BoxFuture<'a, Result<ProjectState, String>> {
        self.inner.snapshot(root)
    }
    fn connect<'a>(&'a self, binding: &'a str) -> BoxFuture<'a, Result<BuilderModel, String>> {
        self.inner.connect(binding)
    }
    fn review<'a>(
        &'a self,
        root: &'a Path,
        binding: &'a str,
        input: String,
    ) -> BoxFuture<'a, Result<ReviewAnswer, String>> {
        self.inner.review(root, binding, input)
    }
    fn models(&self, root: &Path) -> Vec<String> {
        self.inner.models(root)
    }
    fn policy(&self, root: &Path, mode: Mode) -> Result<Policy, String> {
        self.inner.policy(root, mode)
    }
    fn emit(&self, msg: Value) {
        let extra = handle(self.inner.as_ref(), &self.root, &msg);
        self.inner.emit(msg);
        if let Some(m) = extra {
            self.inner.emit(m);
        }
    }
    fn log(&self, root: &Path, ev: NewEvent) {
        self.inner.log(root, ev);
    }
    fn approve<'a>(
        &'a self,
        run: &'a str,
        brick: &'a str,
        id: &'a str,
        req: &'a ApprovalRequest,
    ) -> BoxFuture<'a, Approval> {
        self.inner.approve(run, brick, id, req)
    }
    fn broker(&self, root: &Path) -> Option<Arc<dyn nasaq_tools::Broker>> {
        self.inner.broker(root)
    }
    fn connection(&self, id: &str) -> Option<std::collections::BTreeMap<String, String>> {
        self.inner.connection(id)
    }
    fn container_runtime<'a>(&'a self) -> BoxFuture<'a, Option<(String, Arc<dyn nasaq_tools::sandbox::Runtime>)>> {
        self.inner.container_runtime()
    }
    fn notify(&self, root: &Path, notice: &Notice) -> String {
        self.inner.notify(root, notice)
    }
    fn sound(&self, root: &Path, name: &str) -> String {
        self.inner.sound(root, name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_that_need_a_person_become_notices() {
        let kind = |m: Value| from_message(&m).map(|n| n.kind);
        let gate = |g: &str, s: &str| json!({ "type": "brick_gate", "run": "RUN-0001", "brick": "1.1.1.1", "gate": { "gate": g, "status": s } });
        assert_eq!(kind(gate("review", "awaiting")).as_deref(), Some("review"));
        assert_eq!(kind(gate("approve_after", "awaiting")).as_deref(), Some("gate"));
        assert_eq!(kind(gate("review", "approved")), None, "a decided gate needs nobody");
        let blocked = json!({ "type": "brick_state", "run": "RUN-0001", "brick": "1.1.1.2", "to": "blocked",
                              "reason": "the key is sk-ant-api03-abcdefghijklmnopqrstuvwxyz012345\nmore" });
        let n = from_message(&blocked).unwrap();
        assert_eq!(n.kind, "blocked");
        assert!(!n.body.contains("abcdefghijklmnop") && !n.body.contains("more"), "{}", n.body);
        assert_eq!(kind(json!({ "type": "brick_state", "run": "R", "brick": "b", "to": "done" })), None);
        assert_eq!(
            kind(json!({ "type": "run_budget", "run": "R", "threshold": "pause_80", "budget": {} })).as_deref(),
            Some("budget")
        );
        assert_eq!(kind(json!({ "type": "run_budget", "run": "R", "threshold": "raised", "budget": {} })), None);
        let run = |change: &str, r: Value| json!({ "type": "run", "change": change, "run": r });
        assert_eq!(kind(run("finished", json!({ "id": "R", "status": "done" }))).as_deref(), Some("finished"));
        assert_eq!(kind(run("finished", json!({ "id": "R", "status": "blocked" }))).as_deref(), Some("failed"));
        assert_eq!(
            kind(run("paused", json!({ "id": "R", "pause": { "by": "user:local", "reason": "person" } }))),
            None
        );
        assert_eq!(
            kind(run("paused", json!({ "id": "R", "pause": { "by": "code", "reason": "provider" } }))).as_deref(),
            Some("paused")
        );
        let n = from_message(&run(
            "next_day",
            json!({ "id": "R", "review": { "minutes_per_day": 90 },
                                                       "cycle": { "held": ["a"], "resume_unix": 1766448000 } }),
        ))
        .unwrap();
        assert_eq!(n.kind, "review_day");
        assert!(n.body.contains("90 review minutes") && n.body.contains("1 brick waits for 2025-12-23"), "{}", n.body);
        let d = |c: &str, s: &str| json!({ "type": "delivery", "run": "R", "change": c, "delivery": { "status": s, "target": "main" } });
        assert_eq!(kind(d("opened", "awaiting")).as_deref(), Some("delivery"));
        assert_eq!(kind(d("opened", "delivered")), None, "auto-delivery needs nobody");
        assert_eq!(kind(d("failed", "failed")).as_deref(), Some("failed"));
        assert_eq!(
            kind(json!({ "type": "run_notice", "run": "R", "kind": "review" })),
            None,
            "never a notice of a notice"
        );
        let m = message(&from_message(&gate("review", "awaiting")).unwrap(), "off");
        assert_eq!(
            (m["type"].as_str(), m["os"].as_str(), m["brick"].as_str()),
            (Some("run_notice"), Some("off"), Some("1.1.1.1"))
        );
        assert_eq!(m["source"], "brick_gate");
        // The id comes from the cause's place in the live log: a replay gives the same one.
        let mut seq = gate("review", "awaiting");
        seq["live_seq"] = json!(41);
        assert_eq!(from_message(&seq).unwrap().id, "RUN-0001:review:1.1.1.1:41");
        let fd = from_message(&d("failed", "failed")).unwrap();
        let fr = from_message(&run("finished", json!({ "id": "R", "status": "failed" }))).unwrap();
        assert_eq!((fd.source.as_str(), fr.source.as_str()), ("delivery", "run"), "failed says what failed");
    }

    #[test]
    fn the_run_host_plays_the_sound_a_message_calls_for() {
        let host = crate::builder::guard_tests::Host::default();
        let root = Path::new(".");
        let msgs = [
            json!({ "type": "brick_gate", "run": "R", "brick": "1.1.1.1", "gate": { "gate": "review", "status": "awaiting" } }),
            json!({ "type": "build_step", "run": "R", "brick": "1.1.1.1", "step": { "kind": "approval", "tool": "shell_run" } }),
            json!({ "type": "brick_state", "run": "R", "brick": "1.1.1.1", "from": "integrating", "to": "done" }),
            json!({ "type": "run_budget", "run": "R", "threshold": "pause_80", "budget": {} }),
            json!({ "type": "run", "change": "finished", "run": { "id": "R", "status": "done" } }),
            json!({ "type": "run", "change": "finished", "run": { "id": "R", "status": "failed" } }),
            json!({ "type": "delivery", "run": "R", "change": "opened", "delivery": { "status": "awaiting", "target": "main" } }),
            json!({ "type": "brick_state", "run": "R", "brick": "1.1.1.2", "to": "verifying" }),
        ];
        for m in &msgs {
            handle(&host, root, m);
        }
        assert_eq!(
            *host.sounds.lock().unwrap(),
            ["approval_needed", "approval_needed", "checkpoint", "warning", "run_complete", "error", "run_complete"],
            "a quiet message plays nothing"
        );
        assert_eq!(host.emitted.lock().unwrap().len(), 0, "handle returns the notice; the caller sends it");
    }

    #[test]
    fn the_setting_picks_kinds() {
        assert!(enabled(None, "review") && enabled(Some("on"), "failed"));
        assert!(!enabled(Some("off"), "review"));
        assert!(enabled(Some("review, delivery"), "delivery") && !enabled(Some("review,delivery"), "budget"));
        assert!(valid("off") && valid("review,delivery") && !valid("sometimes"));
    }
}
