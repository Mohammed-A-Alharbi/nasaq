use std::collections::VecDeque;
use std::sync::Mutex;

use serde_json::json;
use tokio::sync::mpsc;

use super::*;

/// Replays one scripted reply per model call and records the requests.
struct Scripted {
    replies: Mutex<VecDeque<Vec<StreamEvent>>>,
    requests: Mutex<Vec<ChatRequest>>,
}

impl Scripted {
    fn new(replies: Vec<Vec<StreamEvent>>) -> Self {
        Self { replies: Mutex::new(replies.into()), requests: Mutex::new(Vec::new()) }
    }
}

impl Model for Scripted {
    fn stream<'a>(&'a self, req: &'a ChatRequest) -> BoxFuture<'a, Result<EventStream, GatewayError>> {
        self.requests.lock().unwrap().push(req.clone());
        let reply = self.replies.lock().unwrap().pop_front().expect("model called more often than scripted");
        Box::pin(async move {
            let (tx, rx) = mpsc::channel(64);
            for ev in reply {
                tx.send(Ok(ev)).await.unwrap();
            }
            tx.send(Ok(StreamEvent::Done { stop_reason: None })).await.unwrap();
            Ok(rx)
        })
    }
}

fn call(id: &str, name: &str, args: Value) -> StreamEvent {
    StreamEvent::ToolCall { id: id.into(), name: name.into(), arguments: args }
}

fn say(text: &str) -> StreamEvent {
    StreamEvent::TextDelta { text: text.into() }
}

struct TestIo {
    answers: VecDeque<Approval>,
    asked: Vec<ApprovalRequest>,
    events: Vec<AgentEvent>,
    /// Message counts at each checkpoint.
    checkpoints: Vec<usize>,
}

impl TestIo {
    fn answering(answers: Vec<Approval>) -> Self {
        Self { answers: answers.into(), asked: vec![], events: vec![], checkpoints: vec![] }
    }
}

impl AgentIo for TestIo {
    fn event(&mut self, ev: &AgentEvent) {
        self.events.push(ev.clone());
    }
    fn approve<'a>(&'a mut self, req: &'a ApprovalRequest) -> BoxFuture<'a, Approval> {
        self.asked.push(req.clone());
        let a = self.answers.pop_front().expect("unexpected approval request");
        Box::pin(async move { a })
    }
    fn checkpoint(&mut self, messages: &[Message], _usage: Usage) {
        self.checkpoints.push(messages.len());
    }
}

fn agent(dir: &tempfile::TempDir, mode: Mode, replies: Vec<Vec<StreamEvent>>) -> Agent<Scripted> {
    let cfg = AgentConfig {
        model: "test".into(),
        max_tokens: 100,
        max_turns: 10,
        system: "sys".into(),
        tools_enabled: true,
        finish_tool: None,
        limits: Limits::default(),
    };
    Agent::new(Scripted::new(replies), cfg, Policy::defaults(mode), ToolContext::new(dir.path()).unwrap())
}

#[tokio::test]
async fn approved_write_runs_then_completes() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = agent(
        &dir,
        Mode::Ask,
        vec![
            vec![say("Creating it."), call("c1", "fs_write", json!({"path": "hello.txt", "content": "hi"}))],
            vec![say("Done.")],
        ],
    );
    let mut io = TestIo::answering(vec![Approval::Once]);
    let reason = a.run("make hello.txt", &mut io).await.unwrap();

    assert_eq!(reason, StopReason::Completed);
    assert_eq!(std::fs::read_to_string(dir.path().join("hello.txt")).unwrap(), "hi");
    assert_eq!(io.asked.len(), 1);
    assert_eq!(io.asked[0].subject, Subject::Path("hello.txt".into()));
    let roles: Vec<Role> = a.messages.iter().map(|m| m.role).collect();
    assert_eq!(roles, [Role::User, Role::Assistant, Role::User, Role::Assistant]);
    assert!(matches!(&a.messages[2].parts[0], Part::ToolResult { call_id, is_error: false, .. } if call_id == "c1"));
    // The system prompt goes first in every request.
    let reqs = a.model.requests.lock().unwrap();
    assert_eq!(reqs[0].messages[0].role, Role::System);
    assert_eq!(reqs.len(), 2);
}

#[tokio::test]
async fn denied_write_is_reported_to_model() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = agent(
        &dir,
        Mode::Ask,
        vec![vec![call("c1", "fs_write", json!({"path": "x.txt", "content": "x"}))], vec![say("OK, not writing.")]],
    );
    let mut io = TestIo::answering(vec![Approval::Deny { feedback: Some("use y.txt".into()) }]);
    a.run("write x", &mut io).await.unwrap();
    assert!(!dir.path().join("x.txt").exists());
    match &a.messages[2].parts[0] {
        Part::ToolResult { is_error, content, .. } => {
            assert!(is_error);
            assert!(content.contains("use y.txt"));
        }
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn plan_mode_offers_only_read_tools_and_blocks_writes() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = agent(
        &dir,
        Mode::Plan,
        vec![vec![call("c1", "shell_run", json!({"command": "echo hi"}))], vec![say("Plan: …")]],
    );
    let mut io = TestIo::answering(vec![]);
    a.run("plan it", &mut io).await.unwrap();
    let reqs = a.model.requests.lock().unwrap();
    let offered: Vec<&str> = reqs[0].tools.iter().map(|t| t.name.as_str()).collect();
    assert!(offered.contains(&"fs_read") && !offered.contains(&"fs_write") && !offered.contains(&"shell_run"));
    assert!(
        matches!(&a.messages[2].parts[0], Part::ToolResult { is_error: true, content, .. } if content.contains("plan mode"))
    );
}

#[tokio::test]
async fn always_approval_is_remembered() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = agent(
        &dir,
        Mode::Ask,
        vec![
            vec![call("c1", "fs_write", json!({"path": "a.txt", "content": "1"}))],
            vec![call("c2", "fs_write", json!({"path": "b.txt", "content": "2"}))],
            vec![say("done")],
        ],
    );
    let mut io = TestIo::answering(vec![Approval::Always]);
    a.run("two files", &mut io).await.unwrap();
    assert_eq!(io.asked.len(), 1);
    assert!(dir.path().join("b.txt").exists());
}

#[tokio::test]
async fn repeated_failure_stops_the_loop() {
    let dir = tempfile::tempdir().unwrap();
    let bad = || vec![call("c", "fs_read", json!({"path": "missing.txt"}))];
    let mut a = agent(&dir, Mode::Ask, vec![bad(), bad(), bad(), vec![say("never reached")]]);
    let mut io = TestIo::answering(vec![]);
    assert_eq!(a.run("read it", &mut io).await.unwrap(), StopReason::RepeatedFailure);
}

#[tokio::test]
async fn unknown_tool_and_events() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = agent(&dir, Mode::Ask, vec![vec![call("c1", "nope", json!({}))], vec![say("sorry")]]);
    let mut io = TestIo::answering(vec![]);
    a.run("x", &mut io).await.unwrap();
    assert!(
        matches!(&a.messages[2].parts[0], Part::ToolResult { is_error: true, content, .. } if content.contains("unknown tool"))
    );
    assert!(matches!(io.events.last(), Some(AgentEvent::Finished { reason: StopReason::Completed })));
}

#[test]
fn recover_interrupted_closes_open_tool_calls() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = agent(&dir, Mode::Ask, vec![]);
    a.messages.push(Message::user("do it"));
    a.messages.push(Message {
        role: Role::Assistant,
        parts: vec![Part::ToolCall { id: "c1".into(), name: "shell_run".into(), arguments: json!({}) }],
    });
    a.recover_interrupted();
    assert_eq!(a.messages.len(), 4);
    assert!(matches!(&a.messages[2].parts[0], Part::ToolResult { call_id, is_error: true, .. } if call_id == "c1"));
    assert_eq!(a.messages[3].role, Role::Assistant);

    // A request the model never answered also ends with an assistant note.
    a.messages.push(Message::user("next"));
    a.recover_interrupted();
    assert_eq!(a.messages.last().unwrap().role, Role::Assistant);
}

#[tokio::test]
async fn each_step_is_checkpointed_and_a_resumed_request_keeps_turns_alternating() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = agent(
        &dir,
        Mode::Auto,
        vec![
            vec![call("c1", "fs_write", json!({"path": "a.txt", "content": "a"}))],
            vec![call("c2", "fs_write", json!({"path": "b.txt", "content": "b"}))],
            vec![say("Done.")],
        ],
    );
    let mut io = TestIo::answering(vec![]);
    a.run("write two files", &mut io).await.unwrap();
    assert_eq!(io.checkpoints, [3, 5], "saved after each model reply and its tool results");

    // A process stopped after the first step resumes from the checkpoint: its last message holds
    // tool results, so "continue" joins it instead of making two user turns in a row.
    let mut b = agent(&dir, Mode::Auto, vec![vec![say("Finished.")]]);
    b.messages = a.messages[..3].to_vec();
    b.run("continue", &mut TestIo::answering(vec![])).await.unwrap();
    let roles: Vec<Role> = b.messages.iter().map(|m| m.role).collect();
    assert_eq!(roles, [Role::User, Role::Assistant, Role::User, Role::Assistant]);
    assert!(matches!(b.messages[2].parts.last(), Some(Part::Text { text }) if text == "continue"));
}

/// A finish tool that accepts any object with a `summary`.
struct Report;

impl Tool for Report {
    fn spec(&self) -> nasaq_domain::ToolSpec {
        nasaq_domain::ToolSpec {
            name: "brick_report".into(),
            description: "hand over".into(),
            input_schema: json!({"type": "object"}),
        }
    }
    fn capability(&self) -> Capability {
        Capability::Read
    }
    fn subject(&self, _args: &Value, _ctx: &ToolContext) -> Subject {
        Subject::None
    }
    fn execute<'a>(&'a self, args: Value, _ctx: &'a ToolContext) -> BoxFuture<'a, ToolOutput> {
        Box::pin(async move {
            if args.get("summary").is_some() { ToolOutput::ok("received") } else { ToolOutput::err("needs summary") }
        })
    }
}

#[tokio::test]
async fn the_finish_tool_ends_the_run_only_when_it_accepts_the_call() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = agent(
        &dir,
        Mode::Auto,
        vec![
            vec![call("c1", "brick_report", json!({}))],
            vec![call("c2", "brick_report", json!({"summary": "done"}))],
            vec![say("never reached")],
        ],
    );
    a.cfg.finish_tool = Some("brick_report".into());
    a.add_tool(Box::new(Report));
    let mut io = TestIo::answering(vec![]);
    assert_eq!(a.run("build it", &mut io).await.unwrap(), StopReason::Handover);
    assert_eq!(a.turns, 2);
    assert_eq!(a.model.requests.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn the_cost_cap_and_the_deadline_stop_before_the_next_call() {
    let dir = tempfile::tempdir().unwrap();
    let step = || {
        vec![
            call("c", "fs_write", json!({"path": "a.txt", "content": "a"})),
            StreamEvent::Usage { usage: Usage { input_tokens: 1_000_000, output_tokens: 0, ..Usage::default() } },
        ]
    };
    let mut a = agent(&dir, Mode::Auto, vec![step(), step(), step()]);
    a.cfg.limits.price = Some(nasaq_providers::Price {
        input: 1.0,
        output: 5.0,
        cached_input: None,
        cache_write_input: None,
        long_context: None,
    });
    a.cfg.limits.max_cost_usd = Some(1.5);
    let mut io = TestIo::answering(vec![]);
    assert_eq!(a.run("go", &mut io).await.unwrap(), StopReason::CostCap);
    assert!((a.cost_usd - 2.0).abs() < 1e-9, "{}", a.cost_usd);

    let mut b = agent(&dir, Mode::Auto, vec![]);
    b.cfg.limits.deadline = Some(std::time::Instant::now());
    assert_eq!(b.run("go", &mut TestIo::answering(vec![])).await.unwrap(), StopReason::TimeLimit);
    assert_eq!(b.turns, 0);
}

#[tokio::test]
async fn long_sessions_are_compressed_before_the_limit_and_cache_use_is_counted() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("big.txt"), "line of output\n".repeat(4000)).unwrap();
    let read = |i: usize| {
        vec![
            call(&format!("r{i}"), "fs_read", json!({"path": "big.txt"})),
            StreamEvent::Usage {
                usage: Usage { input_tokens: 1000, cached_input_tokens: 800, cache_reported: true, ..Usage::default() },
            },
        ]
    };
    let mut replies: Vec<Vec<StreamEvent>> = (0..8).map(read).collect();
    // A local model: no cache counts, so they stay unknown for this call.
    replies.push(vec![say("Done."), StreamEvent::Usage { usage: Usage { input_tokens: 50, ..Usage::default() } }]);
    let mut a = agent(&dir, Mode::Auto, replies);
    a.cfg.limits.compact = Some(crate::Compaction { at_tokens: 40_000, to_tokens: 20_000, keep_steps: 2 });
    let mut io = TestIo::answering(vec![]);
    assert_eq!(a.run("read it again and again", &mut io).await.unwrap(), StopReason::Completed);

    let compacted: Vec<&Notice> = io
        .events
        .iter()
        .filter_map(|e| match e {
            AgentEvent::Notice { notice } if notice.kind == NoticeKind::Compacted => Some(notice),
            _ => None,
        })
        .collect();
    assert!(!compacted.is_empty(), "the conversation passed the limit");
    let reqs = a.model.requests.lock().unwrap();
    let sizes: Vec<u64> = reqs.iter().map(|r| compact::estimate(0, &r.messages)).collect();
    assert!(sizes.iter().all(|s| *s < 40_000 + 20_000), "{sizes:?}");
    // The system prompt and the task open every request: the stable prefix caches read.
    assert!(reqs.iter().all(|r| r.messages[0].text() == "sys" && r.messages[1].text() == "read it again and again"));
    let cache = a.cache.unwrap();
    assert_eq!((cache.calls, cache.input_tokens, cache.read_tokens), (8, 8000, 6400));
    assert_eq!(a.usage.input_tokens, 8050);
}
