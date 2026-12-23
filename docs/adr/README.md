# Architecture decision records

Write an ADR when a change picks between real alternatives, sets a convention, or changes a rule.
Name it `NNNN-short-title.md` with the next free number. Never renumber or delete; supersede instead.

```markdown
# ADR NNNN — Title

**Status:** proposed | accepted | superseded by ADR NNNN · YYYY-MM-DD

## Context
## Decision
## Alternatives considered
## Consequences
```

| ADR | Title | Status |
|---|---|---|
| [0001](0001-phase1-first-slice.md) | Phase 1 begins with BYOK + streaming CLI | accepted |
| [0002](0002-repository-structure.md) | Repository structure, enforced rules and status files | accepted |
| [0003](0003-owner-hub.md) | NASAQ Hub: an Expo (React Native + web) owner workspace | superseded by 0007 |
| [0004](0004-local-hub-and-scripts.md) | Run NASAQ Hub locally; add a `scripts/` folder | accepted; hub part superseded by 0030 |
| [0005](0005-terminal-and-desktop.md) | Two front ends (terminal and desktop) and a `bypass` permission mode | accepted |
| [0006](0006-terminal-interface.md) | Terminal interface: inline drawing with crossterm, not a full-screen TUI | accepted |
| [0007](0007-plain-web-hub.md) | NASAQ Hub as plain HTML/CSS/JS with JSON data files | moved out by 0030 |
| [0008](0008-source-readers.md) | Reading sources with Qurra: local first, capabilities not models | accepted |
| [0009](0009-role-model-bindings.md) | The owner chooses each role's model | accepted |
| [0010](0010-hiraf-folder-and-engine-protocol.md) | Built-in skills in `hiraf/`; front ends talk to `nasaq serve` | accepted |
| [0011](0011-command-guard.md) | Command guard: Job Objects and process groups, plus Landlock on Linux | accepted |
| [0012](0012-structured-output-as-a-forced-tool-call.md) | Structured output as a forced tool call, checked with JSON Schema | accepted |
| [0013](0013-landing-page.md) | Landing page: a React + Vite app, with Thmanyah only for local preview | moved out by 0030 |
| [0014](0014-capabilities-and-methods.md) | Skills declare capabilities and methods; code picks the method | accepted |
| [0015](0015-benchmark-harness.md) | Benchmarks: fixtures in `bench/`, scored by `cargo xtask bench` | accepted |
| [0016](0016-thmanyah-packed-font.md) | Thmanyah on the landing page as packed (scrambled) copies, never font files | moved out by 0030 |
| [0017](0017-intake-source-storage.md) | Intake keeps the source index committed and the copies in `.nasaq/local/` | accepted |
| [0018](0018-plan-storage.md) | Plans live in `.nasaq/plans/`: the live plan, every revision, proposals and G1 | accepted |
| [0019](0019-structured-output-without-forced-tool-choice.md) | Structured output on models that refuse a forced tool call | accepted |
| [0020](0020-assignment-storage-and-rules.md) | MIMAR+ lives next to the plan; assignment is computed, delta, and reviewed once | accepted |
| [0021](0021-routes-filled-from-connected-models.md) | Routes the user hasn't set are filled from the models they have | accepted |
| [0022](0022-environment-storage-and-rules.md) | Environment plans, the step journal and G3: only the difference, resumable, never a silent downgrade | accepted |
| [0023](0023-existing-projects-and-adoption.md) | Existing projects: reconcile, rules-first classification, a fast lane by policy, delta rules in the validator, adoption at G1 | accepted |
| [0024](0024-execution-storage-worktrees-and-the-different-model-rule.md) | Execution: runs in `.nasaq/runs/`, a worktree and branch per brick, scoped checkpoints, deterministic false-fix checks, a review on a different model | accepted |
| [0025](0025-coordinator-journal-dispatch-conflicts-and-budget.md) | The coordinator: an fsync'd journal replayed with Git, one host per run (service, engine or terminal) behind an inbox and a live log, dispatch by lanes, touch sets and review minutes, rebase then integration brick, 80 % pause and 100 % stop | accepted |
| [0026](0026-delivery-review-minutes-and-reflection.md) | Delivery at G4 (sync by merging the target in, records committed with the work, never a force-push), review minutes in a ledger across runs, Reflection and routing by past results in code, the planner metered against the run | accepted |
| [0027](0027-guard-audit-context-compression-and-cache-tracking.md) | The guard asks for destructive, secret, gate and production actions; tool output is redacted and injections marked; every denial on record; compression by code; cache counts unknown unless reported; cost per done brick in `run.yaml` | accepted |
| [0028](0028-container-tier-runs-across-days-and-notifications.md) | Builders' commands and checks in a `--rm` container per command with only the worktree mounted, egress from privacy, secrets only where MIMAR+ lists them, a stated host fallback; runs that wait for the next UTC day and are resumed by the service; `run_notice` and OS notifications | accepted |
| [0029](0029-single-agent-mode-brick-outputs-and-foreign-repositories.md) | XS–S requests built by one builder against the bricks' merged contract; intake sizes by the work; whole-suite checks wait for the bricks still to come; a brick's ignored outputs kept and delivered at G4; nothing outside `.nasaq/` in someone else's repository, and G3 commits only NASAQ's files | accepted |
| [0030](0030-hub-and-site-in-a-private-workspace.md) | NASAQ Hub and the landing page move to a private workspace repository, and out of this history | accepted |
| [0031](0031-interface-sounds-and-cli-attachments.md) | Interface sounds embedded from brand/sounds/ and played with the OS's own player (winmm on Windows; pw-play, paplay or aplay on Linux), run sounds from the run's host, interaction sounds from front ends (`sound` command), a `sound` setting; attachments in the terminal session from pasted paths, `@path` and Ctrl+V | accepted |
