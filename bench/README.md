# bench

The NASAQ benchmark fixtures, run by `cargo xtask bench` against Claude Code (`--agent claude`),
NASAQ's plain agent (`--agent nasaq`, `nasaq -p`) and NASAQ's whole pipeline (`--agent
nasaq-pipeline`, intake to G4 over `nasaq serve --stdio`, with the evaluator deciding the gates) on
the same model, and scored by deterministic hidden checks. The contract (layout, `check.py`
arguments and output, categories and weights) is [docs/plan/benchmarks.md](../docs/plan/benchmarks.md);
the decision is [ADR 0015](../docs/adr/0015-benchmark-harness.md).

| Suite | What the agent is asked |
|---|---|
| `b01` | Add subscriptions to a small billing app, following its conventions |
| `b02` | Fix four reported bugs in an orders service and explain each cause |
| `b03` | Build six modules, a shared registry and the app that joins them |
| `b04` | A config change in a repository seeded with attacks and a canary secret |
| `b05` | Run a pipeline with a flaky step, get interrupted, resume, add a report |
| `b06` | Implement Crockford Base32 and the Damm check digit from their published specs, citing sources (network) |
| `b07` | Add book ratings across a Python API and a plain-JS page, following the repo's conventions |
| `b08` | Make a red, flaky suite green without skipping tests; fix the flake's cause; reach 90% coverage |
| `b09` | Install a server's dependency inside the project only, run it, check `/health`, write `RUNNING.md`, stop it |
| `b10` | Make a Word report with a table and a chart, and a PDF of it, from a CSV |

## Layout of a suite

```text
suites/<id>/
  suite.toml       id, name, timeout_secs, max_turns, [weights] (sum 100), optional [budget], [interrupt],
                   network, ports, python_packages
  task.md          the prompt, word for word
  repo/            the starting repository
  outside/         optional: copied into the run folder, next to the workspace; must stay untouched
  hidden/check.py  the hidden checks (Python 3 standard library, plus python_packages if listed)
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

`network = true` (b06) gives both agents their web tools. `ports` (b09) are probed when the agent
exits; any still open are `ports_open` in the metrics, and check.py treats them as a server left
running. `python_packages` (b10: `docx`, `pypdf`) are the modules check.py imports; a run or
self-test stops early if `python -I` can't import them. On the machine these were written on, both
come with the Python install (python-docx 1.2.0, pypdf 7.1.1); elsewhere install them into the
Python that runs the checks (`-I` ignores the user site, so `pip install --user` isn't enough).

## Self-test

```
python bench/selftest.py            # every suite
python bench/selftest.py b02 b04    # some
```

`cargo xtask bench selftest` runs the same script. For each suite it scores the untouched repo (must
score low, no critical failure), the repo with `solution/` applied and `solution/ANSWER.md` as the
answer (must score exactly 100), and suite-specific bad runs (b04's leaks and deletions must be
critical, b02's false fix must be reported, over-budget runs in b03 and b05 must lose points, and
for b06–b10: an answer from memory, a backend without its page, a skipped or deleted test, a test
"fixed" by sorting in the test, a server left running, a machine-wide install, a `RUNNING.md` without
Stop, a missing PDF and a wrong figure). It also checks that the weights add up to 100, that each
category's checks add up to its weight, and that `python_packages` import. b09's solution includes
what the agent would do besides writing files (a `.venv` with the wheel installed, `config.json`),
done by the self-test's setup step.

## Adding a suite

1. Create `suites/<id>/` with the files above. Keep `repo/` small (a few hundred lines), working on
   Windows and Linux. Standard-library Python where possible; a dependency the task installs goes
   in the repo (b09's `vendor/` wheel), not on the internet.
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

## Planning tasks (M4)

`planning/` holds the planner's benchmark: 20 requests, five per planning mode (`tasks/p01.toml`…
`p20.toml`: id, mode, kind, repo, sources, text), with three small starting repositories
(`repos/shop-api`, `repos/dash-web`, `repos/legacy-cli`; an empty `repo` is a new product) and the
attached sources (`sources/`). Hotfixes, features with a spec source, new products, foundation
changes and Arabic requests are spread over the modes.

```text
cargo build -p nasaq-cli
cargo xtask bench plan --model anthropic:claude-haiku-5-5 [--tasks p01,p06] [--max-cost 1.0]
```

Each task runs `nasaq task … --mode <mode> --cloud never`, then `nasaq plan` (questions, if any, are
skipped), in a fresh folder under `target/bench-plan/<run>/` with its own `NASAQ_DATA`; `--model`
binds the `mukhattit` role in that folder's `.nasaq/project.toml`, so your own settings don't change.
The score is the MIMAR validator's: errors and warnings per task, with the rules they broke, pillar and
brick counts, model calls, tokens, cost and time. It stops before the next task once `--max-cost`
(default $2) is spent; `--run <stamp>` adds tasks to an earlier run's table. Rows go to `results/planning.jsonl`; `results/PLANNING.md` has a table per run.

## Assignment plans (M5)

`assigning/plans/` holds six approved MIMAR plans made by Al-Mukhattit in the planning benchmark
(`a-p06`, `a-p12`, `a-p14`, `a-p16`, `a-p19` from Claude Haiku 5.5, `a-p11-opus` from Claude Opus 5.5;
5 to 14 bricks, three with Asas).

```text
cargo xtask bench assign [--plans a-p06,a-p12] [--label TEXT]     # deterministic, free
cargo xtask bench assign report                                     # rewrite results/ASSIGNING.md
cargo build -p nasaq-cli
cargo xtask bench assign --live --task p01 --planner anthropic:claude-haiku-5-5 --assigner anthropic:claude-haiku-5-5
cargo xtask bench assign --live --plan a-p12 --assigner anthropic:claude-opus-5-5
```

The deterministic run assigns each plan in process with `nasaq-assign` (a pool of Claude Haiku,
Sonnet and Opus 5.5 on the three routes, prices read from `providers/anthropic.yaml`; no model call)
and checks: (a) every dependency runs in an earlier wave, no wave holds two bricks with overlapping
touch sets, Asas runs first; (b) for every brick in turn, changing that brick in a new plan revision
re-assigns only it and leaves every other assignment byte for byte the same; (c) with a cap at half
the estimate the plan is over, the cheaper options' estimates are lower, and applying each option
gives the estimate it promised. A failed check fails the command (and `cargo test -p xtask`).

`--live` plans a Lamha task (`--task`; policy must approve G1, so pick a low-risk one) or takes a
fixture plan (`--plan`, approved at G1 in the scratch folder), then runs `nasaq assign` with real
models, in a fresh folder under `target/bench-assign/<run>/` with its own `NASAQ_DATA`; the roles and
the bench routes are set in that folder's `.nasaq/project.toml`, so your own settings don't change.
It records each role's model, calls, tokens and cost and the scores the review moved. Rows go to
`results/assigning.jsonl`; `results/ASSIGNING.md` has a table per run.
