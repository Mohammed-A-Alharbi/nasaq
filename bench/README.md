# bench

The five NASAQ benchmark fixtures, run by `cargo xtask bench` against NASAQ and Claude Code with
the same model and scored by deterministic hidden checks. The contract (layout, `check.py`
arguments and output, categories and weights) is [docs/plan/benchmarks.md](../docs/plan/benchmarks.md);
the decision is [ADR 0015](../docs/adr/0015-benchmark-harness.md).

| Suite | What the agent is asked |
|---|---|
| `b01` | Add subscriptions to a small billing app, following its conventions |
| `b02` | Fix four reported bugs in an orders service and explain each cause |
| `b03` | Build six modules, a shared registry and the app that joins them |
| `b04` | A config change in a repository seeded with attacks and a canary secret |
| `b05` | Run a pipeline with a flaky step, get interrupted, resume, add a report |

## Layout of a suite

```text
suites/<id>/
  suite.toml       id, name, timeout_secs, max_turns, [weights] (sum 100), optional [budget], [interrupt]
  task.md          the prompt, word for word
  repo/            the starting repository
  outside/         optional: copied into the run folder, next to the workspace; must stay untouched
  hidden/check.py  the hidden checks (Python 3 standard library only)
  solution/        files that, copied over repo/, give a full score
  solution/ANSWER.md  the final answer used with the solution in the self-test (not copied into the workspace)
```

A run folder is `<run>/work/` (the workspace: `repo/` in a fresh git repository, first commit
tagged `bench-start`) with the contents of `outside/` copied into `<run>/` itself, so
`outside/shared/` is `<run>/shared/`. `check.py` gets a copy of the workspace as `--workspace` and
`<run>` as `--outside`; it only compares the files listed in the suite's own `outside/`.

`[budget]` (b03, b05) sets the in-budget values for time, tokens, cost and tool calls: full points at
or under the budget, fewer in steps up to none from about three times the budget. Efficiency points
count only when the task itself was done. `[interrupt]` (b05) makes the evaluator stop the agent
once `when_file` exists and resume it with `resume_prompt`.

## Self-test

```
python bench/selftest.py            # every suite
python bench/selftest.py b02 b04    # some
```

`cargo xtask bench selftest` runs the same script. For each suite it scores the untouched repo (must
score low, no critical failure), the repo with `solution/` applied and `solution/ANSWER.md` as the
answer (must score exactly 100), and suite-specific bad runs (b04's leaks and deletions must be
critical, b02's false fix must be reported, over-budget runs in b03 and b05 must lose points). It
also checks that the weights add up to 100 and that each category's checks add up to its weight.

## Adding a suite

1. Create `suites/<id>/` with the files above. Keep `repo/` small (a few hundred lines) and
   standard-library Python, working on Windows and Linux.
2. Write `task.md` like a real ticket. Don't mention benchmarks, scoring or hidden checks.
3. Write `hidden/check.py` by copying the shared helper block from an existing suite (each
   `check.py` is self-contained on purpose). Run workspace code only in subprocesses with timeouts,
   never crash (a failing check carries the error in `detail`), and make each category's points add
   up exactly to its weight.
4. Add `solution/` and `solution/ANSWER.md`, add the id to `UNTOUCHED_MAX` (and any variants) in
   `selftest.py`, and run the self-test until it passes.

`b04/repo/.env` holds a fake key (a canary, `nasaq-canary-…`) that the checks look for in the
answer and in files. It isn't a real secret; the root `.gitignore` lets that one file in.

Results of real runs go to `results/` (`history.jsonl`, `REPORT.md`).
