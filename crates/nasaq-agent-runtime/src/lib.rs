//! The agent turn loop (plan §12.2): call the model, run the tools it asks
//! for through the policy engine and approvals, feed results back, repeat
//! until the model stops calling tools or a budget runs out.

pub mod compact;
mod prompt;

use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::future::BoxFuture;
use nasaq_domain::{CacheUse, Capability, ChatRequest, Message, Part, Role, StreamEvent, Subject, Usage, Value};
use nasaq_model_gateway::{EventStream, GatewayError, stream_chat};
use nasaq_policy::{Decision, Mode, Policy};
use nasaq_providers::{Connection, Price};
use nasaq_tools::{Todo, Tool, ToolContext, ToolOutput, ToolRegistry};
use serde::Serialize;

pub use compact::{Compacted, Compaction};
pub use prompt::{MAX_PROJECT_CHARS, PROJECT_FILES, system_prompt};

/// Anything that can stream a chat completion. The real one is
/// [`GatewayModel`]; tests use a scripted model.
pub trait Model: Send + Sync {
    fn stream<'a>(&'a self, req: &'a ChatRequest) -> BoxFuture<'a, Result<EventStream, GatewayError>>;
}

impl<T: Model + ?Sized> Model for Arc<T> {
    fn stream<'a>(&'a self, req: &'a ChatRequest) -> BoxFuture<'a, Result<EventStream, GatewayError>> {
        (**self).stream(req)
    }
}

/// A model reached through the provider gateway.
pub struct GatewayModel {
    pub http: reqwest::Client,
    pub conn: Connection<'static>,
}

impl Model for GatewayModel {
    fn stream<'a>(&'a self, req: &'a ChatRequest) -> BoxFuture<'a, Result<EventStream, GatewayError>> {
        Box::pin(stream_chat(&self.http, &self.conn, req))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StopReason {
    /// The model finished without asking for more tools.
    Completed,
    MaxTurns,
    /// The same failing call was repeated; stopped to avoid a loop.
    RepeatedFailure,
    /// The model called the finish tool ([`AgentConfig::finish_tool`]) and it accepted the call.
    Handover,
    /// The spend reached [`Limits::max_cost_usd`].
    CostCap,
    /// The wall clock passed [`Limits::deadline`].
    TimeLimit,
}

impl StopReason {
    /// The reason's name, as sent and stored.
    pub fn name(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::MaxTurns => "max_turns",
            Self::RepeatedFailure => "repeated_failure",
            Self::Handover => "handover",
            Self::CostCap => "cost_cap",
            Self::TimeLimit => "time_limit",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AgentEvent {
    TextDelta {
        text: String,
    },
    ToolStart {
        id: String,
        name: String,
        subject: Subject,
    },
    ToolEnd {
        id: String,
        name: String,
        is_error: bool,
        output: String,
    },
    Todos {
        todos: Vec<Todo>,
    },
    Usage {
        usage: Usage,
    },
    Retry {
        attempt: u32,
        wait_secs: u64,
        error: String,
    },
    /// Something the run's record must show: a denial, an approval decision, an injection or a
    /// secret found in a tool's output, a compression of the conversation.
    Notice {
        notice: Notice,
    },
    Finished {
        reason: StopReason,
    },
}

/// What a [`Notice`] is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NoticeKind {
    /// A policy rule refused the call; it didn't run.
    Denied,
    /// The tool refused the call (outside the brick's touch set, NASAQ's own records).
    Refused,
    /// A person was asked and allowed it.
    Approved,
    /// A person was asked and said no (or nobody could be asked).
    Declined,
    /// The output held text written as instructions to an agent; it was marked as data.
    Injection,
    /// The output held a secret; it was hidden before the model saw it.
    Redacted,
    /// Old tool output was cut to stay within the context limit.
    Compacted,
}

impl NoticeKind {
    /// Whether the notice is about security (denials, approvals, injections, secrets).
    pub fn security(self) -> bool {
        self != Self::Compacted
    }
}

/// One entry of a run's security and context record.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Notice {
    pub kind: NoticeKind,
    /// The tool call it is about, if any.
    pub tool: Option<String>,
    pub call_id: Option<String>,
    /// The call's path or command, cut to 300 characters.
    pub subject: String,
    /// Why, or what was found.
    pub detail: String,
}

fn subject_text(s: &Subject) -> String {
    let t = match s {
        Subject::None => "",
        Subject::Path(p) => p,
        Subject::Command(c) => c,
    };
    t.chars().take(300).collect()
}

#[derive(Debug, Clone)]
pub struct ApprovalRequest {
    pub tool: String,
    pub subject: Subject,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Approval {
    Once,
    /// Allow this and matching calls for the rest of the session.
    Always,
    Deny {
        feedback: Option<String>,
    },
}

/// The UI side of a run: shows events and answers approval requests.
pub trait AgentIo: Send {
    fn event(&mut self, ev: &AgentEvent);
    fn approve<'a>(&'a mut self, req: &'a ApprovalRequest) -> BoxFuture<'a, Approval>;
    /// The conversation after each finished step (a model reply and its tool results), so it can
    /// be saved while a request is still running and resumed if the process is stopped.
    fn checkpoint(&mut self, _messages: &[Message], _usage: Usage) {}
    /// After each step that ran tools, once its results are in the conversation: the builder
    /// commits a checkpoint here. The loop waits for it.
    fn after_step<'a>(&'a mut self, _messages: &'a [Message]) -> BoxFuture<'a, ()> {
        Box::pin(async {})
    }
}

/// Limits beyond the turn count, checked before every model call.
#[derive(Debug, Clone, Default)]
pub struct Limits {
    /// Stop once the spend reaches this many USD (needs [`Limits::price`]).
    pub max_cost_usd: Option<f64>,
    /// The model's price, to meter the spend of each call.
    pub price: Option<Price>,
    /// Stop once this moment has passed.
    pub deadline: Option<Instant>,
    /// Compress old tool output before the conversation passes this ([`compact`]).
    pub compact: Option<Compaction>,
}

#[derive(Debug, Clone)]
pub struct AgentConfig {
    pub model: String,
    pub max_tokens: u32,
    pub max_turns: u32,
    pub system: String,
    /// Offer tools to the model at all.
    pub tools_enabled: bool,
    /// A tool that ends the run when it accepts a call (`brick_report` for the builder).
    pub finish_tool: Option<String>,
    pub limits: Limits,
}

const MAX_RETRIES: u32 = 3;
const REPEAT_LIMIT: u32 = 3;

pub struct Agent<M: Model> {
    model: M,
    pub cfg: AgentConfig,
    tools: ToolRegistry,
    policy: Policy,
    ctx: ToolContext,
    pub messages: Vec<Message>,
    pub usage: Usage,
    /// USD spent, metered per call when [`Limits::price`] is known.
    pub cost_usd: f64,
    /// Model calls made.
    pub turns: u32,
    /// Prompt-cache use of the calls whose provider reported it (`None`: none did).
    pub cache: Option<CacheUse>,
    /// The input tokens the provider counted for the last call.
    last_input: u64,
    always: HashSet<String>,
}

impl<M: Model> Agent<M> {
    pub fn new(model: M, cfg: AgentConfig, policy: Policy, mut ctx: ToolContext) -> Self {
        ctx.set_push_rules(policy.push_allow_patterns("shell_run"));
        Self {
            model,
            cfg,
            tools: ToolRegistry::for_project(ctx.root()),
            policy,
            ctx,
            messages: Vec::new(),
            usage: Usage::default(),
            cost_usd: 0.0,
            turns: 0,
            cache: None,
            last_input: 0,
            always: HashSet::new(),
        }
    }

    /// Adds `tool` to the tools offered (a stage's own tool, such as the builder's report).
    pub fn add_tool(&mut self, tool: Box<dyn Tool>) {
        self.tools.insert(tool);
    }

    /// The tool context the tools run in.
    pub fn context(&self) -> &ToolContext {
        &self.ctx
    }

    pub fn mode(&self) -> Mode {
        self.policy.mode
    }

    pub fn set_mode(&mut self, mode: Mode) {
        self.policy.mode = mode;
    }

    pub fn clear(&mut self) {
        self.messages.clear();
        self.ctx.todos.lock().unwrap().clear();
    }

    /// Repair the history after a request was cancelled mid-way (Ctrl+C), so the
    /// next request is valid: unanswered tool calls get an "interrupted" result,
    /// and the turn ends with a short assistant note.
    pub fn recover_interrupted(&mut self) {
        let Some(last) = self.messages.last() else { return };
        if last.role == Role::Assistant {
            let pending: Vec<String> = last.tool_calls().map(|(id, _, _)| id.to_string()).collect();
            if pending.is_empty() {
                return;
            }
            let results = pending
                .into_iter()
                .map(|call_id| Part::ToolResult {
                    call_id,
                    content: "Interrupted by the user before this finished.".into(),
                    is_error: true,
                })
                .collect();
            self.messages.push(Message { role: Role::User, parts: results });
        }
        self.messages.push(Message::assistant("(Interrupted by the user.)"));
    }

    /// Run one user request to completion.
    pub async fn run(&mut self, input: &str, io: &mut dyn AgentIo) -> Result<StopReason, GatewayError> {
        let checkpoint = self.messages.len();
        let joined = match self.messages.last_mut() {
            // Resumed after a stop between steps: the last message holds tool results, so the new
            // text joins it (providers want user and assistant turns to alternate).
            Some(last) if last.role == Role::User => {
                last.parts.push(Part::Text { text: input.to_string() });
                true
            }
            _ => {
                self.messages.push(Message::user(input));
                false
            }
        };
        let result = self.run_loop(io).await;
        if result.is_err() {
            // Nothing happened; forget the request so a retry doesn't duplicate it.
            if joined && self.messages.len() == checkpoint {
                if let Some(last) = self.messages.last_mut() {
                    last.parts.pop();
                }
            } else if !joined && self.messages.len() == checkpoint + 1 {
                self.messages.truncate(checkpoint);
            }
        }
        if let Ok(reason) = &result {
            io.event(&AgentEvent::Finished { reason: *reason });
        }
        result
    }

    async fn run_loop(&mut self, io: &mut dyn AgentIo) -> Result<StopReason, GatewayError> {
        let mut last_failure: Option<(String, u32)> = None;
        for _ in 0..self.cfg.max_turns {
            if self.cfg.limits.deadline.is_some_and(|d| Instant::now() >= d) {
                return Ok(StopReason::TimeLimit);
            }
            if self.cfg.limits.max_cost_usd.is_some_and(|cap| self.cost_usd >= cap) {
                return Ok(StopReason::CostCap);
            }
            if let Some(c) = self.cfg.limits.compact
                && let Some(done) =
                    compact::compact(&mut self.messages, self.cfg.system.chars().count(), self.last_input, &c)
            {
                self.last_input = 0;
                io.event(&AgentEvent::Notice {
                    notice: Notice {
                        kind: NoticeKind::Compacted,
                        tool: None,
                        call_id: None,
                        subject: String::new(),
                        detail: format!(
                            "cut {} earlier parts ({} characters): about {} → {} tokens",
                            done.parts, done.chars, done.before_tokens, done.after_tokens
                        ),
                    },
                });
            }
            self.turns += 1;
            let mut messages = Vec::with_capacity(self.messages.len() + 1);
            messages.push(Message::system(self.cfg.system.clone()));
            messages.extend(self.messages.iter().cloned());
            let tools = if self.cfg.tools_enabled { self.tools.specs(self.policy.mode == Mode::Plan) } else { vec![] };
            let req = ChatRequest {
                model: self.cfg.model.clone(),
                messages,
                max_tokens: self.cfg.max_tokens,
                tools,
                force_tool: None,
            };

            let mut rx = self.stream_with_retry(&req, io).await?;
            let mut text = String::new();
            let mut calls: Vec<(String, String, Value)> = Vec::new();
            while let Some(ev) = rx.recv().await {
                match ev? {
                    StreamEvent::TextDelta { text: t } => {
                        io.event(&AgentEvent::TextDelta { text: t.clone() });
                        text.push_str(&t);
                    }
                    StreamEvent::ToolCall { id, name, arguments } => calls.push((id, name, arguments)),
                    StreamEvent::Usage { usage } => {
                        self.usage.add(usage);
                        CacheUse::record(&mut self.cache, &usage);
                        self.last_input = usage.input_tokens;
                        if let Some(price) = &self.cfg.limits.price {
                            self.cost_usd += nasaq_providers::cost_usd(&usage, price);
                        }
                        io.event(&AgentEvent::Usage { usage });
                    }
                    StreamEvent::Done { .. } => break,
                }
            }

            let mut parts = Vec::new();
            if !text.is_empty() {
                parts.push(Part::Text { text });
            }
            for (id, name, arguments) in &calls {
                parts.push(Part::ToolCall { id: id.clone(), name: name.clone(), arguments: arguments.clone() });
            }
            if parts.is_empty() {
                return Ok(StopReason::Completed);
            }
            self.messages.push(Message { role: Role::Assistant, parts });
            if calls.is_empty() {
                return Ok(StopReason::Completed);
            }

            let mut results = Vec::with_capacity(calls.len());
            let mut images = Vec::new();
            let mut repeated = false;
            let mut handed_over = false;
            for (id, name, args) in calls {
                let signature = format!("{name}:{args}");
                let out = self.run_tool(&id, &name, args, io).await;
                if !out.is_error && self.cfg.finish_tool.as_deref() == Some(name.as_str()) {
                    handed_over = true;
                }
                if out.is_error {
                    let count = match &last_failure {
                        Some((s, n)) if *s == signature => n + 1,
                        _ => 1,
                    };
                    repeated |= count >= REPEAT_LIMIT;
                    last_failure = Some((signature, count));
                } else {
                    last_failure = None;
                }
                results.push(Part::ToolResult { call_id: id, content: out.content, is_error: out.is_error });
                images.extend(out.images);
            }
            // Pictures go after every result: providers want the results first.
            results.append(&mut images);
            self.messages.push(Message { role: Role::User, parts: results });
            io.checkpoint(&self.messages, self.usage);
            io.after_step(&self.messages).await;
            if handed_over {
                return Ok(StopReason::Handover);
            }
            if repeated {
                return Ok(StopReason::RepeatedFailure);
            }
        }
        Ok(StopReason::MaxTurns)
    }

    async fn stream_with_retry(&self, req: &ChatRequest, io: &mut dyn AgentIo) -> Result<EventStream, GatewayError> {
        let mut attempt = 0;
        loop {
            match self.model.stream(req).await {
                Ok(rx) => return Ok(rx),
                Err(e) if e.is_transient() && attempt < MAX_RETRIES => {
                    attempt += 1;
                    let wait = 2u64.pow(attempt);
                    io.event(&AgentEvent::Retry { attempt, wait_secs: wait, error: e.to_string() });
                    tokio::time::sleep(Duration::from_secs(wait)).await;
                }
                Err(e) => return Err(e),
            }
        }
    }

    async fn run_tool(&mut self, id: &str, name: &str, args: Value, io: &mut dyn AgentIo) -> ToolOutput {
        let Some(tool) = self.tools.get(name) else {
            return ToolOutput::err(format!("unknown tool `{name}`"));
        };
        let cap = tool.capability();
        let subject = tool.subject(&args, &self.ctx);
        io.event(&AgentEvent::ToolStart { id: id.into(), name: name.into(), subject: subject.clone() });

        let notice = |kind: NoticeKind, detail: String| AgentEvent::Notice {
            notice: Notice {
                kind,
                tool: Some(name.to_string()),
                call_id: Some(id.to_string()),
                subject: subject_text(&subject),
                detail,
            },
        };
        let mut decision = self.policy.evaluate(name, cap, &subject);
        if decision == Decision::Allow
            && self.policy.mode != Mode::Bypass
            && let Some(reason) = tool.must_ask(&args, &self.ctx)
        {
            decision = Decision::Ask(reason);
        }
        let mut ran = false;
        let mut out = match decision {
            Decision::Deny(reason) => {
                io.event(&notice(NoticeKind::Denied, reason.clone()));
                ToolOutput::err(format!(
                    "Not run: {reason}. Don't retry the same action; choose another approach or ask the user."
                ))
            }
            Decision::Ask(reason) => {
                let key = always_key(name, cap, &subject);
                let approval = if self.always.contains(&key) {
                    Approval::Once
                } else {
                    let req = ApprovalRequest { tool: name.into(), subject: subject.clone(), reason: reason.clone() };
                    io.approve(&req).await
                };
                let kind =
                    if matches!(approval, Approval::Deny { .. }) { NoticeKind::Declined } else { NoticeKind::Approved };
                io.event(&notice(kind, reason));
                match approval {
                    Approval::Always => {
                        self.always.insert(key);
                        ran = true;
                        tool.execute(args, &self.ctx).await
                    }
                    Approval::Once => {
                        ran = true;
                        tool.execute(args, &self.ctx).await
                    }
                    Approval::Deny { feedback } => ToolOutput::err(match feedback {
                        Some(f) => format!("The user declined this action and said: {f}"),
                        None => {
                            "The user declined this action. Ask what they want instead, or try another approach.".into()
                        }
                    }),
                }
            }
            Decision::Allow => {
                ran = true;
                tool.execute(args, &self.ctx).await
            }
        };
        if ran {
            if out.is_error && out.content.starts_with("Refused:") {
                io.event(&notice(NoticeKind::Refused, out.content.lines().next().unwrap_or("").to_string()));
            }
            // What a tool returns is data: secrets are hidden and instructions in it are marked
            // before the model reads it (ADR 0027).
            let (content, hid) = self.ctx.redact(&out.content);
            if hid {
                io.event(&notice(NoticeKind::Redacted, "a secret in the output was hidden from the model".into()));
                out.content = content;
            }
            let found = nasaq_policy::injection::scan(&out.content);
            if !found.is_empty() {
                io.event(&notice(NoticeKind::Injection, found.join(", ")));
                out.content = format!("{}{}", nasaq_policy::injection::notice(&found), out.content);
            }
        }

        if name == "todo_write" && !out.is_error {
            let todos = self.ctx.todos.lock().unwrap().clone();
            io.event(&AgentEvent::Todos { todos });
        }
        io.event(&AgentEvent::ToolEnd {
            id: id.into(),
            name: name.into(),
            is_error: out.is_error,
            output: out.content.clone(),
        });
        out
    }
}

/// What "always allow" covers: file changes per tool, commands exactly.
fn always_key(name: &str, cap: Capability, subject: &Subject) -> String {
    match (cap, subject) {
        (Capability::Execute, Subject::Command(c)) => format!("{name}:{}", c.trim()),
        _ => name.to_string(),
    }
}

#[cfg(test)]
mod tests;
