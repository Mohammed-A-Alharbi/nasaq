# مِعْمار · MIMAR

## The NASAQ Delivery Method

**WBS discipline · Agile rhythm · AI-native execution**

> *Break it down like an engineer. Ship it like a team. Build it with AI.*

| | |
|---|---|
| **Status** | Method specification v1.1 (adapted to the NASAQ pipeline; v1.0 was the standalone method) |
| **Part of** | NASAQ (نَسَق). Stage 1 of the pipeline, Al-Mukhattit, writes MIMAR; Stage 2, Al-Muwazzi, writes MIMAR+ |
| **Machine format** | `.nasaq/plans/mimar.yaml` (schema `mimar: 1`; revisions in `.nasaq/plans/revisions/`, ADR 0018) |
| **Human format** | `.nasaq/plans/MIMAR.md` (generated) + brick cards + exports |
| **Validator** | `nasaq-mimar` crate (Rust, L4). Replaces the `mimar.py` reference validator |
| **Related** | [`pipeline.md`](pipeline.md) §6 (planner), §7 (MIMAR+), §13 (editing), §14 (canvas) |

**Why the name.** *Mi'mar* (مِعْمار) is the Arabic word for architecture and the craft of building. A
building comes from a plan (the WBS) and is raised course by course (Agile cycles) out of bricks. In
MIMAR, the smallest unit of work is the **Brick** (لَبِنة, *labinah*): a piece of work small enough for
an AI agent to build in one session and for a human to review in one sitting.

**What changed from v1.0.** MIMAR now describes *what* to build. *Who and how* (model, agent, tools,
waves, cost) moved to the MIMAR+ overlay, so the two can't drift (pipeline.md §1, fix 11). Concretely:
the brick's `agent` and `cycle` fields and `estimate.ai_cost_usd` are now in MIMAR+; bricks gain
`hints`; the plan gains a `meta` block and Pillar 0 (**Asas**); validation is in Rust, with rule IDs
(§9).

---

## 1. Why a new method

Classic methods were designed for teams where **humans write the code**:

| Method | Strength | What breaks with AI |
|---|---|---|
| **WBS** | Complete, hierarchical scope; 100% rule; clear deliverables | Assumes fixed, upfront planning; sizes work in human hours |
| **Agile/Scrum** | Iteration, feedback, prioritization, adaptation | Stories are too vague for an agent; velocity in story points means little when an AI writes code in minutes |
| **Kanban** | Flow, WIP limits | No scope model; no verification contract |

With AI agents, three things change:

1. **Building is cheap; checking is expensive.** The bottleneck moves from writing code to **human review and verification**.
2. **Agents need precise contracts.** "As a user I want login" is not enough. An agent needs the deliverable, the files it may touch, the context, and an *executable* definition of done.
3. **Work can run in parallel at scale,** but only if units don't collide (same files, hidden dependencies).

MIMAR keeps **WBS's completeness and structure**, **Agile's rhythm and adaptation**, and adds **AI execution contracts**.

---

## 2. Core principles

1. **The 100% rule (from WBS).** The tree contains *all* the work and nothing outside the scope. Each parent equals the sum of its children. All work lives in Bricks; no other level has work of its own.
2. **Deliverables, not activities.** Every node names an *outcome or artifact* ("Login API with rate limiting"), not a verb ("work on auth").
3. **Rolling-wave planning (WBS meets Agile).** Near-term work is broken down to Bricks; far-term work can stay at Feature or Story level until it gets close.
4. **Review capacity is the budget.** Plan cycles by **human review minutes**, not by AI speed.
5. **Executable acceptance.** Every Brick has acceptance criteria, and wherever possible each criterion comes with a **check**: a command, test, or script that proves it.
6. **Declared blast radius.** Every Brick declares the files and areas it may *touch*. Parallel Bricks must not overlap unless one depends on the other.
7. **Context is part of the task.** Every Brick carries a **context pack**: the files, documents, contracts, and sources the agent must read.
8. **Risk drives autonomy.** Higher risk means less autonomy and more human gates. This is enforced by the policy engine, never left to the agent's judgment.
9. **Evidence over claims.** A Brick is done when its checks pass and evidence is attached, not when an agent says so.
10. **Proportionality.** A one-line fix gets a one-Brick plan. Don't over-decompose.
11. **Foundation first (NASAQ).** Shared ground (project rules, conventions, tokens, contracts) is planned as Pillar 0, **Asas**, and built before anything that depends on it.
12. **Plan and assignment are separate.** MIMAR says what a Brick is; MIMAR+ says who builds it, with which model and tools, in which wave. MIMAR+ refers to bricks only by code.

---

## 3. The structure

### 3.1 Hierarchy

```text
Level 0  PROJECT  (مشروع)   Vision, outcomes, constraints, sources
Level 1  PILLAR   (ركن)     Major capability area          ≈ WBS L1 / Agile Theme
Level 2  FEATURE  (ميزة)    User- or system-facing ability ≈ WBS L2 / Agile Epic
Level 3  STORY    (قصة)     Value slice with acceptance    ≈ Agile User Story
Level 4  BRICK    (لَبِنة)   AI-executable work package     ≈ WBS Work Package
Level 5  STEPS    (خطوات)   Agent actions (not planned; recorded at runtime as events)
```

**WBS codes** are hierarchical and stable: `1` → `1.2` → `1.2.3` → `1.2.3.4`. Codes are never reused
after deletion. A renamed or moved node keeps its code (a move records the old parent in the revision).
**Pillar 0 is Asas**, so foundation bricks have codes `0.x.y.z`.

### 3.2 Level rules

| Level | Must have | Size guide |
|---|---|---|
| **Project** | Vision, measurable outcomes, constraints, non-goals, sources | One per plan |
| **Pillar** | Title, outcome links | 2–7 per project (plus Asas) |
| **Feature** | Title, priority (MoSCoW), value statement | 2–8 per pillar |
| **Story** | User story *or* enabler statement, story-level acceptance (Given/When/Then) | 1–6 bricks |
| **Brick** | Deliverable, kind, acceptance + checks, context pack, touch set, dependencies, risk, human gate, estimate | **1 agent session · 1 review sitting** |

**Enabler stories** cover technical work with no direct user value (scaffolding, migrations, CI). They
are written as: *"To enable ⟨capability⟩, the system needs ⟨deliverable⟩."*

### 3.3 The Brick: the core of MIMAR

A Brick is a **contract between the planner, the agent, and the reviewer**.

```yaml
- id: "1.2.1.3"
  type: brick
  title: "Rate-limit the login endpoint"
  kind: code                     # code | test | doc | design | research | spike | infra | data | review
  deliverable: "Middleware limiting POST /auth/login to 5 attempts/min/IP, with 429 response"
  acceptance:
    - text: "6th attempt within 60s returns 429 with Retry-After header"
      check: "pnpm test -- auth/rate-limit.spec.ts"
    - text: "Limits configurable via env AUTH_RATE_LIMIT"
      check: "pnpm test -- config.spec.ts"
  context:
    files: ["src/auth/login.ts", "src/middleware/index.ts"]
    sources: ["SRC1"]            # e.g. the security requirements PDF
    contracts: ["openapi/auth.yaml"]
    notes: "Follow existing middleware pattern in src/middleware/cors.ts"
  touches: ["src/middleware/rate-limit.ts", "src/auth/login.ts", "tests/auth/**"]
  depends_on: ["1.2.1.1"]        # Asas (Wave 0) is implicit; don't list it
  hints: { needs: [], suggested_role: implementer }   # requests to Al-Muwazzi, not orders
  risk: medium
  human_gate: review             # none | review | approve_before | approve_after
  estimate: { ai_turns: 25, review_min: 15, human_hours: 0, confidence: medium }
  status: ready
```

Not in the Brick, because MIMAR+ owns them: the agent and model (`assignments.<code>.agent`,
`.model`), the wave, tools, Hiraf, connections, and the AI cost estimate.

**The Brick sizing rule ("1 · 1 · 1"):**

- **1 session.** An agent can finish it in a single run (guide: ≤ 100 turns, ≤ ~400 changed lines).
- **1 review.** A human can review it in one sitting (guide: ≤ 45 min; hard warning above 60).
- **1 deliverable.** It produces one mergeable, verifiable result.

If a Brick breaks the rule, split it. If several Bricks are trivially small and touch the same files, merge them.

**Brick kinds**

| Kind | Deliverable | Typical check |
|---|---|---|
| `code` | Source change | Tests, type check, lint |
| `test` | New/updated tests | Test run, coverage delta |
| `doc` | Documentation | Link check, review |
| `design` | UI mockup, architecture sketch, ADR | Human approval |
| `research` | Findings report with sources | Human review |
| `spike` | Time-boxed experiment answering one question | Written answer + recommendation |
| `infra` | CI, build, deployment config | Pipeline run |
| `data` | Migration, seed, dataset | Migration up/down on a disposable DB |
| `review` | Independent review of other Bricks | Review report |

### 3.4 Asas: Pillar 0

Asas holds the bricks that produce shared ground: `NASAQ.md` (project rules), coding conventions,
folder layout, design tokens and theme, API and data contracts, error and logging conventions, and the
test strategy (pipeline.md §6.5).

- All Asas bricks go into **Wave 0**. Every other brick implicitly depends on Wave 0 and gets the Asas
  outputs in its context pack automatically.
- Asas bricks are small and have at least a `review` gate, because every later brick inherits them.
- In a project that already has its foundation, a new task adds no Asas work.

### 3.5 The plan file

```yaml
mimar: 1
meta:
  rev: 7                      # revision number; every edit makes a new one (pipeline.md §13)
  parent_rev: 6
  request: REQ-0007           # which request produced this revision
  mode: mufassal              # lamha | mujaz | mufassal | shamil
  planner: { role: mukhattit@3, model: "<resolved model id>" }
  validator: { errors: 0, warnings: 2 }
project:
  title: "…"
  vision: "…"
  outcomes: [{ id: O1, text: "…", metric: "…" }]
  constraints: ["…"]
  non_goals: ["…"]
  assumptions: ["…"]          # what the planner chose when a question was skipped
  open_questions: []
  sources: [{ id: SRC1, path: ".nasaq/requests/REQ-0007/sources/security.pdf", gives: "…" }]
  risks: [{ text: "…", mitigation: "…" }]
cycles: [{ id: C1, goal: "…", review_capacity_min: 1800 }]
tree: []                      # pillars → features → stories → bricks, each with `id` and `type`
```

---

## 4. Risk, autonomy, and human gates

| Risk | Examples | Max autonomy | Minimum gate |
|---|---|---|---|
| **low** | Docs, tests, isolated refactors, internal tools | 4 | `none` (sampled review) |
| **medium** | Feature code, API changes, dependencies | 3 | `review` |
| **high** | Auth, payments, data migrations, security, deletion, production config | 2 | `approve_before` + `review` |
| **critical** | Irreversible external actions, production data, releases | 1 | `approve_before` + `approve_after` |

Autonomy levels: **0** observe · **1** suggest · **2** execute after approval · **3** auto-execute
low-risk actions within policy · **4** autonomous within explicit boundaries. MIMAR+ sets the autonomy
for each assignment; the validator rejects any value above the risk's maximum, and the policy engine
enforces it at run time (a brick at autonomy 2 runs in `ask` mode, whatever the user's default).

Gates:

- `none`: merged after checks pass; humans review a sample.
- `review`: a human reviews the diff and evidence before merge.
- `approve_before`: a human approves the Brick's plan before the agent starts.
- `approve_after`: a human approves the outcome after deployment or execution.

These per-brick gates are separate from the pipeline gates G1 (plan), G2 (assignment and budget) and
G3 (environment plan) in pipeline.md §4.4.

---

## 5. Estimation: the dual budget

MIMAR estimates **two economies**, because AI and humans cost different things:

| Field | In | Meaning |
|---|---|---|
| `ai_turns` | MIMAR | Expected agent turns (tool-calling iterations) |
| `review_min` | MIMAR | **Human minutes to review the result**, the main planning unit |
| `human_hours` | MIMAR | Human-only work (decisions, design approval, manual testing, external coordination) |
| `confidence` | MIMAR | `low`, `medium` or `high` |
| `ai_cost_usd` | MIMAR+ | Expected model spend, computed from `ai_turns` and the assigned model's price |

**Cycle capacity** is set in review minutes per day. A team with 2 reviewers × 90 min/day and a 10-day
cycle has **1,800 review minutes**. If the planned Bricks need more, the cycle is over-committed,
however fast the AI is.

**Confidence.** Low-confidence Bricks should usually be preceded by a `spike`.

---

## 6. The rhythm

### 6.1 Cadence

```text
CYCLE (دورة)  1–2 weeks      A goal, a set of Bricks, a demo                 ≈ Sprint
WAVE  (مَوجة)  within a cycle  Bricks that can run in parallel (MIMAR+, by code)
PULSE (نبضة)  minutes–hours  One Brick: dispatch → build → verify → review
GATE  (بوابة)  on demand      Human checkpoint required by risk
```

### 6.2 Ceremonies

| Ceremony | When | Who | Output |
|---|---|---|---|
| **Intake** (استلام) | A new task arrives | Istilam + human | Clear request, sources indexed, blocking questions |
| **Blueprint** (مخطط) | After intake; start of each cycle | Al-Mukhattit drafts, human approves at G1 | `mimar.yaml` with the tree, Bricks for the next cycle, risks |
| **Assignment** (توزيع) | After G1 | Al-Muwazzi drafts, human approves at G2 | `mimar-plus.yaml` with models, waves, budget, requirements |
| **Pulses** | Continuously during the cycle | Agents + reviewers | Bricks built, verified, reviewed, merged |
| **Gate reviews** | When a Brick hits a gate | Designated human | Approve / reject / rework |
| **Showcase** (عرض) | End of cycle | Team + stakeholders | Demo of verified outcomes against outcomes/metrics |
| **Reflection** (مراجعة) | End of cycle | Team + AI analytics | Changes to the method, prompts, agents, estimates |

### 6.3 Brick lifecycle

```text
draft ──► ready ──► dispatched ──► building ──► verifying ──► in_review ──► done
  │         │                         │             │              │
  │         └──────── blocked ◄───────┴─────────────┘              │
  └─────────────────────────────── rework ◄────────────────────────┘
```

- **Definition of Ready (DoR):** deliverable stated; acceptance with checks; context pack listed; touch set declared; dependencies done or stubbed by contract; risk and gate set; estimate present; an assignment in MIMAR+ that is not `stale`.
- **Definition of Done (DoD):** all checks pass in a clean environment; no unrelated files changed (diff within the touch set); evidence attached (test report, screenshots, logs); required gates approved; knowledge updated if the Brick discovered something durable.
- Bricks in `dispatched` or later are **frozen**: the plan can't edit them directly (pipeline.md §9.3).

### 6.4 Prioritization

- **Features** use **MoSCoW** (`must`, `should`, `could`, `wont`).
- **Within a cycle**, order Bricks by dependency first, then by **WSJF-lite**: `(value + risk_reduction) / review_min`. This favors Bricks that unlock a lot for little review time.

### 6.5 Parallelism

Bricks can run on parallel agents when they are **independent**: no dependency path between them and
**no overlapping touch sets**. The model proposes dependencies; **code computes the waves** (topological
layers, then touch-set conflicts, then caps by parallel agents and review capacity; pipeline.md §7.2).
Bricks that must overlap run in order, or in separate Git worktrees with a declared integration Brick.

---

## 7. Traceability

Every Brick traces upward to an outcome and back to its sources:

```text
Outcome O1 ◄── Pillar 1 ◄── Feature 1.2 ◄── Story 1.2.1 ◄── Brick 1.2.1.3 ──► SRC1 (security.pdf §4)
                                                                     └──► Evidence: test report, PR
```

- Every Pillar (except Asas) links at least one Outcome.
- Every Outcome is linked by at least one Pillar.
- Requirements from source files (specs, PDFs, tickets, designs) are referenced by `SRC` IDs, so nothing in the inputs gets lost.

---

## 8. Transforming any task into MIMAR

This is what Al-Mukhattit does with a request and its sources (pipeline.md §6.4).

### Step 1 — Intake (done by Istilam)

- Restate the request in one sentence.
- Register every attached or referenced file as a **source** (`SRC1`, `SRC2`, …) with what it contributes.
- Extract: goals, requirements, constraints, non-goals, users, deadlines, quality attributes, existing system facts.
- Classify the task: size (XS–XL), domain, risk. The size picks the planning mode.

### Step 2 — Clarify (only if blocking)

- Ask only questions whose answer changes the structure. The limit depends on the mode (below).
- Otherwise, or when a question is skipped, record **assumptions** explicitly and continue.

### Step 3 — Frame the project

Vision, 1–5 measurable **outcomes**, constraints, non-goals, risks, open questions.

### Step 4 — Asas, then decompose top-down

Decide what foundation is missing (Pillar 0). Then Pillars → Features → Stories → Bricks, applying:

- the 100% rule (nothing missing, nothing extra);
- mutually exclusive siblings (no overlap);
- deliverable naming;
- rolling-wave depth (near-term to Bricks, far-term can stop at Story).

### Step 5 — Engineer the Bricks

For each Brick: kind, deliverable, acceptance with checks, context pack, touch set, dependencies,
risk → gate, estimate, and optional hints for the Assigner.

### Step 6 — Plan cycles

Group Bricks into cycles within review capacity, respecting dependencies; set a cycle goal for each.
(Waves inside a cycle are Al-Muwazzi's job.)

### Step 7 — Validate

Run the validator (§9). Fix every **error**, and fix or justify every **warning**. The planner loops back
to Step 5 a limited number of times, then returns `NeedsInput`.

### Step 8 — Emit

| File (under `.nasaq/plans/`, ADR 0018) | Purpose |
|---|---|
| `mimar.yaml` | Source of truth (machine-readable), one revision per change |
| `MIMAR.md` | Generated readable plan: summary, tree, cycles, dictionary, risks, questions |
| `bricks/<code>.md` | One **brick card** per Brick, ready to hand to an agent as its task prompt |
| `exports/mimar.csv` | Import into Jira, Linear, GitHub Projects, Azure Boards, or a spreadsheet |
| `exports/mimar.mmd` | Mermaid diagrams: WBS tree and dependency graph |
| `exports/mimar.json` | Same as YAML, for tools and APIs |

Written today: `mimar.yaml`, `MIMAR.md` and one file per revision under `revisions/`. Brick cards
and the exports come later; the engine protocol's `get_plan` already gives the plan as JSON.

### Planning modes and proportionality

| Mode (pipeline.md §6.2) | Task size | Questions | Typical structure |
|---|---|---|---|
| **Lamha** (لمحة) | **XS** (bug fix, small tweak) | none | 1 pillar · 1 feature · 1 story · 1–2 bricks · 1 cycle |
| **Mujaz** (موجز) | **S** (small feature) | up to 2 | 1 pillar · 1–2 features · 2–4 stories · 3–10 bricks |
| **Mufassal** (مفصّل) | **M** (multi-part feature) / **L** (module) | up to 3–5 | M: 1–3 pillars · 10–30 bricks · 1–3 cycles. L: 3–5 pillars · 30–120 bricks (near-term only) |
| **Shamil** (شامل) | **XL** (product / platform) | structured interview | 4–7 pillars · Bricks for cycles 1–2 only; rest at Feature/Story level |

---

## 9. Validator rules

`nasaq-mimar` checks every revision and every patch (pipeline.md §13). A revision with errors is saved
as a draft and never becomes the live plan. Rule IDs are stable so tools and the canvas can refer to them.

**Errors**

| ID | Rule |
|---|---|
| `E01` | Schema: `mimar: 1`, required fields present, enums valid |
| `E02` | Codes are unique, hierarchical (a child's code extends its parent's) and never reused (checked against history) |
| `E03` | Only Bricks are leaves that carry work; Stories have 1+ Bricks unless the branch is marked `rolling_wave` |
| `E04` | `depends_on` and `context.sources` refer to codes and `SRC` IDs that exist |
| `E05` | No dependency cycles |
| `E06` | Every Brick has a deliverable, at least one acceptance item, a touch set and an estimate |
| `E07` | The gate is at least the minimum for the Brick's risk (§4) |
| `E08` | Every Pillar except Asas links an Outcome, and every Outcome is linked |
| `E09` | Frozen Bricks (dispatched or later) are unchanged by the patch |
| `E10` | Delta rules: a node newly `superseded` has a reason (its children inherit it); a superseded node never comes back; `follows` names a Brick that was frozen in the previous revision |
| `E11` | Every acceptance check can fail: a command that ends by discarding its exit status (`; echo $?`, `\|\| true`) is an error; `review: …` checks go to the reviewer and are not run |
| `E12` | A `rolling_wave` branch with no Bricks says why in `deferred`: a plan covers the whole request now, or says which part waits and why |

**Warnings**

| ID | Rule |
|---|---|
| `W01` | `review_min` above 45 (above 60 is shown as a hard warning: split the Brick) |
| `W02` | `ai_turns` above 100 |
| `W03` | Acceptance item without a `check` |
| `W04` | Two Bricks in the same cycle with overlapping touch sets and no dependency path |
| `W05` | Low-confidence Brick with no `spike` before it |
| `W06` | A cycle's planned review minutes exceed its capacity |
| `W07` | A source is registered but no Brick uses it |
| `W08` | Activity-style title ("work on…", "handle…") instead of a deliverable |
| `W09` | Plan structure far larger or smaller than the mode's proportionality guide |
| `W10` | A whole-suite check (`python -m unittest discover`, bare `pytest`, `cargo test`, `npm test`, `go test ./...`) on a Brick that other Bricks still to come don't precede: they can still break it, so at run time it goes to the reviewer; check the Brick's own tests and put the suite on the Brick every other one comes before (ADR 0029) |
| `W11` | A check that judges a command by filtering its output (`\| grep`, `\| tail`) instead of its exit status; output lines end in `\r\n` on Windows |

MIMAR+ has its own checks (autonomy within the risk maximum, every brick assigned or listed as
unassignable, `plan_rev` matching the live plan); they live with the assigner in M5.

---

## 10. Metrics (Reflection inputs)

| Metric | Meaning |
|---|---|
| **First-pass yield** | % of Bricks accepted without rework |
| **Review minutes per Brick** | Actual vs. estimated |
| **AI cost per done Brick** | Actual spend vs. estimate |
| **Escape rate** | Defects found after a Brick was done |
| **Touch-set violations** | Diffs outside the declared touch set |
| **Gate wait time** | Time Bricks wait for humans |
| **Plan churn** | % of Bricks added, removed, or re-scoped during the cycle |
| **Outcome progress** | Movement on project outcome metrics |

Low first-pass yield usually means a poor context pack or vague acceptance criteria, not a bad model.
Actual turns, cost and review minutes are written back to each Brick's events for estimation learning.

---

## 11. Using MIMAR inside NASAQ

- **Terminal:** `nasaq task "<task>" -a spec.pdf` runs intake, then `nasaq plan` runs Al-Mukhattit and
  writes `.nasaq/plans/mimar.yaml` and `MIMAR.md` (ADR 0018); `nasaq plan show`, `diff`, `edit`,
  `propose` and `gate` work on the plan from there.
- **Desktop:** Al-Lawha, the canvas, shows the tree, waves, gates and the live Brick lifecycle, and is
  where plans are edited (pipeline.md §13–14).
- Each Brick card becomes an agent task: the context pack feeds the context engine, the touch set feeds
  the policy engine (writes outside it need approval), checks feed the verifier, and gates feed approvals.

MIMAR also works without NASAQ: the YAML, the Markdown and the CSV export are enough to run it with any
AI assistant and any tracker.

---

## 12. Glossary

| Term | Arabic | Meaning |
|---|---|---|
| Project | مشروع | Root: vision, outcomes, sources |
| Pillar | ركن | Major capability area |
| Asas | أساس | Pillar 0: the foundation every other brick builds on |
| Feature | ميزة | User- or system-facing ability |
| Story | قصة | Value slice with acceptance |
| Brick | لَبِنة | AI-executable, reviewable work package |
| Cycle | دورة | Time-boxed iteration |
| Wave | مَوجة | Bricks in a cycle that can run in parallel |
| Pulse | نبضة | One Brick's build–verify–review loop |
| Gate | بوابة | Required human checkpoint |
| Blueprint | مخطط | The planning ceremony and its output |
| MIMAR+ | مِعْمار+ | The assignment overlay: models, agents, tools, waves, budget, requirements |
| Touch set | نطاق التعديل | Files/areas a Brick may change |
| Context pack | حزمة السياق | What the agent must read before building |
| Source | مصدر | An input file or reference that the plan draws on |
