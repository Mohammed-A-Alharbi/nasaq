# ADR 0005 — Two front ends (terminal and desktop) and a `bypass` permission mode

**Status:** accepted · 2026-12-20

## Context
The owner wants two ways to use NASAQ: the desktop app, and a terminal agent started in any folder
(`nasaq --skip-permissions`, as with Claude Code), with the same options on Windows and Linux. Until
now the CLI had `plan`, `ask` and `auto` modes and only a few flags.

## Decision
- NASAQ has two equal front ends over one engine: `apps/cli` (terminal) and `apps/desktop` (Flutter).
  Neither holds business logic; both use the same `.nasaq/`, config and keychain (pipeline.md §3.4).
- A fourth mode, **`bypass`**, never asks. Deny rules still apply, because they hold the safety floor
  (secrets, `.git/` internals, force-push, disk tools) and the user's own `--disallowed-tools`. Options
  considered: making bypass skip deny rules too (rejected: one flag would remove every protection and
  there is no sandbox yet), or making `--skip-permissions` an alias for `auto` (rejected: `auto` still
  stops at ask rules, so it isn't what the flag promises).
- Tool rules can be given on the command line (`--allowed-tools`, `--ask-tools`, `--disallowed-tools`)
  in a compact `tool(pattern, …)` form that compiles to the same rules as `.nasaq/policy.toml`.
- Flags follow the names people already know from Claude Code where the meaning matches
  (`-p`, `--permission-mode`, `--dangerously-skip-permissions`, `--allowedTools`, `--append-system-prompt`,
  `--output-format`), with NASAQ's own spellings as the primary names.
- The terminal uses the brand colour roles through `anstream`/`anstyle`, which handle the Windows
  console and `NO_COLOR` without platform code in the CLI (NASAQ.md §5, `platform-cfg`).
- `scripts/install.ps1` / `scripts/install.sh` install the command with `cargo install` until release
  archives exist (ADR 0004's paired-script rule).

## Consequences
- Every new front-end feature is specified once for both. The desktop must show the current mode,
  and `bypass` must look different from the others.
- When OS sandboxing lands (A5), `bypass` should default to running inside it.
- `-p` is now a switch and the prompt is positional (`nasaq -p "…"` still works).
