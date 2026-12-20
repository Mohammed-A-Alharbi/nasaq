//! The full-screen-free terminal session (like Claude Code): banner, input box with the
//! permission-mode line, spinner, tab-title state, approval menu, and Ctrl+C to interrupt.
//! Used when stdin and stderr are terminals and the output format is text.

use std::cell::Cell;
use std::io::{self, Write};

use anyhow::Result;
use futures_util::future::BoxFuture;
use nasaq_agent_runtime::{AgentEvent, AgentIo, Approval, ApprovalRequest, StopReason};
use nasaq_domain::Subject;
use nasaq_policy::Mode;
use nasaq_tools::render_todos;

use crate::chat::{ChatOpts, Session, build_system, run_turn};
use crate::tui::activity::{Activity, Phase};
use crate::tui::input::{Ask, Editor, Outcome};
use crate::tui::{
    Look, compact_count, compact_duration, menu, mode_line, next_mode, tool_activity, tool_label, truncate_to_width,
    width,
};

const COMMANDS: &[(&str, &str)] = &[
    ("/help", "commands and keys"),
    ("/mode", "plan · ask · auto · bypass"),
    ("/model", "show or change the model"),
    ("/clear", "start the conversation over"),
    ("/usage", "tokens used"),
    ("/exit", "quit"),
];

const HELP: &str = "\
Commands
  /help                 this list
  /mode <name>          plan · ask · auto · bypass
  /model [id]           show or change the model
  /clear                start the conversation over
  /usage                tokens used in this session
  /exit                 quit

Keys
  enter                 send            shift+tab     change permission mode
  ctrl+j                new line        ↑ ↓           history
  ctrl+c                interrupt NASAQ while it works; twice on an empty line to quit
  esc                   clear the line  tab           complete a /command";

/// Agent events rendered for the TUI.
struct TuiIo {
    look: Look,
    activity: Activity,
    verbose: bool,
    /// Assistant text is streaming on the current line.
    mid_line: bool,
    /// Inside a block of assistant text (its dot is already printed).
    in_text: bool,
    feedback: Editor,
}

impl TuiIo {
    fn end_line(&mut self) {
        if self.mid_line {
            anstream::println!();
            self.mid_line = false;
        }
        self.in_text = false;
    }

    fn say(&self, line: impl std::fmt::Display) {
        let mut err = io::stderr();
        let _ = writeln!(err, "{line}");
    }
}

fn subject_text(subject: &Subject) -> String {
    match subject {
        Subject::None => String::new(),
        Subject::Path(p) => p.clone(),
        Subject::Command(c) => c.lines().next().unwrap_or("").to_string(),
    }
}

impl AgentIo for TuiIo {
    fn event(&mut self, ev: &AgentEvent) {
        let look = self.look;
        let pal = look.pal;
        match ev {
            AgentEvent::TextDelta { text } => {
                self.activity.pause();
                let mut out = io::stdout();
                if !self.in_text {
                    let _ = write!(out, "\n{} ", look.paint(pal.bold, "●"));
                    self.in_text = true;
                }
                let _ = write!(out, "{text}");
                let _ = out.flush();
                self.mid_line = !text.ends_with('\n');
            }
            AgentEvent::ToolStart { name, subject, .. } => {
                self.activity.pause();
                self.end_line();
                if name != "todo_write" {
                    let what = truncate_to_width(&subject_text(subject), 100);
                    self.say(format!(
                        "\n{} {}{}",
                        look.paint(pal.primary, "●"),
                        look.paint(pal.bold, tool_label(name)),
                        look.paint(pal.muted, format!("({what})"))
                    ));
                }
                self.activity.spin(&tool_activity(name, subject));
            }
            AgentEvent::ToolEnd { name, is_error, output, .. } => {
                self.activity.pause();
                if name != "todo_write" || *is_error {
                    let lines: Vec<&str> =
                        output.lines().filter(|l| !l.trim().is_empty() && l.trim() != "[stderr]").collect();
                    let style = if *is_error { pal.danger } else { pal.muted };
                    let shown: Vec<&str> =
                        if self.verbose { lines.clone() } else { lines.iter().take(1).copied().collect() };
                    for (i, line) in shown.iter().enumerate() {
                        let mark = if i == 0 { "⎿" } else { " " };
                        self.say(format!(
                            "  {} {}",
                            look.paint(pal.subtle, mark),
                            look.paint(style, truncate_to_width(line, 140))
                        ));
                    }
                    if shown.is_empty() {
                        self.say(format!("  {} {}", look.paint(pal.subtle, "⎿"), look.paint(style, "(no output)")));
                    } else if !self.verbose && lines.len() > 1 {
                        self.say(format!(
                            "    {}",
                            look.paint(pal.subtle, format!("… +{} lines (--verbose shows all)", lines.len() - 1))
                        ));
                    }
                }
                self.activity.spin("Thinking");
            }
            AgentEvent::Todos { todos } => {
                self.activity.pause();
                self.end_line();
                self.say(format!("\n{} {}", look.paint(pal.primary, "●"), look.paint(pal.bold, "Plan")));
                for line in render_todos(todos).lines() {
                    self.say(format!("  {}", look.paint(pal.muted, line)));
                }
            }
            AgentEvent::Retry { attempt, wait_secs, error } => {
                self.activity.pause();
                self.end_line();
                self.say(format!(
                    "  {}",
                    look.paint(pal.warning, format!("… {error}; retrying in {wait_secs}s (attempt {attempt})"))
                ));
                self.activity.spin("Retrying");
            }
            AgentEvent::Finished { reason } => {
                self.activity.pause();
                self.end_line();
                let note = match reason {
                    StopReason::Completed => None,
                    StopReason::MaxTurns => Some("Stopped: turn limit reached (raise --max-turns)"),
                    StopReason::RepeatedFailure => Some("Stopped: the same failing action repeated"),
                };
                if let Some(n) = note {
                    self.say(look.paint(pal.warning, n));
                }
            }
            AgentEvent::Usage { .. } => {}
        }
    }

    fn approve<'a>(&'a mut self, req: &'a ApprovalRequest) -> BoxFuture<'a, Approval> {
        Box::pin(async move {
            let look = self.look;
            let pal = look.pal;
            self.activity.pause();
            self.end_line();
            self.activity.set_phase(Phase::Waiting);
            let question = match req.tool.as_str() {
                "shell_run" => "Run this command?",
                "fs_write" => "Create or replace this file?",
                "fs_edit" => "Edit this file?",
                _ => "Allow this action?",
            };
            self.say(format!("  {} {}", look.paint(pal.warning, "◉"), look.paint(pal.bold, question)));
            match &req.subject {
                Subject::Command(c) => {
                    for line in c.lines() {
                        self.say(format!("    {} {}", look.paint(pal.subtle, "│"), line));
                    }
                }
                Subject::Path(p) => self.say(format!("    {} {}", look.paint(pal.subtle, "│"), p)),
                Subject::None => {}
            }
            self.say(format!("    {}", look.paint(pal.subtle, &req.reason)));

            let options = [
                "Yes",
                "Yes, and don't ask again for this in this session",
                "No, and tell NASAQ what to do instead (esc)",
            ];
            let picked = tokio::task::block_in_place(|| menu::choose(&look, &options)).unwrap_or(2);
            let approval = match picked {
                0 => Approval::Once,
                1 => Approval::Always,
                _ => {
                    let editor = &mut self.feedback;
                    let outcome = tokio::task::block_in_place(|| {
                        editor.read(
                            &look,
                            &Ask { mark: "↳", commands: &[], esc_cancels: true },
                            &mut || {
                                look.paint(
                                    pal.subtle,
                                    "What should NASAQ do instead? · enter to send · esc to just say no",
                                )
                            },
                            &mut || {},
                        )
                    });
                    match outcome {
                        Ok(Outcome::Submit(text)) => Approval::Deny { feedback: Some(text) },
                        _ => Approval::Deny { feedback: None },
                    }
                }
            };
            let result = match &approval {
                Approval::Once => look.paint(pal.success, "approved"),
                Approval::Always => look.paint(pal.success, "approved for this session"),
                Approval::Deny { feedback: Some(f) } => look.paint(pal.danger, format!("declined: {f}")),
                Approval::Deny { feedback: None } => look.paint(pal.danger, "declined"),
            };
            self.say(format!("    {} {result}", look.paint(pal.subtle, "⎿")));
            self.activity.set_phase(Phase::Working);
            if matches!(approval, Approval::Deny { .. }) {
                self.activity.spin("Thinking");
            } else {
                self.activity.spin(&tool_activity(&req.tool, &req.subject));
            }
            approval
        })
    }
}

fn banner(look: &Look, s: &Session) {
    let pal = look.pal;
    let cols = crossterm::terminal::size().map(|(w, _)| w as usize).unwrap_or(80);
    let w = cols.saturating_sub(1).clamp(40, 72);
    let inner = w - 4;
    let folder = std::env::current_dir().map(|d| d.display().to_string()).unwrap_or_default();
    let rows: Vec<(String, String)> = vec![
        (
            format!("{} NASAQ · نسق  v{}", "●", env!("CARGO_PKG_VERSION")),
            format!(
                "{} {}  {}",
                look.paint(pal.dot, "●"),
                look.paint(pal.bold, "NASAQ · نسق"),
                look.paint(pal.subtle, concat!("v", env!("CARGO_PKG_VERSION")))
            ),
        ),
        (String::new(), String::new()),
        row(look, "model", &format!("{} · {}", s.provider_name, s.agent.cfg.model), inner),
        row(look, "folder", &folder, inner),
        row(look, "mode", s.agent.mode().name(), inner),
    ];
    let edge = |l: &str, r: &str| look.paint(pal.subtle, format!("{l}{}{r}", "─".repeat(w - 2)));
    let mut err = io::stderr();
    let _ = writeln!(err, "{}", edge("╭", "╮"));
    for (plain, styled) in rows {
        let pad = inner.saturating_sub(width(&plain));
        let _ = writeln!(
            err,
            "{} {styled}{} {}",
            look.paint(pal.subtle, "│"),
            " ".repeat(pad),
            look.paint(pal.subtle, "│")
        );
    }
    let _ = writeln!(err, "{}", edge("╰", "╯"));
    let _ = writeln!(
        err,
        "  {}",
        look.paint(pal.subtle, "/help for commands · shift+tab to change mode · ctrl+c to interrupt")
    );
}

/// One `label  value` row of the banner: (plain text for width, styled text).
fn row(look: &Look, label: &str, value: &str, inner: usize) -> (String, String) {
    let value = truncate_to_width(value, inner.saturating_sub(11));
    (format!("  {label:<8} {value}"), format!("  {} {value}", look.paint(look.pal.muted, format!("{label:<8}"))))
}

fn echo_user(look: &Look, text: &str) {
    let mut err = io::stderr();
    let _ = writeln!(err);
    for (i, line) in text.lines().enumerate() {
        let mark = if i == 0 { "›" } else { " " };
        let _ = writeln!(err, "{} {}", look.paint(look.pal.primary, mark), look.paint(look.pal.muted, line));
    }
}

fn apply_mode(s: &mut Session, mode: Mode, opts: &ChatOpts) -> Result<()> {
    if s.agent.mode() != mode {
        s.agent.set_mode(mode);
        s.agent.cfg.system = build_system(&std::env::current_dir()?, mode, opts);
    }
    Ok(())
}

/// Run the interactive TUI session.
pub async fn run(mut s: Session, first: Option<String>, opts: ChatOpts) -> Result<()> {
    let look = Look::detect();
    let pal = look.pal;
    let folder =
        std::env::current_dir()?.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "/".into());
    let activity = Activity::start(folder, look);
    let mut io = TuiIo {
        look,
        activity: activity.clone(),
        verbose: opts.verbose,
        mid_line: false,
        in_text: false,
        feedback: Editor::default(),
    };
    let mut editor = Editor::default();
    let mut bypass_allowed = s.agent.mode() == Mode::Bypass;
    let note = |text: String| {
        let mut err = io::stderr();
        let _ = writeln!(err, "{}", look.paint(pal.muted, text));
    };

    banner(&look, &s);
    let mut pending = first;
    loop {
        let line = match pending.take() {
            Some(first) => first,
            None => {
                let mode = Cell::new(s.agent.mode());
                let model = s.agent.cfg.model.clone();
                let outcome = tokio::task::block_in_place(|| {
                    editor.read(
                        &look,
                        &Ask { mark: "›", commands: COMMANDS, esc_cancels: false },
                        &mut || {
                            format!(
                                "{}  {}",
                                mode_line(&look, mode.get(), true),
                                look.paint(pal.subtle, format!("· {model}"))
                            )
                        },
                        &mut || mode.set(next_mode(mode.get(), bypass_allowed)),
                    )
                })?;
                apply_mode(&mut s, mode.get(), &opts)?;
                match outcome {
                    Outcome::Submit(text) => text,
                    Outcome::Exit | Outcome::Cancel => break,
                }
            }
        };
        let line = line.trim().to_string();
        echo_user(&look, &line);
        let (cmd, arg) = line.split_once(' ').map_or((line.as_str(), ""), |(a, b)| (a, b.trim()));
        match (cmd, arg) {
            ("/exit" | "/quit", _) => break,
            ("/help", _) => note(HELP.to_string()),
            ("/clear", _) => {
                s.agent.clear();
                note("Conversation cleared.".into());
            }
            ("/model", "") => note(format!("model: {}", s.agent.cfg.model)),
            ("/model", m) => {
                s.agent.cfg.model = m.to_string();
                note(format!("model: {m}"));
            }
            ("/mode", m) => match Mode::parse(m) {
                Some(mode) => {
                    bypass_allowed |= mode == Mode::Bypass;
                    apply_mode(&mut s, mode, &opts)?;
                    let mut err = io::stderr();
                    let _ = writeln!(err, "{}", mode_line(&look, mode, false));
                }
                None => note(format!("mode: {} (choose plan, ask, auto or bypass)", s.agent.mode().name())),
            },
            ("/usage", _) => {
                let u = s.agent.usage;
                note(format!(
                    "tokens: {} in ({} cached) · {} out",
                    u.input_tokens, u.cached_input_tokens, u.output_tokens
                ));
            }
            _ if cmd.starts_with('/') => note(format!("Unknown command {cmd}; /help lists them.")),
            _ => {
                let before = s.agent.usage;
                activity.begin_turn();
                let result = tokio::select! {
                    r = run_turn(&mut s, &line, &mut io) => Some(r),
                    _ = tokio::signal::ctrl_c() => None,
                };
                activity.pause();
                io.end_line();
                let took = compact_duration(activity.elapsed());
                let u = s.agent.usage;
                let tokens = format!(
                    "{} in · {} out",
                    compact_count(u.input_tokens.saturating_sub(before.input_tokens)),
                    compact_count(u.output_tokens.saturating_sub(before.output_tokens))
                );
                let mut err = io::stderr();
                match result {
                    Some(Ok(())) => {
                        activity.set_phase(Phase::Done);
                        let _ =
                            writeln!(err, "\n{}", look.paint(pal.subtle, format!("◆ Worked for {took} · {tokens}")));
                    }
                    Some(Err(e)) => {
                        activity.set_phase(Phase::Failed);
                        let _ = writeln!(err, "\n{}", look.paint(pal.danger, format!("✗ {e:#}")));
                    }
                    None => {
                        s.agent.recover_interrupted();
                        activity.set_phase(Phase::Failed);
                        let _ = writeln!(
                            err,
                            "\n{}",
                            look.paint(
                                pal.warning,
                                format!("◆ Interrupted after {took} · tell NASAQ what to do instead")
                            )
                        );
                    }
                }
            }
        }
    }
    activity.finish();
    Ok(())
}
