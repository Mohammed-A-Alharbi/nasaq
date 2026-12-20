//! The input box: a rule above and below the text, and a status line under it (permission mode,
//! slash-command hints, notices). Raw mode is on only while reading.

use std::collections::VecDeque;
use std::io::{self, Write};
use std::time::{Duration, Instant};

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::{QueueableCommand, cursor, terminal};
use unicode_width::UnicodeWidthChar;

use super::{Look, truncate_to_width};

/// How reading ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Submit(String),
    /// Ctrl+C twice on an empty line, or Ctrl+D on an empty line.
    Exit,
    /// Esc in a box that allows cancelling (approval feedback).
    Cancel,
}

/// Turns raw mode off again however reading ends.
struct RawGuard;

impl RawGuard {
    fn on() -> io::Result<Self> {
        terminal::enable_raw_mode()?;
        Ok(Self)
    }
}

impl Drop for RawGuard {
    fn drop(&mut self) {
        let _ = terminal::disable_raw_mode();
    }
}

/// Options for one read.
pub struct Ask<'a> {
    /// Prompt mark before the first line.
    pub mark: &'a str,
    /// Slash commands with a short description, for hints and Tab completion.
    pub commands: &'a [(&'a str, &'a str)],
    /// Esc returns `Cancel` instead of clearing the line.
    pub esc_cancels: bool,
}

/// A line editor with history, kept for the whole session.
#[derive(Default)]
pub struct Editor {
    history: Vec<String>,
}

#[derive(Default)]
struct Buf {
    chars: Vec<char>,
    cursor: usize,
}

impl Buf {
    fn text(&self) -> String {
        self.chars.iter().collect()
    }
    fn set(&mut self, s: &str) {
        self.chars = s.chars().collect();
        self.cursor = self.chars.len();
    }
    fn insert(&mut self, c: char) {
        self.chars.insert(self.cursor, c);
        self.cursor += 1;
    }
    fn backspace(&mut self) {
        if self.cursor > 0 {
            self.cursor -= 1;
            self.chars.remove(self.cursor);
        }
    }
    fn delete(&mut self) {
        if self.cursor < self.chars.len() {
            self.chars.remove(self.cursor);
        }
    }
    fn delete_word(&mut self) {
        while self.cursor > 0 && self.chars[self.cursor - 1].is_whitespace() {
            self.backspace();
        }
        while self.cursor > 0 && !self.chars[self.cursor - 1].is_whitespace() {
            self.backspace();
        }
    }
}

impl Editor {
    /// Read one entry. `status` draws the line under the box; `on_cycle` runs on shift+tab.
    pub fn read(
        &mut self,
        look: &Look,
        ask: &Ask<'_>,
        status: &mut dyn FnMut() -> String,
        on_cycle: &mut dyn FnMut(),
    ) -> io::Result<Outcome> {
        let _raw = RawGuard::on()?;
        let mut out = io::stderr();
        let mut buf = Buf::default();
        let mut hist = self.history.len();
        let mut draft = String::new();
        let mut cursor_row = 0usize;
        let mut notice: Option<String> = None;
        let mut last_ctrl_c: Option<Instant> = None;
        // Events read ahead while checking for a paste, handled next.
        let mut ahead: VecDeque<Event> = VecDeque::new();

        loop {
            let footer = match (&notice, buf.chars.first()) {
                (Some(n), _) => look.paint(look.pal.warning, n),
                (None, Some('/')) => command_hints(look, ask.commands, &buf.text()),
                _ => status(),
            };
            draw(&mut out, look, ask.mark, &buf, &footer, &mut cursor_row)?;

            let next = match ahead.pop_front() {
                Some(ev) => ev,
                None => event::read()?,
            };
            let key = match next {
                Event::Key(k) if k.kind != KeyEventKind::Release => k,
                Event::Paste(text) => {
                    text.replace("\r\n", "\n").chars().for_each(|c| buf.insert(c));
                    continue;
                }
                _ => continue,
            };
            if !matches!(key.code, KeyCode::Char('c')) || !key.modifiers.contains(KeyModifiers::CONTROL) {
                notice = None;
            }
            let ctrl = key.modifiers.contains(KeyModifiers::CONTROL) && !key.modifiers.contains(KeyModifiers::ALT);
            let done = |out: &mut io::Stderr, rows: usize| -> io::Result<()> { clear_region(out, rows) };

            match key {
                KeyEvent { code: KeyCode::Enter, modifiers, .. } => {
                    // Pasted text arrives as fast key events; an Enter with more input already
                    // waiting is part of the paste, so it becomes a new line.
                    let pasting = typed_ahead(&mut ahead)?;
                    if pasting || modifiers.intersects(KeyModifiers::SHIFT | KeyModifiers::ALT) {
                        buf.insert('\n');
                        continue;
                    }
                    let text = buf.text();
                    if text.trim().is_empty() {
                        continue;
                    }
                    done(&mut out, cursor_row)?;
                    if self.history.last() != Some(&text) {
                        self.history.push(text.clone());
                    }
                    return Ok(Outcome::Submit(text));
                }
                KeyEvent { code: KeyCode::Char('c'), .. } if ctrl => {
                    if !buf.chars.is_empty() {
                        buf = Buf::default();
                    } else if last_ctrl_c.is_some_and(|t| t.elapsed() < Duration::from_secs(2)) {
                        done(&mut out, cursor_row)?;
                        return Ok(Outcome::Exit);
                    } else {
                        last_ctrl_c = Some(Instant::now());
                        notice = Some("Press ctrl+c again to exit".into());
                    }
                }
                KeyEvent { code: KeyCode::Char('d'), .. } if ctrl => {
                    if buf.chars.is_empty() {
                        done(&mut out, cursor_row)?;
                        return Ok(Outcome::Exit);
                    }
                    buf.delete();
                }
                KeyEvent { code: KeyCode::Char('j'), .. } if ctrl => buf.insert('\n'),
                KeyEvent { code: KeyCode::Char('a'), .. } if ctrl => buf.cursor = 0,
                KeyEvent { code: KeyCode::Char('e'), .. } if ctrl => buf.cursor = buf.chars.len(),
                KeyEvent { code: KeyCode::Char('u'), .. } if ctrl => {
                    buf.chars.drain(..buf.cursor);
                    buf.cursor = 0;
                }
                KeyEvent { code: KeyCode::Char('w'), .. } if ctrl => buf.delete_word(),
                KeyEvent { code: KeyCode::Char(_), .. } if ctrl => {}
                KeyEvent { code: KeyCode::Char(c), .. } => buf.insert(c),
                KeyEvent { code: KeyCode::Backspace, .. } => buf.backspace(),
                KeyEvent { code: KeyCode::Delete, .. } => buf.delete(),
                KeyEvent { code: KeyCode::Left, .. } => buf.cursor = buf.cursor.saturating_sub(1),
                KeyEvent { code: KeyCode::Right, .. } => buf.cursor = (buf.cursor + 1).min(buf.chars.len()),
                KeyEvent { code: KeyCode::Home, .. } => buf.cursor = 0,
                KeyEvent { code: KeyCode::End, .. } => buf.cursor = buf.chars.len(),
                KeyEvent { code: KeyCode::Up, .. } if hist > 0 => {
                    if hist == self.history.len() {
                        draft = buf.text();
                    }
                    hist -= 1;
                    buf.set(&self.history[hist]);
                }
                KeyEvent { code: KeyCode::Down, .. } if hist < self.history.len() => {
                    hist += 1;
                    let next = self.history.get(hist).cloned().unwrap_or_else(|| draft.clone());
                    buf.set(&next);
                }
                KeyEvent { code: KeyCode::BackTab, .. } => on_cycle(),
                KeyEvent { code: KeyCode::Tab, .. } => {
                    let text = buf.text();
                    let hits: Vec<_> = ask.commands.iter().filter(|(c, _)| c.starts_with(text.as_str())).collect();
                    if text.starts_with('/') && hits.len() == 1 {
                        buf.set(&format!("{} ", hits[0].0));
                    }
                }
                KeyEvent { code: KeyCode::Esc, .. } if ask.esc_cancels => {
                    done(&mut out, cursor_row)?;
                    return Ok(Outcome::Cancel);
                }
                KeyEvent { code: KeyCode::Esc, .. } => buf = Buf::default(),
                _ => {}
            }
        }
    }
}

/// Read whatever input is already waiting into `ahead`, and say whether it contains a key
/// press. Key releases (Windows reports them) don't count.
fn typed_ahead(ahead: &mut VecDeque<Event>) -> io::Result<bool> {
    while event::poll(Duration::ZERO)? {
        ahead.push_back(event::read()?);
    }
    Ok(ahead
        .iter()
        .any(|ev| matches!(ev, Event::Key(k) if k.kind != KeyEventKind::Release) || matches!(ev, Event::Paste(_))))
}

fn command_hints(look: &Look, commands: &[(&str, &str)], typed: &str) -> String {
    let word = typed.split_whitespace().next().unwrap_or(typed);
    let hits: Vec<String> = commands
        .iter()
        .filter(|(c, _)| c.starts_with(word) || word.starts_with(c))
        .take(4)
        .map(|(c, d)| format!("{} {}", look.paint(look.pal.primary, c), look.paint(look.pal.subtle, d)))
        .collect();
    if hits.is_empty() { look.paint(look.pal.subtle, "no such command · /help lists them") } else { hits.join("   ") }
}

/// Where each character lands when the text wraps at `avail` columns.
/// Returns the rows and the cursor's (row, column).
fn layout(chars: &[char], cursor: usize, avail: usize) -> (Vec<String>, (usize, usize)) {
    let avail = avail.max(4);
    let mut rows = Vec::new();
    let mut row = String::new();
    let (mut r, mut col) = (0usize, 0usize);
    let mut cur = None;
    for (i, &ch) in chars.iter().enumerate() {
        if ch == '\n' {
            if i == cursor {
                cur = Some((r, col));
            }
            rows.push(std::mem::take(&mut row));
            r += 1;
            col = 0;
            continue;
        }
        let cw = ch.width().unwrap_or(0);
        if col + cw > avail {
            rows.push(std::mem::take(&mut row));
            r += 1;
            col = 0;
        }
        if i == cursor {
            cur = Some((r, col));
        }
        row.push(ch);
        col += cw;
    }
    rows.push(row);
    let mut cur = cur.unwrap_or((r, col));
    if cur.1 >= avail {
        cur = (cur.0 + 1, 0);
        rows.push(String::new());
    }
    (rows, cur)
}

fn clear_region(out: &mut io::Stderr, cursor_row: usize) -> io::Result<()> {
    if cursor_row > 0 {
        out.queue(cursor::MoveUp(cursor_row as u16))?;
    }
    out.queue(cursor::MoveToColumn(0))?;
    out.queue(terminal::Clear(terminal::ClearType::FromCursorDown))?;
    out.flush()
}

fn draw(
    out: &mut io::Stderr,
    look: &Look,
    mark: &str,
    buf: &Buf,
    footer: &str,
    cursor_row: &mut usize,
) -> io::Result<()> {
    let w = terminal::size().map(|(w, _)| w as usize).unwrap_or(80).max(20) - 1;
    clear_region(out, *cursor_row)?;
    let rule = look.paint(look.pal.subtle, "─".repeat(w));
    let (rows, (crow, ccol)) = layout(&buf.chars, buf.cursor, w - 2);
    write!(out, "{rule}\r\n")?;
    for (i, row) in rows.iter().enumerate() {
        let prefix = if i == 0 { look.paint(look.pal.primary, mark) } else { " ".to_string() };
        write!(out, "{prefix} {row}\r\n")?;
    }
    write!(out, "{rule}\r\n")?;
    write!(out, "  {}", truncate_footer(footer, w - 2))?;
    let last = rows.len() + 2;
    let target = 1 + crow;
    out.queue(cursor::MoveUp((last - target) as u16))?;
    out.queue(cursor::MoveToColumn((2 + ccol) as u16))?;
    *cursor_row = target;
    out.flush()
}

/// The footer carries colour codes, so only cut it when its visible text is too wide.
fn truncate_footer(footer: &str, max: usize) -> String {
    let visible = strip_ansi(footer);
    if super::width(&visible) <= max { footer.to_string() } else { truncate_to_width(&visible, max) }
}

fn strip_ansi(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            for n in chars.by_ref() {
                if n.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chars(s: &str) -> Vec<char> {
        s.chars().collect()
    }

    #[test]
    fn layout_wraps_and_places_cursor() {
        let (rows, cur) = layout(&chars("abcdef"), 6, 4);
        assert_eq!(rows, ["abcd", "ef"]);
        assert_eq!(cur, (1, 2));
        let (rows, cur) = layout(&chars("ab\ncd"), 3, 10);
        assert_eq!(rows, ["ab", "cd"]);
        assert_eq!(cur, (1, 0));
        // Cursor exactly at the wrap edge moves to a new row.
        let (rows, cur) = layout(&chars("abcd"), 4, 4);
        assert_eq!(rows, ["abcd", ""]);
        assert_eq!(cur, (1, 0));
    }

    #[test]
    fn wide_characters_count_two_columns() {
        let (rows, cur) = layout(&chars("你好世界"), 4, 6);
        assert_eq!(rows, ["你好世", "界"]);
        assert_eq!(cur, (1, 2));
    }

    #[test]
    fn strip_ansi_keeps_text() {
        assert_eq!(strip_ansi("\x1b[38;2;1;2;3mhi\x1b[0m there"), "hi there");
    }
}
