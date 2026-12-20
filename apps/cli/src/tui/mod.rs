//! The interactive terminal interface: banner, input box with the permission-mode line,
//! approval menu, spinner and tab title. Used when stdin and stderr are terminals; otherwise
//! the CLI falls back to plain line mode. Everything here works the same on Windows and Linux
//! (crossterm handles the console differences).

pub mod activity;
pub mod input;
pub mod menu;

use std::time::Duration;

use anstyle::Style;
use nasaq_domain::Subject;
use nasaq_policy::Mode;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::style::{Palette, p};

/// How to draw: colours on or off, and whether to set the tab title.
#[derive(Clone, Copy)]
pub struct Look {
    pub pal: &'static Palette,
    pub colors: bool,
    pub title: bool,
}

impl Look {
    /// Colours follow `--color`, `NO_COLOR` and whether stderr is a terminal.
    pub fn detect() -> Self {
        let colors = match anstream::ColorChoice::global() {
            anstream::ColorChoice::Never => false,
            anstream::ColorChoice::Always | anstream::ColorChoice::AlwaysAnsi => true,
            anstream::ColorChoice::Auto => std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty()),
        };
        Self { pal: p(), colors, title: true }
    }

    /// `text` in `style` when colours are on.
    pub fn paint(&self, style: Style, text: impl std::fmt::Display) -> String {
        if self.colors { format!("{style}{text}{style:#}") } else { text.to_string() }
    }
}

/// Terminal columns of `s`.
pub fn width(s: &str) -> usize {
    UnicodeWidthStr::width(s)
}

/// Cut `s` to at most `max` columns, adding `…` when cut.
pub fn truncate_to_width(s: &str, max: usize) -> String {
    if width(s) <= max {
        return s.to_string();
    }
    let mut out = String::new();
    let mut w = 0;
    for ch in s.chars() {
        let cw = ch.width().unwrap_or(0);
        if w + cw + 1 > max {
            break;
        }
        out.push(ch);
        w += cw;
    }
    out.push('…');
    out
}

/// `3s`, `1m 05s`, `1h 02m`.
pub fn compact_duration(d: Duration) -> String {
    let s = d.as_secs();
    match s {
        0..60 => format!("{s}s"),
        60..3600 => format!("{}m {:02}s", s / 60, s % 60),
        _ => format!("{}h {:02}m", s / 3600, (s % 3600) / 60),
    }
}

/// `950`, `1.2k`, `34k`, `1.5M`.
pub fn compact_count(n: u64) -> String {
    match n {
        0..1000 => n.to_string(),
        1000..10_000 => format!("{:.1}k", n as f64 / 1000.0),
        10_000..1_000_000 => format!("{}k", n / 1000),
        _ => format!("{:.1}M", n as f64 / 1_000_000.0),
    }
}

/// Short, readable names for tools: `Read(src/main.rs)`, `Run(cargo test)`.
pub fn tool_label(name: &str) -> &str {
    match name {
        "fs_read" => "Read",
        "fs_write" => "Write",
        "fs_edit" => "Update",
        "search_glob" => "Find",
        "search_grep" => "Search",
        "shell_run" => "Run",
        "todo_write" => "Plan",
        other => other,
    }
}

/// What the spinner says while a tool runs.
pub fn tool_activity(name: &str, subject: &Subject) -> String {
    let what = match subject {
        Subject::None => String::new(),
        Subject::Path(p) => format!(" {p}"),
        Subject::Command(c) => format!(" {}", c.lines().next().unwrap_or("")),
    };
    let verb = match name {
        "fs_read" => "Reading",
        "fs_write" => "Writing",
        "fs_edit" => "Editing",
        "search_glob" | "search_grep" => "Searching",
        "shell_run" => "Running",
        _ => "Working",
    };
    format!("{verb}{what}")
}

/// The line under the input box: the permission mode and how to change it.
pub fn mode_line(look: &Look, mode: Mode, can_cycle: bool) -> String {
    let pal = look.pal;
    let (mark, text, style) = match mode {
        Mode::Plan => ("⏸", "plan mode on · read-only", pal.info),
        Mode::Ask => ("◇", "ask mode · approve edits and commands", pal.muted),
        Mode::Auto => ("▸", "auto mode on · runs within policy", pal.success),
        Mode::Bypass => ("▸▸", "bypass permissions on", pal.danger),
    };
    let hint = if can_cycle { " (shift+tab to cycle)" } else { "" };
    format!("{} {}{}", look.paint(style, mark), look.paint(style, text), look.paint(pal.subtle, hint))
}

/// Next mode for shift+tab: ask → auto → plan → (bypass, if the session allows it) → ask.
pub fn next_mode(mode: Mode, bypass_allowed: bool) -> Mode {
    match mode {
        Mode::Ask => Mode::Auto,
        Mode::Auto => Mode::Plan,
        Mode::Plan if bypass_allowed => Mode::Bypass,
        Mode::Plan | Mode::Bypass => Mode::Ask,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_cycle_includes_bypass_only_when_allowed() {
        assert_eq!(next_mode(Mode::Ask, false), Mode::Auto);
        assert_eq!(next_mode(Mode::Auto, false), Mode::Plan);
        assert_eq!(next_mode(Mode::Plan, false), Mode::Ask);
        assert_eq!(next_mode(Mode::Plan, true), Mode::Bypass);
        assert_eq!(next_mode(Mode::Bypass, true), Mode::Ask);
    }

    #[test]
    fn widths_and_truncation() {
        assert_eq!(width("نسق"), 3);
        assert_eq!(truncate_to_width("abcdef", 4), "abc…");
        assert_eq!(truncate_to_width("abc", 4), "abc");
        assert_eq!(compact_duration(Duration::from_secs(65)), "1m 05s");
        assert_eq!(compact_count(1234), "1.2k");
        assert_eq!(compact_count(45_000), "45k");
    }
}
