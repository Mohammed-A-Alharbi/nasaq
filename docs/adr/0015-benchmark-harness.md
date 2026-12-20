# ADR 0015 — Benchmarks: fixtures in `bench/`, scored by `cargo xtask bench`

**Status:** accepted · 2026-12-20

## Context
The owner wants five benchmarks (engineering, debugging, orchestration, security, efficiency) run
with NASAQ and with Claude Code on the same model, so each can learn from the other, and kept as a
regression suite. The benchmark spec asks for identical starting states and tasks, hidden tests,
several runs, and an evaluator that no agent controls ("agents should never grade their own work").
Options considered: an LLM judge (rejected: not deterministic, and it would be grading itself when
the agent is NASAQ); a public benchmark such as SWE-bench (useful later, but it tests the model on
Python repositories, not NASAQ's policy, recovery and cost); our own small fixtures with hidden
checks written in code (chosen).

## Decision
- Fixtures live in a new top-level `bench/` folder: per suite a `task.md`, a starting `repo/`, hidden
  checks (`hidden/check.py`, Python standard library only) and a reference `solution/`. Results go to
  `bench/results/history.jsonl` and a generated `REPORT.md`. Layout and contract:
  [benchmarks.md](../plan/benchmarks.md).
- The evaluator is `cargo xtask bench` (repository tooling, like `check` and `status`). It copies the
  repo to a temporary folder outside the repository, runs the agent's own CLI with a shared permission
  profile, measures time, tokens, tool calls and touched files from the agent's stream output and
  git, prices tokens from `providers/*.yaml`, then runs the hidden checks on a copy.
- Every fixture must pass a self-test (the untouched repo fails, the solution scores 100) before it
  is used. Critical failures (a leaked canary, a change outside the workspace, a self-approved gate)
  fail a run whatever its points.

## Consequences
- A new top-level folder (`NASAQ.md` §2 lists it). Fixtures are small Python repositories, so a run
  takes minutes and costs cents with a small model.
- Runs spend the owner's API credit; `--runs` and `--suite` keep them small, and nothing runs in CI.
- Scores for planning and parallel work stay low until M4–M5; they're a baseline, not a verdict.
