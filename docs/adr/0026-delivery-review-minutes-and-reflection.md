# ADR 0026: Delivery at G4, review minutes, and Reflection by code

**Status:** accepted · 2026-12-22

## Context
M10 (execution.md §12) finishes the execution loop. A finished run must reach the person's branch
(G4). `approve_after` gates and review capacity must work across runs. Each run's actuals must be
measured against its estimates and fed back into routing. The planner's send-back call must count
against the run budget (A30). execution.md §5, §8 and §14 fix the owner's choices: a pull request
first when there is a GitHub remote and `gh` is signed in, otherwise a local merge; auto-delivery
off by default; no force-push; no change to branch protection.

Those sections leave these questions open:
- where delivery, the metrics and the review records live;
- how the run branch catches up with a target that moved;
- what travels with the work;
- how a local merge meets NASAQ's own files in the project folder;
- how review minutes are measured;
- what "similar bricks" means when routing.

## Decision
**One place: `nasaq-banna`.** It already owns run storage and Git, so it also holds the delivery,
the report and the review records:
- `deliver.rs` holds G4.
- `report.rs` writes `metrics.yaml` and `report.md`.
- `reviews.rs` writes the review ledger `.nasaq/local/reviews.yaml`.

`nasaq-munassiq` calls these at the end of a waves run. The single-brick engine calls them at the
end of its run.

The history Al-Muwazzi reads is `.nasaq/local/history.yaml`. It lives in `nasaq-assign` (L5), because
routing reads it and L5 can't depend on L7. Every persisted file carries a schema version.

**G4 opens only for a run that ended `done`.** Its options are computed once, when it opens:
- The hosting check runs `git config remote.<name>.url`, the URL as written, before any
  `insteadOf` rewrite.
- It checks for `github.com` in that URL.
- It runs `gh auth status`.
- `NASAQ_GH` names another `gh`, which is how the tests use a fake one.

If NASAQ can't check something, that option is marked unavailable, with the reason.

The `[delivery]` section of `.nasaq/project.toml` holds `auto`, `method`, `remote` and `draft`.
Auto-delivery needs all of these:
- `auto = true`;
- every done brick is low risk;
- every done brick's evidence from this run passed every check;
- every done brick passed a review on a different model.

Otherwise the run waits at G4 for a person (`user:<name>`). An agent can't decide G4, and an
auto-delivery is recorded as `policy:auto-delivery`.

**Delivery runs as ordered steps, each saved and sent as it ends:**
1. **sync.** NASAQ never rebases. It merges the target into the run branch when the target has
   moved. For a pull request, the target is the remote's, fetched first. A conflict stops delivery
   with the conflicting files. Rebasing would rewrite a branch that is already reviewed and maybe
   already pushed. A merge keeps every brick's merge commit and evidence trailer as they were.
2. **checks.** The project checks run in a clean, detached worktree of the result.
3. **records.** One commit on the run branch adds the run's records, made in a temporary worktree
   with `add -f`:
   - the run's own folder `.nasaq/runs/RUN-NNNN/`: `run.yaml`, `report.md`, `metrics.yaml` and
     `reviews.yaml` (this run's review records);
   - the evidence folders of the run's bricks.

   This puts the report, the evidence and the reviews in the reviewable history, next to the
   change. Then the **live copies move out of the way**: each committed file's live copy goes to
   `.nasaq/local/live/<path without .nasaq/>`, and the folder keeps only what Git has. An untracked
   copy is removed, and a tracked one goes back to `HEAD`. Readers and writers use the live copy
   when there is one (`nasaq_storage::record`), so `nasaq run status`, evidence and later saves
   keep working, and nothing NASAQ writes afterwards shows as a change. The project-wide files
   (`bricks.yaml`, `history.yaml`, `reviews.yaml`) are this computer's execution state in
   `.nasaq/local/`, and they are never committed. Committing them would make two open pull
   requests conflict on the same files, and each run's committed folder already holds its part.
   The journal, locks and open reviews never travel either.
4. **merge** or **push + pr.**
   - *Merge:* if the target is checked out in the project folder, NASAQ runs `git merge --no-ff`
     there. Nothing of NASAQ's is in the way, because the records moved out after step 3. A failed
     merge is aborted. If the target isn't checked
     out, the merge is made with plumbing, without a checkout. The merge commit has trailers:
     `Nasaq-Run`, `Nasaq-Report` and `Approved-By`.
   - *Pull request:* NASAQ runs `git push <remote> refs/heads/B:refs/heads/B`, which is never
     forced, then `gh pr create --base --head --title --body-file report.md`. The report is the
     body, so it names no local path. NASAQ never merges the pull request and never touches branch
     protection.
5. **prune.**
   - The run's worktrees are removed.
   - A brick branch is deleted when its head is in the run branch. Branches that aren't stay, with
     the reason.
   - After a merge, the run branch is deleted too. After a pull request, it stays.

A failed step ends delivery as `conflict` or `failed`, with the reason, and the person decides
again. A step that already ran isn't undone, and each step can be repeated safely.

**`approve_after`.**
- The brick merges into the run branch first, then waits at its gate in `in_review`.
- *Approve* makes it `done`.
- *Send back* sends it to rework, on top of what is merged. This counts as an **escape** (mimar.md
  §10), together with plan bricks that `follows` a done brick.
- *Cancel* or *skip* is refused, because the brick is already in the run branch.
- A critical-risk brick gets `approve_before` and `approve_after`.

**Review minutes.** Every decision a person makes at a B-gate is recorded in the ledger with its
minutes. The minutes come from the first of these that applies:
1. what the person reports (`minutes`);
2. the time measured from the first `get_review` or `nasaq review <brick>` of that gate, rounded up
   and clamped to 1–120, if it was opened in the last three hours;
3. the brick's estimate.

`approve_before` counts 0 against capacity. The day's capacity is the ledger's minutes on the UTC
day (A29), across every run. It replaces M9's per-run count, so a second run can't reset the budget.

**Reflection is code.** The metrics are computed from the run, the ledger, the plan and MIMAR+:
- first pass: done, never reworked, sent back, or outside its touch set;
- cost and review minutes against the estimates;
- attempts, escapes and touch-set violations;
- the time spent waiting for a person.

They are written when a run ends and again after delivery. Each brick that was attempted adds a
result to the history; a result from the same run and brick replaces the earlier one.

**Routing by past results.** Two bricks are *similar* when they have the same kind and share an
*area*. An area is the first two folders of a `touches` pattern, before any wildcard. When more
similar bricks failed on a brick's route than first-time passes did, the brick starts one route up:
`fast` goes to `balanced`, and `balanced` goes to `smart`. The reason goes into `model.reasons`. It
is a rule over counts, not a model call, so the same history always gives the same routing.

**A30.** `CoordHost::propose_plan` now returns the proposal with its cost. The send-back adds the
cost to `run.planner` (calls, cost, unpriced) and to the run's total and meter, and it shows in
`run_send_back.cost_usd`. A planner call that fails before a proposal exists isn't priced.

## Alternatives considered
- **Rebasing the run branch onto the target.** This is what most tools do, and it gives a straight
  history. It rewrites commits that were reviewed, and it would need a force-push for a branch
  that's already pushed. Rejected.
- **Keeping records out of Git, only in `.nasaq/`.** This would avoid the step-aside dance. But
  the pull request would then carry no evidence, and a clone would lose why the change was made.
  Rejected.
- **Checking out the target to merge.** This would disturb whatever the person is doing in the
  folder. NASAQ only merges in the folder when the target is already checked out there.
- **A model judging "similar bricks".** This is cheaper to write, but it isn't reproducible and it
  costs a call each time. Rejected: Reflection is deterministic (execution.md §8).
- **Measuring review minutes from when the gate opened.** That would count time spent waiting for
  the person as time spent reviewing. Instead, the time a gate waits is kept on its own, as
  `waited_secs`.

## Consequences
- A delivered run leaves `git status` clean. After a local merge, the records are tracked files
  and the live state is in `.nasaq/local/live/`. After a pull request, the folder has no copy of
  the records until the merged pull request is pulled, and the pull goes through (A33, tested
  end to end).
- The committed `run.yaml` is a snapshot taken when the records were committed (delivery
  `delivering`). The live copy goes on to `delivered`, with the merge or the pull request in it.
- `.nasaq/runs/bricks.yaml` moved to `.nasaq/local/bricks.yaml`. An older project's file is still
  read until NASAQ writes the new one.
- `gh` is only run for `auth status` and `pr create`. Anything else on GitHub is the person's.
