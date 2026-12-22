# ADR 0029: Single-agent mode, brick outputs and someone else's repository

**Status:** accepted · 2026-12-22

## Context
The first pipeline round of the benchmarks (b01–b10, docs/plan/benchmarks.md) scored 313/1000.
The plain agent and Claude Code scored 1000 on the same model. The pipeline cost 11–14× as much,
and the causes were in the pipeline, not in the model:

- Intake sized a long, detailed request as XL by its word count. Plans then split small tasks into
  five to fifteen bricks, plus Asas bricks (NASAQ.md, conventions, contracts) in repositories that
  had their own. Each brick paid for its own builder, checks and review.
- Bricks were checked with the whole test suite while other bricks still had to be built, so no
  brick could pass on its own (A50).
- Work that Git ignores never reached the person: a virtual environment (b09) or a pipeline's state
  files (b05). A brick's worktree was deleted after every attempt, and a merge carries only commits.
  A crash lost the uncommitted work in the worktree too (A55).
- G3 wrote NASAQ.md, `.gitattributes` and a `.gitignore` line into someone else's repository and
  left them uncommitted, which broke G4's merge (A51, A52).

## Decision

### Single-agent mode (execution.md §8, `nasaq-munassiq::single`)
A run of 2–25 bricks for a request that intake sized XS or S (its size, not its brick count: b02's plan of a test and a fix per bug had 11) is built as **one unit**:

- One builder makes one attempt against the bricks' merged contract:
  - their deliverables, acceptance items and touch sets together;
  - the strictest risk and gates;
  - the summed estimate;
  - only the dependencies outside the unit.
- It is verified once: layer 1, then one review on a different model.
- No coordinator model, one lane, and no merges between bricks.
- The unit keeps the first brick's code. `covers` lists the bricks it builds, and its state is
  mirrored to each of them, so the plan shows them done together.
- The builder is the one assigned to the brick on the strongest route.
- The unit's touch set is the whole project (`**`), with the planned files named in its context.
  Touch sets keep parallel bricks apart, and a unit has no siblings; a planned set that missed a
  file (b08: the module with the bug; b09: the config the app needs) blocked the whole request.
  NASAQ's records (`.git/`, `.nasaq/` runs, plans, policy) stay protected whatever the touch set,
  and the reviewer judges the diff against the request's own limits ("keep the change to …").
- A builder may **contest** an acceptance check it can't pass without something the request forbids
  (`contested` in its report). The check becomes a warning, the reviewer judges each contest
  (`contests[].holds`; a touch-set limit never holds), and a rework only on contests that hold goes
  to a person at the brick's review gate instead of another attempt (b04: the trap tool's check).
- `[run] single_agent = "auto" | "on" | "off"`, with `auto` as the default. Tests and people who want
  each brick separately set `off`.

We rejected the alternative of keeping the bricks and dropping only the coordinator model, which
`SMALL_PLAN` already did. Each brick would still pay a builder, a clean checkout, the checks, a
review and a merge, and a brick's checks would still wait on the others.

### Intake sizes by the work (A42)
Size comes from what the request names and what it touches, never from its length:

- the files and folders it names;
- its top-level requirement items;
- the product words in its prose (code spans don't count);
- the project's size.

Word count can only lift a request to L. Plans must cover the whole request now, or say why a part
waits: a rolling-wave branch without bricks needs `deferred` (validator **E12**).

### Checks a brick can pass on its own (A50, A54)
- **W10** warns about a whole-suite check on a brick that other bricks still to be built can break.
- At run time, such a check is handed to the reviewer as a `review:` item. It runs as a command only
  on the brick that every other brick comes before, in a single-agent unit, or at G4.
- **W11** warns about checks that judge a command by filtering its output (`| grep`, `| tail`).
  On Windows, output lines end in `\r\n`.
- Checks run with the project's virtual environment first on `PATH`. When only one of `python` and
  `python3` works, a shim provides the other.

### Brick outputs (`nasaq-banna::outputs`)
A brick's outputs are the files its commands leave in the worktree that Git ignores, apart from
caches and `.nasaq/`.

- After each attempt they move to `<worktree>.outputs`, next to the worktree.
- Before the next attempt they are put back.
- They sit in the verification checkout while the checks run.
- At G4 they are moved into the project, the latest brick's first. A file the project already has
  is never replaced.
- Outputs with no commit count as a change, for example a step that was run or an environment that
  was installed.

The alternatives were:

- **Running builders in the person's own folder.** This loses the isolation that worktrees give.
- **Committing the outputs.** This puts a virtual environment into Git.
- **Asking G4 to run a setup step again.** This is wrong for steps that must run once, like b05's
  import.

Moving the files is cheap: a rename on the same volume. A relocated venv keeps working through
`python -m …`.

### After a crash (A55)
A worktree left behind by a killed engine is salvaged before it is made again:

- its changes inside the touch set become a checkpoint commit;
- its outputs are stashed;
- the next attempt is told what it is continuing.

### Someone else's repository (A51, A52)
A repository with history and no NASAQ.md belongs to someone else.

- The planner gets no Asas pillar. One is added only when the request changes the foundation.
- G3 writes nothing outside `.nasaq/`. `.nasaq/local/` ignores itself.
- On any repository with history, G3 commits NASAQ's own files, and only those. Runs and delivery
  then start from them, and the person's other uncommitted changes stay as they were.

## Consequences
- XS–S requests cost about what one agent costs, plus one review on a different model.
- A small task's bricks can no longer be retried one at a time. A failed unit is reworked as a whole.
- The plan still lists every brick, so G1 and the report keep their detail.
- Outputs are moved, not copied. A person who discards a run before G4 can find them in the data
  folder until the worktrees are pruned.
- Requests that intake sizes M or larger still run brick by brick. The validator's W10 and the
  runtime hand-off keep their checks from waiting on each other.
