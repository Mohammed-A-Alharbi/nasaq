# ADR 0004 — Run NASAQ Hub locally; add a `scripts/` folder

**Status:** accepted · 2026-12-20 · the hub part is superseded by [ADR 0030](0030-hub-and-site-in-a-private-workspace.md)

## Context
ADR 0003 left hosting open (attention item A7). The owner chose not to host the hub for now and asked
for a `.ps1` file that starts it. Windows and Linux are both required (NASAQ.md §7), and NASAQ.md §2
says nothing new goes at the repository root without an ADR.

## Decision
- The hub runs on the owner's machine only. Nothing is deployed, so its status data and notes never
  leave the computer.
- A new root folder, `scripts/`, holds launchers and installers. Each script comes as a pair with the
  same name and options: `<name>.ps1` (Windows, CRLF) and `<name>.sh` (Linux, LF, executable).
- `scripts/hub.ps1` / `scripts/hub.sh`: refresh status data with `cargo xtask status` when cargo is
  present, then start the hub's local server and open the browser. (Updated for
  [ADR 0007](0007-plain-web-hub.md): the hub has no packages to install and no build step.)

## Consequences
- The hub's files can still be served by any static host (read only, notes in the browser), so
  hosting later is a decision about access control, not a code change.
- Scripts are thin wrappers: the real commands stay in `apps/hub/server.mjs` and `cargo xtask`.
