# ADR 0010 — Built-in skills in `hiraf/`; front ends talk to `nasaq serve`

**Status:** accepted · 2026-12-20

## Context
The owner wants NASAQ to come with skills (reading PDFs and images, writing Word files, GitHub,
Supabase, Cloudflare, full-stack web apps), kept in the repository and loaded whenever they're needed.
The owner also wants the desktop app now, built in Flutter for the UI only, with skills and plugins in
Python and JS.

## Decision
- **`hiraf/` at the repository root** holds the built-in Hiraf in the Hirfa format (pipeline.md §10):
  `hirfa.toml` plus `skills/<name>/SKILL.md` and scripts. `scripts/install` copies them into the user's
  library (`<data>/nasaq/warsha/hiraf/`). Projects can add their own in `.nasaq/hiraf/`, and
  `NASAQ_HIRAF` adds folders (useful while editing skills).
- **Load on demand.** The system prompt carries only each skill's name and description; the `skill_read`
  tool returns the full instructions. Folders are read again on every use, so edits apply at once.
- **Scripts are Python or JS**, run by the agent through `shell_run`, so they go through the same
  permission rules as any command. Their package needs are declared in `hirfa.toml` and installed with
  the user's approval.
- **Pictures** reach the model through the `image_view` tool (`Part::Image`), which keeps file access
  inside the project and works with any provider that accepts images.
- **Front ends use `nasaq serve --stdio`**, JSON Lines over stdin/stdout, one engine per open project
  (docs/plan/engine-protocol.md). It is the first form of `nasaqd`; the same messages move to a named
  pipe or Unix socket when the daemon arrives. The desktop UI is Flutter (ADR 0005); it holds no engine
  logic.

## Alternatives considered
- **Skills compiled into the binary:** always present, but every edit needs a rebuild, and the owner
  asked for a folder that is read when needed.
- **Full Hirfa install/enable/version management first (M2):** right in the end, but the owner needs
  the skills now; the loader reads the same format, so M2 builds on it.
- **Flutter calling Rust through FFI:** fastest calls, but ties the UI build to the Rust build and
  duplicates what the daemon will provide; a process protocol works the same for the daemon later.

## Consequences
- `hiraf/` is a new top-level folder (NASAQ.md §2 updated).
- Skill scripts depend on Python packages and CLIs (`gh`, `wrangler`, `supabase`) on the user's machine;
  skills say how to check and install them.
- The engine protocol is versioned (`protocol: 1`); breaking changes bump it.
