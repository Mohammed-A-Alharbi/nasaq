# ADR 0030: NASAQ Hub and the landing page move to a private workspace repository

**Status:** accepted · 2026-12-23 · supersedes the hub and site parts of [0004](0004-local-hub-and-scripts.md),
[0007](0007-plain-web-hub.md), [0013](0013-landing-page.md) and [0016](0016-thmanyah-packed-font.md)

## Context
NASAQ Hub (`apps/hub`) is the owner's workspace: progress, decisions, notes and internal plans. The
landing page (`apps/site`) is a marketing page with its own toolchain (React, Vite, packed Thmanyah
fonts). Neither ships with NASAQ, and the repository is public. The owner wants both out of the public
repository, including its history.

## Decision
- Both apps, and `scripts/hub.*` and `scripts/site.*`, live in the owner's private workspace repository
  (locally `nasaq-workspace`, beside this repository in `C:\Users\mo\Desktop\DEV\nasaq-dev`), which keeps their history and a copy of `brand/`.
- This repository's history is rewritten without them, and the GitHub repository is recreated from it,
  because merged pull requests keep the old commits reachable otherwise. Releases v0.1.0 and v0.2.0 are
  published again with the same archives. The full original history is kept as a private local backup.
- `cargo xtask status` writes only `docs/plan/roadmap.md`; `cargo xtask status --hub-json <path>` writes the
  hub's status data to the workspace. CI has no hub or site jobs.
- `brand/` stays here as the source of truth; the workspace copies it.

## Consequences
- Pull requests #1–#63, their reviews and CI history are gone from GitHub; commit messages still name them.
- The ruleset has to be applied again on the new repository (A59).
- Hub and landing page changes no longer get CI here; the workspace runs their tests locally.
- Never add the hub or the site back to this repository.
