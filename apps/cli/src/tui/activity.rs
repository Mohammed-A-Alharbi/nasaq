//! The live state of a session: an animated spinner line while NASAQ works, and the terminal
//! tab title (an animated icon for working, a fixed one for waiting, done or failed).

use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crossterm::{QueueableCommand, cursor, terminal};

use super::{Look, compact_duration};

/// What the session is doing, as shown in the tab title.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// At the prompt, nothing running.
    Idle,
    /// Waiting for the model or running a tool.
    Working,
    /// Waiting for the user to approve something.
    Waiting,
    /// The last request finished.
    Done,
    /// The last request failed or was interrupted.
    Failed,
}

/// Pulsing brand dot for the spinner line.
const DOT_FRAMES: [&str; 8] = ["·", "•", "●", "●", "●", "•", "·", " "];
/// Turning circle for the tab title, which can't show colour.
const TITLE_FRAMES: [&str; 4] = ["◐", "◓", "◑", "◒"];
const TICK: Duration = Duration::from_millis(110);

struct State {
    phase: Phase,
    /// The spinner line is wanted (nothing else is printing).
    spinning: bool,
    /// The spinner line is currently on screen.
    shown: bool,
    label: String,
    turn_started: Instant,
    frame: usize,
    folder: String,
    last_title: String,
}

/// Shared handle; cheap to clone. All drawing goes through the one lock, so the ticker and the
/// event printer never interleave output.
#[derive(Clone)]
pub struct Activity {
    state: Arc<Mutex<State>>,
    look: Look,
}

impl Activity {
    /// Start the ticker. `folder` is shown in the tab title.
    pub fn start(folder: String, look: Look) -> Self {
        let state = Arc::new(Mutex::new(State {
            phase: Phase::Idle,
            spinning: false,
            shown: false,
            label: String::new(),
            turn_started: Instant::now(),
            frame: 0,
            folder,
            last_title: String::new(),
        }));
        let me = Self { state, look };
        me.with(draw_title);
        let ticker = me.clone();
        tokio::spawn(async move {
            let mut every = tokio::time::interval(TICK);
            loop {
                every.tick().await;
                ticker.with(|s, look| {
                    s.frame = s.frame.wrapping_add(1);
                    draw_title(s, look);
                    if s.spinning {
                        draw_spinner(s, look);
                    }
                });
            }
        });
        me
    }

    fn with<R>(&self, f: impl FnOnce(&mut State, &Look) -> R) -> R {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut s, &self.look)
    }

    /// A request started.
    pub fn begin_turn(&self) {
        self.with(|s, look| {
            s.turn_started = Instant::now();
            s.phase = Phase::Working;
            draw_title(s, look);
        });
        self.spin("Thinking");
    }

    /// Show the spinner with `label` (for example "Thinking", "Running cargo test").
    pub fn spin(&self, label: &str) {
        self.with(|s, look| {
            s.label = label.to_string();
            s.spinning = true;
            s.phase = Phase::Working;
            draw_title(s, look);
            draw_spinner(s, look);
        });
    }

    /// Remove the spinner line so something else can print. Call before every print.
    pub fn pause(&self) {
        self.with(|s, _| {
            s.spinning = false;
            if s.shown {
                clear_line();
                s.shown = false;
            }
        });
    }

    /// Change the title phase (waiting for approval, done, failed, idle).
    pub fn set_phase(&self, phase: Phase) {
        self.with(|s, look| {
            s.phase = phase;
            draw_title(s, look);
        });
    }

    /// Time since the current request started.
    pub fn elapsed(&self) -> Duration {
        self.with(|s, _| s.turn_started.elapsed())
    }

    /// Put a plain title back when the session ends.
    pub fn finish(&self) {
        self.pause();
        let mut err = std::io::stderr();
        let _ = err.queue(terminal::SetTitle("nasaq"));
        let _ = err.flush();
    }
}

fn clear_line() {
    let mut err = std::io::stderr();
    let _ = err.queue(cursor::MoveToColumn(0));
    let _ = err.queue(terminal::Clear(terminal::ClearType::CurrentLine));
    let _ = err.flush();
}

fn draw_spinner(s: &mut State, look: &Look) {
    let dot = DOT_FRAMES[s.frame % DOT_FRAMES.len()];
    let secs = compact_duration(s.turn_started.elapsed());
    let width = terminal::size().map(|(w, _)| w as usize).unwrap_or(80).saturating_sub(1);
    let label = super::truncate_to_width(&format!("{}…", s.label), width.saturating_sub(34).max(10));
    let line = format!(
        "{} {} {}",
        look.paint(look.pal.dot, dot),
        look.paint(look.pal.primary, label),
        look.paint(look.pal.subtle, format!("({secs} · ctrl+c to interrupt)"))
    );
    let mut err = std::io::stderr();
    let _ = err.queue(cursor::MoveToColumn(0));
    let _ = err.queue(terminal::Clear(terminal::ClearType::CurrentLine));
    let _ = write!(err, "{line}");
    let _ = err.flush();
    s.shown = true;
}

fn draw_title(s: &mut State, look: &Look) {
    if !look.title {
        return;
    }
    let icon = match s.phase {
        Phase::Idle => "○",
        Phase::Working => TITLE_FRAMES[(s.frame / 2) % TITLE_FRAMES.len()],
        Phase::Waiting => "◉",
        Phase::Done => "●",
        Phase::Failed => "✗",
    };
    let suffix = match s.phase {
        Phase::Waiting => " · needs you",
        _ => "",
    };
    let title = format!("{icon} nasaq · {}{suffix}", s.folder);
    if title != s.last_title {
        let mut err = std::io::stderr();
        let _ = err.queue(terminal::SetTitle(&title));
        let _ = err.flush();
        s.last_title = title;
    }
}
