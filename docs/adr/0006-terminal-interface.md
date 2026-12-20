# ADR 0006 — Terminal interface: inline drawing with crossterm, not a full-screen TUI

**Status:** accepted · 2026-12-20

## Context
The owner wants the `nasaq` session to look and behave like Claude Code, in the NASAQ brand: a mode
line under the input with Shift+Tab, and an animated icon in the tab title for working, blocked and
finished. It must behave the same on Windows and Linux.

## Decision
- Draw inline in the normal scrollback with **crossterm** (raw mode only while reading input or a menu),
  instead of a full-screen alternate-screen app (ratatui). The conversation stays in the terminal's own
  scrollback, so it can be selected, copied and searched, and output from long commands isn't clipped.
- The tab title carries the state (`◐◓◑◒` working, `◉ needs you`, `●` done, `✗` failed). It is set through
  crossterm, which uses the console API on Windows and an OSC sequence elsewhere.
- One lock guards all drawing, so the spinner ticker and the event printer never interleave.
- Ctrl+C while working cancels the request; `Agent::recover_interrupted` closes any open tool calls so the
  next request is valid. At the prompt, Ctrl+C twice quits.
- Shift+Tab cycles ask → auto → plan, and includes bypass only when the session was started with
  `--skip-permissions` or the user typed `/mode bypass`, so a stray key press can't turn approvals off.
- Pipes, CI and JSON output keep the plain line mode.

## Consequences
- Windows reports key releases and delivers pastes as fast key presses; the editor handles both
  (release events are ignored; an Enter with more keys already waiting is a new line).
- A full-screen view (split panes, live diff) can come later as a separate mode without changing this one.
