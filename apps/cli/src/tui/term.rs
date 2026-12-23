//! The terminal itself: raw mode for the whole session, a thread that reads keys, the live region
//! at the bottom (redrawn in place while finished output scrolls above it), clipboard and title.
//!
//! Everything goes through crossterm, so the same code runs in Windows Terminal, conhost and Linux
//! terminals. Raw mode stops the terminal turning `\n` into a new line on Linux, so all output here
//! writes `\r\n`.

use std::io::{self, Write};

use crossterm::event::{
    self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyboardEnhancementFlags, PopKeyboardEnhancementFlags,
    PushKeyboardEnhancementFlags,
};
use crossterm::{ExecutableCommand, QueueableCommand, cursor, terminal};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use unicode_width::UnicodeWidthChar;

use super::bidi;

/// Raw mode and terminal features for the session; restored on drop (and on panic).
pub struct Term {
    enhanced: bool,
}

impl Term {
    /// Enter raw mode. Asks the terminal for the keyboard protocol that reports Shift+Enter
    /// (kitty, WezTerm, foot, Ghostty…); Windows reports it already.
    pub fn enter() -> io::Result<Self> {
        terminal::enable_raw_mode()?;
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let _ = terminal::disable_raw_mode();
            prev(info);
        }));
        let enhanced = terminal::supports_keyboard_enhancement().unwrap_or(false);
        let mut err = io::stderr();
        if enhanced {
            let _ = err.execute(PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES));
        }
        let _ = err.execute(EnableBracketedPaste);
        Ok(Self { enhanced })
    }
}

impl Drop for Term {
    fn drop(&mut self) {
        let mut err = io::stderr();
        if self.enhanced {
            let _ = err.execute(PopKeyboardEnhancementFlags);
        }
        let _ = err.execute(DisableBracketedPaste);
        let _ = err.execute(cursor::Show);
        let _ = terminal::disable_raw_mode();
    }
}

/// Read terminal events on a thread and hand them to the async session loop.
pub fn spawn_keys() -> UnboundedReceiver<Event> {
    let (tx, rx) = unbounded_channel();
    std::thread::spawn(move || {
        while let Ok(ev) = event::read() {
            if tx.send(ev).is_err() {
                break;
            }
        }
    });
    rx
}

/// Clear the visible window (not the scrollback) and start at the top.
pub fn clear_screen() {
    let mut err = io::stderr();
    let _ = err.queue(terminal::Clear(terminal::ClearType::All));
    let _ = err.queue(cursor::MoveTo(0, 0));
    let _ = err.flush();
}

/// Terminal width minus one column, so no line ever triggers an automatic wrap.
pub fn usable_width() -> usize {
    terminal::size().map(|(w, _)| w as usize).unwrap_or(80).max(24) - 1
}

pub fn height() -> usize {
    terminal::size().map(|(_, h)| h as usize).unwrap_or(24).max(8)
}

pub fn set_title(title: &str) {
    let mut err = io::stderr();
    let _ = err.queue(terminal::SetTitle(title));
    let _ = err.flush();
}

/// What the live region shows: its lines (each at most `usable_width()` columns) and where the
/// cursor goes (`None` hides it).
#[derive(Default)]
pub struct Frame {
    pub lines: Vec<String>,
    pub cursor: Option<(usize, usize)>,
}

/// The live region at the bottom of the output.
#[derive(Default)]
pub struct Live {
    /// Rows between the top of the region and the row the cursor is on.
    cursor_row: usize,
}

impl Live {
    fn erase(&mut self, out: &mut impl Write) -> io::Result<()> {
        if self.cursor_row > 0 {
            out.queue(cursor::MoveUp(self.cursor_row as u16))?;
        }
        out.queue(cursor::MoveToColumn(0))?;
        out.queue(terminal::Clear(terminal::ClearType::FromCursorDown))?;
        self.cursor_row = 0;
        Ok(())
    }

    /// Print finished output above the region, then draw the region again below it.
    pub fn print(&mut self, text: &str, frame: &Frame) {
        let mut out = io::stderr().lock();
        let _ = out.queue(terminal::BeginSynchronizedUpdate);
        let _ = out.queue(cursor::Hide);
        let _ = self.erase(&mut out);
        let rtl = bidi::enabled();
        for line in text.split('\n') {
            if rtl && bidi::has_rtl(line) {
                // Wrap here, not in the terminal, so each row can be laid out right to left.
                for row in bidi::display_rows(line, usable_width()) {
                    let _ = write!(out, "{row}\r\n");
                }
            } else {
                let _ = write!(out, "{line}\r\n");
            }
        }
        let _ = self.paint(&mut out, frame);
        let _ = out.queue(terminal::EndSynchronizedUpdate);
        let _ = out.flush();
    }

    /// Redraw the region in place.
    pub fn draw(&mut self, frame: &Frame) {
        let mut out = io::stderr().lock();
        let _ = out.queue(terminal::BeginSynchronizedUpdate);
        let _ = out.queue(cursor::Hide);
        let _ = self.erase(&mut out);
        let _ = self.paint(&mut out, frame);
        let _ = out.queue(terminal::EndSynchronizedUpdate);
        let _ = out.flush();
    }

    /// Remove the region (at exit, or before handing the terminal to something else).
    pub fn clear(&mut self) {
        let mut out = io::stderr().lock();
        let _ = self.erase(&mut out);
        let _ = out.queue(cursor::Show);
        let _ = out.flush();
    }

    fn paint(&mut self, out: &mut impl Write, frame: &Frame) -> io::Result<()> {
        let rtl = bidi::enabled();
        for (i, line) in frame.lines.iter().enumerate() {
            if i > 0 {
                write!(out, "\r\n")?;
            }
            if rtl && bidi::has_rtl(line) {
                write!(out, "{}", bidi::visual_line(line))?;
            } else {
                write!(out, "{line}")?;
            }
        }
        let last = frame.lines.len().saturating_sub(1);
        match frame.cursor {
            Some((row, col)) => {
                let row = row.min(last);
                let col = match frame.lines.get(row) {
                    Some(line) if rtl && bidi::has_rtl(line) => bidi::visual_cursor(line, col),
                    _ => col,
                };
                if last > row {
                    out.queue(cursor::MoveUp((last - row) as u16))?;
                }
                out.queue(cursor::MoveToColumn(col as u16))?;
                out.queue(cursor::Show)?;
                self.cursor_row = row;
            }
            None => self.cursor_row = last,
        }
        Ok(())
    }
}

/// Visible width of text that may contain colour codes.
pub fn visible_width(s: &str) -> usize {
    let mut w = 0;
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            for n in chars.by_ref() {
                if n.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            w += c.width().unwrap_or(0);
        }
    }
    w
}

/// Cut styled text to `max` visible columns, keeping colour codes and adding `…` when cut.
pub fn fit(s: &str, max: usize) -> String {
    if visible_width(s) <= max {
        return s.to_string();
    }
    let mut out = String::new();
    let mut w = 0;
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            out.push(c);
            for n in chars.by_ref() {
                out.push(n);
                if n.is_ascii_alphabetic() {
                    break;
                }
            }
            continue;
        }
        let cw = c.width().unwrap_or(0);
        if w + cw + 1 > max {
            break;
        }
        out.push(c);
        w += cw;
    }
    out.push('…');
    out.push_str("\x1b[0m");
    out
}

/// Wrap plain or styled text into rows of `width` visible columns.
pub fn wrap(s: &str, width: usize) -> Vec<String> {
    let width = width.max(8);
    let mut rows = vec![String::new()];
    let mut w = 0;
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        let row = rows.last_mut().expect("rows is never empty");
        if c == '\x1b' {
            row.push(c);
            for n in chars.by_ref() {
                row.push(n);
                if n.is_ascii_alphabetic() {
                    break;
                }
            }
            continue;
        }
        let cw = c.width().unwrap_or(0);
        if w + cw > width {
            rows.push(String::new());
            w = 0;
        }
        rows.last_mut().expect("rows is never empty").push(c);
        w += cw;
    }
    rows
}

/// Copy text: the system clipboard when there is one, else the terminal's (OSC 52, which also
/// works over SSH in most terminals).
pub struct Clipboard {
    sys: Option<arboard::Clipboard>,
}

impl Clipboard {
    pub fn new() -> Self {
        Self { sys: arboard::Clipboard::new().ok() }
    }

    pub fn copy(&mut self, text: &str) -> bool {
        if let Some(c) = &mut self.sys
            && c.set_text(text.to_string()).is_ok()
        {
            return true;
        }
        let mut err = io::stderr();
        write!(err, "\x1b]52;c;{}\x07", base64(text.as_bytes())).is_ok() && err.flush().is_ok()
    }

    pub fn paste(&mut self) -> Option<String> {
        self.sys.as_mut()?.get_text().ok()
    }

    /// The files copied in a file manager (Explorer, Files, Dolphin…), if that is what it holds.
    pub fn paste_files(&mut self) -> Option<Vec<std::path::PathBuf>> {
        self.sys.as_mut()?.get().file_list().ok().filter(|f| !f.is_empty())
    }

    /// A copied picture (a screenshot), as a PNG file.
    pub fn paste_image(&mut self) -> Option<Vec<u8>> {
        let img = self.sys.as_mut()?.get_image().ok()?;
        crate::attach::png(u32::try_from(img.width).ok()?, u32::try_from(img.height).ok()?, &img.bytes).ok()
    }
}

fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(T[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widths_ignore_colour_codes() {
        let s = "\x1b[38;2;1;2;3mhi\x1b[0m نسق";
        assert_eq!(visible_width(s), 6);
        assert_eq!(visible_width(&fit(s, 4)), 4);
        assert!(fit(s, 4).ends_with("…\x1b[0m"));
    }

    #[test]
    fn wrap_counts_visible_columns() {
        assert_eq!(wrap("abcdefghij", 8), ["abcdefgh", "ij"]);
        assert_eq!(wrap("\x1b[1mabcdefghij", 8).len(), 2);
    }

    #[test]
    fn base64_matches_known_values() {
        assert_eq!(base64(b"hi"), "aGk=");
        assert_eq!(base64(b"nasaq"), "bmFzYXE=");
        assert_eq!(base64(b"abc"), "YWJj");
    }
}
