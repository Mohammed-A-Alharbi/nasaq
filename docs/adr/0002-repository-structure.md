# ADR 0002 — Repository structure, enforced rules and status files

**Status:** accepted · 2026-12-20

## Context
The project will grow to dozens of crates, a Flutter app, an owner hub, and many AI-written changes.
Without structure, docs drift from code, progress lives in chat history, and layers leak into each other.

## Decision
- One rulebook, `NASAQ.md`; `CLAUDE.md` imports it so Claude Code always loads it.
- Each kind of information has one source of truth (NASAQ.md §1).
- Progress lives in `status/*.yaml`. `cargo xtask status` generates `docs/plan/roadmap.md` and the hub's
  data; `cargo xtask check` fails CI when they are stale.
- Crate layers are declared in `layers.toml` and checked in CI, with OS-specific code confined to
  `nasaq-platform`.
- The brand system is vendored in `brand/` as the single source of design tokens; CI checks that its
  three token files agree.
- Trunk-based development, squash-merged PRs with Conventional Commit titles, release-please for
  versions and changelog, release archives for Windows and Linux.
- Windows and Linux are required in CI; macOS is deferred.

## Alternatives considered
- **Progress tracked only in GitHub Projects:** good for teams, but invisible to the offline hub and to
  agents without network access. Issues can still mirror `status/` later.
- **cargo-dist for releases:** strong for installers and updaters, but generates large workflows we
  don't need yet. Revisit with the desktop installers.
- **Layer rules by convention only:** they erode. A check is cheap.

## Consequences
Every PR touches `status/` when it moves the roadmap. Generated files are committed, so the hub builds
without running Rust.
