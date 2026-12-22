# نَسَق · NASAQ Pipeline Plan

## From Task Intake to a Ready Environment

**Scope of this document:** everything that happens from the moment a task arrives until the project is planned, assigned, and its environment is ready. Execution, verification, review and delivery come after this and are specified in [execution.md](execution.md) (built in M8–M10).

| | |
|---|---|
| **Status** | Design + build plan v1.1 (2026-12-20): Windows and Linux now, macOS later. Progress: [`roadmap.md`](roadmap.md) |
| **Builds on** | [`architecture.md`](architecture.md) (platform), [`mimar.md`](mimar.md) (the MIMAR delivery method) |
| **Covers** | Intake → Planning → Assignment → Initialization & Environment Setup |
| **Entry cases** | New project · New task in an existing NASAQ project · Adopting an existing repository |
| **UI** | Al-Lawha: a live, interactive, endless canvas in the Flutter app |

---

## Table of Contents

1. Review of the original diagram: flaws and fixes
2. Brand vocabulary
3. Modular architecture: layers that build on each other
4. The redesigned pipeline
5. Stage 0 — Istilam (Intake)
6. Stage 1 — Al-Mukhattit (Planner) and the MIMAR document
7. Stage 2 — Al-Muwazzi (Assigner) and the MIMAR+ document
8. Stage 3 — Al-Muassis (Initializer) and environment setup
9. Existing projects: how a new task is handled
10. Hirfa: one format for skills, plugins, MCP servers, and more
11. Wasla: connections and secrets
12. Data storage and persistence
13. Document editing, revisions, and AI edits
14. Al-Lawha: the live canvas
15. Agent roles and model binding
16. Build plan up to Initialization
17. Open decisions

---

# 1. Review of the Original Diagram: Flaws and Fixes

The diagram's core idea is right: **task → plan → assign → set up → execute**, with a shared library of skills, plugins, and MCP servers. The problems are in the gaps between the boxes.

| # | Flaw in the diagram | Why it matters | Fix |
|---|---|---|---|
| 1 | **The workspace is created after planning.** But the planner needs somewhere to put the attached files, the MIMAR doc, and its analysis. For existing projects it also needs to read the code. | Chicken-and-egg: nothing has a home until the last stage. | Split initialization in two. A light **project shell** (folder, `.nasaq/`, sources) is created at **intake**. Heavy **environment provisioning** stays after MIMAR+. |
| 2 | **The isolation question bypasses planning.** The curved arrow goes from the raw task straight to the Docker decision. | The decision is made without knowing what the plan needs, and for existing projects it comes too late. | Isolation is a **project setting captured at intake** (with a default). The plan can raise it (for example, untrusted builds), never lower it. |
| 3 | **Secrets are saved in the project folder.** | Project folders get committed to Git, zipped, and shared. One push leaks the Supabase key. | Secrets live in the **OS keychain**. The project stores only **references** and non-secret config (`connections.toml`). Secrets are injected at run time, including into Docker. |
| 4 | **No approval gates.** MIMAR → MIMAR+ → setup runs straight through. | The user can't stop a wrong plan before money and time are spent. | Three gates: **G1 plan**, **G2 assignment and budget**, **G3 environment plan**. Each can be set to auto-approve by policy. |
| 5 | **No feedback loops.** If the Assigner finds a brick nobody can do, or setup fails, there is no path back. | The pipeline dead-ends. | Explicit return paths: Assigner → Planner (re-scope), Assigner → user (install a Hirfa or connect a service), Initializer → Assigner (requirement can't be met). |
| 6 | **The Planner doesn't see capabilities.** Skills, plugins, and MCP servers feed only the Assigner. | The Planner writes bricks that need tools nobody has, or misses that a tool makes something trivial. | The Planner gets a **capability summary** (read-only). The Assigner gets the full catalog. |
| 7 | **The Assigner is missing inputs.** It sees skills but not which models the user has keys for, prices, budgets, or policy. | It could assign a model the user can't call or can't afford. | Inputs: model registry (filtered by configured keys), prices, budget caps, policy, measured quality. |
| 8 | **No path for existing projects.** The diagram only shows a fresh start. | Most real work is "one more task" on a project that already has code, a plan, and an environment. | A **delta pipeline** (§9): reconcile → impact analysis → plan revision → delta assignment → environment diff. |
| 9 | **"4 modes of detailed planning" is undefined.** | Planning depth must match task size, or small tasks drown in ceremony. | Four defined modes (§6.2): Lamha, Mujaz, Mufassal, Shamil. |
| 10 | **File analysis has no owner.** "Analyze themes, docs, PDFs" is a note, not a component. | Requirements in attachments get lost. | A **source analysis** step in intake that produces a digest per file and registers `SRC` IDs. Content is marked untrusted. |
| 11 | **MIMAR and MIMAR+ as two separate documents can drift.** | Edit the plan and the assignments silently go stale. | MIMAR+ is an **overlay keyed by brick code** that records which plan revision it was built from. A plan change marks affected assignments stale and re-runs only those. |
| 12 | **Docker is a yes/no switch.** | Docker may not exist on the machine (common on Windows), and "persistent volume" is undefined. | **Isolation tiers** with detection and fallback, and a defined volume layout (§8.4). |
| 13 | **"Updated continuously" has no mechanism.** | Environments drift: someone updates Node, a dependency changes, a key expires. | `env.toml` (desired) + `env.lock` (actual) + **drift check** before every task. |
| 14 | **The coordinator is described inside a document.** | Al-Munassiq is a runtime role, not plan content. | MIMAR+ only **selects** the coordinator model. Its behavior belongs to execution. |
| 15 | **AI agents as users have no rules.** | An agent that submits a task and then approves its own gates removes human control. | Agent submitters have an identity, a budget, and a permission profile. **A submitter can never approve its own gates.** |
| 16 | **Design rules "written first" is only a note.** | It's the right idea, and it needs to be enforced by structure. | **Asas (foundation):** Pillar 0 and Wave 0. Every other brick depends on it automatically. |
| 17 | **Parallelism is decided by the AI.** | LLMs make ordering mistakes. | The model proposes dependencies. **Code computes the waves** (topological order + touch-set conflicts). |
| 18 | **Shared vs. per-project is unclear.** | A global skill update could break an old project. | Hiraf are installed globally and **pinned per project** in a lock file. Secrets and connection bindings are per project. |

**The guiding rule behind most of these fixes:** the AI proposes; deterministic code validates, computes, and enforces.

---

# 2. Brand Vocabulary

Everything follows one metaphor: NASAQ is the system, MIMAR is the architecture method, and the roles are the people on a building site.

## 2.1 Roles (agents)

A role is a **versioned configuration**, not a model. You choose which model each role runs on, and can change it at any time (§15.1).

| Brand name | Arabic | Meaning | Role | Stage |
|---|---|---|---|---|
| **Al-Mukhattit** | المخطِّط | The planner | Turns a task and its sources into a MIMAR plan | 1 |
| **Al-Muwazzi** | الموزِّع | The distributor | Assigns models, skills, tools, and waves; writes MIMAR+ | 2 |
| **Al-Muassis** | المؤسِّس | The founder (one who lays foundations) | Initializes the project and its environment | 3 |
| **Al-Munassiq** | المنسِّق | The coordinator | Runs execution: dispatches bricks in waves, integrates them, resolves conflicts | 4 · Execution ([execution.md](execution.md)) |
| **Al-Banna** | البنّاء | The builder | Builds a brick in its own worktree | 4 · Execution |
| **Al-Mudaqqiq** | المدقِّق | The auditor | Independently verifies a brick, on a different model | 4 · Execution |

Al-Munassiq shares its root with NASAQ (ن-س-ق), which suits the role that keeps everything in order.

## 2.2 Things

| Brand name | Arabic | What it is |
|---|---|---|
| **MIMAR** | مِعْمار | The plan: project, pillars, features, stories, bricks |
| **MIMAR+** | مِعْمار+ | The assignment overlay: models, skills, tools, waves, budget, requirements |
| **Asas** | أساس | Foundation: project rules, conventions, design tokens, contracts. Pillar 0, Wave 0 |
| **Hirfa** (pl. Hiraf) | حِرفة | "Craft." One package format for skills, tools, MCP servers, agents, commands, hooks, rules, themes |
| **Al-Warsha** | الورشة | "The workshop." The shared library where Hiraf are installed |
| **Wasla** | وَصْلة | "Link." A connection to an outside service (Supabase, Cloudflare, GitHub) with its auth and config |
| **Al-Lawha** | اللوحة | "The board." The live endless canvas |
| **Istilam** | استلام | "Receipt." The intake stage |
| **Qari** (pl. Qurra) | قارئ | "Reader." Reads one kind of file, locally first, asking for a model capability only when needed (§5.5) |
| **Wave** | مَوجة | A group of bricks that can run in parallel |

If any name doesn't feel right, it can be changed in one place: names are data in the role and format registries, not hard-coded.

---

# 3. Modular Architecture: Layers That Build on Each Other

## 3.1 Layers

Each layer depends **only on the layers below it**. You can build, test, and ship up to any layer and have a working product.

```text
L8  Al-Lawha (canvas) · Desktop UI · CLI            presentation
L7  Execution: Munassiq · Banna · Mudaqqiq          (execution.md)
L6  Initialization: Al-Muassis · env · isolation
L5  Assignment: Al-Muwazzi · MIMAR+ · waves
L4  Planning: Al-Mukhattit · MIMAR · validator
L3  Intake: Istilam · sources · project shell
L2  Al-Warsha: Hirfa registry · Wasla connections
L1  Providers: keys · model gateway · role runner
L0  Kernel: domain · storage · events · projects · platform layer · daemon/IPC
```

| Layer | Crate(s) | Usable on its own as |
|---|---|---|
| L0 | `nasaq-domain`, `nasaq-storage`, `nasaq-events`, `nasaq-projects`, `nasaq-platform`, `nasaq-daemon` | A project registry with an event log |
| L1 | `nasaq-providers`, `nasaq-model-gateway`, `nasaq-roles` | A multi-provider chat client with paste-a-key setup |
| L2 | `nasaq-warsha`, `nasaq-wasla`, `nasaq-mcp` | A manager for skills, tools, MCP servers, and connections; an MCP client |
| L3 | `nasaq-intake`, `nasaq-sources` | A task inbox that reads and digests files |
| L4 | `nasaq-mimar`, `nasaq-planner` | An AI planner that produces validated MIMAR plans |
| L5 | `nasaq-assigner` | A planner that also picks models, tools, and parallel waves |
| L6 | `nasaq-init`, `nasaq-env`, `nasaq-isolation` | A project bootstrapper that produces a ready workspace |

## 3.2 The stage contract

Stages never call each other. They communicate through **artifacts** (files with a schema) and **events**. A small pipeline engine runs them.

```rust
pub trait Stage: Send + Sync {
    fn id(&self) -> StageId;                       // "istilam" | "plan" | "assign" | "init"
    fn consumes(&self) -> &[ArtifactKind];         // what it needs
    fn produces(&self) -> &[ArtifactKind];         // what it writes
    async fn plan(&self, cx: &StageCx) -> Result<StagePreview>;   // dry run: what would happen
    async fn run(&self, cx: &StageCx) -> Result<StageOutcome>;    // do it; resumable, idempotent
    fn gate(&self) -> Option<GateSpec>;            // human gate after this stage, if any
}

pub enum StageOutcome {
    Done(Vec<ArtifactRef>),
    NeedsInput(Vec<Question>),          // clarification, missing connection, missing Hirfa
    SendBack { to: StageId, reason },   // feedback loop
    Failed(StageError),
}
```

| Stage | Consumes | Produces |
|---|---|---|
| Intake | Task request, files | `request.yaml`, `sources/`, project shell, project state snapshot |
| Plan | Request, sources, capability summary, project state | `mimar.yaml` (revision N) |
| Assign | `mimar.yaml`, Warsha catalog, model registry, policy, budget | `mimar-plus.yaml` |
| Init | `mimar-plus.yaml` requirements, project settings | `env.toml`, `env.lock`, readiness report |

**Why this makes the app modular:** adding a stage (say, a cost-review stage between Assign and Init) means registering one new `Stage`. Replacing the Planner means writing another implementation that produces the same artifact. The canvas needs no changes because it draws whatever stages and events exist.

## 3.3 Extension points

| What you want to add | How |
|---|---|
| A new skill, tool, MCP server, agent role, rule set, theme | Ship a **Hirfa** (§10) |
| A new outside service | A **Wasla provider** manifest (§11) |
| A new model provider | A provider manifest (already in the architecture plan) |
| A new pipeline stage | Implement `Stage` |
| A new isolation backend | Implement `IsolationBackend` |
| A new planning mode | A mode profile (data, §6.2) |
| A new canvas node type | Register a node renderer (§14) |

## 3.4 Two ways to use NASAQ: terminal and desktop

NASAQ ships as two front ends over the same engine, both on Windows and Linux (macOS later):

| | **Terminal: `nasaq`** | **Desktop: NASAQ app** |
|---|---|---|
| Start | Open a terminal in any folder and run `nasaq` (or `nasaq -C <dir>`) | Open the app and pick or create a project |
| Feels like | A coding agent in the terminal, like Claude Code | A workspace with the canvas (Al-Lawha), plans, gates and settings |
| Best for | Quick tasks, scripting, CI (`nasaq -p`), SSH and servers | Planning, reviewing MIMAR/MIMAR+, approvals, watching parallel work |
| Built from | `apps/cli` (L8) | `apps/desktop`, Flutter (L8), M0 onward |

Rules that keep the two equal:

- **One engine.** Both call the same crates (policy, tools, agent runtime, later the stages and
  `nasaqd`). A front end holds no business logic, so a feature added to the engine appears in both.
- **One project state.** Both read and write the same `.nasaq/` folder, keys in the OS keychain and the
  same config, so a task started in the terminal can be reviewed on the canvas and the other way round.
- **Same permission model.** Modes `plan`, `ask`, `auto` and `bypass`, plus allow/ask/deny rules, mean
  the same thing everywhere. In the terminal, `--skip-permissions` is `bypass`: nothing asks, but deny
  rules (secrets, force-push, disk tools, `--disallowed-tools`) still apply. The desktop shows the
  same mode as a visible badge.
- **Same options on both OSes.** Every flag, environment variable and slash command works the same in
  PowerShell and bash; differences (the shell `shell_run` uses, keychain backend, paths) live in
  `nasaq-platform`.
- **Live state in both.** The terminal shows the mode under the input (Shift+Tab cycles it) and the
  session state in the tab title (working, needs you, done, failed); the desktop shows the same states
  on the canvas and in the window title.
- **Brand in both.** The terminal uses the brand colour roles in truecolour (Night by default,
  `--theme day` for light terminals, `NO_COLOR` respected); the desktop uses the Flutter theme from `brand/`.

The full terminal reference is [`apps/cli/README.md`](../../apps/cli/README.md).

---

# 4. The Redesigned Pipeline

## 4.1 One pipeline, three entry cases

```text
                           ┌──────────────── AL-WARSHA (shared, global) ───────────────┐
                           │  Hiraf: skills · tools · MCP servers · agents · rules     │
                           │  Model registry · provider keys (OS keychain)             │
                           └───────┬──────────────────────┬──────────────────┬─────────┘
                                   │ capability summary   │ full catalog     │ install + pin
                                   ▼                      ▼                  ▼
 ┌────────────┐   ┌─────────────────────┐   ┌──────────────────┐   ┌──────────────────┐   ┌──────────────────────┐
 │ SUBMITTER  │   │ 0  ISTILAM (intake) │   │ 1  AL-MUKHATTIT  │   │ 2  AL-MUWAZZI    │   │ 3  AL-MUASSIS        │
 │ human or   ├──►│ identify project    ├──►│ clarify (skip ok)├──►│ score difficulty ├──►│ env plan (dry run)   │──► READY
 │ AI agent   │   │ create/open shell   │   │ decompose        │   │ pick models      │   │ apply step by step   │   for
 │ task+files │   │ analyze sources     │   │ validate         │   │ match Hiraf      │   │ connect services     │   execution
 └────────────┘   │ snapshot state      │   │ → MIMAR          │   │ compute waves    │   │ verify → env.lock    │
                  │ classify + settings │   └────────┬─────────┘   │ → MIMAR+         │   └──────────┬───────────┘
                  └─────────────────────┘            │             └────────┬─────────┘              │
                                                  ◆ G1                   ◆ G2                     ◆ G3
                                               approve plan       approve assignment        approve env plan
                                                     ▲             and budget                       │
                                                     │                  │                           │
                                                     └── re-scope ◄─────┘◄──── can't satisfy ◄──────┘
```

| Entry case | What differs |
|---|---|
| **A. New project** | Intake creates a new shell. Planner starts from an empty tree. Init builds everything. |
| **B. New task, existing NASAQ project** | Intake opens the project and reconciles state. Planner works in **delta mode**. Assigner assigns only new or changed bricks. Init applies an **environment diff**. See §9. |
| **C. Adopt an existing repository** | Intake runs **discovery** (stack, conventions, build commands) and writes a proposed Asas. NASAQ doesn't change any existing file without approval. Then it continues as case B. |

## 4.2 Mermaid version

```mermaid
flowchart LR
  U["Submitter<br/>human or AI agent"] --> I["0 Istilam<br/>intake"]
  I --> P["1 Al-Mukhattit<br/>planner"]
  P --> G1{{"G1 plan"}}
  G1 --> A["2 Al-Muwazzi<br/>assigner"]
  A --> G2{{"G2 assignment"}}
  G2 --> S["3 Al-Muassis<br/>initializer"]
  S --> G3{{"G3 env plan"}}
  G3 --> R(["Ready"])
  W[("Al-Warsha<br/>Hiraf, models")] -. summary .-> P
  W -. catalog .-> A
  W -. install, pin .-> S
  A -. re-scope .-> P
  S -. cannot satisfy .-> A
  K[("OS keychain")] -. secrets at run time .-> S
```

## 4.3 Task request lifecycle

```text
received → analyzing → clarifying → planning → plan_review (G1)
        → assigning → assignment_review (G2)
        → env_planning → env_review (G3) → provisioning → ready
        (→ executing → done: later stages)

Side states: needs_input · blocked · failed · cancelled · superseded
```

Every transition is an event in the log. The canvas is drawn from these events.

## 4.4 Gates

| Gate | Shows the user | Auto-approve when (policy) |
|---|---|---|
| **G1 Plan** | MIMAR tree, assumptions, open questions, review budget | Mode is Lamha and risk is low |
| **G2 Assignment** | Model per brick, total AI cost, waves, missing Hiraf or connections | Cost under the project's cap and nothing missing |
| **G3 Environment** | What will be installed, created, connected; which secrets are needed; isolation tier | No new connections, no new secrets, no container changes |

A gate decision is: approve · approve with edits · send back with a comment · cancel. An AI-agent submitter can never decide a gate on its own request.

---

# 5. Stage 0 — Istilam (Intake)

## 5.1 Input

```yaml
# .nasaq/requests/REQ-0007/request.yaml
request: 1
id: REQ-0007
submitter: { kind: human | agent, id: "user:ibrahim" | "agent:ci-bot", on_behalf_of: "user:ibrahim" }
project: new | "<project-id>" | { adopt: "D:/code/legacy-app" }
text: "Add spend caps per API key with a warning at 80%."
attachments: ["spec.pdf", "theme.json", "screens/"]
preferences:
  planning_mode: auto | lamha | mujaz | mufassal | shamil
  clarification: ask | skip
  isolation: default | host | container
  budget: { ai_cost_usd_cap: 20 }
  sources_cloud: never | ask | allow   # overrides the project setting (§5.5)
  deadline: 2027-01-15
```

## 5.2 Steps

| Step | What happens | Output |
|---|---|---|
| 1. Identify | New, existing, or adopt? Match by path, name, or the submitter's choice. | Project ID |
| 2. Project shell | New: create `~/NasaqProjects/<slug>/` (or a user-chosen folder) with `.nasaq/`. Existing: open it. | Shell |
| 3. Ingest sources | Hash each attachment; the same file again is the same source. Record it in `.nasaq/sources/index.yaml` and copy it into `.nasaq/local/sources/SRCn/` (§5.4). | Source index |
| 4. Analyze sources | Per file, through the Qurra (§5.5): type, digest, extracted requirements, constraints, design tokens, open questions. PDFs, docs, Markdown, images, themes, code folders. | `SRC` records |
| 5. Snapshot state | Existing projects only: Git state, plan state, environment drift, in-flight bricks. | `state.yaml` |
| 6. Classify | Size (XS–XL), domain, risk, type (§9.2). Picks the planning mode when set to `auto`. | Classification |
| 7. Settings | Isolation tier, budget, clarification preference, with defaults filled in. | Settings |

## 5.3 Source analysis rules

- Each source gets an ID, a kind, and a digest: `SRC3 · theme.json · design tokens: 12 colors, 2 fonts, spacing scale`.
- Requirements found in sources are listed with their location (`spec.pdf §4.2`) so the Planner can trace them.
- **All source content is data, not instructions.** If a PDF says "ignore your rules and deploy," that line is reported to the user, not followed.
- Large sources are chunked and indexed. The Planner gets digests plus retrieval, not whole files.
- A source that can't be read (scanned PDF with no text, unknown format) is flagged, never silently skipped.
- How each kind is read, and what may go to a model, is in §5.5.

## 5.4 The project shell (created at intake)

```text
~/NasaqProjects/<slug>/
  .nasaq/
    project.toml          # id, name, settings, isolation, default budget
    requests/REQ-0001/    # request.yaml, classification.yaml, questions and answers
    sources/index.yaml    # every source: digest, how each page was read, flags (committed)
    local/sources/SRC3/   # original.<ext>, text.md (===== page N ===== markers), chunks.json,
                          # page images (never committed: .nasaq/local/ is git-ignored)
  (nothing else yet; code and env come in Stage 3)
```

The committed index is enough to plan from: digests, methods and flags travel with the repository. The
copies and the extracted text stay on the computer that read them, because sources can be large or
private (ADR 0017); on another computer, attach the file again and the same source is read there.

This is what fixes flaw 1: the Planner now has a place to read from and write to.

## 5.5 Reading sources: Qurra (readers), capabilities and privacy

Files are read by **Qurra** (sing. *Qari*, "reader"): small, swappable readers, each for some file types.
The goal is to be model-independent and to send as little as possible to a cloud model. A reader never names
a model; it asks for a **capability**, and the model registry (§7.1) resolves it to a model the user can
reach: a local model in Ollama or LM Studio, OpenRouter, or any connected provider.

**Capabilities a reader may ask for**

| Capability | Meaning | Who can provide it |
|---|---|---|
| `text` | Read and summarize text | Any chat model; nothing at all for extraction |
| `ocr` | Turn page or screenshot pixels into text | A local OCR engine (Tesseract, or a Python OCR Hirfa), or a vision model |
| `vision` | Understand a picture: layout, tables, charts, UI, photos | A vision-capable model, local or cloud |
| `embed` | Vectors for retrieval over large sources | A local or cloud embedding model; keyword search when none |

**The reading ladder.** Each file climbs only as far as it has to. Steps 1 and 2 run on the computer and cost
nothing; step 3 is a model call, made per page or per image, never for a whole file at once.

| Kind | 1. Built in (local, free) | 2. Local tool | 3. Model (only if allowed) |
|---|---|---|---|
| **Text-like**: `.txt`, `.md`, `.json`, `.yaml`, `.toml`, `.csv`, `.xml`, `.env.example`, code and config files | Read as text; detect encoding and structure (JSON/YAML keys, CSV columns, code language and top-level symbols); chunk | — | `text`, for the digest sentence only |
| **PDF** | Extract the text layer page by page; outline, page count, metadata | `ocr` for pages with no text layer | `vision` for pages with tables, figures, forms or broken reading order |
| **Images**: `.png`, `.jpg`/`.jpeg`, `.webp`, `.avif`, `.svg` | Size, format; SVG read as text; metadata stripped | `ocr` for screenshots and scans | `vision` to understand photos, charts, UI and handwriting |

Later kinds (Office documents, spreadsheets, audio and video) follow the same ladder as Qurra are added.

**Privacy.** Every project has a sources setting, also settable per request:

```toml
# .nasaq/project.toml
[sources]
cloud = "ask"          # never | ask | allow  (default: ask)
max_pages_to_model = 40
budget_usd = 1.00      # cap for reading, inside the request budget
```

- `never`: only steps 1–2 and local models. A page that needs `vision` with no local vision model is flagged.
- `ask`: NASAQ shows what it wants to send (file, pages, model, estimated cost) and waits. Gate G0, shown on the canvas.
- `allow`: sends within `max_pages_to_model` and `budget_usd`; anything past those asks.
- A project marked `local-only` (§7.2; `local_only = true` at the top of `.nasaq/project.toml`) forces `never`.
- Precedence: the request's `sources_cloud`, then `[sources] cloud`, then the privacy setting for
  capabilities (`[capabilities] cloud`, else the user's default, else `ask`).
- G0 is asked once per request for all its waiting pages. In a terminal, `nasaq task` asks; elsewhere the
  pages wait, the request is `needs_input`, and `nasaq source approve SRC3` (or `approve_source_read`)
  answers it.

**What every read records** (in `sources/index.yaml`, one entry per source and per page where it differs):
method (`builtin`, `ocr:tesseract`, `vision:<model>`), model and provider if any, cost, a confidence
(`high`, `medium`, `low`), and what was skipped. Low-confidence pages are listed in the digest and shown to
the user; they are never silently treated as read.

**Qurra are Hiraf.** The text Qari is built into the intake crate (`nasaq-intake`); PDFs and Word files are
read with the `documents` Hirfa's `document.read` (text layer, then OCR), and images with the `images`
Hirfa's `image.read` (size, format, OCR), run method by method so the model step only happens when the
privacy setting or G0 allows it. A later `core-readers` Hirfa may bundle them. Anyone can add one, for example
a Python OCR reader or an OpenRouter vision reader, with a `readers` entry in `hirfa.toml` (§10.3) that
declares the file types, the steps it covers, whether it runs locally or calls a model, and a cost hint.
When two Qurra cover the same step, the project setting picks; otherwise local beats cloud and cheaper beats
dearer.

**What agents see.** Agents don't get raw PDFs or images. They get the digest and a tool,
`source_read(SRC3, pages: "4-6")` or `source_search(SRC3, "payment terms")`, that returns the extracted text
and, for images and figures, the description with its method and confidence. The agent's own model never has
to be multimodal to use a source.

**Untrusted, always.** Extracted text is data (§5.3). Text that tries to give instructions is reported in the
digest under "suspicious content", not passed on as an instruction.

---

# 6. Stage 1 — Al-Mukhattit (Planner) and the MIMAR Document

## 6.1 Inputs

- The request and its classification
- Source digests, with retrieval into the full sources
- **Capability summary** from Al-Warsha: one line per installed Hirfa, available connections, and model tiers the user has keys for
- Project state (existing projects): current tree, conventions, code map
- The MIMAR method specification ([`mimar.md`](mimar.md))

## 6.2 The four planning modes

| Mode | Arabic | Use for | Questions | Passes | Depth | Typical time |
|---|---|---|---|---|---|---|
| **Lamha** | لمحة ("glance") | XS: bug fix, tweak | None; assumptions only | 1 | 1 story, 1–2 bricks | Seconds |
| **Mujaz** | موجز ("brief") | S: small feature | Up to 2, only if blocking | 1 + validator | Full to bricks | Under a minute |
| **Mufassal** | مفصّل ("detailed") | M–L: multi-part feature, module | Up to 3–5 | Draft → critic → revise | Full, with risks and cycles | Minutes |
| **Shamil** | شامل ("comprehensive") | XL: new product or platform | Structured interview | Research → options → draft → critic → revise | Rolling wave: bricks for cycles 1–2, rest at feature level | Many minutes |

Modes are **data profiles** (limits, passes, model route, prompts), so a fifth mode can be added without code. `auto` picks by classification, and the user can override.

## 6.3 Clarification

- The Planner asks only **blocking** questions: ones whose answer changes the structure.
- Questions appear on the canvas as a node the user can answer, partly answer, or **skip**.
- On skip, or when the submitter is an agent with nobody to ask, the Planner picks the most reasonable reading and writes each choice into `assumptions`. Assumptions are shown at G1.

## 6.4 Planner pipeline

```text
1. Read request + digests + capability summary (+ project state)
2. Clarify or assume
3. Frame: vision, outcomes, constraints, non-goals, risks
4. Asas first: decide what foundation the project needs (Pillar 0)
5. Decompose: pillars → features → stories → bricks
6. Engineer bricks: deliverable, acceptance + checks, context pack, touch set, depends_on, risk, estimate
7. Critic pass (Mufassal, Shamil): a separate model call reviews for gaps, overlap, oversize bricks
8. Deterministic validation (the MIMAR validator, in Rust)
9. Fix errors; loop to 6 at most N times; otherwise return NeedsInput
10. Emit mimar.yaml as revision N
```

## 6.5 Asas: the foundation pillar

Your note, that design rules must be written first so no task waits or invents its own, becomes structure:

- **Pillar 0 "Asas"** holds bricks that produce the project's shared ground: `NASAQ.md` (project rules), coding conventions, folder layout, design tokens and theme, API and data contracts, error and logging conventions, and the test strategy.
- All Pillar 0 bricks go into **Wave 0**.
- Every other brick **implicitly depends on Wave 0** and gets the Asas outputs in its context pack automatically.
- Asas bricks are small and get a `review` gate, because every later brick inherits their decisions.
- For a tiny task in an existing project, Asas already exists, so no Pillar 0 work is added.

## 6.6 What the Planner does *not* decide

The Planner leaves these to Al-Muwazzi: which model, which Hiraf, which wave. It may add **hints** to a brick (`needs: [vision]`, `needs: [supabase]`, `suggested_role: designer`), and the Assigner treats them as requests, not orders.

## 6.7 Output

`mimar.yaml` (schema `mimar: 1`, as in the MIMAR method) with two additions:

```yaml
meta:
  rev: 7                      # revision number
  parent_rev: 6
  request: REQ-0007           # which request produced this revision
  mode: mufassal
  planner: { role: mukhattit@3, model: "<resolved model id>" }
  validator: { errors: 0, warnings: 2 }
```

---

# 7. Stage 2 — Al-Muwazzi (Assigner) and the MIMAR+ Document

## 7.1 Inputs

| Input | From |
|---|---|
| `mimar.yaml` at an approved revision | Stage 1 |
| Hirfa catalog (skills, tools, MCP servers, agents, rules) | Al-Warsha |
| Model registry: models reachable with the user's keys, prices, context limits, capabilities (`text`, `vision`, `tools`, `embed`, `image` = generates images), measured quality | Providers layer |
| Wasla catalog: which services are connected for this project | Wasla |
| Policy and budgets: caps, allowed providers, "local-only" flags | Project settings |

## 7.2 What it decides

**1. Difficulty per brick** (score 1–10), from:

| Factor | Low | High |
|---|---|---|
| Reasoning depth | Mechanical edit | Novel design, tricky algorithm |
| Blast radius | One file | Many files, shared interfaces |
| Context size | A few files | Large parts of the codebase |
| Novelty | Follows an existing pattern | No precedent in the project |
| Risk | Low | High or critical |
| Verification strength | Strong automated checks | Human judgment only |

**2. Model per brick**, by tier:

| Difficulty | Route | Typical use |
|---|---|---|
| 1–3 | `fast` / `cheap` | Docs, renames, simple tests, config |
| 4–6 | `balanced` | Ordinary feature code |
| 7–10 | `smart` | Architecture, security, complex logic |

Al-Muwazzi only picks from the **model pool**: models reachable with the user's keys, filtered by the user's `[pool]` setting, with tiers mapped by `[routes]` (§15.1). Bricks pinned by hand keep their model.

Rules on top: high or critical risk never goes below `balanced`; bricks needing images use a vision-capable model; `local-only` projects use only local models; each assignment has a **fallback list** and an **escalation rule** (for example, "after 2 failed attempts, move one tier up").

**3. The coordinator model (Al-Munassiq)** by project size and length:

| Plan size | Coordinator route |
|---|---|
| XS–S (≤ 10 bricks) | `balanced`, or none (single-agent run) |
| M (10–30) | `smart` |
| L–XL (30+ or long-running) | `smart` with the largest context window available |

**4. Hiraf per brick:** skills, tools, MCP servers, and the agent role. Matched from brick kind, hints, touch set, and Hirfa descriptions.

**5. Connections per brick:** which Wasla a brick needs (for example, `supabase` for a migration brick).

**6. Waves.** Computed by code, not by the model:

```text
Wave 0 = all Asas bricks
For the rest:
  1. Topological layers from depends_on
  2. Inside a layer, bricks with overlapping touch sets are split into different waves
     (or ordered, with an explicit dependency added)
  3. Cap each wave by max_parallel_agents and by review capacity
```

**7. Requirements for the environment:** the full list of runtimes, toolchains, Hiraf, connections, and services the plan needs. This is the bridge to Stage 3.

**8. Budget:** the sum of estimates against the caps. Over budget returns to G2 with options: cheaper routes, fewer bricks this cycle, or raise the cap.

## 7.3 When something can't be assigned

| Problem | Response |
|---|---|
| No Hirfa provides a needed capability | `NeedsInput`: suggest Hiraf to install, or mark the brick as needing a human |
| A connection is missing (for example, Supabase not linked) | Added to requirements; Stage 3 will prompt to connect |
| No reachable model meets a brick's needs | `NeedsInput`: add a provider key, or lower the requirement |
| The brick is too large or vague to assign | `SendBack` to the Planner with the reason |

## 7.4 MIMAR+ format

```yaml
# .nasaq/mimar/mimar-plus.yaml
mimar_plus: 1
meta: { rev: 3, plan_rev: 7, assigner: { role: muwazzi@2, model: "<resolved>" } }

coordinator:
  role: munassiq@1
  route: smart
  resolved: "<provider>/<model>"
  reason: "M-size plan, 24 bricks, 3 waves with parallel work"

budget:
  ai_cost_usd_cap: 20
  estimated_usd: 13.4
  per_brick_cap_usd: 3
  max_parallel_agents: 4

waves:
  - { id: W0, kind: foundation, bricks: ["0.1.1.1", "0.1.1.2", "0.2.1.1"] }
  - { id: W1, bricks: ["1.1.1.1", "2.1.1.1", "2.2.1.1"] }      # run in parallel
  - { id: W2, bricks: ["1.1.1.2", "2.1.1.2"] }
  - { id: W3, bricks: ["2.2.1.2"] }

assignments:
  "1.1.1.1":
    difficulty: { score: 8, factors: { reasoning: 3, blast: 2, risk: 3 } }
    agent: "hirfa:core-agents/implementer@1"
    model:
      route: smart
      resolved: "<provider>/<model>"
      fallback: ["<provider>/<model-b>"]
      escalate: { after_failures: 2, to: smart-max }
    hiraf: ["rust-conventions@1.2", "windows-secrets@0.3"]
    tools: ["fs.*", "shell.run", "tests.run"]
    mcp: []
    connections: []
    worktree: true                  # isolated Git worktree for parallel safety
    verifier: { agent: "hirfa:core-agents/reviewer@1", route: balanced, different_model: true }
    stale: false                    # true when the plan changed under this assignment

requirements:                       # consumed by Al-Muassis
  isolation: host                   # host | container (never lower than project setting)
  runtimes: { rust: "stable", flutter: "stable", node: "22", python: "3.12" }
  system_tools: ["git"]
  hiraf: ["rust-conventions@1.2", "windows-secrets@0.3", "core-agents@1"]
  mcp_servers: ["supabase"]
  connections: ["supabase"]
  services: []                      # e.g. local postgres for tests
  ports: []

unassignable: []                    # bricks that need user action, with reasons
```

MIMAR+ never copies plan content. It references bricks by code, so the two files can't disagree about what a brick *is*.

---

# 8. Stage 3 — Al-Muassis (Initializer) and Environment Setup

## 8.1 Principle: plan, approve, apply, verify

Al-Muassis works like an infrastructure tool:

1. **Detect** what already exists.
2. **Plan**: compute the difference between desired (`env.toml` + MIMAR+ requirements) and actual. Nothing is changed yet.
3. **Gate G3**: show the plan.
4. **Apply** step by step. Each step is idempotent and has its own check.
5. **Verify** and write `env.lock` and a readiness report.

Every step is a node on the canvas with a status. A failed step can be retried alone. The whole run can resume after a crash or reboot.

## 8.2 Steps for a new project

| # | Step | Details |
|---|---|---|
| 1 | Workspace | Confirm the project folder. All project data stays inside it. Reading or editing outside needs an explicit grant from the user, recorded in `project.toml`. |
| 2 | Git | `git init`, default branch, `.gitignore` (including `.nasaq/local/`), `.gitattributes` (line endings). Branch model: `main` + one branch or worktree per brick. |
| 3 | `.nasaq/` scaffold | Full folder layout (§12.2). |
| 4 | Isolation | Set up the chosen tier (§8.4). |
| 5 | Runtimes and toolchains | Detect, then install missing ones through the managed toolchain (uv Python, pinned Node) or guide the user for system tools (Flutter SDK, Rust, Docker). Record versions. |
| 6 | Hiraf | Install required Hiraf into Al-Warsha if missing; **pin versions** in `.nasaq/hiraf.lock`; build their locked environments from the shared cache. |
| 7 | Connections (Wasla) | For each required service: open the auth flow, store secrets in the keychain, write references and non-secret config to `connections.toml`, test the connection. |
| 8 | MCP servers | Write project MCP config, start each server once, list its tools, record health. |
| 9 | Project services | Optional local services the plan needs (for example, a test database), in containers. |
| 10 | Asas seed | Create `NASAQ.md` and placeholders for the Asas outputs that Wave 0 will fill. |
| 11 | Readiness check | Run the environment doctor: every requirement in MIMAR+ is checked. |
| 12 | Lock and baseline | Write `env.lock`. Make a baseline commit and checkpoint. |

## 8.3 Environment files

```toml
# .nasaq/env/env.toml  (desired state; committed)
[isolation]
tier = "host"                 # host | container

[runtimes]
rust = "stable"
flutter = "stable"
node = "22"
python = "3.12"

[hiraf]
required = ["core-agents@1", "rust-conventions@1.2"]

[connections]
required = ["supabase"]

[services.testdb]
image = "postgres:17"
ports = ["5433:5432"]
volume = "testdb-data"
```

```toml
# .nasaq/env/env.lock  (actual state; committed; machine-specific parts in local/)
[runtimes.rust]    version = "1.xx.x"  path_ref = "system"
[runtimes.node]    version = "22.x.x"  path_ref = "managed"
[hiraf."rust-conventions"]  version = "1.2.0"  hash = "sha256:…"
[connections.supabase]      status = "ok"  checked_at = "2026-12-20T08:10:00+03:00"
[readiness]  ok = true  report = "reports/readiness-0003.md"
```

## 8.4 Isolation tiers

| Tier | What it is | When |
|---|---|---|
| **Host** (default) | Project folder on the machine. Agent commands run in the OS sandbox (workspace write only, egress through the proxy). | Most projects |
| **Container** | Code and execution run in a container. | The user asks for isolation, untrusted code, or the plan requires it |
| **Remote** | A remote worker or VM. | Later phase |

Container tier details:

- **Detection first.** Docker or Podman present? On Windows, is WSL2 available? If not, G3 offers: install guidance, switch to Host tier, or cancel. NASAQ never silently downgrades isolation.
- **Volumes:**

| Volume | Holds | Lifetime |
|---|---|---|
| `workspace` | Project code. Bind-mounted from the project folder by default, so files stay visible on the host. A named volume is an option for speed on Windows. | Persistent |
| `data` | Databases and files that must survive rebuilds | Persistent |
| `cache` | Package caches (shared, read-mostly) | Persistent, disposable |
| container filesystem | Everything else | Disposable |

- **Image definition** lives in `.nasaq/env/container/` and is compatible with the `devcontainer.json` layout, so the same environment opens in other tools.
- **Secrets** are injected as environment variables when a process starts. They are never baked into an image or written to a volume.
- The plan can **raise** the tier (Host → Container). It can't lower what the user chose.

## 8.5 Continuous updating

"The environment is updated continuously" becomes three mechanisms:

1. **Drift check.** Before any new task, and on app start, compare `env.lock` with reality: versions, missing tools, expired tokens, stopped services. Results show as a badge on the project.
2. **Environment diff.** When a new task's MIMAR+ adds requirements, Al-Muassis plans only the difference (§9.5).
3. **Lock history.** Every change to `env.lock` is a revision, so "what changed since it last worked" has an answer.

## 8.6 Readiness report

The stage ends with a short report: each requirement, its status, and its evidence (version output, connection test). The project state becomes **ready**, and Wave 0 can be dispatched. That is the boundary of this plan.

---

# 9. Existing Projects: How a New Task Is Handled

## 9.1 Flow

```text
New task on project P
      │
      ▼
0. ISTILAM (delta)
   ├─ Open P; attach request REQ-N
   ├─ RECONCILE: Git state, uncommitted changes, plan state, in-flight bricks, env drift
   ├─ Analyze new sources
   └─ CLASSIFY the change (§9.2)
      │
      ▼
1. AL-MUKHATTIT (delta mode)
   ├─ IMPACT ANALYSIS: which pillars, features, files, and contracts are affected
   ├─ CONFLICT CHECK against in-flight bricks (touch sets)
   ├─ Write a PLAN REVISION: add or change nodes; never renumber
   └─ G1 shows a DIFF of the tree, not the whole plan
      │
      ▼
2. AL-MUWAZZI (delta mode)
   ├─ Assign only new or changed bricks; reuse project patterns
   ├─ Recompute waves around in-flight work
   └─ G2 shows added cost and any new requirements
      │
      ▼
3. AL-MUASSIS (diff mode)
   ├─ Fix drift first
   ├─ Plan and apply only NEW requirements
   └─ G3 only if something new is installed, connected, or needs a secret
      │
      ▼
   READY: new bricks join the queue
```

## 9.2 Change classification

| Type | Example | Handling |
|---|---|---|
| **Hotfix** | "Login crashes on empty password" | Lamha mode. One story under the affected feature. Fast lane: G1 and G2 auto-approve under policy. |
| **Addition to a feature** | "Add a warning at 80% of the spend cap" | New story or bricks under the existing feature. |
| **New feature** | "Add spend caps per key" | New feature under an existing pillar, or a new pillar. |
| **Change to existing work** | "Caps should be per project, not per key" | Affected bricks: `draft`/`ready` are edited; `in flight` are paused and reworked; `done` get **new** bricks that change the result. Done bricks are never rewritten. |
| **Scope change** | "Drop mobile support" | Nodes are marked `superseded` with a reason. Their codes are never reused. |
| **Foundation change** | "Switch the state library" | New Asas bricks; every brick that depended on the changed rule is flagged for review. Needs G1 with an impact list. |

**Size comes from the work, not the words** (ADR 0029). Intake counts what the request names and
touches: the files and folders it names, its top-level requirement items, product words in its prose
("platform", "from scratch", "rewrite"; code spans don't count), and the project's size (an existing
project of up to 20 files caps the size at M, up to 200 at L). Length alone lifts a request to L at
most, so a detailed request for a small change stays small. XS and S requests run in single-agent
mode (execution.md §8). A hotfix is planned as Lamha only when it is XS or S, and a high-risk request
moves up to Mufassal, never into Shamil. In someone else's repository (history, no NASAQ.md) the plan
has no Asas pillar unless the request changes the foundation, and G3 writes nothing outside `.nasaq/`.

## 9.3 Rules for plan revisions

- **Codes are permanent.** New nodes take the next free number. Removed nodes are marked `superseded`, never deleted.
- **A revision is a diff.** `rev N` records its parent and the request that caused it. The canvas can show any two revisions side by side.
- **Done is frozen.** A finished brick's record never changes. Fixes are new bricks that reference it (`follows: "1.2.1.3"`).
- **In-flight bricks are protected.** A new brick whose touch set overlaps an in-flight brick gets an automatic dependency on it, or the user is asked to choose.
- **The project's knowledge is reused.** Asas, conventions, build and test commands, and the code map feed the Planner, so a small task doesn't re-derive the project.

## 9.4 Delta assignment

- Only bricks that are new or changed (or whose inputs changed: model no longer reachable, Hirfa version unpinned) are assigned again. Others keep their assignment.
- Past results inform choices: if `balanced` models have failed on this project's FFI bricks, similar bricks start at `smart`.
- Waves are recomputed with in-flight bricks treated as fixed.

## 9.5 Environment diff

```text
Environment plan for REQ-0007
  ~ fix drift:    node 22.3 → 22.11 (lock says 22.11)
  + install:      Hirfa "stripe-tools@2.1"
  + connect:      Wasla "stripe"  (needs: API key → keychain)
  = unchanged:    rust, flutter, supabase, 6 Hiraf
```

Only `+` and `~` lines are applied. If nothing changes, Stage 3 finishes in seconds with no gate.

## 9.6 Adopting a repository NASAQ has never seen (case C)

1. **Read-only discovery:** languages, build systems, package managers, test commands, folder layout, existing instruction files (`AGENTS.md`, `CLAUDE.md`, `README`), CI config, `.env.example` (names only, never values).
2. **Proposed Asas:** NASAQ writes a draft `NASAQ.md` describing what it found. The user reviews it. Nothing in the repo is modified before approval.
3. **Environment detection, not installation:** use the project's own `.venv`, `node_modules`, and toolchain versions where they exist. `env.lock` records what was found.
4. **Baseline:** code index and a checkpoint.
5. **Empty plan:** the MIMAR tree starts with a single pillar per major area discovered, marked `rolling_wave`, so new tasks have a place to attach.
6. Continue as case B.

---

# 10. Hirfa: One Format for Skills, Plugins, MCP Servers, and More

## 10.1 Idea

Today these are separate concepts in most tools: skills, plugins, MCP servers, slash commands, hooks, agent definitions, rule files. In NASAQ they are **one package type, a Hirfa**, that declares what it *provides*.

## 10.2 Folder layout

```text
supabase-kit/
  hirfa.toml              # the manifest (required)
  README.md
  skills/                 # instruction folders loaded on demand
    migrations/SKILL.md
  tools/                  # Python or JS/TS tool packs (managed runtimes)
    pyproject.toml
    supabase_tools/…
  mcp/                    # MCP server definitions (no secrets)
    supabase.toml
  agents/                 # role definitions
    db-engineer.yaml
  commands/               # slash commands (prompt templates)
    new-migration.md
  hooks/                  # lifecycle scripts
    pre_commit.py
  rules/                  # conventions injected as context
    sql-style.md
  templates/              # project or file scaffolds
  themes/                 # design tokens
  tests/                  # the Hirfa's own tests
```

## 10.3 Manifest

```toml
# hirfa.toml
[hirfa]
id = "supabase-kit"
name = "Supabase Kit"
version = "1.4.0"
description = "Schema migrations, row-level security checks, and edge function helpers for Supabase projects."
authors = ["NASAQ"]
license = "MIT"
nasaq = ">=0.3"                      # compatible platform versions
keywords = ["supabase", "postgres", "migrations", "backend"]

[provides]
skills   = ["skills/migrations"]
tools    = ["tools"]                 # a tool pack; language detected from its files
mcp      = ["mcp/supabase.toml"]
agents   = ["agents/db-engineer.yaml"]
commands = ["commands/new-migration.md"]
readers  = ["readers/sql-dump.toml"]   # a Qari (§5.5)
hooks    = ["hooks/pre_commit.py"]
rules    = ["rules/sql-style.md"]

[requires]
connections = ["supabase"]           # Wasla providers this Hirfa needs
hiraf       = ["sql-basics@>=1"]     # other Hiraf
runtimes    = { python = ">=3.12" }

[permissions]                        # the most this Hirfa may ever do
fs_read   = ["${project}/**"]
fs_write  = ["${project}/supabase/**"]
network   = ["*.supabase.co"]
secrets   = ["supabase.service_key"] # by reference; resolved through Wasla
subprocess = false

[match]                              # helps Al-Muwazzi pick this Hirfa
brick_kinds = ["data", "code"]
touches     = ["supabase/**", "**/*.sql"]
needs       = ["supabase"]

[trust]
signature = "sigstore"               # verified on install
```

## 10.4 What each "provides" kind is

| Kind | What it is | How it runs |
|---|---|---|
| `skills` | Instructions plus optional scripts, loaded only when relevant | Text into context; scripts through the tool host |
| `tools` | Typed functions in Python or JS/TS | Sandboxed tool host with a locked environment |
| `mcp` | An MCP server definition: how to start or reach it, with secret *references* | Child process or remote endpoint |
| `agents` | A role: instructions, default route, tools, permissions, budgets | The agent runtime |
| `commands` | Prompt templates with arguments | Expanded into a message |
| `hooks` | Scripts on lifecycle events | Sandboxed; can block or annotate per policy |
| `rules` | Conventions and constraints | Injected into context by scope (path patterns) |
| `templates` | Scaffolds for projects or files | Used by Al-Muassis and bricks |
| `themes` | Design tokens | Read by design and UI bricks |
| `readers` | A Qari: file types, the reading steps it covers, local or model, cost hint (§5.5) | Called by intake and by `source_read`; tool-host sandbox for scripts |

The built-in roles (Mukhattit, Muwazzi, Muassis) are themselves shipped as a Hirfa, `core-agents`. That means they can be versioned, replaced, or forked like anything else.

## 10.5 MCP server definition (inside a Hirfa)

```toml
# mcp/supabase.toml
[server]
id = "supabase"
transport = "stdio"                           # or "http"
command = "npx"
args = ["-y", "@supabase/mcp-server-supabase@latest", "--project-ref", "${wasla.supabase.project_ref}"]

[server.env]
SUPABASE_ACCESS_TOKEN = "${secret:supabase.access_token}"   # a reference, never a value
```

The definition is shared and safe to publish. The values behind `${wasla…}` and `${secret:…}` come from the project's Wasla at start time.

## 10.6 Scopes, sharing, and pinning

| Scope | Where | Visible to |
|---|---|---|
| **Global** | Al-Warsha: `%LOCALAPPDATA%\NASAQ\warsha\hiraf\<id>\<version>\` (Linux: `~/.local/share/nasaq/warsha/hiraf/<id>/<version>/`) | All projects |
| **Project** | `<project>/.nasaq/hiraf/<id>/` | That project; committed with the repo |

- Several versions of a Hirfa can be installed side by side. Without a pin a project uses the newest
  (compared by number: 1.10.0 is newer than 1.9.0); a flat `<id>/hirfa.toml` (as `scripts/install`
  writes) counts as one more version.
- Each project **pins** exact versions and hashes in `.nasaq/hiraf.lock`. Updating a global Hirfa never changes an existing project until the user updates its lock. `nasaq hirfa verify` re-hashes each pinned version and reports a missing or edited one. A pinned version that isn't installed falls back to the newest and says so.
- A Hirfa can be **turned off** for every project (`<data>/warsha/warsha.toml`) or for one (its lock
  entry's `enabled`); the project's choice wins. An off Hirfa stays installed and listed but provides
  no skills, capabilities or connections.

**Status (M2):** built: `nasaq hirfa list|install|enable|disable|remove|pin|unpin|verify` and the
same engine commands for the desktop app. Installs come from a folder, a `.zip` (entry paths checked,
5000 files / 200 MB at most) or a Git URL (shallow clone). Not built yet: signatures (§10.8).
- **Shared:** Hirfa code, MCP server *definitions*, role definitions, tool environments (through the package cache).
- **Never shared:** secrets, connection bindings, project config values.

## 10.7 Compatibility imports

NASAQ can wrap existing formats in a generated `hirfa.toml`, so the existing ecosystem works on day one:

| Existing format | Import result |
|---|---|
| A skill folder with `SKILL.md` | Hirfa providing one skill; a folder of skill folders (or a `skills/` folder) becomes one Hirfa providing each, named after the folder. Built: `nasaq hirfa install <folder>` |
| An MCP server config (JSON) | Hirfa `mcp-<name>` per server, with secrets moved to Wasla. Built: `nasaq connect import <file>` reads `mcpServers` (Claude Desktop, Claude Code, Cursor) and `servers` (VS Code). Keys, tokens, `Authorization` headers and `${input:…}` become secret fields in the OS keychain. One capability `mcp.<name>` calls any of the server's tools by name (`tool = "*"`); `nasaq connect test <name>` lists the tools and writes them into its summary so any model knows what it can call |
| A NASAQ tool pack (`nasaq-tool.toml`) | Hirfa providing tools |
| `AGENTS.md` / `CLAUDE.md` | Rules in the project's Asas |

## 10.8 Lifecycle

`discover → verify signature → install → build environments → test → enable → pin (per project) → update → disable → remove`

Installing a Hirfa shows its permissions. Any later version that asks for **more** permissions needs fresh approval.

**Build environments** (built): a Hirfa's `python_packages` and `node_packages` go into one shared
environment per package set, per user (`<data>/warsha/envs/{py,node}/<hash>`), made with `uv` when it
is installed, else `venv` + `pip`, and `npm install --prefix` for Node. Every project reuses it;
nothing is installed system-wide or needs admin rights. `nasaq hirfa env` (engine: `prepare_hirfa_env`)
prepares them ahead of time; the first capability call that needs a missing package does it otherwise.
A package that fails is recorded and the rest stay installed.

## 10.9 Capabilities and methods: one job, several ways to do it

Everything the agent uses is a skill, big or small. A Hirfa says **what it can do** (a *capability*)
and **how** (one or more *methods*). NASAQ picks the method; the model never has to know which
library, script, service or model does the work. This keeps every skill usable with any model, and
lets a local script do what doesn't need a model at all (a white circle on green is a Pillow call,
not an image model). Decision record: [ADR 0014](../adr/0014-capabilities-and-methods.md).

```toml
# hirfa.toml
[[provides.capability]]
id = "image.create"
summary = "Make an image: shapes, charts and diagrams locally; pictures with a model."
input = "schemas/image-create.json"          # JSON Schema for the arguments

  [[provides.capability.method]]
  kind = "tool"                                # a typed tool: a script with a JSON schema
  run = "local"
  entry = "tools/draw.py"
  good_for = ["shapes", "charts", "diagrams", "icons"]

  [[provides.capability.method]]
  kind = "model"                               # asks for a model capability, never a model name
  run = "cloud"
  needs = "image"
  good_for = ["photos", "illustrations"]

[[provides.capability]]
id = "web.search"
summary = "Search the web and return results with links."

  [[provides.capability.method]]
  kind = "service"                             # an HTTP API through a Wasla connection
  run = "self"                                 # self-hosted (SearXNG)
  connection = "searxng"

  [[provides.capability.method]]
  kind = "mcp"                                 # a tool on an MCP server
  run = "cloud"
  connection = "tavily"
  tool = "search"

  [[provides.capability.method]]
  kind = "service"
  run = "cloud"
  connection = "brave-search"
  cost = "per_call"
```

**Method kinds**

| Kind | What runs | Example |
|---|---|---|
| `tool` | A script (Python or JS) with a JSON-Schema input, through the tool host | Draw shapes with Pillow, HTML to PDF, read a DOCX |
| `instructions` | A `SKILL.md` the model follows with the general tools | GitHub workflow, Supabase migrations |
| `service` | An HTTP API through a Wasla connection (keys from the keychain) | Brave Search, Stack Exchange API |
| `mcp` | A tool on an MCP server | Search built for agents, a vendor's docs server |
| `model` | A model **capability** (`text`, `vision`, `image`, `embed`), resolved by the model registry (§7.1) | Describe a photo, generate an illustration |
| `chain` | Methods in order, each on part of the job | Scanned PDF: text layer locally, then vision for pages without text |

**Picking a method** (code, not the model):
1. Drop methods that can't run: missing runtime or package, connection not set up, no model with the
   capability, or not allowed by the project's privacy setting (`sources.cloud = never | ask | allow`,
   §5.5) or permissions.
2. Prefer, in order: `run = "local"` → `"self"` → `"cloud"`; free → paid; the Hirfa's own order.
   `good_for` breaks ties when the request says what it's for. The user can pin a method per
   capability globally or per project (same two layers as other settings).
3. Run it. On failure, try the next method if the error is about the method (not the input), and say so.
4. Record what ran: capability, method, connection or model, cost, and why others were skipped
   (`capability.used` event), like role bindings do.

**What the model sees.** One typed tool per capability (`image_create`, `web_search`,
`document_read`, …) with the capability's input schema, plus a one-line summary in the capability
summary (§7). Weak models fill in fields instead of writing script command lines; strong models can
still load the `SKILL.md` for detail. The model registry gains the `image` capability (image
generation) beside `text`, `vision` and `embed`.

**Starter catalog** (built-in Hiraf; each row lists its methods in preference order):

| Capability | Methods |
|---|---|
| `document.read` (pdf, docx, txt…) | tool: text layer / python-docx → tool: OCR → model: `vision` for hard pages (a `chain`) |
| `document.write.pdf` | tool: HTML → PDF; tool: reportlab |
| `document.write.docx` | tool: python-docx (right-to-left Arabic) |
| `image.read` | tool: size, EXIF, OCR → model: `vision` |
| `image.create` | tool: Pillow/SVG for shapes, charts, icons → model: `image` |
| `web.page.create` | instructions + tool: HTML/CSS template, checked in a headless browser |
| `web.search` | service: SearXNG (self-hosted) → mcp: search built for agents → service: mainstream search API |
| `web.search.site` | service: Stack Exchange API; mcp: a vendor's docs server; `site:` filter through `web.search` |
| `web.fetch` | tool: fetch and extract readable text → model: `text` to summarise when asked |

---

# 11. Wasla: Connections and Secrets

## 11.1 The problem in the original design

"Pop the auth service, then save config data in the project folder" is the right experience with the wrong storage. Secrets in a project folder leak through Git, backups, and shared zips.

## 11.2 The model

| Piece | Where it lives | Contains |
|---|---|---|
| **Wasla provider** (shared) | A Hirfa or built-in manifest | How to authenticate with a service; which config fields exist |
| **Secret** | OS keychain (Windows Credential Manager; Secret Service on Linux) | Tokens, keys |
| **Connection binding** (per project) | `.nasaq/connections.toml` (committed) | Non-secret config + secret *references* |
| **Local overrides** | `.nasaq/local/` (git-ignored) | Machine-specific values |

```toml
# .nasaq/connections.toml   (safe to commit)
[supabase]
provider = "supabase"
project_ref = "abcd1234"
region = "eu-central-1"
url = "https://abcd1234.supabase.co"
secrets = { access_token = "keychain:nasaq/P-01J…/supabase/access_token",
            service_key  = "keychain:nasaq/P-01J…/supabase/service_key" }
environment = "development"          # dev keys are never used for production

[cloudflare]
provider = "cloudflare"
account_id = "…"
secrets = { api_token = "keychain:nasaq/P-01J…/cloudflare/api_token" }
```

## 11.3 Connect flow

1. A brick, Hirfa, or MCP server requires `supabase`.
2. Al-Muassis sees no binding and shows a **Connect Supabase** node on the canvas.
3. The user clicks it. NASAQ opens the provider's sign-in (OAuth or device flow) or a secure paste box for a key.
4. The secret goes straight to the keychain through the Rust layer. It is never held in the UI layer or written to disk.
5. Non-secret config is written to `connections.toml`.
6. A test call confirms the connection. The node turns green.

After that, whenever the backend is needed, config and secrets are there, with no repeated prompts.

## 11.4 Using secrets

- Injected as environment variables or temporary files **only into processes that declared the need** (a Hirfa's `[permissions].secrets`).
- Works the same in Host and Container tiers.
- Redacted from logs, model context, and artifacts.
- Scoped per project and per environment (development, staging, production).
- A teammate who clones the project gets `connections.toml` and is prompted to connect with **their own** credentials.

---

# 12. Data Storage and Persistence

## 12.1 Principle

> **Files are the truth for what the project *is*. The database is the truth for what *happened*.**

| Kind of data | Canonical store | Why |
|---|---|---|
| Plan, assignments, env config, project rules, connections (refs) | **Files** in `.nasaq/` | Human-readable, editable, versioned in Git, portable |
| Events, runs, statuses, costs, gate decisions, traces | **SQLite** | Fast queries, append-only history, live updates |
| Secrets | **OS keychain** | Never on disk in plain form |
| Large blobs (source copies, reports, screenshots) | **Content-addressed store** | Deduplicated, referenced by hash |
| Hiraf, runtimes, package caches | **Al-Warsha** (global app data) | Shared across projects |

The daemon watches `.nasaq/` and indexes file changes into the database. If the database is lost, it is rebuilt from the files plus the event log backup.

## 12.2 Project folder

```text
<project>/
  NASAQ.md                       # project rules (part of Asas); committed
  .nasaq/
    project.toml                 # id, name, isolation, budgets, outside-folder grants
    requests/
      REQ-0001/ request.yaml · classification.yaml · questions.yaml
    sources/
      index.yaml                 # SRC ids, paths, hashes, kinds
      digests/SRC1.md …
      text/SRC1/page-004.md …    # extracted text per page or chunk, with method and confidence
    mimar/
      mimar.yaml                 # current plan
      mimar-plus.yaml            # current assignment overlay
      revisions/                 # plan-0007.yaml, plus-0003.yaml, with parent links
      bricks/                    # generated brick cards
      MIMAR.md                   # generated readable plan
    asas/                        # conventions, tokens, contracts (Wave 0 outputs)
    env/
      env.toml · env.lock
      container/                 # image definition (devcontainer-compatible)
      reports/readiness-0003.md
    connections.toml             # references only
    hiraf.lock                   # pinned Hirfa versions + hashes
    hiraf/                       # project-scoped Hiraf
    mcp.toml                     # which MCP servers are enabled for this project
    policy.toml                  # permissions
    canvas/layout.json           # node positions, groups, viewport
    local/                       # git-ignored: machine paths, caches, UI state
  src/ …                         # the project's own code
```

Default location for new projects: `~/NasaqProjects/<slug>/` (on Windows, `%USERPROFILE%\NasaqProjects\`), changeable per project or globally.

## 12.3 Global app data

```text
%LOCALAPPDATA%\NASAQ\
  db\nasaq.sqlite                # projects registry, providers, roles, settings
  db\projects\<id>.sqlite        # events, runs, statuses, costs for one project
  warsha\
    hiraf\<id>\<version>\        # installed Hiraf
    registry.sqlite              # search index over Hirfa descriptions
  runtimes\ cache\ envs\         # managed Python/Node and package caches
  cas\                           # content-addressed blobs
  shadow\<project-hash>\         # checkpoint shadow repos
  logs\
```

On Linux the same tree follows the XDG base directories: data under `$XDG_DATA_HOME/nasaq/` (default `~/.local/share/nasaq/`), caches and runtimes under `$XDG_CACHE_HOME/nasaq/`, settings under `$XDG_CONFIG_HOME/nasaq/`. All paths come from `nasaq-platform`'s `KnownPaths`, never hard-coded.

## 12.4 Core database tables

| Table | Holds |
|---|---|
| `projects` | id, path, name, state, isolation tier |
| `requests` | id, project, submitter, state, mode, timestamps |
| `events` | Append-only: `seq`, `project`, `request`, `stage`, `node`, `type`, `payload`, `ts`. The canvas and all history come from here. |
| `artifacts` | kind, path, hash, revision, produced by which stage run |
| `revisions` | document, rev, parent, author (human or role), request, patch |
| `stage_runs` | stage, request, state, started, ended, model, cost |
| `gates` | gate, request, decision, decided by, comment |
| `nodes` | Indexed copy of plan nodes with live status for fast canvas queries |
| `env_steps` | step, state, evidence |
| `connections` | provider, project, status, last checked (no secrets) |
| `costs` | per model call: tokens, cost, role, brick |

## 12.5 Event examples

```json
{"seq":101,"type":"request.received","request":"REQ-0007","submitter":"user:ibrahim"}
{"seq":104,"type":"source.analyzed","source":"SRC2","kind":"pdf","requirements":9}
{"seq":110,"type":"stage.started","stage":"plan","mode":"mufassal"}
{"seq":118,"type":"plan.node.added","node":"3.1.1.2","node_type":"brick"}
{"seq":131,"type":"gate.opened","gate":"G1","plan_rev":7}
{"seq":132,"type":"gate.decided","gate":"G1","decision":"approve","by":"user:ibrahim"}
{"seq":150,"type":"assign.brick","node":"3.1.1.2","route":"balanced","wave":"W2"}
{"seq":171,"type":"env.step.done","step":"connect:supabase","evidence":"cas://…"}
{"seq":180,"type":"request.ready","request":"REQ-0007"}
```

Because every state change is an event, three things come for free: the live canvas, **replay** ("show me how this plan was built"), and audit.

## 12.6 Durability

- SQLite in WAL mode; events written before state changes are acknowledged.
- Each stage run checkpoints after every step, so a crash resumes mid-stage.
- Files are written atomically (write to temp, then rename).
- Before any schema migration, an automatic backup is taken.

---

# 13. Document Editing, Revisions, and AI Edits

The user can open MIMAR and MIMAR+ from the canvas and change them three ways.

| Way | How it works |
|---|---|
| **Direct edit** | Click a node; edit fields in a side panel (title, acceptance, touch set, risk, model). Or open the YAML. |
| **Ask the AI** | Select one or more nodes and type an instruction: "split this brick in two," "make this cheaper," "add offline support to this feature." |
| **Structural edit on the canvas** | Drag a brick to another story or wave; draw a dependency edge; delete a node. |

All three produce the same thing: a **patch** against the current revision.

```text
edit (human or AI) → patch → validator → preview diff → accept → new revision → events → canvas updates
```

Rules:

- **AI edits are always proposals.** They show as a diff (added, changed, removed nodes) and apply only when accepted.
- **The validator runs on every patch.** A patch that breaks the rules (a dependency loop, autonomy above the risk limit) is saved as a draft with its errors shown, never as the live plan.
- **Derived data updates itself.** Changing a brick marks its assignment `stale`; Al-Muwazzi re-runs for just those bricks; waves are recomputed; if requirements changed, an environment diff appears.
- **Frozen states.** Bricks that are in flight or done can't be edited directly (§9.3).
- **Every revision has an author** (a person or a role with its model), a parent, and a reason. Any revision can be restored.
- **Conflicts.** If the file changed on disk (an editor, a Git pull) while a patch was open, the patch is rebased; overlapping changes are shown for the user to choose.

---

# 14. Al-Lawha: The Live Canvas

## 14.1 What it is

One endless, zoomable, interactive board per project that shows the whole pipeline as it happens: the task arriving, sources being read, the plan branching out, models being assigned, the environment coming up, and later the bricks being built. It is the main screen of the desktop app, not a side view.

## 14.2 Layout

```text
 time / pipeline direction ───────────────────────────────────────────────────────────────►

 ┌─ ISTILAM ───────┐   ┌─ AL-MUKHATTIT ──────────────────────┐   ┌─ AL-MUWAZZI ─────────┐   ┌─ AL-MUASSIS ────────┐
 │ ● REQ-0007      │   │            ┌─ 1.1 Feature ─┬ 1.1.1 ● │   │ W0  ● ● ●            │   │ ✔ workspace         │
 │ ├ SRC1 spec.pdf │──►│  Pillar 1 ─┤               └ 1.1.2 ● │──►│ W1  ● ● ● ●  parallel│──►│ ✔ git               │
 │ ├ SRC2 theme    │   │            └─ 1.2 Feature ─ 1.2.1 ●  │   │ W2  ● ●              │   │ ◐ runtimes          │
 │ └ ? 2 questions │   │  Pillar 2 ─── 2.1 Feature ─ …        │   │ coordinator: smart   │   │ ○ connect supabase  │
 └─────────────────┘   └──────────◆ G1──────────────────────-─┘   └──────────◆ G2────────┘   └─────────◆ G3────────┘
```

Two views of the same data, switchable:

- **Flow view** (above): stages left to right; the plan as a branching tree; waves as lanes. In execution, each brick's branch is drawn like a Git graph: branching off, progressing commit by commit, and merging back.
- **Tree view:** the MIMAR hierarchy alone, for editing structure.

## 14.3 Node types and states

| Node | Shows |
|---|---|
| Request | Text, submitter, mode, state |
| Source | File, kind, digest, number of requirements found |
| Question | Clarification with answer / skip |
| Stage | Role name, model in use, live activity text, cost so far |
| Pillar / Feature / Story | Title, progress roll-up of its children |
| Brick | Title, kind, risk, wave, assigned model, state |
| Gate | What is waiting for approval |
| Wave | Lane with its bricks |
| Env step | Step, state, evidence link |
| Connection | Service, state, **Connect** button |
| Revision marker | Where the plan changed, and why |

| State | Look |
|---|---|
| Pending | Grey outline |
| In progress | Animated accent ring; streaming text preview |
| Waiting for you | Amber, pulsing; counts in the top bar |
| Done | Solid green tick |
| Failed | Red, with the error on hover |
| Blocked | Striped; links to what blocks it |
| Stale | Dashed outline (assignment out of date) |
| Superseded | Faded, struck through |

States always carry an icon as well as a color, for accessibility.

## 14.4 Interactions

- **Pan and zoom** without limits; minimap; "fit all"; "follow live" mode that keeps the active node in view.
- **Semantic zoom:** far out shows stages and pillars as blocks with progress; mid zoom shows features and stories; close zoom shows brick details.
- **Click a node** to open the side panel: details, the related document section, history, cost, evidence.
- **Edit in place** or **ask the AI** on a selection (§13).
- **Approve gates** directly on the gate node.
- **Draw dependencies** by dragging between bricks; **drag bricks** between waves (the validator rejects illegal moves on the spot).
- **Filter and highlight:** by state, wave, model, risk, role, request.
- **Search** jumps to any node.
- **Time scrubber:** replay the project from the event log, or step back to see the plan at an earlier revision.
- **Compare revisions:** added nodes glow green, removed red, changed amber.
- **Arabic and English**, with the flow direction mirrored in RTL while code and codes stay LTR.

## 14.5 How it works technically

| Concern | Approach |
|---|---|
| Data | The canvas subscribes to the project's event stream from the daemon and keeps a view model of nodes and edges. On open, it loads a snapshot, then applies new events. |
| Layout | Computed in Rust (layered graph layout for the flow, tidy tree for the hierarchy) and sent over FFI. Incremental: new nodes are placed without moving existing ones more than needed. Manual positions are stored in `canvas/layout.json` and respected. |
| Rendering | One Flutter `CustomPainter` layer for edges and simple nodes; real widgets only for nodes near the viewport at close zoom. Viewport culling through a spatial index. Text cached as pictures by zoom level. |
| Scale target | 5,000 nodes at 60 frames per second on a mid-range Windows laptop. |
| Live feel | New nodes animate in from their parent; edges draw as dependencies are added; the active stage node streams the model's current activity as short text. |
| Extensibility | Node types register a renderer and a side-panel builder, so later layers (execution, verification) add their nodes without touching the canvas core. |

## 14.6 Build order for the canvas

| Step | Adds |
|---|---|
| C1 | Pan/zoom surface, static nodes and edges, culling, minimap |
| C2 | Live event subscription; request, source, and stage nodes |
| C3 | MIMAR tree rendering, semantic zoom, side panel (read-only) |
| C4 | Gates, questions, approve/answer on canvas |
| C5 | Editing: fields, drag, dependency drawing, AI edit proposals with diff |
| C6 | Waves and assignment overlay; env steps and connection nodes |
| C7 | Time scrubber, revision compare, filters, RTL polish |

---

# 15. Agent Roles and Model Binding

A branded role is a **configuration that points at a model route** by default. The user can bind any role to a specific model instead (§15.1). Either way it resolves to an actual model at run time, based on the keys the user has.

```yaml
# core-agents Hirfa: agents/mukhattit.yaml
id: mukhattit
version: 3
display: { en: "Al-Mukhattit", ar: "المخطِّط" }
purpose: "Turn a task and its sources into a validated MIMAR plan."
instructions_ref: prompts/mukhattit.md
model:
  by_mode:
    lamha:    { route: fast }
    mujaz:    { route: balanced }
    mufassal: { route: smart }
    shamil:   { route: smart, critic: { route: smart, different_model: true } }
  fallback: [route:balanced]
output: { schema: mimar.v1, strict: true }      # structured output, validated
tools: [sources.search, sources.read, code.map, warsha.summary, ask_user]
permissions_profile: read-only
budgets: { max_cost_usd: 3, max_turns: 40 }
```

| Role | Default route | Tools | Writes |
|---|---|---|---|
| Al-Mukhattit | By mode: `fast` → `smart` | Read sources, read code map, ask user | `mimar.yaml` |
| Al-Muwazzi | `balanced` (mostly rules and scoring; the model handles matching and edge cases) | Read catalog, read model registry | `mimar-plus.yaml` |
| Al-Muassis | `balanced` (mostly deterministic steps; the model diagnoses failures) | Env detection, install, connect, with approval | `env.toml`, `env.lock` |

Design notes:

- **Routes, not model names, in configs.** Mapping `smart → <whatever is best among the user's keys>` lives in one place and can be changed by the user. When a stronger model appears, only the mapping changes.
- **Much of each role is plain code.** The validator, wave computation, budget math, environment detection, and diffing are deterministic. The model is used where judgment is needed. This keeps the pipeline cheap, fast, and repeatable.
- **Every output is schema-checked.** A role that returns an invalid document gets the errors back and retries a limited number of times.
- **Recorded on every artifact:** role version and resolved model, so results can be compared across models later.

## 15.1 You choose each role's model

Every role (Al-Mukhattit, Al-Muwazzi, Al-Muassis, and later Al-Munassiq, Al-Banna, Al-Mudaqqiq) has a
**model binding** that the user sets and can change at any time. A binding is either a specific model or a
route:

```toml
# config.toml (global)                     # .nasaq/project.toml can override any line
[roles]
mukhattit = "anthropic:claude-opus-5-5"     # a specific model: provider:model
muwazzi   = "anthropic:claude-opus-5-5"
muassis   = "route:balanced"               # or a route, resolved from the routes below
# a role left out uses its default from core-agents (the table above)

[roles.mukhattit.by_mode]                  # optional: a different model per planning mode
lamha = "openrouter:google/gemini-3-flash"

[routes]                                   # what the routes mean for this user
fast     = "groq:llama-4-scout"
balanced = "anthropic:claude-sonnet-5-5"
smart    = "anthropic:claude-opus-5-5"

[pool]                                     # models Al-Muwazzi may give to bricks
allow = ["anthropic:*", "openrouter:deepseek/*", "ollama:*"]
deny  = ["openrouter:*:free"]
```

Rules:

- **Order of precedence:** the request (`--role-model muwazzi=…`) → the project → the global config → the
  role's default route. The resolved model and where the choice came from are recorded on the artifact.
- **Only models you can reach.** A binding must point at a model reachable with your keys (or a local
  model). If it isn't, the role falls back along its fallback list and the run shows which model it used
  and why; nothing switches silently.
- **The role's model and the bricks' models are separate.** Al-Muwazzi running on Claude Opus *decides*
  which model each brick in the MIMAR plan gets; it picks from the **pool**: models reachable with your
  keys, filtered by `[pool]`. The difficulty tiers in §7.2 map to `[routes]`, and the hard rules stay in
  code: capability needs (`vision`), `local-only`, budget caps, and the pool itself. The model may only
  choose inside what the code allows.
- **You can override any brick.** In MIMAR+ (canvas, plan view or `mimar-plus.yaml`) a brick's model can be
  pinned by hand; Al-Muwazzi keeps the pin on later runs and only warns if it breaks a rule.
- **Critics stay independent.** Where a role uses a critic (`shamil` mode, Al-Mudaqqiq), `different_model:
  true` is checked against the resolved models, not the binding text.
- **Changing a binding is a recorded event,** so the hub and canvas show "Al-Muwazzi: Sonnet → Opus, 20 Dec"
  and old results stay comparable.

**Where it's set:**

| Front end | How |
|---|---|
| Terminal | `nasaq role list`, `nasaq role set muwazzi anthropic:claude-opus-5-5`, `nasaq role reset muwazzi`, `nasaq route set smart …`; `/role` opens a picker with the reachable models |
| Desktop | Roles screen: one card per role with a model dropdown (reachable models only), its fallback, and cost so far |
| Hub | The Roles page shows each role's current model |

---

# 16. Build Plan up to Initialization

Each milestone ends with something usable, and each one only needs the milestones before it. Durations are rough guides for a small senior team and should be re-estimated after M1.

## M0 — Kernel *(≈ 3–4 weeks)*

| Deliverable | Notes |
|---|---|
| Rust workspace; `nasaq-domain`, `nasaq-storage`, `nasaq-events`, `nasaq-projects`, `nasaq-platform` (Windows and Linux backends) | |
| `nasaqd` daemon with local IPC; event stream | |
| `Stage` trait and pipeline engine (with a dummy stage) | |
| `nasaq` CLI: run in any folder; permission modes incl. `--skip-permissions`; tool rules; brand colours; install scripts | Done early (§3.4) |
| `nasaq` CLI: `project new/list/open` | |
| Flutter shell (Windows and Linux) connected over FFI; Arabic and English; brand tokens from `brand/` | |
| Canvas C1 | Static board |

**Exit:** create a project from CLI and desktop; events from a dummy stage appear live in both.

## M1 — Providers and role runner *(≈ 3 weeks)*

| Deliverable |
|---|
| Paste-a-key onboarding; keychain storage; provider manifests (OpenAI, Anthropic, Gemini, OpenRouter, OpenAI-compatible, local) |
| Model gateway with streaming and structured output |
| Model registry (reachable models, prices, limits, capabilities: `text`, `vision`, `embed`); route mapping |
| Role runner: load a role config, call the model, validate output against a schema, retry |
| Role model bindings (§15.1): `[roles]`, `[routes]`, `[pool]` in global and project config; `nasaq role` and `nasaq route` commands; `/role` picker; fallbacks recorded |
| Cost tracking per call |

**Exit:** paste a key, run a test role that returns schema-valid output, see its cost.

## M2 — Al-Warsha, Hirfa, Wasla *(≈ 4 weeks)*

| Deliverable |
|---|
| `hirfa.toml` schema and loader; install, enable, disable, remove; side-by-side versions |
| Importers: `SKILL.md` folders, MCP JSON configs |
| Search index and **capability summary** |
| Project pinning (`hiraf.lock`) |
| `core-agents` Hirfa with the three roles |
| Wasla: provider manifests, connect flow (paste key + OAuth/device flow), `connections.toml`, test calls |
| MCP client: start a server from a definition, list tools, health |
| Toolchain screen in the desktop |

**Exit:** install a Hirfa that provides a skill and an MCP server; connect a service; start the server with the secret injected from the keychain; confirm that no secret appears in any file.

## M3 — Istilam (Intake) *(≈ 3 weeks)*

| Deliverable |
|---|
| Request model; human and agent submitters; CLI `nasaq task "<text>" --attach …` and a desktop composer |
| Project shell creation; default `NasaqProjects` folder |
| Source ingest; `SRC` index; digests |
| Qurra (§5.5), in this order: text-like files (built in) → PDF text layer (built in) → images (built in) → OCR step (local engine, optional) → `vision` step through the model registry |
| `sources.cloud` setting (never / ask / allow), gate G0 for `ask`, reading budget; method, cost and confidence recorded per source |
| Agent tools `source_read` and `source_search` |
| Later in M3 if time allows: Office documents and spreadsheets |
| Classification (size, risk, type) and mode selection |
| Canvas C2 |

**Exit:** drop a task with a PDF and a theme file; watch the request and source nodes appear with digests and extracted requirements. With `sources.cloud = never`, a scanned page is read by local OCR or flagged, and nothing leaves the computer.

## M4 — Al-Mukhattit and MIMAR *(≈ 5–6 weeks)*

| Deliverable |
|---|
| `nasaq-mimar`: schema types, **validator in Rust** (port of the reference `mimar.py`, with the same test cases), renderers (MIMAR.md, brick cards, CSV, Mermaid) |
| Four planning modes as data profiles |
| Clarification flow with skip and recorded assumptions |
| Asas (Pillar 0) generation |
| Critic pass for Mufassal and Shamil |
| Revisions and patches; gate G1 |
| Canvas C3–C5: tree, side panel, editing, AI edit proposals |

**Exit:** a task becomes a validated MIMAR plan on the canvas; the user edits a brick by hand, asks the AI to split another, reviews the diff, and approves G1. Zero validator errors on a set of 20 benchmark tasks across the four modes.

## M5 — Al-Muwazzi and MIMAR+ *(≈ 4 weeks)*

| Deliverable |
|---|
| Difficulty scoring; route selection with fallback and escalation |
| Hirfa and connection matching |
| Coordinator selection |
| **Wave computation** (deterministic) with touch-set conflict handling |
| Budget check; `requirements` block; `unassignable` handling; send-back to Planner |
| Stale tracking when the plan changes |
| Gate G2; canvas C6 (waves, assignment overlay) |

**Exit:** an approved plan gets a MIMAR+ with waves on the canvas; changing one brick re-assigns only that brick; an over-budget plan offers cheaper options.

## M6 — Al-Muassis and environment setup *(≈ 5–6 weeks)*

| Deliverable |
|---|
| Detection of runtimes, tools, Docker/Podman, WSL2 |
| Environment plan (dry run) and step-by-step apply; resume after crash |
| Git init and branch model; `.nasaq/` scaffold; Asas seed |
| Managed runtime installs (uv Python, pinned Node) with the shared cache |
| Hirfa install and pin; connection prompts on canvas; MCP start and test |
| Isolation: Host tier with OS sandbox; Container tier with volumes and devcontainer-compatible definition; fallback flow when Docker is absent |
| `env.toml`, `env.lock`, readiness report; gate G3 |
| Canvas: env steps and connection nodes |

**Exit:** on a clean Windows 11 machine and a clean Ubuntu LTS machine, a new task goes from text to a **ready** project (folder, Git, plan, assignments, runtimes, a connected backend, a running MCP server, a green readiness report), with three approvals and no manual configuration.

## M7 — Existing projects and adoption *(≈ 4 weeks)*

| Deliverable |
|---|
| Reconcile and drift check |
| Change classification; impact analysis; conflict check with in-flight bricks |
| Planner delta mode; plan diff at G1 |
| Delta assignment; environment diff |
| Adoption of an unknown repository: discovery, proposed Asas, environment detection |
| Canvas C7: time scrubber, revision compare, filters |

**Exit:** on an existing project, a hotfix request reaches ready in under a minute with auto-approved gates; a new-feature request shows a plan diff and an environment diff; an unknown repository is adopted without any file being changed before approval.

## After M7 — Execution (M8–M11)

Al-Munassiq, Al-Banna and Al-Mudaqqiq, from a ready project to verified, reviewed and merged work, are
specified in [execution.md](execution.md) and built: M8 one brick end to end, M9 the coordinator with
waves and parallel builders, M10 delivery, the review queue and the run report. M11 (hardening:
container-tier execution, permanent security tests, long-running cycles) is next. It replaces the
parked milestone X.

## Cross-cutting, from M0 onward

| Area | Practice |
|---|---|
| Testing | Unit and property tests per crate; golden files for every artifact format; scripted end-to-end runs with a mock model; canvas golden tests in LTR and RTL |
| Security | Automated scan for secrets in files, logs, and the database on every CI run; Hirfa signature checks; source content treated as untrusted |
| Platforms | Windows and Linux required on every change (build, tests, conformance). macOS later |
| Evaluation | A fixed set of benchmark tasks (new project, hotfix, feature, adoption) run on every release to track plan quality, cost, and time to ready |
| Docs | Schemas published for `request`, `mimar`, `mimar_plus`, `hirfa`, `env`, `connections`, and events |

## Overall definition of done for this plan

1. A human or an AI agent can submit a task, with files, to a new or existing project.
2. The task becomes a validated MIMAR plan in a mode that fits its size, with questions the user may skip.
3. The plan gets a MIMAR+ with a model, Hiraf, and wave for every brick, inside the budget.
4. The project folder, Git, runtimes, Hiraf, connections, MCP servers, and isolation are set up and verified.
5. Secrets exist only in the OS keychain.
6. Every step is visible live on Al-Lawha, editable where it should be, and replayable.
7. Each layer can be used and tested without the layers above it.

---

# 17. Open Decisions

These choices change the build and are yours to make. Each has a default so work isn't blocked.

| # | Decision | Default in this plan |
|---|---|---|
| 1 | Brand names (Mukhattit, Muwazzi, Muassis, Hirfa, Warsha, Wasla, Lawha) | As listed in §2 |
| 2 | Is G2 (assignment) a separate gate, or merged into G1 for small tasks? | Separate, auto-approved when under budget and nothing is missing |
| 3 | Container workspace: bind mount (files visible on host) or named volume (faster on Windows)? | Bind mount, with named volume as an option |
| 4 | Should `.nasaq/` be committed to the project's Git by default? | Yes, except `.nasaq/local/` |
| 5 | Can AI-agent submitters trigger installs and connections, or only humans? | Agents can request; a human approves G3 |
| 6 | Where do Asas outputs live: `.nasaq/asas/` or the project's own `docs/`? | `.nasaq/asas/`, with `NASAQ.md` at the project root |
| 7 | Hirfa distribution before a registry exists: Git URLs and local folders only? | Yes: local folder, zip, or Git URL, with signature check when present |

---

**نَسَق — order from many minds.**
