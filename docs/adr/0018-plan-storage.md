# ADR 0018 — Plans live in `.nasaq/plans/`: the live plan, every revision, proposals and G1

**Status:** accepted · 2026-12-21

## Context
Al-Mukhattit (pipeline.md §6) writes a MIMAR plan, and every later change (a planner run for a new
request, a manual edit, an accepted AI proposal, an edit at gate G1) makes a new revision with a
parent and a cause (pipeline.md §9.3, §13). mimar.md §8 named `.nasaq/mimar/` for the files, but
said nothing about where revisions, drafts, proposals or gate decisions go, and the owner asked for
`.nasaq/plans/`. Revisions must never change once written, two processes (the terminal and the
desktop engine) may save at once, and a revision with validator errors must not become the plan
agents work from.

## Decision
Committed with the project, all written atomically (temp file, then rename):

```text
.nasaq/plans/
  mimar.yaml                 the live plan: the newest revision with no validator errors
  MIMAR.md                   the live plan, readable (generated from mimar.yaml)
  revisions/rev-NNNN.yaml    every revision, drafts included; written once, never changed
  proposals/P-NNNN.yaml      AI edit proposals: patch, rationale, validation, diff, status
  gates.yaml                 gate G1 decisions, oldest first (who, which revision, comment)
.nasaq/requests/REQ-NNNN/questions.yaml   the planner's questions, answers and skips
```

- A revision number is taken by hard-linking the finished temp file to `rev-NNNN.yaml`; if the name
  exists, another process won and the save retries with the next number.
- A revision with validator errors is saved with `state: draft` and never copied to `mimar.yaml`.
  The validator's code-stability rule (E02) compares against valid revisions only: a draft never
  went live, so its codes bind nothing. Patches still never reuse a code from any revision.
- G1's status is computed from `gates.yaml` and the revisions: a new valid revision after a
  decision reopens it.
- The planning modes ship in `nasaq-mimar` (`modes.toml`); a project overrides or adds modes in
  `.nasaq/planning-modes.toml`, key by key.

## Alternatives considered
- **`.nasaq/mimar/`** as mimar.md first said: the same layout under another name; `plans/` says
  what it holds to people browsing the project, and leaves `mimar` for the method.
- **Only the live file, revisions in Git history**: simple, but drafts and proposals would have
  nowhere to live, a diff between revisions would need Git, and the engine couldn't show history
  in a folder that isn't a repository.
- **SQLite in `.nasaq/local/`**: atomic and queryable, but not committed, not reviewable in a PR,
  and lost on another clone.

## Consequences
- `.nasaq/plans/` grows by one small YAML file per change; old revisions can be pruned later
  without touching the live plan.
- Front ends read plans only through the engine (`get_plan`, `list_plan_revisions`…), so the
  layout can change behind the protocol.
- Brick cards and the CSV, Mermaid and JSON exports of mimar.md §8 Step 8 are not written yet; they
  would go under `.nasaq/plans/` too.
