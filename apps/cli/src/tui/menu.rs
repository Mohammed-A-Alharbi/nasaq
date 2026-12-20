//! A small choice menu for approvals: arrows or number keys, Enter to pick, Esc for the last
//! option (which is always "No").

use std::io::{self, Write};

use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::{QueueableCommand, cursor, terminal};

use super::{Look, truncate_to_width};

/// Show `options` and return the index picked. Esc and Ctrl+C pick the last option.
pub fn choose(look: &Look, options: &[&str]) -> io::Result<usize> {
    terminal::enable_raw_mode()?;
    let result = run(look, options);
    let _ = terminal::disable_raw_mode();
    result
}

fn run(look: &Look, options: &[&str]) -> io::Result<usize> {
    let mut out = io::stderr();
    let mut sel = 0usize;
    let last = options.len() - 1;
    let mut drawn = false;
    loop {
        draw(&mut out, look, options, sel, drawn)?;
        drawn = true;
        let Event::Key(k) = event::read()? else { continue };
        if k.kind == KeyEventKind::Release {
            continue;
        }
        let pick = match k.code {
            KeyCode::Up | KeyCode::Char('k') => {
                sel = sel.checked_sub(1).unwrap_or(last);
                None
            }
            KeyCode::Down | KeyCode::Char('j') | KeyCode::Tab => {
                sel = if sel == last { 0 } else { sel + 1 };
                None
            }
            KeyCode::Enter => Some(sel),
            KeyCode::Esc => Some(last),
            KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => Some(last),
            KeyCode::Char(d) if d.is_ascii_digit() => {
                let n = d.to_digit(10).unwrap_or(0) as usize;
                (1..=options.len()).contains(&n).then(|| n - 1)
            }
            _ => None,
        };
        if let Some(i) = pick {
            clear(&mut out, options.len())?;
            return Ok(i);
        }
    }
}

fn clear(out: &mut io::Stderr, rows: usize) -> io::Result<()> {
    out.queue(cursor::MoveUp(rows as u16))?;
    out.queue(cursor::MoveToColumn(0))?;
    out.queue(terminal::Clear(terminal::ClearType::FromCursorDown))?;
    out.flush()
}

fn draw(out: &mut io::Stderr, look: &Look, options: &[&str], sel: usize, redraw: bool) -> io::Result<()> {
    if redraw {
        clear(out, options.len())?;
    }
    let w = terminal::size().map(|(w, _)| w as usize).unwrap_or(80).max(20) - 1;
    for (i, opt) in options.iter().enumerate() {
        let text = truncate_to_width(&format!("{}. {opt}", i + 1), w - 4);
        if i == sel {
            write!(out, "  {} {}\r\n", look.paint(look.pal.primary, "❯"), look.paint(look.pal.primary, text))?;
        } else {
            write!(out, "    {}\r\n", look.paint(look.pal.muted, text))?;
        }
    }
    out.flush()
}
