//! The interactive terminal interface (ADR 0006): drawn inline in the user's own terminal tab,
//! with finished output scrolling up and a live region at the bottom (status word, input box,
//! menus, status bar). Used when stdin and stderr are terminals; pipes get plain lines.

pub mod bidi;
pub mod buf;
pub mod picker;
pub mod term;

use std::time::Duration;

use anstyle::Style;
use crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers};
use nasaq_domain::Subject;
use nasaq_policy::Mode;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::style::{Palette, p};
use picker::Picker;
use term::{Frame, fit};

/// How to draw: colours on or off.
#[derive(Clone, Copy)]
pub struct Look {
    pub pal: &'static Palette,
    pub colors: bool,
}

impl Look {
    /// Colours follow `--color`, `NO_COLOR` and whether stderr is a terminal.
    pub fn detect() -> Self {
        let colors = match anstream::ColorChoice::global() {
            anstream::ColorChoice::Never => false,
            anstream::ColorChoice::Always | anstream::ColorChoice::AlwaysAnsi => true,
            anstream::ColorChoice::Auto => std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty()),
        };
        Self { pal: p(), colors }
    }

    /// `text` in `style` when colours are on.
    pub fn paint(&self, style: Style, text: impl std::fmt::Display) -> String {
        if self.colors { format!("{style}{text}{style:#}") } else { text.to_string() }
    }
}

/// Terminal columns of `s` (no colour codes).
pub fn width(s: &str) -> usize {
    UnicodeWidthStr::width(s)
}

/// Cut plain `s` to at most `max` columns, adding `…` when cut.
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

/// Short verbs for tools, shown as `✓ read  src/main.rs`, `✓ run   cargo test`.
pub fn tool_label(name: &str) -> &str {
    match name {
        "fs_read" => "read",
        "fs_write" => "write",
        "fs_edit" => "edit",
        "search_glob" => "find",
        "search_grep" => "search",
        "shell_run" => "run",
        "todo_write" => "plan",
        "image_view" => "view",
        "skill_read" => "skill",
        "source_read" => "source",
        "source_search" => "search",
        other => other,
    }
}

/// `verb  subject` for a tool step, the verb padded so subjects line up.
pub fn tool_step(look: &Look, name: &str, what: &str, max: usize) -> String {
    let verb = format!("{:<6}", tool_label(name));
    format!("{} {}", look.paint(look.pal.bold, verb), look.paint(look.pal.muted, truncate_to_width(what, max)))
}

/// A horizontal rule with labels set into it: `╶─ left ────────── right ─╴`.
/// `left` and `right` may carry colour; the rule itself is subtle.
pub fn rule(look: &Look, left: &str, right: &str, w: usize) -> String {
    let pal = look.pal;
    let lw = term::visible_width(left);
    let rw = term::visible_width(right);
    let ends = |s: &str| if s.is_empty() { String::new() } else { format!(" {s} ") };
    let used = 4 + if lw > 0 { lw + 2 } else { 0 } + if rw > 0 { rw + 2 } else { 0 };
    if used > w {
        return term::fit(&format!("{}{}", look.paint(pal.subtle, "╶─"), ends(left)), w);
    }
    format!(
        "{}{}{}{}{}",
        look.paint(pal.subtle, "╶─"),
        ends(left),
        look.paint(pal.subtle, "─".repeat(w - used)),
        ends(right),
        look.paint(pal.subtle, "─╴")
    )
}

/// The busy marker: a shuttle (the brand dot) sliding back and forth along a thread.
pub fn shuttle(look: &Look, frame: usize) -> String {
    const LEN: usize = 8;
    let step = frame % (2 * (LEN - 1));
    let pos = if step < LEN { step } else { 2 * (LEN - 1) - step };
    (0..LEN).map(|i| if i == pos { look.paint(look.pal.dot, "●") } else { look.paint(look.pal.subtle, "╌") }).collect()
}

/// What NASAQ is doing while a tool runs, for the status word's detail.
pub fn tool_activity(name: &str, subject: &Subject) -> String {
    let what = match subject {
        Subject::None => String::new(),
        Subject::Path(p) => format!(" {p}"),
        Subject::Command(c) => format!(" {}", c.lines().next().unwrap_or("")),
    };
    let verb = match name {
        "fs_read" => "reading",
        "fs_write" => "writing",
        "fs_edit" => "editing",
        "search_glob" | "search_grep" => "searching",
        "shell_run" => "running",
        _ => "working",
    };
    format!("{verb}{what}")
}

/// The permission mode as a short label: `ask · approve changes`, coloured by how much it allows.
pub fn mode_line(look: &Look, mode: Mode, can_cycle: bool) -> String {
    let pal = look.pal;
    let (name, what, style) = match mode {
        Mode::Plan => ("plan", "read only", pal.info),
        Mode::Ask => ("ask", "approve changes", pal.primary),
        Mode::Auto => ("auto", "within policy", pal.success),
        Mode::Bypass => ("bypass", "no approvals", pal.danger),
    };
    let hint = if can_cycle { " · shift+tab" } else { "" };
    format!("{} {}", look.paint(style, name), look.paint(pal.subtle, format!("· {what}{hint}")))
}

/// Next mode for Shift+Tab: ask → auto → plan → (bypass, if the session allows it) → ask.
pub fn next_mode(mode: Mode, bypass_allowed: bool) -> Mode {
    match mode {
        Mode::Ask => Mode::Auto,
        Mode::Auto => Mode::Plan,
        Mode::Plan if bypass_allowed => Mode::Bypass,
        Mode::Plan | Mode::Bypass => Mode::Ask,
    }
}

/// The NASAQ mark in half blocks: a Tea Green dot over a Pine Teal bowl. `d` and `b` in the
/// masks say which part each cell belongs to.
const LOGO: [(&str, &str); 4] = [
    ("    ▄██▄    ", "    dddd    "),
    ("▄   ▀██▀   ▄", "b   dddd   b"),
    ("▀██▄▄▄▄▄▄██▀", "bbbbbbbbbbbb"),
    ("  ▀▀████▀▀  ", "  bbbbbbbb  "),
];

/// The logo rows, coloured.
pub fn logo(look: &Look) -> Vec<String> {
    LOGO.iter()
        .map(|(cells, mask)| {
            cells
                .chars()
                .zip(mask.chars())
                .map(|(c, m)| match m {
                    'd' => look.paint(look.pal.dot, c),
                    'b' => look.paint(look.pal.bowl, c),
                    _ => c.to_string(),
                })
                .collect()
        })
        .collect()
}

/// `word` with a band of light moving across it; `frame` advances the band.
pub fn shimmer(look: &Look, word: &str, frame: usize) -> String {
    let n = word.chars().count();
    let pos = (frame % (n + 8)) as isize - 3;
    word.chars()
        .enumerate()
        .map(|(i, c)| {
            let d = (i as isize - pos).unsigned_abs();
            let style = match d {
                0 => look.pal.shimmer[2],
                1 | 2 => look.pal.shimmer[1],
                _ => look.pal.shimmer[0],
            };
            look.paint(style, c)
        })
        .collect()
}

/// Light Markdown for one line of an answer: headings, bullets, `code` and **bold**.
/// `in_code` tracks fenced blocks across lines; fence lines return `None`.
pub fn markdown_line(look: &Look, line: &str, in_code: &mut bool) -> Option<String> {
    let pal = look.pal;
    if line.trim_start().starts_with("```") {
        *in_code = !*in_code;
        return None;
    }
    if *in_code {
        return Some(look.paint(pal.info, line));
    }
    let trimmed = line.trim_start();
    if let Some(h) = trimmed.strip_prefix("#") {
        return Some(look.paint(pal.bold, h.trim_start_matches('#').trim()));
    }
    let indent = &line[..line.len() - trimmed.len()];
    let body = match trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
        Some(rest) => format!("{indent}• {rest}"),
        None => line.to_string(),
    };
    Some(inline_md(look, &body))
}

fn inline_md(look: &Look, s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    loop {
        let tick = rest.find('`');
        let star = rest.find("**");
        let next = match (tick, star) {
            (Some(t), Some(b)) => Some(if t < b { (t, "`") } else { (b, "**") }),
            (Some(t), None) => Some((t, "`")),
            (None, Some(b)) => Some((b, "**")),
            (None, None) => None,
        };
        let Some((at, mark)) = next else {
            out.push_str(rest);
            return out;
        };
        let after = &rest[at + mark.len()..];
        match after.find(mark) {
            Some(end) => {
                out.push_str(&rest[..at]);
                let inner = &after[..end];
                let style = if mark == "`" { look.pal.primary } else { look.pal.bold };
                out.push_str(&look.paint(style, inner));
                rest = &after[end + mark.len()..];
            }
            None => {
                out.push_str(rest);
                return out;
            }
        }
    }
}

/// A picker as region lines: title, optional body, filter line, the visible items, and a hint.
/// Returns the lines and the cursor position (on the filter line, if any).
pub fn render_picker(
    look: &Look,
    title: &str,
    title_style: Style,
    body: &[String],
    picker: &Picker,
    hint: &str,
    width: usize,
) -> (Vec<String>, Option<(usize, usize)>) {
    let pal = look.pal;
    let mut lines = vec![rule(look, &look.paint(title_style, title), "", width)];
    for b in body {
        lines.push(fit(b, width));
    }
    lines.push(String::new());
    let mut cursor = None;
    if let Some(f) = &picker.filter {
        let shown = if f.is_empty() { look.paint(pal.subtle, "type to filter") } else { f.clone() };
        cursor = Some((lines.len(), 2 + width_of_filter(f)));
        lines.push(format!("{} {shown}", look.paint(pal.primary, "›")));
    }
    let matches = picker.matches().len();
    if matches == 0 {
        lines.push(look.paint(pal.subtle, "  nothing matches"));
    }
    let numbered = picker.filter.is_none();
    for (i, item) in picker.visible() {
        let selected = i == picker.sel;
        let num = if numbered { format!("{}. ", i + 1) } else { String::new() };
        let mark = if selected { look.paint(pal.primary, "▸") } else { " ".into() };
        let label = if selected {
            look.paint(pal.primary, format!("{num}{}", item.label))
        } else {
            format!("{num}{}", item.label)
        };
        let hint =
            if item.hint.is_empty() { String::new() } else { format!("  {}", look.paint(pal.subtle, &item.hint)) };
        lines.push(fit(&format!("{mark} {label}{hint}"), width));
    }
    if matches > picker.window {
        lines.push(look.paint(pal.subtle, format!("  {} of {matches} · pgup/pgdn", (picker.sel + 1).min(matches))));
    }
    lines.push(String::new());
    lines.push(look.paint(pal.subtle, hint));
    (lines, cursor)
}

fn width_of_filter(f: &str) -> usize {
    width(f)
}

/// What a key did to a picker.
pub enum PickKey {
    Chose(String),
    Cancel,
    Moved,
}

/// Apply one key to a picker: arrows, page keys, Enter, Esc, number keys (unfiltered lists)
/// and typing (filtered lists).
pub fn picker_key(p: &mut Picker, ev: &Event) -> Option<PickKey> {
    let Event::Key(k) = ev else {
        return None;
    };
    if k.kind == KeyEventKind::Release {
        return None;
    }
    let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
    Some(match k.code {
        KeyCode::Up => {
            p.up();
            PickKey::Moved
        }
        KeyCode::Down | KeyCode::Tab => {
            p.down();
            PickKey::Moved
        }
        KeyCode::PageUp => {
            p.page(false);
            PickKey::Moved
        }
        KeyCode::PageDown => {
            p.page(true);
            PickKey::Moved
        }
        KeyCode::Enter => match p.selected() {
            Some(it) => PickKey::Chose(it.value.clone()),
            None => PickKey::Moved,
        },
        KeyCode::Esc => PickKey::Cancel,
        KeyCode::Char('c' | 'q') if ctrl => PickKey::Cancel,
        KeyCode::Backspace => {
            p.backspace();
            PickKey::Moved
        }
        KeyCode::Char(d) if p.filter.is_none() && d.is_ascii_digit() => {
            let n = d.to_digit(10).unwrap_or(0) as usize;
            match p.matches().get(n.wrapping_sub(1)) {
                Some(it) => PickKey::Chose(it.value.clone()),
                None => PickKey::Moved,
            }
        }
        KeyCode::Char(c) if !ctrl => {
            p.type_char(c);
            PickKey::Moved
        }
        _ => return None,
    })
}

/// Show one picker on its own (outside a session, e.g. `nasaq provider add`) and return the
/// chosen value, or `None` on Esc.
pub async fn pick(title: &str, body: &[String], picker: Picker) -> std::io::Result<Option<String>> {
    let look = Look::detect();
    let term = term::Term::enter()?;
    let mut keys = term::spawn_keys();
    let mut live = term::Live::default();
    let mut picker = picker;
    let result = loop {
        let w = term::usable_width();
        let (lines, cursor) = render_picker(
            &look,
            title,
            look.pal.primary,
            body,
            &picker,
            "↑↓ to move · enter to choose · esc to skip",
            w,
        );
        live.draw(&Frame { lines, cursor });
        let Some(ev) = keys.recv().await else { break None };
        match picker_key(&mut picker, &ev) {
            Some(PickKey::Chose(v)) => break Some(v),
            Some(PickKey::Cancel) => break None,
            _ => {}
        }
    };
    live.clear();
    drop(term);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain() -> Look {
        Look { pal: p(), colors: false }
    }

    #[test]
    fn rule_sets_labels_into_the_line_at_full_width() {
        let r = rule(&plain(), "ask", "model-1", 30);
        assert_eq!(r, "╶─ ask ──────────── model-1 ─╴");
        assert_eq!(term::visible_width(&r), 30);
        assert_eq!(term::visible_width(&rule(&plain(), "", "", 12)), 12);
        // Too narrow for both labels: keep the left one, never wider than the screen.
        assert!(term::visible_width(&rule(&plain(), "a long left label", "right", 16)) <= 16);
    }

    #[test]
    fn shuttle_slides_back_and_forth_on_a_fixed_track() {
        let pos = |f| shuttle(&plain(), f).chars().position(|c| c == '●').expect("dot");
        let path: Vec<usize> = (0..16).map(pos).collect();
        assert_eq!(path, [0, 1, 2, 3, 4, 5, 6, 7, 6, 5, 4, 3, 2, 1, 0, 1]);
        assert_eq!(term::visible_width(&shuttle(&plain(), 3)), 8);
    }

    #[test]
    fn mode_cycle_includes_bypass_only_when_allowed() {
        assert_eq!(next_mode(Mode::Ask, false), Mode::Auto);
        assert_eq!(next_mode(Mode::Auto, false), Mode::Plan);
        assert_eq!(next_mode(Mode::Plan, false), Mode::Ask);
        assert_eq!(next_mode(Mode::Plan, true), Mode::Bypass);
        assert_eq!(next_mode(Mode::Bypass, true), Mode::Ask);
    }

    #[test]
    fn widths_and_counts() {
        assert_eq!(width("نسق"), 3);
        assert_eq!(truncate_to_width("abcdef", 4), "abc…");
        assert_eq!(compact_duration(Duration::from_secs(65)), "1m 05s");
        assert_eq!(compact_count(1234), "1.2k");
        assert_eq!(compact_count(45_000), "45k");
    }

    #[test]
    fn logo_rows_line_up() {
        for (cells, mask) in LOGO {
            assert_eq!(cells.chars().count(), 12);
            assert_eq!(mask.chars().count(), 12);
        }
    }

    #[test]
    fn markdown_basics() {
        let look = Look { pal: p(), colors: false };
        let mut code = false;
        assert_eq!(markdown_line(&look, "## Title", &mut code).as_deref(), Some("Title"));
        assert_eq!(markdown_line(&look, "- item `x` **y**", &mut code).as_deref(), Some("• item x y"));
        assert_eq!(markdown_line(&look, "```rust", &mut code), None);
        assert!(code);
        assert_eq!(
            markdown_line(&look, "- not a bullet in code", &mut code).as_deref(),
            Some("- not a bullet in code")
        );
        assert_eq!(markdown_line(&look, "```", &mut code), None);
        assert!(!code);
        assert_eq!(markdown_line(&look, "a ** b", &mut code).as_deref(), Some("a ** b"));
    }

    #[test]
    fn shimmer_keeps_the_word() {
        let look = Look { pal: p(), colors: false };
        assert_eq!(shimmer(&look, "Weaving", 3), "Weaving");
    }
}
