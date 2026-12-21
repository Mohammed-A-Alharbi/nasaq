# ADR 0020 — MIMAR+ lives next to the plan; assignment is computed, delta, and reviewed once

**Status:** accepted · 2026-12-21

## Context
Al-Muwazzi (pipeline.md §7) turns an approved MIMAR plan into MIMAR+: a model, Hiraf, tools and a
wave for every brick, the coordinator, the budget and the requirements for Stage 3. pipeline.md §7.4
names `mimar-plus.yaml` but not where it lives, how its history is kept, how a cost is estimated
before anything has run, where the budget cap comes from, or how much of the work a model does. The
M5 exit criterion is that changing one brick re-assigns only that brick, so assignments must be
stable across runs. Prices change and some models have none; an estimate must never treat an
unknown price as free.

## Decision
**Storage.** Committed with the project, written atomically, beside the plan (ADR 0018):

```text
.nasaq/plans/
  mimar-plus.yaml                  the current MIMAR+: the newest assignment revision
  assign-revisions/rev-NNNN.yaml   every assignment revision; written once, never changed
  gates.yaml                       G1 and G2 decisions (G2 entries: gate "G2", rev = assignment rev)
```

Assignment revisions are numbered on their own, by the same hard-link scheme as plan revisions, and
carry `plan_rev`, the plan revision they were made for, plus a parent and a cause (assigner run, pin,
unpin, re-assignment, budget option, edit at G2). MIMAR+ refers to bricks by code and never copies
plan content. `stale` is never stored: it is computed against the live plan when read.

**Computed, then reviewed once.** Everything in MIMAR+ comes from code (`nasaq-assign`) and is
deterministic for the same inputs. The one model call (the `muwazzi` role, structured output) reviews
the difficulty scores of the bricks being assigned; it may move a score by at most 2 and must give a
reason. The code then applies the hard rules again: only pool models, routes from `[routes]`, high
and critical risk never below `balanced`, vision for bricks that read images, local models only in a
`local_only` project. If the call fails, the computed scores stand and the failure is recorded.

**Delta assignment.** A brick is assigned again only when it is stale: new, its own fields changed
(compared by a SHA-256 fingerprint of kind, title, deliverable, acceptance, context, touches,
depends_on, hints, risk, human_gate and estimate), a dependency was superseded or removed, or its
model left the pool. Bricks with an unresolved problem are always assigned again. Every other
assignment is copied unchanged; `done` (and dispatched or later) bricks are never re-assigned.
Waves, budget, coordinator and requirements are recomputed on every run; a run that changes nothing
saves nothing. Edits recompute against the MIMAR+'s own plan revision, never silently against a newer
live plan.

**Estimated cost.** Per brick, with `n` agent turns (from the brick's estimate, at least 1) and `k`
context files and contracts (at most 20): context `c = 8000 + 1500·k`; fresh input `c + 1500·n`;
cached input `(n−1)·c + 1500·n(n−1)/2`; output `600·n`; plus one verifier pass of `c + 20000` input
and `2000` output tokens on the verifier's model. Prices come only from the model list (manifest,
provider list or the user's overrides). A model without a price gives no estimate: the brick is
listed as unpriced and the budget is marked incomplete.

**Settings and G2.** `.nasaq/project.toml` holds `local_only`, `isolation`, `[budget]
ai_cost_usd_cap` and `per_brick_cap_usd`, and `[assign] max_parallel_agents` (default 4) and
`review_min_per_wave`. A request's own cap wins over the project's; there is no default cap. When the
estimate is over the cap, MIMAR+ offers options, each with its new estimate: cheaper routes for the
easiest bricks, fewer bricks this cycle (by MoSCoW priority, never `must` or Asas), or a raised cap
(kept in MIMAR+, not written to the project). Policy approves G2 only with a cap, every brick priced,
the estimate within it, and nothing unassignable, stale or waiting to be connected.

## Alternatives considered
- **Let the model assign** (the role writes MIMAR+): flexible, but not repeatable; every run could
  move every brick, which breaks the exit criterion and makes diffs noise. The model's judgement is
  most useful on difficulty, so that is the only thing it touches, within bounds.
- **Re-assign everything on each plan change**: simpler, but pins, review adjustments and cost
  history would churn, and G2 would ask the owner to re-read unchanged work.
- **Store MIMAR+ inside the plan revision**: one file fewer, but assignment changes (pins, options)
  would make plan revisions without any plan change, and plan diffs would mix the two.
- **Measure cost from past runs**: better later (§11 metrics), but nothing has run yet in M5; the
  formula is documented so it can be replaced by calibrated numbers.
- **A default cap**: safer for new users, but any number would be a guess and policy would approve
  against it; the owner decides (attention item).

## Consequences
- `.nasaq/plans/` grows by one small YAML file per assignment change.
- The estimate is a model of cost, not a measurement; it should be calibrated against real runs in
  M7 (Al-Munassiq records actual cost per brick).
- Front ends read MIMAR+ only through the engine (`get_assignment`, `list_assign_revisions`…), so
  the layout can change behind the protocol.
