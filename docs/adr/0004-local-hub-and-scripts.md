# ADR 0004 — Run NASAQ Hub locally; add a `scripts/` folder

**Status:** accepted · 2026-12-20

## Context
ADR 0003 left hosting open (attention item A7). The owner chose not to host the hub for now and asked
for a `.ps1` file that starts it. Windows and Linux are both required (NASAQ.md §7), and NASAQ.md §2
says nothing new goes at the repository root without an ADR.

## Decision
- The hub runs on the owner's machine only. Nothing is deployed, so its status data and notes never
  leave the computer.
- A new root folder, `scripts/`, holds launchers and installers. Each script comes as a pair with the
  same name and options: `<name>.ps1` (Windows, CRLF) and `<name>.sh` (Linux, LF, executable).
- `scripts/hub.ps1` / `scripts/hub.sh`: install packages on first run, refresh status data with
  `cargo xtask status` when cargo is present, then start the Expo dev server (default) or build and
  serve the static site (`-Static` / `--static`).

## Consequences
- The static build (`npm run build:web`) still works, so hosting later is a decision about access
  control, not a code change.
- Scripts are thin wrappers: the real commands stay in `package.json` and `cargo xtask`, which CI runs.
