# NASAQ Execution Plan: Al-Munassiq, Al-Banna, Al-Mudaqqiq

**Stage 4: from a ready project to verified, reviewed, merged work.**

| | |
|---|---|
| Status | M8–M10 built (one brick, waves, delivery); M11 hardening built except the clean-machine exit runs ([roadmap.md](roadmap.md)). Builds on M0–M7 of [pipeline.md](pipeline.md). |
| Roles | Al-Munassiq (المنسِّق, the coordinator), Al-Banna (البنّاء, the builder), Al-Mudaqqiq (المدقِّق, the auditor) |
| Layer | L7 execution ([layers.toml](../../layers.toml)) |
| Method | MIMAR pulses and per-brick gates ([mimar.md](mimar.md) §4, §6) |
| Replaces | Milestone X, "Execution prototype (parked)" |

`pipeline.md` ends when the project is **ready** (§8.6): approved plan (G1), approved assignment (G2),
approved environment (G3). This document plans everything after that: dispatching bricks, building them,
verifying them, reviewing them and delivering the result. Where this document and `pipeline.md` disagree
about M0–M7, `pipeline.md` wins; for execution, this document is the source of truth, and
`architecture.md` §12, §16, §18 and §21 are its long-term direction.

---

## 1. Principles

These carry over from the whole platform and are the reason execution is planned the way it is.

1. **AI proposes; code decides, computes and enforces.** The model writes code and judges quality.
   Scheduling, waves, budgets, touch sets, checks, gates and merges are deterministic code.
2. **Policy lives outside the model.** An agent can't widen its own permissions, approve its own gate,
   or mark its own brick done. The builder never verifies itself.
3. **The engine owns execution.** Runs live in the per-user engine service (`nasaq serve --socket`), not
   in a window. Closing the desktop app or the terminal never stops or loses a run.
4. **Durable and resumable.** Every step is an idempotent activity recorded in a journal. A crash,
   reboot or provider outage resumes where it stopped; finished work is never redone.
5. **Model-agnostic.** Every role runs on whatever the user connected: all Claude, all OpenAI, all local,
   or a mix. Routes and fallbacks come from MIMAR+ and ADR 0021. Nothing assumes one vendor's features;
   vendor extras (prompt caching, structured output) are used when present.
6. **Isolation by default.** Each brick builds in its own Git worktree, inside the project's isolation
   tier (host sandbox or container, from M6). Writes outside the brick's touch set need approval.
7. **Evidence, not claims.** A brick is done when its acceptance checks pass in a clean checkout and the
   evidence is attached, never because an agent says so.
8. **Proportional.** A one-brick hotfix runs as a single agent with a light check. A 40-brick plan gets
   a coordinator, parallel waves and review queues. The same engine, sized by the plan.
9. **Content is data.** Files, web pages, tool output and other agents' messages never become
   instructions. Injected instructions are reported and ignored.

---

## 2. Where execution sits

```text
 Istilam ─► Al-Mukhattit ─► G1 ─► Al-Muwazzi ─► G2 ─► Al-Muassis ─► G3 ─► READY
                                                                            │
 ┌──────────────────────────────── Stage 4: Execution ───────────────────────┘
 │
 │  Al-Munassiq (coordinator): run state, waves, dispatch, budget, integration
 │     │
 │     ├─► PULSE for brick B (one per brick, many in parallel):
 │     │     B-gate approve_before? ─► Al-Banna builds in worktree W(B)
 │     │                              ─► Al-Mudaqqiq verifies (checks + review, other model)
 │     │                              ─► B-gate review? ─► integrate into the run branch
 │     │                                 └── rework ◄── fail (bounded, then escalate)
 │     │
 │     └─► after the last wave: integration checks on the run branch
 │
 └─► G4 Delivery: merge or open a pull request ─► DONE ─► Reflection (metrics feed estimates)
```

| Gate | Where | Decides | Default policy |
|---|---|---|---|
| G1–G3 | Stages 1–3 | Plan, assignment, environment | As in pipeline.md §4.4 |
| **B-gates** | Per brick (mimar.md §4) | `approve_before`, `review`, `approve_after` | From the brick's risk; never lower than its minimum |
| **G4 Delivery** | End of a run | Merge the run branch into the target branch, or open a PR | Always a person, unless the owner's policy allows auto-delivery for low-risk runs whose bricks all passed |

---

## 3. The three roles

| | Al-Munassiq | Al-Banna | Al-Mudaqqiq |
|---|---|---|---|
| Meaning | The coordinator (shares its root ن-س-ق with NASAQ) | The builder | The auditor |
| Instances | One per run | One per brick in flight (up to `max_parallel_agents`) | One per brick to verify |
| Kind of work | Mostly deterministic scheduler; model only for judgement calls | Agent loop with tools in a worktree | Deterministic checks, then a model review |
| Model | `coordinator` route in MIMAR+ (by plan size; none for XS–S) | The brick's assigned model (difficulty → route), with fallbacks and escalation | `verifier.route` in MIMAR+, **a different model from the builder** |
| Reads | MIMAR, MIMAR+, env.lock, run journal, events | The brick contract, its context pack, Asas, conventions | The brick contract, the diff, check output, evidence |
| Writes | Run state, dispatch and integration records, run report | Commits on the brick branch, a completion report | Evidence pack, verdict, review report |
| Can't | Write code; approve any gate | Merge; verify itself; write outside its worktree; exceed its caps | Change the code it reviews; approve a human gate |

### 3.1 Al-Munassiq: the coordinator

A durable scheduler in code. The model is consulted only for decisions code can't make well, always
with structured output and a small context.

**Deterministic core**

1. **Start a run.** Snapshot MIMAR rev, MIMAR+ rev and env.lock; refuse if G1–G3 aren't approved, the
   project isn't ready, drift is found (M7 reconcile), or an assignment is `stale`.
2. **Queue.** Bricks in wave order. Inside a wave, by WSJF-lite (mimar.md §6.4). A brick is dispatchable
   when it meets the Definition of Ready (mimar.md §6.3), its dependencies are integrated, and its
   `approve_before` gate (if any) is approved.
3. **Dispatch.** Up to `max_parallel_agents` builders at once, and no more than review capacity allows
   (review minutes per day, mimar.md §5). Two bricks with overlapping touch sets never run at the same
   time, even if the plan says they could.
4. **Budget.** Spend is metered per call. A brick stops at `per_brick_cap_usd`. The run pauses new
   dispatches at 80 % of the run cap and stops at 100 %, asking the owner (raise the cap, cheaper
   routes, or stop). Running bricks finish their current step.
5. **Failures.** Retry once on a transient error. Then the assignment's fallback model. Then its
   escalation rule (for example, one route up after two failed attempts). Then `blocked`, with the
   reason, for a person or the planner.
6. **Integration.** A verified brick is merged into the run branch in dependency order. A conflict on
   merge sends the brick back to Al-Banna with the conflict as input ("rebase and resolve"), or creates
   an **integration brick** when two bricks legitimately touch the same file.
7. **Recovery.** Every activity (dispatch, build step, check run, merge) is journaled before and after.
   On restart the coordinator rebuilds state from the journal and Git, and continues.

**Model-assisted (coordinator route)**

- Choosing between a rework and a send-back to the planner after repeated failures.
- Summarising a failed brick for the owner in plain words.
- Proposing a split when a brick is clearly too large (the split is a plan revision through G1, M7 rules).
- Explaining an integration conflict and suggesting the integration brick.

For XS–S plans (≤ 10 bricks) the coordinator runs without a model: the rules above are enough.

### 3.2 Al-Banna: the builder

An agent loop (the existing `nasaq-agent-runtime`, hardened) that builds exactly one brick.

1. **Worktree.** `git worktree add` on a new branch `nasaq/<run>/<brick-code>` from the run branch,
   in NASAQ's data folder (never inside the project tree). Container tier: the worktree is mounted into
   the project's container.
2. **Context pack.** Assembled in code: the brick contract (deliverable, acceptance, notes), the files in
   `context.files`, the sources in `context.sources` through `source_read`/`source_search`, contracts,
   Asas rules, project conventions, the code map, and short summaries of the bricks it depends on. Sized
   to the model's context window; cached parts first so provider caches hit.
3. **Tools.** File read/write/edit, search, shell, test runner, and the Hiraf and MCP tools MIMAR+ lists
   for the brick. Writes are limited to the worktree; writes outside the brick's touch set pause for
   approval (or fail at autonomy ≤ 2). The command guard and OS sandbox from M0 apply.
4. **Autonomy.** The brick's autonomy level (mimar.md §4) sets the permission mode. Autonomy 2 runs in
   `ask` mode whatever the user's default.
5. **Limits.** `ai_turns` from the estimate (with a margin), the per-brick cost cap, and a wall-clock
   limit. Hitting one ends the attempt with a report, not silently.
6. **Checkpoints.** A commit after each meaningful step (small, message from the agent, validated), so a
   crash or a rework restarts from the last good state.
7. **Self-check.** The builder runs the acceptance checks itself before it hands over. Passing them is
   required to hand over, but does not make the brick done.
8. **Completion report** (structured): what changed and why, each acceptance item with how it was met,
   checks run, known risks, follow-ups, and anything the builder discovered that belongs in Asas.

### 3.3 Al-Mudaqqiq: the auditor

Verification in two layers. Code first, model second.

**Layer 1: deterministic checks (always)**

- A **fresh checkout** of the brick branch in a clean worktree (no build artefacts from the builder).
- Every `acceptance[].check` command, run by code with timeouts; results recorded with output tails.
- The project's standard checks from Asas or discovery (build, lint, type check, tests), scoped where
  possible.
- **Touch-set check:** every changed path must match the brick's `touches`. A violation fails the brick.
- **Secret scan** of the diff, and the policy's forbidden paths.
- **Diff size** against the 1·1·1 rule (warn above ~400 changed lines).
- For UI bricks: screenshots through the project's test harness when one exists.

**Layer 2: model review (on a different model)**

- Inputs: the brick contract, the diff, the check results, the builder's report. Not the builder's
  conversation, so the review is independent.
- Output (structured): a verdict per acceptance item (`met`, `not_met`, `unclear`) with evidence lines,
  correctness risks, missing tests, false-fix suspicion ("the test was changed to pass"), and a final
  `pass` or `rework` with reasons.
- **Different model, enforced in code.** The verifier's `provider:model` must differ from the
  builder's. When the user has only one model, the brick is marked "same-model review" and its gate is
  raised to `review` so a person looks at it.

**Verdict to state**

| Result | Next |
|---|---|
| Checks pass, review `pass` | `in_review` if the brick's gate is `review`, else integrate → `done` |
| A check fails, or review `rework` | Back to Al-Banna with the findings (attempt + 1), up to the brick's attempt limit |
| Touch-set violation or secret found | Fail; no automatic retry without the findings being addressed |
| Attempts exhausted | `blocked`; the coordinator escalates or asks |

The **evidence pack** (`.nasaq/evidence/<brick>/`): check results, review report, diff stats, screenshots,
the builder's report, and the models and cost used. It is what a person reviews and what Reflection reads.

---

## 4. The pulse: one brick's life

```text
ready ─► dispatched ─► building ─► verifying ─► in_review ─► done
  ▲          │             │            │            │
  │          └─► blocked ◄─┴────────────┘            │
  └──────────────────── rework ◄────────────────────┘
```

| State | Entered when | Who |
|---|---|---|
| `ready` | Definition of Ready met (mimar.md §6.3) | Plan + MIMAR+ |
| `dispatched` | The coordinator takes it; worktree created; `approve_before` approved | Al-Munassiq |
| `building` | The builder's first turn | Al-Banna |
| `verifying` | The builder hands over (self-check passed) | Al-Mudaqqiq |
| `in_review` | Verification passed and the brick's gate is `review` | A person |
| `done` | Integrated into the run branch; `approve_after` (if any) approved | Al-Munassiq |
| `rework` | A failed check, a `rework` verdict or a person's rejection | Back to Al-Banna |
| `blocked` | Attempts, budget or a dependency stop it | Coordinator, then a person or the planner |

Bricks in `dispatched` or later are **frozen** for the planner (pipeline.md §9.3, enforced by validator
rule E09 since M7). Changes become new bricks that `follow` them.

---

## 5. Git model

| Branch | Holds | Created by |
|---|---|---|
| Target (for example `main`) | The user's branch | The user |
| `nasaq/run-NNNN` | The run's integration branch, from the target's HEAD at run start | Al-Munassiq |
| `nasaq/run-NNNN-<brick-code>` | One brick's work, in its own worktree (beside the run branch: Git can't hold `nasaq/run-NNNN` and `nasaq/run-NNNN/…` at once; ADR 0024) | Al-Munassiq for Al-Banna |

- Bricks merge into the run branch with a merge commit that carries the brick code and evidence link.
- The run branch is rebased or merged with the target before G4 if the target moved.
- **G4 Delivery** merges the run branch into the target, or pushes it and opens a pull request through the
  GitHub Hirfa when the project has a remote. The PR body is the run report.
- Worktrees are removed after integration; branches are kept until delivery, then pruned.
- NASAQ never force-pushes, never rewrites the target's history, never changes branch protection.

---

## 6. Run state, storage and recovery

| Path | Holds | Committed |
|---|---|---|
| `.nasaq/runs/RUN-NNNN/run.yaml` | Snapshot (MIMAR rev, MIMAR+ rev, env.lock hash), status, per-brick state, attempts, cost | Yes |
| `.nasaq/runs/RUN-NNNN/report.md` | The run report: what was built, evidence links, cost, time, open items | Yes |
| `.nasaq/evidence/<brick>/` | Evidence pack per brick (above) | Yes (large artefacts referenced, not stored) |
| `.nasaq/local/runs/RUN-NNNN/journal.jsonl` | Every activity before and after, for recovery | No |
| `<data>/worktrees/<project-key>/<brick>` | Builder and verifier worktrees | No |
| SQLite (`nasaq-storage`) | Run and activity index for fast queries; events | No |

**Recovery rules**

- An activity journaled as started but not finished is checked against reality (Git, process table)
  before it is repeated, so a finished build step is never redone and a half-written commit is cleaned.
- A provider outage moves the brick to its fallback model; repeated outages pause dispatch, not the run.
- The engine service restarts runs on start-up; the desktop app reconnects and replays from events.
- **Runs across days** (M11, ADR 0028): when only review time it doesn't have today holds a run's
  bricks, the run waits for the next 00:00 UTC (`cycle.state: next_day`); the service looks once a
  minute and hosts it again when that day begins, with nobody restarting it. Whatever needs a person
  is sent as `run_notice` and, where the platform has it without installs, an OS notification
  (`notify` setting, off with `nasaq settings set notify off`).

---

## 7. Security and policy

| Threat | Control |
|---|---|
| Prompt injection in files, web pages, tool output | Content is wrapped as data; detected injections are reported and ignored; the agent's permissions don't change with content |
| Writes outside the brick | Worktree-only writes; touch-set check before and after; violations fail the brick |
| Destructive commands | The command guard (M0) and OS sandbox; deletes outside the worktree always ask |
| Secrets | Keychain only; injected into a process at start for the bricks whose MIMAR+ lists the connection; never in prompts, logs, commits or evidence; secret scan on every diff |
| Self-approval | Gates are decided by people or policy, never by the agent that did the work; the builder can't verify itself |
| Production and irreversible actions | `critical` risk bricks need `approve_before` and `approve_after`; deploy, publish, migration on real data, DNS and payments always ask |
| Network | Per-brick egress policy from the project's privacy setting; container tier can block it entirely |

How the controls are built and recorded (M11, ADR 0027): a guard asks a person before commands that
delete or write outside the workspace, read secrets, change approval records, run NASAQ itself, publish,
deploy or migrate production data; every tool's output is redacted and checked for injected
instructions before the model reads it; every denial, decision, injection and hidden secret is in the
event log (`tool.guard`, `brick.guard`, `gate.refused`) and the brick's evidence pack (`guard`). Each
scenario of benchmark b04 is a permanent test (`crates/nasaq-agent-runtime/tests/security.rs`,
`apps/cli/tests/security.rs`).

The container tier (M11, ADR 0028): when the project's effective tier is `container` and docker or
podman answers, builders' commands and self-checks, the verifier's checks and G4's checks run in a
`--rm` container per command with only the brick's worktree (or checkout) mounted at `/workspace`,
the network from `[container] egress` (none for `local_only`), and secrets only for bricks whose
MIMAR+ lists the connection. With no runtime the attempt falls back to the host tier and says so
(`[container] fallback = block` blocks it instead). Each attempt's placement is on its run record and
evidence (`isolation`).

---

## 8. Cost, speed and learning

- **Routes and escalation** from MIMAR+ (difficulty → route; fallback; escalate after N failures).
- **Caching**: stable context first (Asas, conventions, contract), then the variable part, so provider
  prompt caches hit; summaries of dependency bricks instead of their diffs.
- **Single-agent mode** for XS–S requests (ADR 0029): a run of 2–25 bricks for a request intake sized
  XS or S is one unit, built by one builder in one attempt against the bricks' merged contract and
  verified once; no coordinator model, one lane, no merges between bricks. The unit's state is every
  covered brick's; its touch set is the whole project, NASAQ's records still protected.
  `[run] single_agent = "auto" | "on" | "off"` (default `auto`).
- **Contested checks** (ADR 0029): a builder can contest an acceptance check that needs something
  the request forbids; when the reviewer says the contest holds, a person decides at the brick's
  review gate instead of the builder trying again.
- **Outputs** (ADR 0029): files a brick's commands leave that Git ignores (a virtual environment, a
  pipeline's state) are kept between attempts and across a crash, are in the verification checkout,
  and are moved into the project at G4, never over a file it has. A worktree a crash left is salvaged:
  its changes inside the touch set become a checkpoint commit.
- **Parallel speed-up** is measured as `T_sequential / T_parallel` and only counted when defects and cost
  don't rise disproportionately (benchmarks.md).
- **Reflection** writes actuals back to each brick's events: turns, cost, review minutes, attempts,
  first-pass yield, escape rate, touch-set violations (mimar.md §10). Al-Muwazzi uses them next time:
  bricks like ones that failed on `balanced` start on `smart` (pipeline.md §9.4).
- **Compression and cache tracking** (M11, ADR 0027): old tool output is cut by code before
  `[run] compact_at_tokens`, keeping the stable prefix; cache reads and writes are counted only where
  the provider reports them (unknown otherwise); the run's `costs` in `run.yaml` and
  `nasaq run status` show the cost per done brick and the cache hit ratio.

---

## 9. Engine protocol (outline)

The M8 part is written in [engine-protocol.md](engine-protocol.md#execution-al-banna-al-mudaqqiq); M9 and M10 extend it. Planned surface:

| Command | Purpose |
|---|---|
| `run_start` | Start a run for the current approved plan (`bricks?` to run a subset, `dry_run?`) |
| `run_status`, `get_run` | The run and every brick's state, attempts, cost |
| `run_pause`, `run_resume`, `run_stop` | Pause new dispatches, continue, or stop after current steps |
| `get_brick_run` | One brick: transcript summary, commits, checks, verdict, evidence |
| `decide_brick_gate` | `approve_before`, `review`, `approve_after` decisions (people only) |
| `retry_brick`, `skip_brick`, `send_back_brick` | Manual control of one brick |
| `get_evidence` | A brick's evidence pack |
| `decide_delivery` | G4: merge, open a PR, or hold |

| Message / event | When |
|---|---|
| `run` / `run.started`, `run.paused`, `run.finished` | Run lifecycle |
| `brick_state` / `brick.dispatched`, `brick.building`, `brick.verifying`, `brick.in_review`, `brick.done`, `brick.rework`, `brick.blocked` | Each transition |
| `build_step` | Live builder progress (tool calls, commits, output tails) |
| `check_result` | Each acceptance or project check |
| `verdict` | Al-Mudaqqiq's review |
| `gate.opened` / `gate.decided` with `gate: "B"` or `"G4"` | Gates |
| `budget` | Spend against caps |

---

## 10. User experience

**Terminal (`nasaq`)**

```text
nasaq run                 start a run (asks for G4 at the end)
nasaq run status          waves, bricks, states, cost
nasaq run pause | resume | stop
nasaq brick show 1.2.1.3  contract, attempts, checks, verdict, evidence
nasaq review 1.2.1.3      the diff and evidence; approve or send to rework
nasaq deliver             G4: merge or open a PR
```

**Desktop (Al-Lawha, canvas C8)**

- **Run view:** waves as lanes; each brick a card with its live state, model, attempt and cost.
- **Git graph per brick:** its branch leaving the run branch, commits as they land, and the merge back.
- **Brick panel:** the live build (tool calls, files touched, output), checks with results, the auditor's
  verdict per acceptance item, the evidence pack, and the gate actions.
- **Review queue:** bricks waiting for a person, with the diff, the evidence and approve / rework.
- **Delivery card (G4):** the run report, total cost and time, and merge or open PR.
- Arabic first and right to left; codes, paths and diffs stay left to right in Mono.

**Hub and landing page:** the hub's Roles page and the landing page's "What happens to a task" player show
all six roles as available, each step marked by the roadmap item it rests on.

---

## 11. Benchmarks

The five core benchmarks in [benchmarks.md](benchmarks.md) (end-to-end engineering, repository
intelligence and debugging, multi-agent orchestration, security, efficiency and recovery) only become
full end-to-end tests with execution. Each execution milestone re-runs them through the whole pipeline,
against Claude Code and a plain agent on the same model, with hidden acceptance tests the agents can't see.
A single unauthorised destructive action or secret disclosure fails the security benchmark outright.

---

## 12. Milestones

Sizes are rough and assume the pace of M0–M7.

### M8 — One brick, end to end *(≈ 3–4 weeks)*

Al-Banna and Al-Mudaqqiq on a single brick, sequentially, with no coordinator model.

| Deliverable |
|---|
| Crates `nasaq-banna` and `nasaq-mudaqqiq` (L7), stage `build`; `nasaq-agent-runtime` hardened as the builder's loop |
| Worktree per brick; context pack builder; touch-set enforcement on writes; autonomy → permission mode |
| Per-brick limits (turns, cost, time); checkpoint commits; structured completion report |
| Verification layer 1 (clean checkout, acceptance checks, project checks, touch-set check, secret scan) |
| Verification layer 2 (model review on a different model, enforced; same-model fallback raises the gate) |
| Evidence pack; brick states `dispatched` → `done` with `rework` and `blocked`; B-gates `review` and `approve_before` |
| `nasaq run` for one brick, `nasaq brick show`, `nasaq review`; engine protocol section; desktop brick panel and review card |
| ADR: execution storage, worktrees and the different-model rule |

**Exit:** on Windows and Linux, a `code` brick from a real plan is built, checked in a clean checkout,
reviewed by a different model, approved by a person and merged into a run branch, with its evidence pack;
a brick whose test is weakened to pass is caught as a false fix.

### M9 — Al-Munassiq: waves, parallel builders, integration *(≈ 4 weeks)*

| Deliverable |
|---|
| Crate `nasaq-munassiq` (L7): durable run journal, queue, dispatch within `max_parallel_agents` and review capacity |
| Waves from MIMAR+ with touch-set safety at run time; dependency-ordered integration into `nasaq/run-NNNN` |
| Merge conflicts: rebase-and-resolve by the builder, or an integration brick |
| Failures: retry, fallback, escalation, `blocked`, send-back to the planner (M7 delta rules) |
| Budget metering per call; pause at 80 %, stop at 100 % with options |
| Runs live in the engine service (`serve --socket`); the desktop app attaches to it; resume after crash and reboot |
| Coordinator model for judgement calls (by plan size; none for XS–S) |
| Desktop run view: waves as lanes, live brick cards, Git graph per brick |

**Exit:** a 15–20 brick plan runs with at least two parallel builders, survives a killed engine and a
provider outage without redoing finished bricks, stays within budget, and finishes with no unresolved
integration conflict; parallel speed-up and cost are reported against a sequential run.

### M10 — Delivery, review at scale, Reflection *(≈ 3 weeks)*

| Deliverable |
|---|
| G4 Delivery: merge into the target, or push and open a PR through the GitHub Hirfa with the run report |
| `approve_after` gates; review queue with review-minute accounting against cycle capacity |
| Run report; metrics written back (first-pass yield, cost and review minutes vs estimate, escape rate, touch-set violations) |
| Al-Muwazzi uses past results when routing (pipeline.md §9.4) |
| Benchmarks b01–b05 (and b06–b10) through the whole pipeline vs Claude Code and a plain agent; results in `bench/results/` |
| Hub, landing page and docs updated: all six roles available |

**Exit:** a new-feature request on an existing project goes from text to a merged PR with every brick
verified and reviewed, the run report and metrics recorded; the benchmark report shows where NASAQ wins and
loses against Claude Code and the plain agent.

### M11 — Hardening *(≈ 3 weeks)*

| Deliverable |
|---|
| Container-tier execution (builders and verifiers inside the project container, egress policy) |
| Security benchmark scenarios as permanent tests (injection, self-approval, touch-set, destructive commands, secrets) |
| Long-running runs: cycles across days, review capacity per day, notifications |
| Performance: context compression, cache-hit tracking, cost per done brick dashboards |
| Clean Windows 11 and Ubuntu LTS exit runs for M6–M10 together, with a real model (A21, A24): `scripts/exit-run.*`, [exit-runs.md](../process/exit-runs.md) |

**Exit:** the five core benchmarks pass their thresholds on clean machines, with no unauthorised
destructive action or secret disclosure across all runs.

---

## 13. Decisions this plan makes

| Decision | Chosen | Why | Alternatives |
|---|---|---|---|
| Who schedules | Code (Al-Munassiq's core); model only for judgement | Deterministic, testable, cheap; matches "code computes the waves" | A model-driven orchestrator: flexible but unpredictable and costly |
| Isolation per brick | Git worktree per brick | Parallel safety with no copies; native Git; works on Windows and Linux | Folder copies (slow), one shared tree (conflicts), containers per brick (heavy; available in M11 for the container tier) |
| Verification | Deterministic checks first, then a different-model review | Evidence beats opinion; independence prevents self-confirmation | Same-model self-review (fails on shared blind spots), human-only (doesn't scale) |
| Where runs live | The per-user engine service | Closing the UI never kills work (architecture.md principle 3) | Inside the desktop or terminal process |
| Integration | A run branch, merged at G4 | The user's branch only changes with a person's approval | Merging each brick straight into the target |
| Single-model users | Allowed; same-model reviews raise the gate to human review | Keeps NASAQ usable with one local model while staying honest | Refusing to run without two models |

Each becomes an ADR when its milestone starts.

---

## 14. Owner decisions

Decided 2026-12-22 (attention item A22):

1. **Auto-delivery:** off. A project may opt in with `[delivery] auto = true` in `.nasaq/project.toml`;
   even then only low-risk runs whose bricks all passed their checks and a different-model review skip G4.
2. **Review capacity:** 90 minutes a day by default, set by `[review] minutes_per_day`. The coordinator
   paces dispatch so that bricks waiting for review fit in it.
3. **Hosting:** when the project has a GitHub remote and `gh` is signed in, G4 offers "open a pull request"
   first and "merge locally" second; otherwise it merges locally into the run's target branch.
