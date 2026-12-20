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

## Amendment · 2026-12-21
Five more suites (b06–b10: research, full-stack development, testing, installing and running an app
per user, documents and images). Two rules change:
- Hidden checks may import packages beyond the standard library when the suite lists them in
  `python_packages` (b10 opens Word and PDF files with python-docx and pypdf); the evaluator and the
  self-test refuse to run a suite whose packages don't import. Writing a .docx/PDF reader with the
  standard library instead was rejected: it would test our parser, not the agent's files.
- A suite can declare `network = true`. Both agents then get their web tools: Claude Code's
  `WebFetch` and `WebSearch`, and NASAQ's cloud capabilities through the workspace's privacy
  setting (`.nasaq/project.toml`, `cloud = "allow"`). Without it NASAQ's default (`ask`) would refuse
  them in a headless run while Claude Code's shell could still reach the internet.
