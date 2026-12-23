# ADR 0007 — NASAQ Hub as plain HTML/CSS/JS with JSON data files

**Status:** accepted · 2026-12-20 · supersedes [ADR 0003](0003-owner-hub.md) · moved out of this repository by [ADR 0030](0030-hub-and-site-in-a-private-workspace.md)

## Context
The first hub (ADR 0003) was an Expo app. The owner's notes and answers lived in one browser's storage
and reached the agents only through a manual export. The owner asked to be able to edit the notes and
pages themselves, and for agents to edit them too, as ordinary files: HTML, CSS, JS and JSON.
The Expo app also pulled in a large npm tree (five Dependabot alerts at the time) and a build step.

## Decision
- `apps/hub` is plain HTML, CSS and ES-module JavaScript. No framework, no build step, no npm packages.
- Everything the hub shows or edits is a JSON file in `apps/hub/data/`:
  - `status.json`: generated from `status/*.yaml` by `cargo xtask status` (read only in the hub).
  - `docs.json`: roles, pipeline, layers, functions, vocabulary, brand roles, process. Edited by hand.
  - `notes.json`, `replies.json`, `layout.json`: written by the owner in the browser and by agents.
- `apps/hub/server.mjs` (Node built-ins only) serves the hub and the brand folder, and saves the three
  editable files with `PUT /api/data/<name>`. It listens on loopback only, checks Host and Origin,
  requires `application/json`, validates with the same `js/schema.js` the browser uses, and writes
  atomically (temp file, then rename).
- The browser re-reads the files when the tab regains focus, so an agent's edit shows up without a reload.
- Styles come from `brand/css/` and icons from `brand/js/nasaq.icons.js`, served as-is.
- On first open at `localhost:8081`, the hub moves notes and answers left in the old Expo hub's
  browser storage into the files (the old keys are kept as a backup).
- Tests use `node --test` with no packages; CI runs them on Windows and Linux.

## Alternatives considered
- **Keep Expo and add a file sync:** keeps the npm tree and build step; the owner asked for plain files.
- **Static files only, no server:** a browser can't write repo files, so notes would stay in browser
  storage again. The hub still runs that way (read only from the repo, notes in the browser) when hosted
  statically, and says so on screen.
- **A database:** the data is small and belongs in git next to the code it describes.

## Consequences
- Notes and answers are committed with the work they refer to, and agents read them directly
  (CLAUDE.md). The export/import step is gone.
- Phone apps (iOS/Android builds) are dropped; the hub is a responsive web page instead.
- `status.json` moved from the old `apps/hub/src/` to `apps/hub/data/`; `cargo xtask check` follows.
- Anyone who can reach the server can edit the files, so it stays on loopback. Hosting it later needs
  access control in front (attention item A7 is still the place for that decision).
