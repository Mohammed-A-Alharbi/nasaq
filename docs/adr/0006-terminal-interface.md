# ADR 0006 — Terminal interface: inline drawing with crossterm, not a full-screen TUI

**Status:** accepted · 2026-12-20 (revised the same day: live region, editor keys, trust prompt; then its own look)

## Context
The owner wants the `nasaq` session to look and behave like Claude Code, in the NASAQ brand: a mode
line under the input with Shift+Tab, and an animated icon in the tab title for working, blocked and
finished. It must behave the same on Windows and Linux.

## Decision
- Draw inline in the terminal the user started `nasaq` in, with **crossterm**: no new window and no
  alternate screen (ratatui-style full-screen). On start the visible window is cleared; finished output
  is printed and scrolls into the terminal's own scrollback, where it can be selected and searched.
- The bottom of the window is a **live region**, redrawn in place: the status word, queued messages,
  the input box or a menu, and the status bar (permission mode, session tokens, model). Raw mode stays
  on for the whole session, so every key reaches NASAQ.
- One loop owns the screen and waits on keys (read on a thread), events from the running request (a
  channel), and an animation tick. The request future runs in the same task; stopping drops it, and
  `Agent::recover_interrupted` closes any open tool calls so the next request is valid.
- Keys follow common editors rather than shells: Ctrl+C copies, Ctrl+V pastes (system clipboard via
  `arboard`, falling back to OSC 52 over SSH), Ctrl+S stops, Ctrl+Q quits, Shift+Enter adds a line.
  Every choice (approvals, trust, mode, model, provider) is an arrow-key menu.
- The tab title carries the state (`◐◓◑◒` working, `◉ needs you`, `●` done, `✗` failed).
- Shift+Tab cycles ask → auto → plan, and includes bypass only when the session was started with
  `--skip-permissions` or the user picked bypass in `/mode`, so a stray key press can't turn approvals off.
- A folder must be trusted once before NASAQ works in it; the answer is kept in the user config
  (the home folder is trusted for one session only).
- Pipes, CI and JSON output keep the plain line mode.

## Consequences
- Windows reports key releases and can deliver pastes as fast key presses; release events are ignored
  and an Enter with more keys already waiting is a new line. Bursts of keys are drawn once.
- Shift+Enter depends on the terminal reporting it (keyboard enhancement on Linux); Alt+Enter and
  Ctrl+J are the fallbacks.
- Ctrl+C no longer interrupts, which differs from shells; the status bar shows "ctrl+s to stop" while
  NASAQ works, and Esc also stops.
- A full-screen view (split panes, live diff) can come later as a separate mode without changing this one.

## Revision: a look of its own (2026-12-20)
The owner asked for the session to look less like Claude Code and more like NASAQ, and found the Arabic
name shown reversed: most terminals (Windows Terminal included) neither join Arabic letters nor lay out
right-to-left text.
- The terminal shows only `nasaq` (Latin). Arabic stays in the hub and the desktop app, which render it.
- The idea is a loom (نسق: arrangement, weaving): the busy marker is the brand dot sliding along a thread
  (`╌╌●╌╌╌`); rules carry their labels (`╶─ ask · approve changes ──── model ─╴`), with the mode and
  model above the input and tokens and the next key below it.
- Your messages have a primary bar (`▌`), answers start with the brand diamond (`◆`), and each tool is
  one checklist line: `✓ run   cargo test  12 passed  (+40 lines)`, `✗` in red when it failed.
- The status bar's mode names are short (`ask`, `auto`, `plan`, `bypass`) with what they allow.

## Revision: Arabic text and the first-visit question (2026-12-20)
- Arabic in answers and input is laid out by NASAQ for terminals that don't: letters are replaced with
  their joined presentation forms, each screen row is reordered with the Unicode bidirectional algorithm
  (`unicode-bidi`), brackets are mirrored in right-to-left runs, and printed right-to-left paragraphs are
  wrapped by NASAQ and aligned right. The cursor in the input box follows the reordering. Terminals that
  do bidi themselves (VTE, Konsole, mlterm) are detected and left alone; `NASAQ_BIDI` overrides.
  Alternatives: leave it to the terminal (unreadable on Windows), or a full text shaper such as
  HarfBuzz (a C dependency, and terminals draw one glyph per cell anyway). Lam-alef is shown as two
  joined letters rather than the ligature, so one character is always one cell.
- The trust question is now "First time in this folder": the folder, what's in it, and three choices
  (work here and remember, only this time, not here).
