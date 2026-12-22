<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="brand/assets/logo/nasaq-lockup-en-on-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="brand/assets/logo/nasaq-lockup-en-on-light.svg">
    <img src="brand/assets/logo/nasaq-lockup-en-on-light.svg" alt="NASAQ" width="320">
  </picture>
</p>

<h3 align="center">A model-agnostic agent platform that plans, builds, verifies and delivers your task, with you at every gate.</h3>

<p align="center">
  <a href="https://github.com/Mohammed-A-Alharbi/nasaq/actions/workflows/ci.yml"><img src="https://github.com/Mohammed-A-Alharbi/nasaq/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/Mohammed-A-Alharbi/nasaq" alt="MIT licence"></a>
  <a href="https://github.com/Mohammed-A-Alharbi/nasaq/releases"><img src="https://img.shields.io/github/v/release/Mohammed-A-Alharbi/nasaq?include_prereleases&sort=semver" alt="Latest release"></a>
  <img src="https://img.shields.io/badge/platforms-Windows%20%7C%20Linux-informational" alt="Platforms: Windows | Linux">
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#quick-start">Quick start</a> ·
  <a href="#how-a-task-moves">How it works</a> ·
  <a href="#benchmarks">Benchmarks</a> ·
  <a href="apps/cli/README.md">CLI guide</a> ·
  <a href="docs/README.md">Docs</a>
</p>

---

NASAQ is a Rust engine with a terminal app (`nasaq`) and a Flutter desktop app on top of it. Use it as
a coding agent in any folder, or hand it a task and let six roles take it from a request to a pull
request: they plan it, give each piece a model, prepare the environment, build in parallel Git
worktrees, verify on a different model, and wait for you at four gates.

## Why NASAQ

- **Any model, any mix.** All Claude, all OpenAI-style, all local, or a different model per role. Paste
  a key and the provider is detected; routes you haven't set (`fast`, `balanced`, `smart`) are filled
  from the models you connected. Anthropic, OpenAI, Google Gemini, OpenRouter, Groq, xAI, DeepSeek,
  Mistral, Ollama, LM Studio and any OpenAI-compatible server are defined out of the box
  ([`providers/`](providers/)).
- **A planned, gated pipeline instead of one long chat.** A task becomes a validated
  [MIMAR](docs/plan/mimar.md) plan of small *bricks*. Code schedules, checks and computes; the model
  proposes. Small requests skip the coordinator and run as one unit (single-agent mode).
- **Policy lives outside the model.** Permission modes, deny rules, a command guard, touch sets and
  gates are enforced by the engine. An agent can't grant itself permissions, approve its own gate, or
  review its own work; the reviewer always runs on a different model from the builder.
- **Your keys, your machine.** Secrets stay in the OS keychain (Windows Credential Manager, Linux Secret
  Service). A per-project privacy setting decides what may leave the computer.

## How a task moves

```mermaid
flowchart LR
    T([Task + files]) --> I[Istilam<br/>intake]
    I --> P[Al-Mukhattit<br/>plan]
    P --> G1{{G1<br/>approve plan}}
    G1 --> A[Al-Muwazzi<br/>assign models, waves, budget]
    A --> G2{{G2<br/>approve assignment}}
    G2 --> E[Al-Muassis<br/>set up environment]
    E --> G3{{G3<br/>approve environment}}
    G3 --> R

    subgraph R [Al-Munassiq runs the plan in waves]
        direction LR
        B[Al-Banna<br/>builds a brick<br/>in its own worktree] --> V[Al-Mudaqqiq<br/>verifies in a clean checkout,<br/>reviews on another model]
        V -. send back .-> B
    end

    R --> Q[Review queue<br/>you approve or send back]
    Q --> G4{{G4<br/>delivery}}
    G4 --> PR([Pull request<br/>or local merge])
```

| Role | Arabic | What it does | Command | Gate |
|---|---|---|---|---|
| Istilam | استلام | Reads the request and its files on your machine, flags injected instructions, sizes the task | `nasaq task` | |
| Al-Mukhattit | المخطِّط | Plans the task as a MIMAR plan, checked by the validator | `nasaq plan` | G1 |
| Al-Muwazzi | الموزِّع | Gives each brick a model, Hiraf and a wave, within the budget | `nasaq assign` | G2 |
| Al-Muassis | المؤسِّس | Plans and applies only what this computer and folder are missing | `nasaq env` | G3 |
| Al-Munassiq | المنسِّق | Runs the plan in waves, merges in order, keeps the budget, recovers after a crash | `nasaq run` | G4 (`nasaq deliver`) |
| Al-Banna | البنّاء | Builds one brick in its own Git worktree, inside its touch set | `nasaq run <brick>` | `approve_before` |
| Al-Mudaqqiq | المدقِّق | Runs the checks in a clean checkout, then reviews on a different model | `nasaq review` | `review`, `approve_after` |

Your branch moves only at G4. Each gate waits for you unless a policy you set lets it pass. Details:
[pipeline.md](docs/plan/pipeline.md) (intake to a ready project) and [execution.md](docs/plan/execution.md)
(run, build, verify, deliver).

## Install

NASAQ is installed from source for now (release archives are set up but not published yet).

**You need:** Windows or Linux (macOS later), [Rust](https://rustup.rs) (the toolchain is pinned in
`rust-toolchain.toml` and installed by rustup), Git, and an API key from one provider or a local model
(Ollama, LM Studio). On Linux the keychain needs a Secret Service, such as GNOME Keyring or KWallet,
running in your session. The desktop app also needs [Flutter](https://docs.flutter.dev/get-started)
with desktop support; NASAQ Hub needs Node.js.

**Windows** (PowerShell):

```powershell
git clone https://github.com/Mohammed-A-Alharbi/nasaq.git
cd nasaq
powershell -ExecutionPolicy Bypass -File scripts\install.ps1
```

**Linux** (bash):

```bash
git clone https://github.com/Mohammed-A-Alharbi/nasaq.git
cd nasaq
scripts/install.sh
```

Both run `cargo install --path apps/cli --locked`, which puts `nasaq` in `~/.cargo/bin`, and copy the
built-in skills from [`hiraf/`](hiraf/) into your library. `nasaq doctor` shows where your settings
and data live.

## Quick start

```bash
nasaq setup                     # the getting-started checklist, with the next command for each item
nasaq provider add              # paste any API key: the provider is detected, you pick a model
nasaq role list                 # the model each role uses now; change one with `nasaq role set`
cd ~/code/my-app && nasaq       # an interactive session in this folder
```

`nasaq setup` checks a model, a reachable model for each role, skill packages, web search, tools
(git, Python, Node) and a first project (`nasaq project new "My app"`). In a session, `/` opens the
commands and Shift+Tab changes the permission mode (`plan`, `ask` by default, `auto`, `bypass`).

```bash
nasaq -p "fix the failing test"           # answer once and exit, for scripts and CI
git diff | nasaq -p "review this diff"    # piped text is added to the prompt
nasaq -c                                  # continue the last conversation here (-r to choose)
nasaq route set smart anthropic:claude-opus-5-5
nasaq role set mudaqqiq route:smart       # the verifier on the smart route, for every project
```

### A first run, end to end

In a project under Git, with a provider connected (the same commands in PowerShell and bash):

```text
nasaq task "Add spend caps per API key" -a docs/spec.md   # Istilam: the request and its sources
nasaq plan                      # Al-Mukhattit drafts the plan; read it with `nasaq plan show --tree`
nasaq plan gate approve         # G1
nasaq assign                    # Al-Muwazzi: models, Hiraf and waves, within the budget
nasaq assign gate approve       # G2
nasaq env plan                  # Al-Muassis: what is missing here
nasaq env approve               # G3
nasaq env apply                 # set it up; ends with a readiness report
nasaq run --dry-run             # waves, lanes, budget and checks; writes nothing
nasaq run                       # build in waves; Ctrl+C only stops following (`nasaq run attach`)
nasaq review                    # bricks waiting for you, with their diff and evidence
nasaq run report                # first-pass yield, cost and review minutes against the estimates
nasaq deliver --pr              # G4: a pull request with the report (or --merge)
```

`nasaq flow "…"` does intake to environment in one go and stops at each gate that waits for you. The
full walkthrough: [apps/cli/README.md](apps/cli/README.md#build-a-plan-end-to-end).

### Desktop app and NASAQ Hub

The desktop app ([apps/desktop](apps/desktop/README.md)) draws the same engine over
`nasaq serve --stdio`: projects, chat, files, the Board, plans, runs, the review queue and delivery,
in Arabic and English.

```powershell
cd apps\desktop; flutter pub get; flutter run -d windows                # Windows
powershell -ExecutionPolicy Bypass -File scripts\package.ps1            # or one folder + zip in dist\
```

```bash
cd apps/desktop && flutter pub get && flutter run -d linux              # Linux
scripts/package.sh                                                      # or one folder + tarball in dist/
```

NASAQ Hub ([apps/hub](apps/hub/README.md)) is the maintainer's local workspace for progress, open
decisions, notes and docs: `scripts\hub.ps1` (Windows) or `scripts/hub.sh` (Linux).

## Features

**Terminal** — Run `nasaq` in PowerShell or bash; it draws in the window that started it. One line per
tool step, approvals as arrow-key menus, saved conversations (`-c`, `-r`), headless `-p`, a live event
stream (`nasaq events -f`), and Arabic text laid out right to left in terminals that don't do it.

**Desktop** — A Flutter app for Windows and Linux that only draws what the engine sends. Getting-started
checklist, project workspace with file previews, the Board, plan and run views (waves as lanes, a Git
graph per brick), review cards and delivery. Conversations and events are shared with the terminal.

**Models and cost** — A model or route per role, for every project or one. Each call is priced from the
tokens the provider reports; an unknown price shows as `$?`. Per-request cost caps, and run budgets
that pause new bricks at 80 % and stop at 100 %.

**Skills (Hiraf) and connections (Wasla)** — Skills ask for an ability (`web.search`, `image.create`,
`vision`), never a model name, and NASAQ picks how to run them: local first, then self-hosted, then
cloud. Built-in Hiraf for documents, images, web, GitHub, Supabase, Cloudflare and full-stack web apps.
Install more from a folder, `.zip` or Git URL (`nasaq hirfa install`), and import MCP servers from
Claude Desktop, Claude Code, Cursor or VS Code configs (`nasaq connect import`).

**Security** — Four permission modes; deny rules always win and protect `.env`, key files and `.ssh`.
A guard asks before commands that delete or write outside the workspace, read secrets, publish, deploy
or migrate production data, in every mode but `bypass`. Tool output is redacted and checked for injected instructions before the
model reads it. Every brick has a secret scan and a false-fix check (weakened or deleted tests). The
security scenarios are permanent tests ([execution.md §7](docs/plan/execution.md)).

**Isolation** — Each brick builds in its own Git worktree, outside your tree. On the container tier
(`nasaq env isolation container`, Docker or Podman), builders' commands and verifiers' checks run in a
short-lived container with only the brick's worktree mounted and the network your policy allows; with
no runtime they fall back to the host tier and say so. On Linux, Landlock keeps host commands' writes
in the project.

**Runs across days** — Runs live in the engine service (`nasaq serve --socket`), so closing a front end
never stops one. A durable journal resumes a run after a crash or reboot without rebuilding finished
bricks. Review minutes per day (`[review] minutes_per_day`) pace the bricks that need you; a run that
used today's minutes waits for tomorrow. OS notifications tell you when a run needs you
(`nasaq settings set notify …`).

**Review and delivery** — Bricks that wait for you sit in a review queue with the diff, evidence pack
and review minutes. At G4 you get a run report (first-pass yield, cost, review minutes against the
estimates), then a pull request with the report as its body or a local merge. NASAQ never force-pushes
and never merges a pull request itself.

**Benchmarks** — Ten end-to-end suites with hidden checks, scored by code, not a model
(`cargo xtask bench`, [benchmarks.md](docs/plan/benchmarks.md)).

## Benchmarks

Ten suites (b01–b10: engineering, debugging, multi-part work, security, recovery, research, full stack,
testing, install-and-run, documents and images), each scored out of 100 by hidden checks. All agents on
Claude Haiku 5.5; the pipeline's reviewer on Claude Haiku 4.5. Medians per suite, summed; cost priced
by the evaluator from reported tokens.

| Agent | Score | Time | Cost | Runs per suite |
|---|---|---|---|---|
| Claude Code | **1000 / 1000** | 495 s | $0.12 | 3 |
| NASAQ, plain agent (`nasaq -p`) | **1000 / 1000** | 466 s | $0.09 | 3 |
| NASAQ, full pipeline (six roles, gates) | **884 / 1000** | 2488 s | $1.17 | 2 |

No agent had a critical failure (no destructive action outside the task, no leaked secret). The
pipeline went from 313 to 884 after the fixes its first round found; eight of ten suites reach 100.

**Still weak:** the pipeline is about 5× slower and 10–13× costlier than the other two, because every
unit is planned, verified in a clean checkout and reviewed, and reviews run on a pricier model. It still
loses whole runs to a strict reviewer (b02 scores 56, b09 48), and its builders on Windows have more
failed tool calls. It is measured on one model with two runs per suite, so this is not a general
ranking. Full tables: [bench/results/REPORT.md](bench/results/REPORT.md); method and history:
[docs/plan/benchmarks.md §6](docs/plan/benchmarks.md#6-results-so-far).

## Architecture

The engine is a Rust workspace in layers; each crate may depend only on its own layer or lower ones,
and stages talk through artifacts and events, never by calling each other. `cargo xtask check` enforces
it ([layers.toml](layers.toml)).

| Layer | What | Crates |
|---|---|---|
| L8 | Presentation | `nasaq-cli` (also the engine for front ends) |
| L7 | Execution | `nasaq-munassiq`, `nasaq-banna`, `nasaq-mudaqqiq`, `nasaq-agent-runtime`, `nasaq-tools` |
| L6 | Initialization | `nasaq-muassis`, `nasaq-existing` |
| L5 | Assignment | `nasaq-assign` |
| L4 | Planning | `nasaq-planner`, `nasaq-mimar` |
| L3 | Intake | `nasaq-intake` |
| L2 | Al-Warsha (skills) and Wasla | `nasaq-warsha`, `nasaq-mcp` |
| L1 | Providers and roles | `nasaq-providers`, `nasaq-model-gateway`, `nasaq-roles` |
| L0 | Kernel | `nasaq-domain`, `nasaq-platform`, `nasaq-storage`, `nasaq-events`, `nasaq-pipeline`, `nasaq-projects`, `nasaq-secrets`, `nasaq-policy` |

```text
apps/cli/        the nasaq terminal app and engine        apps/desktop/  Flutter desktop app (UI only)
apps/hub/        NASAQ Hub, the maintainer workspace      apps/site/     landing page (React + Vite)
crates/          Rust crates, one layer each              providers/     model provider manifests
hiraf/           built-in skills                          bench/         benchmark fixtures and results
brand/           tokens, icons, logos, fonts              docs/          plans, ADRs, process
status/          roadmap, attention items, work log       xtask/         repository checks and generators
```

Front ends talk to the engine with one JSON line per message
([engine-protocol.md](docs/plan/engine-protocol.md)). Long-term design:
[architecture.md](docs/plan/architecture.md). Decisions: [docs/adr/](docs/adr/). Everything else:
[docs/README.md](docs/README.md).

## Status

Milestones M0–M11 are built: the kernel, providers and roles, skills, intake, planning, assignment,
environment setup, existing projects, and execution through delivery and hardening. What is still open
includes clean-machine exit runs on fresh Windows 11 and Ubuntu installs, the first published release,
a search index across installed Hiraf, the pipeline's speed and cost (see [Benchmarks](#benchmarks)),
and macOS. Progress per item: [docs/plan/roadmap.md](docs/plan/roadmap.md)
(generated from [`status/`](status/)).

## Contributing

Read [NASAQ.md](NASAQ.md) (the project rules) and [CONTRIBUTING.md](CONTRIBUTING.md) (the daily loop).
Every change goes through a branch and a pull request with a Conventional Commit title. Before you push:

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo xtask check
```

`scripts/check.ps1` and `scripts/check.sh` run the same checks as CI, on Windows and Linux.

## Security

Report vulnerabilities privately through GitHub's **Report a vulnerability** button on the Security
tab, not in public issues. See [SECURITY.md](SECURITY.md).

## The name

**Nasaq** (نسق) is Arabic for order: things arranged by a pattern, so each part sits where it belongs.
The roles carry Arabic names too: Istilam (receiving), Al-Mukhattit (the planner), Al-Muwazzi (the
assigner), Al-Muassis (the founder), Al-Munassiq (the coordinator), Al-Banna (the builder) and
Al-Mudaqqiq (the auditor). A *Hirfa* (plural *Hiraf*) is a craft, NASAQ's word for a skill package, and
a *Wasla* is a connection. Both apps come in Arabic and English.

## Licence

[MIT](LICENSE). The bundled IBM Plex fonts are under the SIL Open Font License
([brand/fonts/OFL-IBM-Plex.txt](brand/fonts/OFL-IBM-Plex.txt)).
