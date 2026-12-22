# ADR 0024: Execution storage, worktrees and the different-model rule

**Status:** accepted · 2026-12-22

## Context
M8 (execution.md §12) builds one brick end to end: Al-Banna builds it in its own Git worktree,
Al-Mudaqqiq verifies it, a person reviews it when its gate says so, and it is merged into a run
branch. execution.md says what has to happen. It doesn't settle these questions:
- where a run's state lives, and how the plan shows a brick's execution status when bricks in
  flight are frozen (validator rule E09) and a status change can't be a plan revision;
- what the branches are called, given Git's ref rules;
- where worktrees live, how they are cleaned up on Windows, and how a brick merges without touching
  the person's checkout;
- what keeps the builder inside its touch set when it can also run commands;
- how a weakened test is told apart from a real fix, deterministically;
- how "the reviewer is a different model" is enforced, and what happens with one model.

## Decision
**Two crates at L7.** `nasaq-mudaqqiq` does verification without I/O beyond running checks: diff
parsing, the diff checks, the check runner, the review prompt and answer, the reviewer choice, and
the evidence pack. `nasaq-banna` holds runs, Git, the context pack, the build attempt on
`nasaq-agent-runtime`, the state machine and the `build` stage. Models, reconcile, policy, approvals
and the event log come from the app through `ExecHost`, as earlier stages do.

**Storage.** The run is `.nasaq/runs/RUN-NNNN/run.yaml` (schema `run_state: 1`); a run id is taken by
creating its folder. Each brick's execution status is mirrored to `.nasaq/runs/bricks.yaml` (moved to `.nasaq/local/bricks.yaml` by ADR 0026)
(`brick_states: 1`), which `nasaq-mimar` lays over the plan whenever it loads it: the plan shows
`dispatched` … `done`, E09 sees bricks in flight, and no revision is written per transition. The
evidence pack is `.nasaq/evidence/<brick>/` (`evidence: 1`, `diff.patch` cut at 512 KB, a
`README.md`). These are meant to be committed, but M8 never commits to the person's branch; G4
(M10) does. The journal, the stop request and the lock are in `.nasaq/local/runs/RUN-NNNN/`.

**Branches.** The run branch is `nasaq/run-NNNN` at the person's `HEAD` (committed work only). A
brick builds on `nasaq/run-NNNN-<brick>`, beside it: Git can't hold `nasaq/run-0001` and
`nasaq/run-0001/<brick>` at once (a ref can't be both a file and a folder), so execution.md's
`nasaq/run-NNNN/<brick>` isn't possible. Approving merges with a merge commit (`Nasaq-Brick:`,
`Nasaq-Run:`, `Nasaq-Evidence:` trailers) built with `git merge-tree --write-tree`, `commit-tree` and
`update-ref` against the old value: nothing is checked out, the person's branch and working tree
never move, and a concurrent move of the run branch fails the update instead of being overwritten.
NASAQ commits with the person's Git identity when there is one, else `NASAQ <nasaq@localhost>`;
hooks are off (`core.hooksPath=`, `--no-verify`), signing too.

**Worktrees** live in NASAQ's data folder, `<data>/worktrees/<project-key>/<run>-<brick>` (and
`…-verify` for the verifier's clean, detached checkout), never inside the repository. Every Git
call has `core.longpaths=true`. They are removed after every attempt with `git worktree remove
--force --force`, retried while Windows holds files, then the folder itself and `git worktree
prune`; the branch keeps the commits, and the next attempt makes a new worktree on it.

**The touch set, in two layers.** The file tools refuse a write outside the brick's `touches` or to
NASAQ's and Git's records, whatever the mode (`ToolContext::with_write_scope`). Commands can still
write anywhere in the worktree, so checkpoint commits take only paths inside the touch set; the rest
is reported once as `refused` and goes with the worktree. (The first real run showed why: `cargo
build` wrote `Cargo.lock`.) The verifier's `touch_set` check reads the diff anyway and blocks the
brick if anything outside reached a commit; a retry after such a block restarts the brick branch
from the run branch.

**False fixes, deterministically.** On the diff: a test file deleted or moved out of the tests
(paths under `test/`, `tests/`, `__tests__/`, `spec/`, `*_test.*`, `test_*.py`, `*.test.*`,
`*.spec.*`, `*Test.java`…); and in every changed file, so inline tests such as Rust's `mod tests`
count too: fewer test definitions or assertions added than removed; a skip marker added
(`#[ignore]`, `@pytest.mark.skip`, `.skip(`, `xit(`, `t.Skip(`, `@Disabled`…); a trivially true
assertion added (`assert!(true)`, `assert True`, `expect(true)`, `assert_eq!(x, x)`).
Each fails the brick (rework with the findings) unless the brick's own deliverable, title or
acceptance says to remove, skip or disable tests, which makes them warnings. Rewriting an expected
value isn't caught by counting; the review is told to look for it (`false_fix.suspected` forces
`rework`).

**The different-model rule, in code.** Two bindings are the same model when their ids match after
the provider and any `vendor/` prefix are dropped, lower case, dots as dashes. The reviewer is the
assignment's verifier when it is another model and connected, else the first connected route model
that is different. After the review, the model that actually answered is checked again. With no
other model the review still runs, on the builder's model, the brick gets a `review` gate with
`source: same_model` and the reason, and a person decides. Only `user:*` decides B-gates.

**Ready.** The planner leaves bricks `draft`; a brick is ready when the Definition of Ready holds
(mimar.md §6.3), checked by code at the start: deliverable, acceptance, touch set, risk, estimate,
dependencies done, an assignment that isn't stale, G1–G3 approved, no drift.

## Consequences
- Run and evidence files appear uncommitted in the person's working tree until G4 exists (M10).
- Brick branches stay after merging, until delivery cleans them up.
- A command's writes outside the touch set are silently useful nowhere: if a brick truly needs a
  generated file (a lock file after adding a dependency), its touch set must say so.
- Counting can't catch a rewritten expectation; that rests on the review on another model.
- M9 adds waves and parallel bricks on the same storage (`mode: waves`, pause and resume).
