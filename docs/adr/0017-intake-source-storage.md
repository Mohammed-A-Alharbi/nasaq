# ADR 0017 — Intake keeps the source index in `.nasaq/sources/`, the copies in `.nasaq/local/sources/`

**Status:** accepted · 2026-12-21

## Context
Istilam (pipeline.md §5) ingests the files attached to a request: specs, design tokens, PDFs,
screenshots. §5.4 put the index, digests, extracted text and "copies or links" together in
`.nasaq/sources/`, which is committed with the project. Attachments can be large (a 40 MB scanned
PDF), private (a client contract, a screenshot with customer data), or both, and the extracted text
of a PDF is as sensitive as the PDF. Committing them would put them in Git history for good; links
to the original path break as soon as the file moves or another person clones the project.

## Decision
- Committed: `.nasaq/requests/REQ-NNNN/request.yaml` and `classification.yaml`, and
  `.nasaq/sources/index.yaml`: per source its id, name, where it came from (a path in the project,
  `pasted` or `external`), kind, size, sha256, pages, structure, digest, how each page was read
  (method, confidence, cost), flags, unread pages and suspicious lines. Enough to plan from.
- Not committed: `.nasaq/local/sources/SRCn/` holds `original.<ext>`, `text.md` (with
  `===== page N =====` markers), `chunks.json` and page images. `.nasaq/local/` is already
  git-ignored by its own `.gitignore` (`*`).
- Sources are deduplicated by sha256 within a project: the same file attached again is the same
  `SRC`, and is read once. On another computer, attaching it again reads it there.
- Files that look like secrets (`.env`, keys, by the policy's secret patterns) are recorded as refused
  and never copied or read; `.env.example` keeps only the variable names.

## Alternatives considered
- **Everything committed** (§5.4 as written): one place, works on every clone, but large and private
  files end up in Git history, and reviewers see extracted contract text in diffs.
- **Links to the original files**: no copies, but they break when files move, don't exist on other
  computers, and change under the index without its hash noticing.
- **Copies in the user's data folder** (outside the project): private, but tied to one machine's
  layout, harder to clean up with the project, and invisible to the user browsing the project.

## Consequences
- Agents and front ends read source text through intake (`source_read`, `read_source`), which says
  plainly when a source's text isn't on this computer.
- Team members share digests and reading decisions, not the files; a later "share sources" option can
  add an opt-in committed copy per source without changing the index.
- `nasaq source` commands and the engine protocol's intake commands work only from these files, so
  the desktop app and the terminal show the same thing.
