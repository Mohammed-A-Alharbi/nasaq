# ADR 0001 — Phase 1 begins with BYOK + streaming CLI

**Status:** accepted · 2026-12-20

## Decision
Build the first vertical slice as: provider manifests → key detection → OS keychain →
validation/discovery → streaming gateway → `nasaq` CLI. The daemon, Flutter app and agent
loop build on these crates next.

## Why
It hits the Phase 1 exit criterion "paste a key → first response in < 30 s" early, and every
later component (daemon, desktop, agents) needs the gateway and secrets layer.

## Notes
- Gemini goes through Google's OpenAI-compatible endpoint for now; a native adapter is
  planned for caching and reasoning controls.
- Config is JSON (`%APPDATA%\nasaq\config.json`) until SQLite storage lands.
- The CLI calls crates in-process; it becomes a `nasaqd` client when the daemon exists.
