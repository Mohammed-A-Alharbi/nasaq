//! The interactive session (ADR 0006), drawn inline in the user's terminal tab.
//!
//! One loop owns the screen. It waits on three things: keys (from a reader thread), events from
//! the running request (through a channel), and an animation tick. Finished output is printed
//! above a live region that holds the status word, queued messages, the input box or a menu, and
//! the status bar with the permission mode and token counts.
//!
//! Files join a message as chips above the input: a pasted or dropped path, an `@path` in the
//! message, or Ctrl+V with copied files or a picture. On send they go through [`crate::attach`]
//! as `nasaq serve` does. Interaction sounds (brand/sounds/) follow the `sound` setting.

use std::collections::VecDeque;
use std::future::Future;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::Result;
use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use futures_util::future::BoxFuture;
use nasaq_agent_runtime::{AgentEvent, AgentIo, Approval, ApprovalRequest, StopReason};
use nasaq_domain::{Message, Part, Role, Subject};
use nasaq_policy::Mode;
use nasaq_providers::{ProviderManifest, Registry};
use nasaq_tools::render_todos;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::oneshot;

use crate::attach;
use crate::chat::{ChatOpts, Resume, Session, build_system, open_for, open_with, run_turn, wanted_transcript};
use crate::config::Config;
use crate::provider;
use crate::transcript;
use crate::tui::buf::{Buf, layout};
use crate::tui::picker::{Item, Picker};
use crate::tui::term::{self, Clipboard, Frame, Live, fit, wrap};
use crate::tui::{
    Look, PickKey, compact_count, compact_duration, logo, markdown_line, mode_line, next_mode, picker_key,
    render_picker, rule, shimmer, shuttle, tool_activity, tool_step, truncate_to_width,
};

const COMMANDS: &[(&str, &str)] = &[
    ("/model", "choose the model"),
    ("/role", "choose the model each role uses"),
    ("/provider", "switch provider or paste a new API key"),
    ("/mode", "choose the permission mode"),
    ("/resume", "continue an earlier conversation"),
    ("/clear", "start a new conversation"),
    ("/copy", "copy the last answer"),
    ("/sound", "turn interface sounds on or off"),
    ("/usage", "tokens and cost of this conversation"),
    ("/setup", "getting-started checklist: model, roles, skills, search"),
    ("/task", "record a task with intake (REQ, classification, planning mode)"),
    ("/help", "commands and keys"),
    ("/exit", "quit (ctrl+q)"),
];

/// Commands that run as soon as they are picked from the list (the others take an argument).
const NO_ARGS: &[&str] = &[
    "/model",
    "/role",
    "/provider",
    "/mode",
    "/resume",
    "/clear",
    "/copy",
    "/sound",
    "/usage",
    "/setup",
    "/help",
    "/exit",
];

const HELP: &str = "\
Keys
  enter              send                     shift+enter, alt+enter, ctrl+j   new line
  ← → ↑ ↓            move (↑ ↓ also history)  shift+arrows, ctrl+a            select
  ctrl+← ctrl+→      jump by word             ctrl+w                          delete word
  ctrl+c             copy selection, line or last answer
  ctrl+v             paste text, copied files or a copied picture (they attach)
  backspace          at the start of the input, removes the last attached file
  ctrl+s, esc        stop NASAQ while it works
  ctrl+q             quit
  shift+tab          change permission mode   tab                             complete a /command

Commands
  /model             choose the model         /provider    switch provider or add a key
  /mode              permission mode          /clear       new conversation
  /resume            earlier conversations    (saved after every request; `nasaq -c` continues the last)
  /copy              copy the last answer     /usage       tokens, cost
  /role              models for each role     /setup       getting-started checklist
  /task <text>       record a task (intake)   /sound       interface sounds on or off
  /exit              quit

Files
  Drop a file on the terminal, paste its path, or type @path (relative to the project): it
  attaches as a chip above the input and goes with the next message (200 MB at most).";

const VERBS: &[&str] = &[
    "Arranging",
    "Weaving",
    "Aligning",
    "Composing",
    "Ordering",
    "Drafting",
    "Mapping",
    "Laying bricks",
    "Raising walls",
    "Measuring",
    "Structuring",
    "Threading",
    "Assembling",
    "Sketching",
];

const PLACEHOLDERS: &[&str] =
    &["Try \"explain this project\"", "Try \"fix the failing tests\"", "Try \"add a README section for setup\""];

const TITLE_SPIN: [&str; 4] = ["◐", "◓", "◑", "◒"];

/// Messages from the running request to the screen loop.
enum Ui {
    Event(AgentEvent),
    Approve(ApprovalRequest, oneshot::Sender<Approval>),
}

/// The agent's side of the channel.
struct ChanIo {
    tx: UnboundedSender<Ui>,
}

impl AgentIo for ChanIo {
    fn event(&mut self, ev: &AgentEvent) {
        let _ = self.tx.send(Ui::Event(ev.clone()));
    }

    fn approve<'a>(&'a mut self, req: &'a ApprovalRequest) -> BoxFuture<'a, Approval> {
        Box::pin(async move {
            let (tx, rx) = oneshot::channel();
            if self.tx.send(Ui::Approve(req.clone(), tx)).is_err() {
                return Approval::Deny { feedback: None };
            }
            rx.await.unwrap_or(Approval::Deny { feedback: None })
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum InputKind {
    Prompt,
    /// After "No, and tell NASAQ what to do instead".
    Feedback,
    /// Pasting an API key (shown masked).
    Key,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PickKind {
    Resume,
    Approval,
    Trust,
    Mode,
    Model,
    Provider,
    Detected,
    AddModel,
    Role,
    RoleModel,
}

struct Pick {
    kind: PickKind,
    title: String,
    warn: bool,
    body: Vec<String>,
    picker: Picker,
    hint: &'static str,
}

/// A file waiting to go with the next message, shown as `name · size` above the input.
struct Chip {
    name: String,
    bytes: u64,
    source: ChipSource,
}

enum ChipSource {
    /// A file on disk.
    File(PathBuf),
    /// Content without a file (a pasted picture, as PNG).
    Pasted(Vec<u8>),
}

/// Sounds stay quiet for replies quicker than this.
const AGENT_DONE_AFTER: Duration = Duration::from_secs(8);

/// What a key asks the loop to do.
enum Act {
    None,
    Submit(String),
    ApiKey(String),
    Picked(PickKind, String),
    Stop,
    Quit,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Idle,
    Done,
    Failed,
}

struct Busy {
    verb: &'static str,
    started: Instant,
    /// Output tokens reported for finished model calls in this request.
    out_real: u64,
    /// Characters streamed since the last report (shown as an estimate until it arrives).
    pending_chars: usize,
    activity: String,
}

struct App {
    look: Look,
    live: Live,
    keys: UnboundedReceiver<Event>,
    ahead: VecDeque<Event>,
    clip: Clipboard,
    input: Buf,
    kind: InputKind,
    history: Vec<String>,
    hist: usize,
    draft: String,
    slash_sel: usize,
    pick: Option<Pick>,
    /// The role whose model is being chosen (between the two /role pickers).
    role_pending: Option<String>,
    approval: Option<oneshot::Sender<Approval>>,
    busy: Option<Busy>,
    running_tool: Option<String>,
    /// The last thing printed was a tool step (consecutive steps sit together).
    in_tools: bool,
    partial: String,
    block_started: bool,
    in_code: bool,
    queue: VecDeque<String>,
    notice: Option<(String, Instant)>,
    last_esc: Option<Instant>,
    mode: Mode,
    bypass_allowed: bool,
    provider: String,
    model: String,
    total_in: u64,
    total_out: u64,
    /// The conversation's cost so far, as shown (`$0.0123`, or `$?`).
    cost: String,
    answer: String,
    last_answer: String,
    frame: usize,
    phase: Phase,
    folder: String,
    title: String,
    placeholder: &'static str,
    quit: bool,
    /// Show tool output in full (`--verbose`).
    verbose: bool,
    /// Key and manifest waiting for a model choice, while adding a provider.
    pending_add: Option<(&'static ProviderManifest, String)>,
    /// The project folder: attachments are copied into it and its `sound` setting applies.
    root: PathBuf,
    /// Files for the next message.
    chips: Vec<Chip>,
    /// Pictures pasted so far (`pasted-image-<n>.png`).
    pasted: usize,
    player: nasaq_platform::sound::Player,
}

impl App {
    fn new(look: Look, keys: UnboundedReceiver<Event>, mode: Mode) -> Self {
        let folder = std::env::current_dir()
            .ok()
            .and_then(|d| d.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "/".into());
        let seed =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
        Self {
            look,
            live: Live::default(),
            keys,
            ahead: VecDeque::new(),
            clip: Clipboard::new(),
            input: Buf::default(),
            kind: InputKind::Prompt,
            history: Vec::new(),
            hist: 0,
            draft: String::new(),
            slash_sel: 0,
            pick: None,
            role_pending: None,
            approval: None,
            busy: None,
            running_tool: None,
            in_tools: false,
            partial: String::new(),
            block_started: false,
            in_code: false,
            queue: VecDeque::new(),
            notice: None,
            last_esc: None,
            mode,
            bypass_allowed: mode == Mode::Bypass,
            provider: String::new(),
            model: String::new(),
            total_in: 0,
            total_out: 0,
            cost: "$0.0000".into(),
            answer: String::new(),
            last_answer: String::new(),
            frame: seed as usize % 97,
            phase: Phase::Idle,
            folder,
            title: String::new(),
            placeholder: PLACEHOLDERS[seed as usize % PLACEHOLDERS.len()],
            quit: false,
            verbose: false,
            pending_add: None,
            root: std::env::current_dir().unwrap_or_default(),
            chips: Vec::new(),
            pasted: 0,
            player: nasaq_platform::sound::Player::new(),
        }
    }

    async fn next_key(&mut self) -> Option<Event> {
        match self.ahead.pop_front() {
            Some(ev) => Some(ev),
            None => self.keys.recv().await,
        }
    }

    fn notify(&mut self, text: impl Into<String>) {
        self.notice = Some((text.into(), Instant::now()));
    }

    /// Plays interaction sound `name` when the `sound` setting is on; never waits.
    fn sound(&self, name: &str) {
        let _ = crate::settings_api::play_sound(&self.player, &self.root, name);
    }

    // ---- attachments ------------------------------------------------------------------------

    fn home(&self) -> Option<PathBuf> {
        nasaq_platform::paths::home_dir().ok()
    }

    /// Adds files on disk as chips; one that is too large or unreadable is a notice instead.
    fn add_files(&mut self, paths: Vec<PathBuf>) {
        for p in paths {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "file".into());
            match std::fs::metadata(&p) {
                Ok(m) if !m.is_file() => self.notify(format!("{name} is a folder: attach files")),
                Ok(m) if m.len() > attach::MAX_BYTES => {
                    self.notify(format!("{name} is larger than {} MB", attach::MAX_BYTES / (1024 * 1024)))
                }
                Ok(m) => self.chips.push(Chip { name, bytes: m.len(), source: ChipSource::File(p) }),
                Err(e) => self.notify(format!("Can't attach {name}: {e}")),
            }
        }
    }

    /// Adds a pasted picture (PNG) as a chip.
    fn add_picture(&mut self, png: Vec<u8>) {
        if png.len() as u64 > attach::MAX_BYTES {
            return self.notify(format!("The picture is larger than {} MB", attach::MAX_BYTES / (1024 * 1024)));
        }
        self.pasted += 1;
        let name = format!("pasted-image-{}.png", self.pasted);
        self.chips.push(Chip { name, bytes: png.len() as u64, source: ChipSource::Pasted(png) });
    }

    /// Pasted text: the files it names when it is only paths (a dropped file), else text.
    fn paste_text(&mut self, text: &str) {
        if self.kind == InputKind::Prompt
            && let Some(paths) = attach::dropped_paths(text, &self.root, self.home().as_deref())
        {
            return self.add_files(paths);
        }
        self.input.insert_str(text);
    }

    /// Removes the last chip; false when there is none.
    fn remove_chip(&mut self) -> bool {
        match self.chips.pop() {
            Some(c) => {
                self.notify(format!("Removed {}", c.name));
                true
            }
            None => false,
        }
    }

    /// When the word just typed before the cursor is `@path` to a file, it becomes a chip.
    fn take_at_word(&mut self) -> bool {
        let chars = self.input.chars();
        let cur = self.input.cursor();
        let start = chars[..cur].iter().rposition(|c| c.is_whitespace()).map_or(0, |i| i + 1);
        if chars.get(start) != Some(&'@') || cur - start < 2 {
            return false;
        }
        let word: String = chars[start..cur].iter().collect();
        let (rest, files) = attach::at_files(&word, &self.root, self.home().as_deref());
        if files.is_empty() || !rest.is_empty() {
            return false;
        }
        for _ in start..cur {
            self.input.backspace();
        }
        self.add_files(files);
        true
    }

    /// The message to send: `text` without its `@path` words, and an `<attachments>` block for
    /// the chips, copied into the project like `nasaq serve` does. The chips are used up.
    fn with_attachments(&mut self, text: &str) -> Result<String> {
        let (rest, files) = attach::at_files(text, &self.root, self.home().as_deref());
        let text = if files.is_empty() { text.to_string() } else { rest };
        self.add_files(files);
        if self.chips.is_empty() {
            return Ok(text);
        }
        let mut done = Vec::with_capacity(self.chips.len());
        for c in &self.chips {
            done.push(match &c.source {
                ChipSource::File(p) => attach::add_path(&self.root, p)?,
                ChipSource::Pasted(data) => attach::add_bytes(&self.root, &c.name, data)?,
            });
        }
        self.chips.clear();
        let text = if text.trim().is_empty() { "See the attached files." } else { text.as_str() };
        Ok(format!("{text}{}", attach::note(&done)))
    }

    /// The chips, on one line above the input.
    fn chip_line(&self, w: usize) -> Option<String> {
        if self.chips.is_empty() || self.kind != InputKind::Prompt {
            return None;
        }
        let look = &self.look;
        let pal = look.pal;
        let items: Vec<String> = self
            .chips
            .iter()
            .map(|c| {
                format!(
                    "{} {}",
                    look.paint(pal.info, "▣"),
                    look.paint(pal.muted, format!("{} · {}", c.name, attach::size(c.bytes)))
                )
            })
            .collect();
        Some(fit(&format!("  {}", items.join("   ")), w))
    }

    // ---- drawing -------------------------------------------------------------------------

    fn print(&mut self, lines: &[String]) {
        let frame = self.frame();
        self.live.print(&lines.join("\n"), &frame);
    }

    fn draw(&mut self) {
        self.update_title();
        let frame = self.frame();
        self.live.draw(&frame);
    }

    fn update_title(&mut self) {
        let icon = if self.approval.is_some() {
            "◉"
        } else if self.busy.is_some() {
            TITLE_SPIN[(self.frame / 3) % TITLE_SPIN.len()]
        } else {
            match self.phase {
                Phase::Idle => "○",
                Phase::Done => "●",
                Phase::Failed => "✗",
            }
        };
        let tail = if self.approval.is_some() { " · needs you" } else { "" };
        let title = format!("{icon} nasaq · {}{tail}", self.folder);
        if title != self.title {
            term::set_title(&title);
            self.title = title;
        }
    }

    fn slash_matches(&self) -> Vec<(&'static str, &'static str)> {
        if self.kind != InputKind::Prompt || self.pick.is_some() {
            return Vec::new();
        }
        let text = self.input.text();
        if !text.starts_with('/') || text.contains(char::is_whitespace) {
            return Vec::new();
        }
        matching_commands(&text)
    }

    fn frame(&self) -> Frame {
        let look = &self.look;
        let pal = look.pal;
        let w = term::usable_width();
        let mut lines: Vec<String> = Vec::new();

        if !self.partial.is_empty() {
            let mut code = self.in_code;
            let text = markdown_line(look, &self.partial, &mut code).unwrap_or_default();
            let prefix = if self.block_started { "  ".to_string() } else { format!("{} ", look.paint(pal.dot, "◆")) };
            let rows = wrap(&format!("{prefix}{text}"), w);
            let skip = rows.len().saturating_sub(6);
            lines.extend(rows.into_iter().skip(skip));
        }
        if let Some(tool) = &self.running_tool {
            let dot = if (self.frame / 3).is_multiple_of(2) { "•" } else { "◦" };
            lines.push(fit(&format!("  {} {tool}", look.paint(pal.primary, dot)), w));
        }
        if let Some(b) = &self.busy {
            let tokens = b.out_real + (b.pending_chars / 4) as u64;
            let word = shimmer(look, b.verb, self.frame);
            let detail = format!(
                "· {} · ↓ {} · {}",
                compact_duration(b.started.elapsed()),
                compact_count(tokens),
                if self.approval.is_some() { "waiting for you" } else { b.activity.as_str() }
            );
            lines.push(String::new());
            lines.push(fit(&format!("  {} {word} {}", shuttle(look, self.frame), look.paint(pal.subtle, detail)), w));
        }
        for q in &self.queue {
            let one = q.lines().next().unwrap_or("");
            lines.push(fit(&look.paint(pal.subtle, format!("  ↳ queued · {one}")), w));
        }
        lines.push(String::new());

        let base = lines.len();
        let mut cursor;
        if let Some(p) = &self.pick {
            let style = if p.warn { pal.warning } else { pal.primary };
            let (pl, cur) = render_picker(look, &p.title, style, &p.body, &p.picker, p.hint, w);
            cursor = cur.map(|(r, c)| (base + r, c));
            lines.extend(pl);
        } else {
            let model = if self.model.is_empty() { "no model".to_string() } else { self.model.clone() };
            let tokens = format!(
                "↑ {} ↓ {} tokens · {}",
                compact_count(self.total_in),
                compact_count(self.total_out),
                self.cost
            );
            let (tl, tr, bl, br) = match self.kind {
                InputKind::Prompt => (
                    mode_line(look, self.mode, true),
                    look.paint(pal.subtle, model),
                    look.paint(pal.subtle, tokens),
                    look.paint(pal.subtle, if self.busy.is_some() { "ctrl+s to stop" } else { "/ for commands" }),
                ),
                InputKind::Feedback => (
                    look.paint(pal.warning, "declined"),
                    String::new(),
                    look.paint(pal.subtle, "enter to send · esc to just say no"),
                    String::new(),
                ),
                InputKind::Key => (
                    look.paint(pal.warning, "api key"),
                    String::new(),
                    look.paint(pal.subtle, "enter to check it · esc to cancel · it goes to your OS keychain"),
                    String::new(),
                ),
            };
            if let Some(chips) = self.chip_line(w) {
                lines.push(chips);
            }
            let base = lines.len();
            lines.push(rule(look, &tl, &tr, w));
            let mark = match self.kind {
                InputKind::Prompt => look.paint(pal.primary, "▸"),
                InputKind::Feedback => look.paint(pal.warning, "↳"),
                InputKind::Key => look.paint(pal.warning, "⚿"),
            };
            if self.input.is_empty() {
                let ph = match self.kind {
                    InputKind::Prompt => self.placeholder,
                    InputKind::Feedback => "What should NASAQ do instead?",
                    InputKind::Key => "Paste an API key (OpenRouter, OpenAI, Anthropic, Gemini, Groq, xAI…)",
                };
                cursor = Some((lines.len(), 2));
                lines.push(fit(&format!("{mark} {}", look.paint(pal.subtle, ph)), w));
            } else {
                let (rows, (crow, ccol)) = layout(self.input.chars(), self.input.cursor(), w - 2);
                let sel = self.input.selection();
                let skip = rows.len().saturating_sub(10).min(crow);
                for (r, row) in rows.iter().enumerate().skip(skip) {
                    let mut s = if r == 0 { format!("{mark} ") } else { "  ".to_string() };
                    for &(i, c) in row {
                        let c = if self.kind == InputKind::Key { '•' } else { c };
                        if sel.is_some_and(|(a, b)| i >= a && i < b) && look.colors {
                            s.push_str(&format!("\x1b[7m{c}\x1b[27m"));
                        } else {
                            s.push(c);
                        }
                    }
                    lines.push(s);
                }
                cursor = Some((base + 1 + crow - skip, 2 + ccol));
            }
            lines.push(rule(look, &bl, &br, w));
            lines.extend(self.footer(w));
        }

        // Never taller than the window: drop from the top.
        let max = term::height().saturating_sub(1);
        if lines.len() > max {
            let cut = lines.len() - max;
            lines.drain(..cut);
            cursor = cursor.and_then(|(r, c)| r.checked_sub(cut).map(|r| (r, c)));
        }
        Frame { lines, cursor }
    }

    fn footer(&self, w: usize) -> Vec<String> {
        let look = &self.look;
        let pal = look.pal;
        let matches = self.slash_matches();
        if !matches.is_empty() {
            return matches
                .iter()
                .enumerate()
                .map(|(i, (c, d))| {
                    let sel = i == self.slash_sel.min(matches.len() - 1);
                    let mark = if sel { look.paint(pal.primary, "▸") } else { " ".into() };
                    let name = if sel { look.paint(pal.primary, format!("{c:<11}")) } else { format!("{c:<11}") };
                    fit(&format!("  {mark} {name} {}", look.paint(pal.subtle, d)), w)
                })
                .collect();
        }
        if let Some((n, at)) = &self.notice
            && at.elapsed() < Duration::from_secs(4)
        {
            return vec![fit(&format!("  {}", look.paint(pal.warning, n)), w)];
        }
        Vec::new()
    }

    // ---- output ---------------------------------------------------------------------------

    fn header(&mut self) {
        let look = self.look;
        let pal = look.pal;
        let folder = std::env::current_dir().map(|d| home_short(&d)).unwrap_or_default();
        let w = term::usable_width();
        let model = if self.model.is_empty() {
            look.paint(pal.warning, "no model yet · paste an API key below")
        } else {
            format!("{} {}", self.model, look.paint(pal.subtle, format!("via {}", self.provider)))
        };
        let text = [
            look.paint(pal.primary.bold(), "n a s a q"),
            model,
            look.paint(pal.muted, truncate_to_width(&folder, w.saturating_sub(18))),
            look.paint(pal.subtle, concat!("v", env!("CARGO_PKG_VERSION"), " · / for commands · ctrl+q to quit")),
        ];
        let mut lines: Vec<String> = logo(&look).into_iter().zip(text).map(|(l, t)| format!("  {l}   {t}")).collect();
        lines.push(String::new());
        self.print(&lines);
    }

    fn echo_user(&mut self, text: &str) {
        let look = self.look;
        self.in_tools = false;
        let mark = look.paint(look.pal.primary, "▌");
        let (said, files) = match text.split_once("\n\n<attachments>\n") {
            Some((said, block)) => (said, block.lines().filter_map(|l| l.strip_prefix("- ")).collect()),
            None => (text, Vec::new()),
        };
        let mut lines = vec![String::new()];
        lines.extend(said.lines().map(|line| format!("{mark} {line}")));
        lines.extend(
            files
                .iter()
                .map(|f| format!("{mark} {} {}", look.paint(look.pal.info, "▣"), look.paint(look.pal.muted, f))),
        );
        self.print(&lines);
    }

    fn say(&mut self, text: impl Into<String>, style: anstyle::Style) {
        let look = self.look;
        let lines: Vec<String> = text.into().lines().map(|l| look.paint(style, l)).collect();
        self.print(&lines);
    }

    /// Print one finished line of the answer.
    fn text_line(&mut self, line: &str) {
        let look = self.look;
        let mut code = self.in_code;
        let md = markdown_line(&look, line, &mut code);
        self.in_code = code;
        let Some(md) = md else { return };
        let mut lines = Vec::new();
        if !self.block_started {
            lines.push(String::new());
            lines.push(format!("{} {md}", look.paint(look.pal.dot, "◆")));
            self.block_started = true;
            self.in_tools = false;
        } else {
            lines.push(format!("  {md}"));
        }
        self.print(&lines);
    }

    fn end_text(&mut self) {
        if !self.partial.is_empty() {
            let rest = std::mem::take(&mut self.partial);
            self.text_line(&rest);
        }
        self.block_started = false;
    }

    fn on_agent(&mut self, msg: Ui) {
        let look = self.look;
        let pal = look.pal;
        match msg {
            Ui::Approve(req, reply) => {
                self.end_text();
                let question = match req.tool.as_str() {
                    "shell_run" => "Run this command?",
                    "fs_write" => "Create or replace this file?",
                    "fs_edit" => "Edit this file?",
                    _ => "Allow this action?",
                };
                let mut body: Vec<String> = match &req.subject {
                    Subject::Command(c) => {
                        c.lines().take(8).map(|l| format!("  {} {l}", look.paint(pal.subtle, "│"))).collect()
                    }
                    Subject::Path(p) => vec![format!("  {} {p}", look.paint(pal.subtle, "│"))],
                    Subject::None => Vec::new(),
                };
                body.push(look.paint(pal.subtle, format!("  {}", req.reason)));
                let picker = Picker::new(
                    vec![
                        Item::new("Yes", "", "yes"),
                        Item::new("Yes, and don't ask again for this in this session", "", "always"),
                        Item::new("No, and tell NASAQ what to do instead", "esc", "no"),
                    ],
                    false,
                );
                self.pick = Some(Pick {
                    kind: PickKind::Approval,
                    title: question.into(),
                    warn: true,
                    body,
                    picker,
                    hint: "↑↓ or 1-3 · enter to choose · esc for no",
                });
                self.approval = Some(reply);
                self.sound("approval_needed");
            }
            Ui::Event(ev) => match ev {
                AgentEvent::TextDelta { text } => {
                    if let Some(b) = &mut self.busy {
                        b.pending_chars += text.chars().count();
                        b.activity = "writing".into();
                    }
                    self.answer.push_str(&text);
                    self.partial.push_str(&text);
                    while let Some(i) = self.partial.find('\n') {
                        let line: String = self.partial[..i].trim_end_matches('\r').to_string();
                        self.partial = self.partial[i + 1..].to_string();
                        self.text_line(&line);
                    }
                }
                AgentEvent::ToolStart { name, subject, .. } => {
                    self.end_text();
                    if let Some(b) = &mut self.busy {
                        b.activity = tool_activity(&name, &subject);
                    }
                    if name != "todo_write" {
                        let what = match &subject {
                            Subject::None => String::new(),
                            Subject::Path(p) => p.clone(),
                            Subject::Command(c) => c.lines().next().unwrap_or("").to_string(),
                        };
                        self.running_tool = Some(tool_step(&look, &name, &what, 100));
                    }
                }
                AgentEvent::ToolEnd { name, is_error, output, .. } => {
                    let tool = self.running_tool.take();
                    if let Some(b) = &mut self.busy {
                        b.activity = "thinking".into();
                    }
                    if name == "todo_write" && !is_error {
                        return;
                    }
                    let out: Vec<&str> =
                        output.lines().filter(|l| !l.trim().is_empty() && l.trim() != "[stderr]").collect();
                    let summary = if name == "fs_read" && !is_error {
                        format!("{} lines", out.len())
                    } else {
                        let first = out.first().map_or("no output".to_string(), |f| f.trim().to_string());
                        let more = if out.len() > 1 { format!("  (+{} lines)", out.len() - 1) } else { String::new() };
                        format!("{first}{more}")
                    };
                    let mark = if is_error { look.paint(pal.danger, "✗") } else { look.paint(pal.success, "✓") };
                    let head = tool.unwrap_or_else(|| tool_step(&look, &name, "", 100));
                    let style = if is_error { pal.danger } else { pal.subtle };
                    let w = term::usable_width();
                    let mut lines = Vec::new();
                    if !self.in_tools {
                        lines.push(String::new());
                    }
                    self.in_tools = true;
                    lines.push(fit(&format!("  {mark} {head}  {}", look.paint(style, summary)), w));
                    if self.verbose {
                        lines.extend(
                            out.iter()
                                .map(|l| format!("      {} {}", look.paint(pal.subtle, "│"), look.paint(style, l))),
                        );
                    }
                    self.print(&lines);
                }
                AgentEvent::Todos { todos } => {
                    self.end_text();
                    let mut lines = vec![
                        String::new(),
                        format!("{} {}", look.paint(pal.primary, "◇"), look.paint(pal.bold, "plan")),
                    ];
                    lines.extend(render_todos(&todos).lines().map(|l| format!("  {}", look.paint(pal.muted, l))));
                    self.print(&lines);
                }
                AgentEvent::Retry { attempt, wait_secs, error } => {
                    self.end_text();
                    self.say(format!("  … {error}; retrying in {wait_secs}s (attempt {attempt})"), pal.warning);
                }
                AgentEvent::Finished { reason } => {
                    self.end_text();
                    match reason {
                        StopReason::Completed => {}
                        StopReason::MaxTurns => {
                            self.say("Stopped: turn limit reached (raise --max-turns)", pal.warning)
                        }
                        StopReason::RepeatedFailure => {
                            self.say("Stopped: the same failing action repeated", pal.warning)
                        }
                        // A chat sets no finish tool, cost cap or deadline.
                        StopReason::Handover | StopReason::CostCap | StopReason::TimeLimit => {}
                    }
                }
                AgentEvent::Notice { notice } => {
                    if let Some(what) = crate::chat::notice_line(&notice) {
                        self.end_text();
                        self.say(format!("  {what}"), pal.muted);
                    }
                }
                AgentEvent::Usage { usage } => {
                    self.total_in += usage.input_tokens;
                    self.total_out += usage.output_tokens;
                    if let Some(b) = &mut self.busy {
                        b.out_real += usage.output_tokens;
                        b.pending_chars = 0;
                    }
                }
            },
        }
    }

    // ---- keys -----------------------------------------------------------------------------

    /// Read input that is already waiting into `ahead`; true if it holds a key press (a paste).
    fn typed_ahead(&mut self) -> bool {
        for _ in 0..2 {
            while let Ok(ev) = self.keys.try_recv() {
                self.ahead.push_back(ev);
            }
            if !self.ahead.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(3));
        }
        self.ahead
            .iter()
            .any(|ev| matches!(ev, Event::Key(k) if k.kind != KeyEventKind::Release) || matches!(ev, Event::Paste(_)))
    }

    fn on_key(&mut self, ev: Event, busy: bool) -> Act {
        let key = match ev {
            Event::Paste(text) => {
                match &mut self.pick {
                    Some(p) => text.chars().filter(|c| !c.is_control()).for_each(|c| p.picker.type_char(c)),
                    None => self.paste_text(&text),
                }
                return Act::None;
            }
            Event::Key(k) if k.kind != KeyEventKind::Release => k,
            _ => return Act::None,
        };
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL) && !key.modifiers.contains(KeyModifiers::ALT);
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);

        // Keys that work everywhere.
        match key.code {
            KeyCode::Char('q') if ctrl => return Act::Quit,
            KeyCode::Char('s') if ctrl => {
                if busy {
                    return Act::Stop;
                }
                self.notify("Nothing is running");
                return Act::None;
            }
            _ => {}
        }

        if let Some(p) = &mut self.pick {
            let kind = p.kind;
            return match picker_key(&mut p.picker, &Event::Key(key)) {
                Some(PickKey::Chose(v)) => self.picked(kind, v),
                Some(PickKey::Cancel) => self.pick_cancelled(kind),
                _ => Act::None,
            };
        }
        if busy && key.code == KeyCode::Esc && self.input.is_empty() && self.kind == InputKind::Prompt {
            return Act::Stop;
        }
        self.edit(key, ctrl, shift)
    }

    fn picked(&mut self, kind: PickKind, value: String) -> Act {
        self.pick = None;
        if kind != PickKind::Approval {
            return Act::Picked(kind, value);
        }
        let look = self.look;
        let reply = match value.as_str() {
            "yes" => Some(Approval::Once),
            "always" => Some(Approval::Always),
            _ => None,
        };
        match reply {
            Some(a) => {
                self.sound("accept");
                // A plain yes shows as the tool running; only "don't ask again" needs a note.
                if a == Approval::Always {
                    self.say("  ↳ allowed for the rest of this session", look.pal.success);
                }
                if let Some(tx) = self.approval.take() {
                    let _ = tx.send(a);
                }
            }
            None => {
                self.kind = InputKind::Feedback;
                self.input.clear();
            }
        }
        Act::None
    }

    fn pick_cancelled(&mut self, kind: PickKind) -> Act {
        self.pick = None;
        match kind {
            PickKind::Approval => {
                self.deny(None);
                Act::None
            }
            PickKind::Trust => Act::Quit,
            PickKind::AddModel | PickKind::Detected => {
                self.pending_add = None;
                Act::None
            }
            _ => Act::None,
        }
    }

    fn deny(&mut self, feedback: Option<String>) {
        let look = self.look;
        let note = match &feedback {
            Some(f) => format!("  ↳ declined: {f}"),
            None => "  ↳ declined".into(),
        };
        self.say(note, look.pal.danger);
        self.sound("discard");
        if let Some(tx) = self.approval.take() {
            let _ = tx.send(Approval::Deny { feedback });
        }
        self.kind = InputKind::Prompt;
        self.input.clear();
    }

    fn edit(&mut self, key: KeyEvent, ctrl: bool, shift: bool) -> Act {
        let matches = self.slash_matches();
        match key.code {
            KeyCode::Enter => {
                let newline = key.modifiers.intersects(KeyModifiers::SHIFT | KeyModifiers::ALT);
                if newline || self.typed_ahead() {
                    self.input.insert('\n');
                    return Act::None;
                }
                if let Some((cmd, _)) = matches.get(self.slash_sel.min(matches.len().saturating_sub(1))) {
                    if self.input.text() != *cmd && !NO_ARGS.contains(cmd) {
                        self.input.set(&format!("{cmd} "));
                        return Act::None;
                    }
                    self.input.set(cmd);
                }
                let text = self.input.text();
                if text.trim().is_empty() && (self.chips.is_empty() || self.kind != InputKind::Prompt) {
                    return Act::None;
                }
                self.input.clear();
                self.slash_sel = 0;
                match self.kind {
                    InputKind::Feedback => {
                        self.deny(Some(text.trim().to_string()));
                        Act::None
                    }
                    InputKind::Key => Act::ApiKey(text.trim().to_string()),
                    InputKind::Prompt => {
                        if !text.trim().is_empty() && self.history.last() != Some(&text) {
                            self.history.push(text.clone());
                        }
                        self.hist = self.history.len();
                        if text.trim_start().starts_with('/') {
                            return Act::Submit(text);
                        }
                        match self.with_attachments(&text) {
                            Ok(full) => Act::Submit(full),
                            Err(e) => {
                                self.input.set(&text);
                                self.notify(format!("{e:#}"));
                                Act::None
                            }
                        }
                    }
                }
            }
            KeyCode::Char('j') if ctrl => {
                self.input.insert('\n');
                Act::None
            }
            KeyCode::Char('c') if ctrl => {
                let (what, text) = match self.input.selected_text() {
                    Some(t) => ("selection", t),
                    None if !self.input.is_empty() && self.kind != InputKind::Key => ("line", self.input.text()),
                    None => ("last answer", self.last_answer.clone()),
                };
                if text.is_empty() {
                    self.notify("Nothing to copy yet · ctrl+q quits");
                } else if self.clip.copy(&text) {
                    self.notify(format!("Copied the {what} ({} characters)", text.chars().count()));
                } else {
                    self.notify("Couldn't reach the clipboard");
                }
                Act::None
            }
            KeyCode::Char('v') if ctrl => {
                // Copied files first, then text, then a picture: an office app copies text
                // together with a picture of it, and that should paste as text.
                let prompt = self.kind == InputKind::Prompt;
                if prompt && let Some(files) = self.clip.paste_files() {
                    self.add_files(files);
                } else if let Some(t) = self.clip.paste().filter(|t| !t.is_empty()) {
                    self.paste_text(&t);
                } else if prompt && let Some(png) = self.clip.paste_image() {
                    self.add_picture(png);
                } else {
                    self.notify("The clipboard is empty or unavailable");
                }
                Act::None
            }
            KeyCode::Char('a') if ctrl => {
                self.input.select_all();
                Act::None
            }
            KeyCode::Char('w') if ctrl => {
                self.input.delete_word_back();
                Act::None
            }
            KeyCode::Char('u') if ctrl => {
                self.input.clear();
                Act::None
            }
            KeyCode::Char('d') if ctrl && self.input.is_empty() => Act::Quit,
            KeyCode::Char(_) if ctrl => Act::None,
            KeyCode::Char(c) => {
                if c == ' ' && self.kind == InputKind::Prompt && self.take_at_word() {
                    // The word became a chip; a space is already there unless it was the first.
                    if self.input.chars()[..self.input.cursor()].last().is_some_and(|c| !c.is_whitespace()) {
                        self.input.insert(c);
                    }
                    return Act::None;
                }
                self.input.insert(c);
                self.slash_sel = 0;
                Act::None
            }
            KeyCode::Backspace if ctrl || key.modifiers.contains(KeyModifiers::ALT) => {
                self.input.delete_word_back();
                Act::None
            }
            KeyCode::Backspace => {
                if self.input.cursor() == 0 && self.input.selection().is_none() && self.remove_chip() {
                    return Act::None;
                }
                self.input.backspace();
                self.slash_sel = 0;
                Act::None
            }
            KeyCode::Delete => {
                self.input.delete();
                Act::None
            }
            KeyCode::Left => {
                self.input.left(shift, ctrl);
                Act::None
            }
            KeyCode::Right => {
                self.input.right(shift, ctrl);
                Act::None
            }
            KeyCode::Home => {
                self.input.home(shift);
                Act::None
            }
            KeyCode::End => {
                self.input.end(shift);
                Act::None
            }
            KeyCode::Up => {
                if !matches.is_empty() {
                    self.slash_sel = if self.slash_sel == 0 { matches.len() - 1 } else { self.slash_sel - 1 };
                } else if !self.input.up(shift) && !shift && self.kind == InputKind::Prompt && self.hist > 0 {
                    if self.hist == self.history.len() {
                        self.draft = self.input.text();
                    }
                    self.hist -= 1;
                    self.input.set(&self.history[self.hist]);
                }
                Act::None
            }
            KeyCode::Down => {
                if !matches.is_empty() {
                    self.slash_sel = (self.slash_sel + 1) % matches.len();
                } else if !self.input.down(shift)
                    && !shift
                    && self.kind == InputKind::Prompt
                    && self.hist < self.history.len()
                {
                    self.hist += 1;
                    let next = self.history.get(self.hist).cloned().unwrap_or_else(|| self.draft.clone());
                    self.input.set(&next);
                }
                Act::None
            }
            KeyCode::Tab => {
                if let Some((cmd, _)) = matches.get(self.slash_sel.min(matches.len().saturating_sub(1))) {
                    self.input.set(cmd);
                }
                Act::None
            }
            KeyCode::BackTab => {
                self.mode = next_mode(self.mode, self.bypass_allowed);
                if self.busy.is_some() {
                    self.notify("The new mode applies from the next request");
                }
                Act::None
            }
            KeyCode::Esc => {
                match self.kind {
                    InputKind::Feedback => self.deny(None),
                    InputKind::Key if !self.model.is_empty() => {
                        self.kind = InputKind::Prompt;
                        self.input.clear();
                    }
                    _ if self.input.selection().is_some() => self.input.deselect(),
                    _ if self.input.is_empty() => {}
                    _ if self.last_esc.is_some_and(|t| t.elapsed() < Duration::from_millis(900)) => {
                        self.input.clear();
                        self.last_esc = None;
                    }
                    _ => {
                        self.last_esc = Some(Instant::now());
                        self.notify("Press esc again to clear the line");
                    }
                }
                Act::None
            }
            _ => Act::None,
        }
    }

    // ---- requests ---------------------------------------------------------------------------

    fn start_busy(&mut self, activity: &str) {
        let verb = VERBS[(self.frame + self.history.len() * 7) % VERBS.len()];
        self.busy =
            Some(Busy { verb, started: Instant::now(), out_real: 0, pending_chars: 0, activity: activity.into() });
    }

    /// Run `fut` while animating; Esc, Ctrl+S or Ctrl+Q cancel it.
    async fn wait<T>(&mut self, activity: &str, fut: impl Future<Output = T>) -> Option<T> {
        self.start_busy(activity);
        tokio::pin!(fut);
        let mut tick = tokio::time::interval(Duration::from_millis(90));
        let result = loop {
            tokio::select! {
                r = &mut fut => break Some(r),
                ev = self.next_key() => match ev {
                    Some(ev) => match self.on_key(ev, true) {
                        Act::Stop => break None,
                        Act::Quit => { self.quit = true; break None }
                        _ => {}
                    },
                    None => break None,
                },
                _ = tick.tick() => { self.frame += 1; self.draw(); }
            }
        };
        self.busy = None;
        result
    }
}

/// What the loop needs besides the screen: the HTTP client, options and the open session.
struct Ctx<'a> {
    http: &'a reqwest::Client,
    opts: &'a ChatOpts,
    s: Option<Session>,
}

async fn request(app: &mut App, ctx: &mut Ctx<'_>, text: String) {
    let Some(s) = ctx.s.as_mut() else {
        app.notify("Connect a model first: paste an API key");
        return;
    };
    if s.agent.mode() != app.mode {
        s.agent.set_mode(app.mode);
        if let Ok(root) = std::env::current_dir() {
            s.agent.cfg.system = build_system(&root, app.mode, ctx.opts);
        }
    }
    app.echo_user(&text);
    app.sound("send");
    app.start_busy("thinking");
    app.answer.clear();
    let (tx, mut rx) = unbounded_channel();
    let mut io = ChanIo { tx };
    let result = {
        let turn = run_turn(s, &text, &mut io);
        tokio::pin!(turn);
        let mut tick = tokio::time::interval(Duration::from_millis(90));
        loop {
            tokio::select! {
                r = &mut turn => break Some(r),
                Some(msg) = rx.recv() => app.on_agent(msg),
                ev = app.next_key() => match ev {
                    Some(ev) => match app.on_key(ev, true) {
                        Act::Stop => break None,
                        Act::Quit => { app.quit = true; break None }
                        Act::Submit(t) => app.queue.push_back(t),
                        _ => {}
                    },
                    None => break None,
                },
                _ = tick.tick() => { app.frame += 1; app.draw(); }
            }
        }
    };
    while let Ok(msg) = rx.try_recv() {
        app.on_agent(msg);
    }
    app.end_text();
    app.running_tool = None;
    if app.approval.take().is_some() {
        app.pick = None;
        app.kind = InputKind::Prompt;
    }
    let took = app.busy.as_ref().map(|b| compact_duration(b.started.elapsed())).unwrap_or_default();
    let took_ms = app.busy.as_ref().map(|b| b.started.elapsed().as_millis() as u64).unwrap_or(0);
    let out = app.busy.as_ref().map(|b| b.out_real + (b.pending_chars / 4) as u64).unwrap_or(0);
    app.busy = None;
    app.cost = s.cost.display();
    let look = app.look;
    let pal = look.pal;
    match result {
        Some(Ok(())) => {
            if took_ms >= AGENT_DONE_AFTER.as_millis() as u64 {
                app.sound("agent_done");
            }
            app.phase = Phase::Done;
            app.last_answer = app.answer.trim().to_string();
            app.print(&[String::new(), look.paint(pal.subtle, format!("── {took} · ↓ {} tokens", compact_count(out)))]);
        }
        Some(Err(e)) => {
            app.sound("error");
            app.phase = Phase::Failed;
            app.print(&[String::new(), look.paint(pal.danger, format!("✗ {e:#}"))]);
        }
        None => {
            s.agent.recover_interrupted();
            // The request was dropped mid-way, so it records its own end here.
            s.record("request.finished", serde_json::json!({ "outcome": "stopped", "ms": took_ms }));
            app.phase = Phase::Failed;
            app.print(&[
                String::new(),
                look.paint(pal.warning, format!("── stopped after {took} · tell NASAQ what to do instead")),
            ]);
        }
    }
    if let Some(warning) = s.persist() {
        app.say(warning, pal.warning);
    }
}

/// Switch the session to another provider or model, keeping the conversation.
fn reopen(app: &mut App, ctx: &mut Ctx<'_>, provider: &str, model: Option<String>) -> Result<()> {
    let saved = ctx.s.as_mut().map(|s| {
        s.transcript.messages = s.agent.messages.clone();
        s.transcript.usage = s.agent.usage;
        s.transcript.cost = Some(s.cost);
        s.transcript.clone()
    });
    let mut s = open_with(ctx.http, ctx.opts, Some(provider), model, Some(app.mode))?;
    if let Some(t) = saved {
        s.attach(t);
    }
    app.provider = s.provider_name.clone();
    app.model = s.agent.cfg.model.clone();
    ctx.s = Some(s);
    Ok(())
}

fn remember_default(provider: &str, model: Option<&str>) -> Result<()> {
    let mut cfg = Config::load()?;
    if let Some(m) = model
        && let Some(p) = cfg.find_mut(provider)
    {
        p.default_model = Some(m.to_string());
    }
    cfg.default_provider = Some(provider.to_string());
    cfg.save()
}

async fn command(app: &mut App, ctx: &mut Ctx<'_>, text: &str) {
    let look = app.look;
    let pal = look.pal;
    let (cmd, arg) = text.trim().split_once(' ').map_or((text.trim(), ""), |(a, b)| (a, b.trim()));
    app.echo_user(text.trim());
    match cmd {
        "/exit" | "/quit" => app.quit = true,
        "/help" => app.say(HELP, pal.muted),
        "/clear" => {
            if let Some(s) = ctx.s.as_mut() {
                s.start_fresh();
            }
            app.total_in = 0;
            app.total_out = 0;
            app.cost = "$0.0000".into();
            app.live.clear();
            term::clear_screen();
            app.header();
        }
        "/sound" => toggle_sound(app, arg),
        "/resume" if !arg.is_empty() => resume(app, ctx, arg),
        "/resume" => open_resume_picker(app),
        "/copy" => {
            if app.last_answer.is_empty() {
                app.notify("No answer to copy yet");
            } else {
                let text = app.last_answer.clone();
                let ok = app.clip.copy(&text);
                app.notify(if ok { "Copied the last answer" } else { "Couldn't reach the clipboard" });
            }
        }
        "/task" => {
            let http = ctx.http.clone();
            let text = arg.to_string();
            match app.wait("recording the task", async move { crate::intake::cli::slash(&http, &text).await }).await {
                Some(Ok(line)) => app.say(line, pal.muted),
                Some(Err(e)) => app.notify(format!("{e:#}")),
                None => {}
            }
        }
        "/setup" => {
            match std::env::current_dir().map_err(anyhow::Error::from).and_then(|d| crate::setup::status(&d, "en")) {
                Ok(s) => {
                    let mut lines = vec![format!("Getting started  {}/{} done", s["done"], s["total"])];
                    for i in s["items"].as_array().into_iter().flatten() {
                        let mark = if i["ok"] == true { "✓" } else { "○" };
                        lines.push(format!(
                            "{mark} {} · {}",
                            i["title"].as_str().unwrap_or(""),
                            i["detail"].as_str().unwrap_or("")
                        ));
                        if i["ok"] != true
                            && let Some(cmd) = i["fix"]["command"].as_str()
                        {
                            lines.push(format!("    → {cmd}"));
                        }
                    }
                    app.say(lines.join("\n"), pal.muted);
                }
                Err(e) => app.notify(format!("Couldn't check the setup: {e:#}")),
            }
        }
        "/usage" => {
            let msg = match ctx.s.as_ref() {
                Some(s) => crate::pricing::usage_report(&s.requests, &s.agent.usage, &s.cost).join("\n"),
                None => format!("Tokens in this conversation: {} in · {} out", app.total_in, app.total_out),
            };
            app.say(msg, pal.muted);
        }
        "/mode" => match Mode::parse(arg) {
            Some(m) => set_mode(app, m),
            None => {
                let picker = Picker::new(
                    [Mode::Ask, Mode::Auto, Mode::Plan, Mode::Bypass]
                        .iter()
                        .map(|m| {
                            let hint = match m {
                                Mode::Plan => "read-only: look and plan, change nothing",
                                Mode::Ask => "approve every edit and command",
                                Mode::Auto => "run edits and commands within policy",
                                Mode::Bypass => "never ask; deny rules still apply",
                            };
                            Item::new(m.name(), hint, m.name())
                        })
                        .collect(),
                    false,
                )
                .select_value(app.mode.name());
                app.pick = Some(Pick {
                    kind: PickKind::Mode,
                    title: "Permission mode".into(),
                    warn: false,
                    body: vec![],
                    picker,
                    hint: "↑↓ · enter to choose · esc to cancel",
                });
            }
        },
        "/role" => {
            let Ok(cwd) = std::env::current_dir() else { return };
            match Config::load().and_then(|cfg| crate::roles::list(&cfg, &cwd)) {
                Ok(roles) => {
                    let items = roles
                        .iter()
                        .map(|r| {
                            let s = |v: &serde_json::Value| v.as_str().unwrap_or("").to_string();
                            let uses = match r["resolved"]["model"].as_str() {
                                Some(m) => format!("{} → {}:{m}", s(&r["binding"]), s(&r["resolved"]["provider"])),
                                None => format!("{} · {}", s(&r["binding"]), s(&r["resolved"]["error"])),
                            };
                            Item::new(s(&r["display"]["en"]), uses, s(&r["id"]))
                        })
                        .collect();
                    app.pick = Some(Pick {
                        kind: PickKind::Role,
                        title: "Choose a role".into(),
                        warn: false,
                        body: vec![look.paint(
                            pal.muted,
                            "Its model is saved for all projects (`nasaq role set … --project` for one)",
                        )],
                        picker: Picker::new(items, false),
                        hint: "↑↓ · enter to choose · esc to cancel",
                    });
                }
                Err(e) => app.say(format!("Couldn't load the roles: {e:#}"), pal.danger),
            }
        }
        "/model" if !arg.is_empty() => {
            if let Some(s) = ctx.s.as_mut() {
                s.agent.cfg.model = arg.to_string();
                app.model = arg.to_string();
                app.say(format!("Model: {arg}"), pal.muted);
            }
        }
        "/model" => {
            if ctx.s.is_none() {
                app.kind = InputKind::Key;
                return;
            }
            let provider_name = app.provider.clone();
            let http = ctx.http.clone();
            let load = async move {
                let cfg = Config::load()?;
                let p = cfg.resolve(Some(&provider_name))?;
                let manifest = Registry::builtin().get(&p.manifest_id)?;
                let conn = provider::connect(p)?;
                let mut models = conn.discover_models(&http).await?;
                models.sort();
                anyhow::Ok((manifest, models))
            };
            match app.wait("loading models", load).await {
                Some(Ok((manifest, models))) if !models.is_empty() => {
                    let picker = provider::model_picker(manifest, &models, Some(&app.model));
                    let body = vec![look.paint(pal.muted, format!("{} models from {}", models.len(), app.provider))];
                    app.pick = Some(Pick {
                        kind: PickKind::Model,
                        title: "Choose a model".into(),
                        warn: false,
                        body,
                        picker,
                        hint: "type to filter · ↑↓ · enter to choose · esc to cancel",
                    });
                }
                Some(Ok(_)) => app.say("This provider didn't list any models; use /model <id>", pal.warning),
                Some(Err(e)) => app.say(format!("Couldn't load models: {e:#}"), pal.danger),
                None => {}
            }
        }
        "/provider" => {
            let cfg = Config::load().unwrap_or_default();
            let mut items: Vec<Item> = cfg
                .providers
                .iter()
                .map(|p| {
                    let current = if p.name == app.provider { "current · " } else { "" };
                    Item::new(
                        p.name.clone(),
                        format!("{current}{}", p.default_model.as_deref().unwrap_or("no model")),
                        p.name.clone(),
                    )
                })
                .collect();
            items.push(Item::new("Add a provider", "paste an API key", "+add"));
            let picker = Picker::new(items, false).select_value(&app.provider);
            app.pick = Some(Pick {
                kind: PickKind::Provider,
                title: "Provider".into(),
                warn: false,
                body: vec![],
                picker,
                hint: "↑↓ · enter to choose · esc to cancel",
            });
        }
        _ => app.say(format!("Unknown command {cmd} · type / to see them"), pal.warning),
    }
}

/// `/sound [on|off]`: switches interface sounds for every project (no argument: the other way).
fn toggle_sound(app: &mut App, arg: &str) {
    let pal = app.look.pal;
    let was_on = crate::settings_api::sound_setting(&app.root) == "on";
    let on = match arg.to_ascii_lowercase().as_str() {
        "" => !was_on,
        "on" => true,
        "off" => false,
        other => return app.say(format!("`/sound` is on or off, not `{other}`"), pal.warning),
    };
    // Played before turning off, so switching off is still heard.
    if !on {
        app.sound("toggle_off");
    }
    let value = if on { "on" } else { "off" };
    if let Err(e) = crate::settings_api::set(&app.root, "sound", crate::settings_api::Scope::Default, Some(value)) {
        return app.say(format!("Couldn't change sounds: {e:#}"), pal.danger);
    }
    if on {
        app.sound("toggle_on");
    }
    let now = crate::settings_api::sound_setting(&app.root);
    let note = if now == value {
        format!("Sounds {value} for every project")
    } else {
        format!("Sounds {value} for every project; this project's own setting keeps them {now}")
    };
    app.say(note, pal.muted);
}

fn set_mode(app: &mut App, m: Mode) {
    app.bypass_allowed |= m == Mode::Bypass;
    app.mode = m;
    let line = format!("  {} {}", app.look.paint(app.look.pal.subtle, "mode"), mode_line(&app.look, m, false));
    app.print(&[line]);
}

/// Show the saved conversations for this folder to choose from.
fn open_resume_picker(app: &mut App) {
    let pal = app.look.pal;
    let list = std::env::current_dir().map_err(anyhow::Error::from).and_then(|d| transcript::list(&d));
    let list = match list {
        Ok(l) if !l.is_empty() => l,
        Ok(_) => return app.say("No saved conversations in this folder yet.", pal.muted),
        Err(e) => return app.say(format!("Couldn't read saved conversations: {e:#}"), pal.danger),
    };
    let now = transcript::now_unix();
    let items = list
        .iter()
        .map(|c| {
            let n = if c.requests == 1 { "1 request".to_string() } else { format!("{} requests", c.requests) };
            let title = if c.title.is_empty() { "(no text)".to_string() } else { c.title.clone() };
            Item::new(title, format!("{} · {n}", transcript::ago(c.updated_unix, now)), c.id.clone())
        })
        .collect();
    app.pick = Some(Pick {
        kind: PickKind::Resume,
        title: "Resume a conversation".into(),
        warn: false,
        body: vec![],
        picker: Picker::new(items, true),
        hint: "type to filter · ↑↓ · enter to resume · esc to cancel",
    });
}

/// Switch to saved conversation `id` and show where it left off.
fn resume(app: &mut App, ctx: &mut Ctx<'_>, id: &str) {
    let pal = app.look.pal;
    let Some(s) = ctx.s.as_mut() else {
        return app.notify("Connect a model first: paste an API key");
    };
    let t = match std::env::current_dir().map_err(anyhow::Error::from).and_then(|d| transcript::load(&d, id)) {
        Ok(t) => t,
        Err(e) => return app.say(format!("{e:#}"), pal.danger),
    };
    if let Some(warning) = s.persist() {
        app.say(warning, pal.warning);
    }
    s.attach(t);
    app.live.clear();
    term::clear_screen();
    app.header();
    replay(app, s);
    app.sound("rewind");
}

/// Print the end of the conversation `s` holds, so a resumed session shows where it left off.
fn replay(app: &mut App, s: &Session) {
    const SHOWN: usize = 30;
    let look = app.look;
    let pal = look.pal;
    let msgs: &[Message] = &s.agent.messages;
    let failed: std::collections::HashSet<&str> = msgs
        .iter()
        .flat_map(|m| &m.parts)
        .filter_map(|p| match p {
            Part::ToolResult { call_id, is_error: true, .. } => Some(call_id.as_str()),
            _ => None,
        })
        .collect();
    let skip = msgs.len().saturating_sub(SHOWN);
    if skip > 0 {
        app.say(format!("  … {skip} earlier messages"), pal.subtle);
    }
    for m in &msgs[skip..] {
        for part in &m.parts {
            match (m.role, part) {
                (Role::User, Part::Text { text }) => app.echo_user(text),
                (Role::Assistant, Part::Text { text }) => {
                    for line in text.lines() {
                        app.text_line(line.trim_end_matches('\r'));
                    }
                    app.end_text();
                }
                (Role::Assistant, Part::ToolCall { id, name, arguments }) if name != "todo_write" => {
                    let what = ["path", "command", "pattern"]
                        .iter()
                        .find_map(|k| arguments.get(k).and_then(|v| v.as_str()))
                        .map(|w| w.lines().next().unwrap_or("").to_string())
                        .unwrap_or_default();
                    let mark = if failed.contains(id.as_str()) {
                        look.paint(pal.danger, "✗")
                    } else {
                        look.paint(pal.success, "✓")
                    };
                    let mut lines = Vec::new();
                    if !app.in_tools {
                        lines.push(String::new());
                    }
                    app.in_tools = true;
                    lines.push(format!("  {mark} {}", tool_step(&look, name, &what, 100)));
                    app.print(&lines);
                }
                _ => {}
            }
        }
    }
    app.total_in = s.agent.usage.input_tokens;
    app.total_out = s.agent.usage.output_tokens;
    app.cost = s.cost.display();
    let t = &s.transcript;
    let now = transcript::now_unix();
    app.print(&[
        String::new(),
        look.paint(pal.subtle, format!("── resumed {} · last active {}", t.id, transcript::ago(t.updated_unix, now))),
    ]);
}

async fn on_picked(app: &mut App, ctx: &mut Ctx<'_>, kind: PickKind, value: String) {
    let pal = app.look.pal;
    match kind {
        PickKind::Resume => resume(app, ctx, &value),
        PickKind::Mode => {
            if let Some(m) = Mode::parse(&value) {
                set_mode(app, m);
            }
        }
        PickKind::Role => {
            let provider_name = app.provider.clone();
            let http = ctx.http.clone();
            let load = async move {
                let cfg = Config::load()?;
                let p = cfg.resolve(Some(&provider_name))?;
                let conn = provider::connect(p)?;
                let mut models = conn.discover_models(&http).await?;
                models.sort();
                anyhow::Ok((p.name.clone(), models))
            };
            let (name, models) = match app.wait("loading models", load).await {
                Some(Ok(x)) => x,
                Some(Err(e)) => {
                    app.say(format!("Couldn't load models: {e:#}"), pal.danger);
                    return;
                }
                None => return,
            };
            let mut items = vec![Item::new("Default", "the role's own default", "default")];
            for r in ["fast", "balanced", "smart"] {
                items.push(Item::new(format!("route:{r}"), "whatever this route stands for", format!("route:{r}")));
            }
            items.extend(models.iter().map(|m| Item::new(m.clone(), name.clone(), format!("{name}:{m}"))));
            app.role_pending = Some(value.clone());
            app.pick = Some(Pick {
                kind: PickKind::RoleModel,
                title: format!("Model for {value}"),
                warn: false,
                body: vec![],
                picker: Picker::new(items, true),
                hint: "type to filter · ↑↓ · enter to choose · esc to cancel",
            });
        }
        PickKind::RoleModel => {
            let Some(role) = app.role_pending.take() else { return };
            let to = (value != "default").then_some(value.as_str());
            let Ok(cwd) = std::env::current_dir() else { return };
            match crate::roles::change(&cwd, crate::roles::Scope::Global, crate::roles::Change::Role(&role), to) {
                Ok(_) => app.say(format!("{role} now uses {}", to.unwrap_or("its default")), pal.muted),
                Err(e) => app.say(format!("Couldn't change {role}: {e:#}"), pal.danger),
            }
        }
        PickKind::Model => {
            if let Some(s) = ctx.s.as_mut() {
                s.agent.cfg.model = value.clone();
            }
            app.model = value.clone();
            let saved = remember_default(&app.provider.clone(), Some(&value)).is_ok();
            let note = if saved { " (saved as the default)" } else { "" };
            app.say(format!("Model: {value}{note}"), pal.muted);
        }
        PickKind::Provider if value == "+add" => {
            app.kind = InputKind::Key;
            app.input.clear();
        }
        PickKind::Provider => match reopen(app, ctx, &value, None) {
            Ok(()) => {
                let _ = remember_default(&value, None);
                let msg = format!("Provider: {} · {}", app.provider, app.model);
                app.say(msg, pal.muted);
            }
            Err(e) => app.say(format!("Couldn't switch: {e:#}"), pal.danger),
        },
        PickKind::Detected => {
            let key = app.pending_add.take().map(|(_, k)| k);
            if let (Some(key), Ok(m)) = (key, Registry::builtin().get(&value)) {
                check_key(app, ctx, m, key).await;
            }
        }
        PickKind::AddModel => {
            if let Some((manifest, key)) = app.pending_add.take() {
                finish_add(app, ctx, manifest, &key, value);
            }
        }
        PickKind::Approval | PickKind::Trust => {}
    }
}

async fn on_api_key(app: &mut App, ctx: &mut Ctx<'_>, key: String) {
    let pal = app.look.pal;
    let found = Registry::builtin().detect(&key);
    match found.as_slice() {
        [] => app.say(
            "Couldn't recognise that key. Check it, or run `nasaq provider add <id>` for other providers \
             (`nasaq provider catalog` lists them).",
            pal.danger,
        ),
        [one] => check_key(app, ctx, one, key).await,
        many => {
            let items = many.iter().map(|m| Item::new(m.display_name.clone(), m.id.clone(), m.id.clone())).collect();
            app.pending_add = Some((many[0], key));
            app.pick = Some(Pick {
                kind: PickKind::Detected,
                title: "That key fits several providers. Which is it?".into(),
                warn: false,
                body: vec![],
                picker: Picker::new(items, false),
                hint: "↑↓ · enter to choose · esc to cancel",
            });
        }
    }
}

async fn check_key(app: &mut App, ctx: &mut Ctx<'_>, manifest: &'static ProviderManifest, key: String) {
    let look = app.look;
    let pal = look.pal;
    let http = ctx.http.clone();
    let k = key.clone();
    let label = format!("checking the {} key", manifest.display_name);
    let checked = app.wait(&label, async move { provider::check(&http, manifest, None, Some(k)).await }).await;
    match checked {
        Some(Ok((_, models))) if !models.is_empty() => {
            let picker = provider::model_picker(manifest, &models, None);
            let body = vec![
                look.paint(pal.success, format!("✓ {} key works · {} models", manifest.display_name, models.len())),
            ];
            app.pending_add = Some((manifest, key));
            app.pick = Some(Pick {
                kind: PickKind::AddModel,
                title: "Choose a model".into(),
                warn: false,
                body,
                picker,
                hint: "type to filter · ↑↓ · enter to choose · esc to cancel",
            });
        }
        Some(Ok(_)) => {
            let guess = manifest.default_model_hints.first().cloned().unwrap_or_default();
            finish_add(app, ctx, manifest, &key, guess);
        }
        Some(Err(e)) => app.say(format!("✗ {e:#}"), pal.danger),
        None => {}
    }
}

fn finish_add(app: &mut App, ctx: &mut Ctx<'_>, manifest: &'static ProviderManifest, key: &str, model: String) {
    let pal = app.look.pal;
    let saved = Config::load().and_then(|mut cfg| {
        provider::save(&mut cfg, manifest, &manifest.id, None, Some(key), Some(model.clone()))?;
        cfg.default_provider = Some(manifest.id.clone());
        cfg.save()
    });
    if let Err(e) = saved {
        app.say(format!("✗ {e:#}"), pal.danger);
        return;
    }
    match reopen(app, ctx, &manifest.id, Some(model)) {
        Ok(()) => {
            app.kind = InputKind::Prompt;
            let msg = format!("✓ Connected {} · {} · the key is in your OS keychain", manifest.display_name, app.model);
            app.say(msg, pal.success);
            app.sound("key_connected");
        }
        Err(e) => app.say(format!("✗ {e:#}"), pal.danger),
    }
}

/// Ask once per folder whether NASAQ may work in it. Returns false to exit.
async fn trust(app: &mut App) -> Result<bool> {
    let dir = std::env::current_dir()?;
    let mut cfg = Config::load()?;
    if cfg.is_trusted(&dir) {
        return Ok(true);
    }
    let home = nasaq_platform::paths::home_dir().is_ok_and(|h| h == dir);
    let look = app.look;
    let pal = look.pal;
    let mut body = vec![
        format!("{} {}", look.paint(pal.bold, home_short(&dir)), look.paint(pal.subtle, folder_summary(&dir))),
        String::new(),
        "NASAQ will read files, make changes and run commands here,".into(),
        "always within the permission mode you choose.".into(),
    ];
    if home {
        body.push(look.paint(pal.muted, "This is your home folder: NASAQ won't remember it."));
    }
    let mut items = Vec::new();
    if !home {
        items.push(Item::new("Work here", "remember this folder", "yes"));
    }
    items.push(Item::new("Only this time", "ask again next time", "once"));
    items.push(Item::new("Not here", "exit", "no"));
    app.pick = Some(Pick {
        kind: PickKind::Trust,
        title: "First time in this folder".into(),
        warn: false,
        body,
        picker: Picker::new(items, false),
        hint: "↑↓ · enter to choose · esc to exit",
    });
    loop {
        app.draw();
        let Some(ev) = app.next_key().await else { return Ok(false) };
        match app.on_key(ev, false) {
            Act::Picked(PickKind::Trust, v) => {
                if v == "yes" {
                    cfg.trusted_folders.push(dir.display().to_string());
                    cfg.save()?;
                }
                return Ok(v != "no");
            }
            Act::Quit => return Ok(false),
            _ => {}
        }
    }
}

/// What a folder looks like at a glance: `git · Rust, Node · 12 items`.
fn folder_summary(dir: &std::path::Path) -> String {
    const KINDS: &[(&str, &str)] = &[
        ("Cargo.toml", "Rust"),
        ("package.json", "Node"),
        ("pubspec.yaml", "Flutter"),
        ("pyproject.toml", "Python"),
        ("requirements.txt", "Python"),
        ("go.mod", "Go"),
        ("pom.xml", "Java"),
        ("build.gradle", "Gradle"),
        ("Gemfile", "Ruby"),
        ("composer.json", "PHP"),
    ];
    let Ok(rd) = std::fs::read_dir(dir) else { return String::new() };
    let names: Vec<String> = rd.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    let mut parts = Vec::new();
    if names.iter().any(|n| n == ".git") {
        parts.push("git".to_string());
    }
    let mut kinds: Vec<&str> = Vec::new();
    for (file, kind) in KINDS {
        if names.iter().any(|n| n == file) && !kinds.contains(kind) {
            kinds.push(kind);
        }
    }
    if names.iter().any(|n| n.ends_with(".sln") || n.ends_with(".csproj")) {
        kinds.push(".NET");
    }
    if !kinds.is_empty() {
        parts.push(kinds.join(", "));
    }
    let shown = names.iter().filter(|n| !n.starts_with('.')).count();
    parts.push(match shown {
        0 => "empty".into(),
        1 => "1 item".into(),
        n => format!("{n} items"),
    });
    parts.join(" · ")
}

/// Commands starting with `typed`, an exact match first (so `/mode` + Enter isn't `/model`).
fn matching_commands(typed: &str) -> Vec<(&'static str, &'static str)> {
    let mut found: Vec<_> = COMMANDS.iter().copied().filter(|(c, _)| c.starts_with(typed)).collect();
    found.sort_by_key(|(c, _)| *c != typed);
    found
}

/// `path` with the home folder shown as `~`.
fn home_short(path: &std::path::Path) -> String {
    match nasaq_platform::paths::home_dir().ok().and_then(|h| path.strip_prefix(h).ok().map(|r| r.to_path_buf())) {
        Some(rest) if rest.as_os_str().is_empty() => "~".into(),
        Some(rest) => format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display()),
        None => path.display().to_string(),
    }
}

/// Run the interactive session in this terminal.
pub async fn run(http: &reqwest::Client, first: Option<String>, opts: ChatOpts) -> Result<()> {
    let look = Look::detect();
    let term = term::Term::enter()?;
    let keys = term::spawn_keys();
    term::clear_screen();
    let mode = opts.mode.map(Mode::from);
    let mut app = App::new(look, keys, mode.unwrap_or_default());
    app.verbose = opts.verbose;

    if !trust(&mut app).await? {
        app.live.clear();
        drop(term);
        return Ok(());
    }
    app.live.clear();
    term::clear_screen();

    let mut ctx = Ctx { http, opts: &opts, s: None };
    let has_provider = Config::load().map(|c| !c.providers.is_empty()).unwrap_or(false);
    let mut failure = None;
    let mut wanted = None;
    if has_provider {
        match wanted_transcript(&opts) {
            Ok(t) => wanted = t,
            // e.g. `--continue` in a folder with nothing saved: say so and start a new one.
            Err(e) => failure = Some(e),
        }
        match open_for(http, &opts, wanted, mode) {
            Ok(s) => {
                app.mode = s.agent.mode();
                app.bypass_allowed |= app.mode == Mode::Bypass;
                app.provider = s.provider_name.clone();
                app.model = s.agent.cfg.model.clone();
                ctx.s = Some(s);
            }
            Err(e) => failure = Some(e),
        }
    }
    if ctx.s.is_none() {
        app.kind = InputKind::Key;
    }
    app.header();
    let resumed = ctx.s.as_ref().is_some_and(|s| !s.agent.messages.is_empty());
    if let Some(s) = ctx.s.as_ref()
        && resumed
    {
        replay(&mut app, s);
    }
    app.sound(if resumed { "rewind" } else { "app_open" });
    if let Some(e) = failure {
        app.say(format!("✗ {e:#}"), look.pal.danger);
    }
    if ctx.s.is_some() && opts.resume == Resume::Pick {
        open_resume_picker(&mut app);
    }
    if let Some(f) = first {
        app.queue.push_back(f);
    }

    while !app.quit {
        if ctx.s.is_some()
            && app.pick.is_none()
            && let Some(next) = app.queue.pop_front()
        {
            if next.trim_start().starts_with('/') {
                command(&mut app, &mut ctx, &next).await;
            } else {
                request(&mut app, &mut ctx, next).await;
            }
            continue;
        }
        // Draw once per burst of keys (fast typing, or a paste without bracketed paste).
        if app.ahead.is_empty() && app.keys.is_empty() {
            app.draw();
        }
        tokio::select! {
            ev = app.next_key() => {
                let Some(ev) = ev else { break };
                match app.on_key(ev, false) {
                    Act::Submit(text) if text.trim_start().starts_with('/') => command(&mut app, &mut ctx, &text).await,
                    Act::Submit(text) => request(&mut app, &mut ctx, text).await,
                    Act::ApiKey(key) => on_api_key(&mut app, &mut ctx, key).await,
                    Act::Picked(kind, value) => on_picked(&mut app, &mut ctx, kind, value).await,
                    Act::Quit => app.quit = true,
                    Act::Stop | Act::None => {}
                }
            }
            _ = tokio::time::sleep(Duration::from_millis(500)) => {}
        }
    }

    app.live.clear();
    let bye = look.paint(
        look.pal.subtle,
        format!(
            "── ↑ {} ↓ {} tokens · {} in this conversation",
            compact_count(app.total_in),
            compact_count(app.total_out),
            app.cost
        ),
    );
    app.live.print(&bye, &Frame::default());
    if let Some(s) = ctx.s.as_mut()
        && !s.agent.messages.is_empty()
        && opts.persist
        && s.persist().is_none()
        && s.saved
    {
        let hint = look.paint(look.pal.subtle, format!("── resume it with: nasaq -r {}", s.transcript.id));
        app.live.print(&hint, &Frame::default());
    }
    term::set_title("nasaq");
    drop(term);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_command_comes_first() {
        let names = |t| matching_commands(t).into_iter().map(|(c, _)| c).collect::<Vec<_>>();
        assert_eq!(names("/mode"), ["/mode", "/model"]);
        assert_eq!(names("/mo"), ["/model", "/mode"], "otherwise the listed order");
        assert_eq!(names("/x"), Vec::<&str>::new());
    }

    #[test]
    fn folder_summary_names_what_it_finds() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert_eq!(folder_summary(dir.path()), "empty");
        std::fs::create_dir(dir.path().join(".git")).expect("git");
        std::fs::write(dir.path().join("Cargo.toml"), "").expect("write");
        std::fs::write(dir.path().join("package.json"), "").expect("write");
        assert_eq!(folder_summary(dir.path()), "git · Rust, Node · 2 items");
    }

    fn app_in(root: &std::path::Path) -> App {
        let (_keys, rx) = unbounded_channel();
        let mut app = App::new(Look { pal: crate::style::p(), colors: false }, rx, Mode::Ask);
        app.root = root.to_path_buf();
        app
    }

    fn press(app: &mut App, code: KeyCode) -> Act {
        app.on_key(Event::Key(KeyEvent::new(code, KeyModifiers::NONE)), false)
    }

    #[test]
    fn dropped_paths_and_at_words_become_chips_and_go_with_the_message() {
        let d = tempfile::tempdir().expect("tempdir");
        let root = d.path();
        std::fs::write(root.join("shot one.png"), b"png").expect("write");
        std::fs::create_dir(root.join("src")).expect("src");
        std::fs::write(root.join("src").join("main.rs"), b"fn main() {}").expect("write");
        let mut app = app_in(root);
        app.on_key(Event::Paste(format!("\"{}\"", root.join("shot one.png").display())), false);
        assert_eq!(app.chips.len(), 1, "a dropped file is a chip");
        assert!(app.input.is_empty(), "not text");
        app.on_key(Event::Paste("missing.png".into()), false);
        assert_eq!(app.input.text(), "missing.png", "a path that isn't there stays text");
        app.input.clear();
        for c in "explain @src/main.rs please".chars() {
            press(&mut app, KeyCode::Char(c));
        }
        assert_eq!(app.input.text(), "explain please");
        assert_eq!(app.chips.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["shot one.png", "main.rs"]);
        let line = app.chip_line(80).expect("a chip line");
        assert!(line.contains("shot one.png · 3 B") && line.contains("main.rs · 12 B"), "{line}");
        let Act::Submit(text) = press(&mut app, KeyCode::Enter) else { panic!("sent") };
        assert!(text.starts_with("explain please\n\n<attachments>\n"), "{text}");
        assert!(
            text.contains("- shot one.png (shot one.png, 3 B)") && text.contains("- src/main.rs (main.rs"),
            "{text}"
        );
        assert!(app.chips.is_empty(), "used up");
        assert_eq!(app.history.last().map(String::as_str), Some("explain please"), "history keeps what was typed");
    }

    #[test]
    fn backspace_at_the_start_removes_the_last_chip() {
        let d = tempfile::tempdir().expect("tempdir");
        std::fs::write(d.path().join("a.txt"), b"a").expect("write");
        std::fs::write(d.path().join("b.txt"), b"b").expect("write");
        let mut app = app_in(d.path());
        app.on_key(Event::Paste("a.txt b.txt".into()), false);
        assert_eq!(app.chips.len(), 2);
        press(&mut app, KeyCode::Char('x'));
        press(&mut app, KeyCode::Backspace);
        assert_eq!(app.chips.len(), 2, "a backspace that deletes text keeps the chips");
        press(&mut app, KeyCode::Backspace);
        assert_eq!(app.chips.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["a.txt"]);
        let Act::Submit(text) = press(&mut app, KeyCode::Enter) else { panic!("only files can be sent") };
        assert!(text.starts_with("See the attached files.\n\n<attachments>\n- a.txt"), "{text}");
        assert!(matches!(press(&mut app, KeyCode::Enter), Act::None), "nothing left to send");
    }

    #[test]
    fn a_pasted_picture_is_named_in_order() {
        let d = tempfile::tempdir().expect("tempdir");
        let mut app = app_in(d.path());
        app.add_picture(vec![0; 10]);
        app.add_picture(vec![0; 20]);
        assert_eq!(
            app.chips.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
            ["pasted-image-1.png", "pasted-image-2.png"]
        );
        let text = app.with_attachments("what is this?").expect("attached");
        assert!(text.contains(".nasaq/local/attachments/pasted-image-2.png (pasted-image-2.png, 20 B)"), "{text}");
    }

    #[test]
    fn home_folder_is_shortened() {
        let home = nasaq_platform::paths::home_dir().expect("home");
        assert_eq!(home_short(&home), "~");
        let inside = home.join("code").join("app");
        assert_eq!(home_short(&inside), format!("~{0}code{0}app", std::path::MAIN_SEPARATOR));
    }
}
