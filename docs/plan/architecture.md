# نَسَق · NASAQ

## The AI Orchestration Framework

**Product, Architecture, Toolchain, Platforms, and Five-Phase Implementation Plan**

| | |
|---|---|
| **Document status** | Architecture proposal v2.1 (2026-12-20): platform direction. Build order: [`roadmap.md`](roadmap.md) |
| **UI** | Flutter (Dart) for desktop; mobile/web companion later |
| **Core** | Rust, reached from Flutter through FFI (`flutter_rust_bridge`) |
| **Tool ecosystem** | Python and JavaScript/TypeScript as the main tool-library languages, using managed runtimes and a shared package cache |
| **Interfaces** | `nasaq` CLI + NASAQ Desktop, both clients of one core |
| **Platforms** | **Windows and Linux** now; macOS later, through one platform abstraction layer |
| **Models** | Any major provider, set up by pasting an API key (OpenRouter, OpenAI, Anthropic, Google, and others), plus local models |
| **Environments** | Development, Staging, Production |

> **How to read this document (v2.1).** This is the long-term platform design. What to build *now* is set by [`pipeline.md`](pipeline.md) §16 (milestones M0–M7, from task intake to a ready environment) and [`execution.md`](execution.md) (M8–M11: Al-Munassiq, Al-Banna, Al-Mudaqqiq; M8–M10 built), tracked in [`roadmap.md`](roadmap.md). Execution topics here (agent runtime §12, multi-agent §18, inference §19, sandboxing §21, Phases 2–5 in §32) remain the long-term direction; execution.md is what is built. Where this document and `pipeline.md` disagree, `pipeline.md` wins. Visual identity lives in [`../../brand/DESIGN-GUIDE.md`](../../brand/DESIGN-GUIDE.md).

> **NASAQ (نَسَق)** means *order, harmony, a system arranged by a pattern*. The platform takes many models, agents, and tools and runs them as one coordinated, verifiable system.

---

## Table of Contents

1. Executive Summary
2. What Changed from v1
3. Product Principles
4. Product Experience
5. System Architecture and Process Model
6. Flutter + Rust FFI Strategy
7. Platform Strategy: Windows First, Cross-Platform by Design
8. Technology Stack
9. Rust Core Architecture
10. Flutter Application Architecture
11. Providers and BYOK: Connect Any Model with an API Key
12. Agent Runtime
13. Tool System and the Python/JS Toolchain
14. Context Engineering Engine
15. Memory and Knowledge Engine
16. State, Durable Execution, Checkpoints and Rewind
17. Planning and Task Graph Engine
18. Multi-Agent Collaboration
19. Inference Intelligence and Optimization
20. Codebase Intelligence
21. Execution and Sandboxing
22. Security, Permissions, and Human Control
23. Extensions: MCP, Skills, Plugins, Hooks
24. Environments: Development, Staging, Production
25. Data Model and Storage
26. Protocols and APIs
27. Observability and Operations
28. Evaluation and Benchmarking
29. Testing Strategy
30. Distribution, Packaging, and Updates
31. Localization and Accessibility (Arabic-first RTL)
32. Five-Phase Implementation Roadmap
33. Repository Structure
34. Architecture Decision Records
35. Risks and Mitigations
36. Non-Goals for the Initial Release
37. Definition of the First Complete Product
38. Glossary
39. Final Vision

---

# 1. Executive Summary

NASAQ is a **persistent, model-independent agent engineering platform**. In it, AI agents understand software projects, plan work, change code, run tools and applications, debug failures, work with other agents, check their results, and keep their progress across sessions, models, and machines.

NASAQ is an **engineering runtime**, not a chat window around an LLM. It has:

- A **Rust core** (`nasaqd`) that owns agents, tasks, state, policy, secrets, and execution.
- A **Flutter desktop app** that is a rich client of the core. It calls Rust directly through **FFI** for hot paths (diffing, search, terminal emulation, syntax highlighting, tokenization, crypto) and for security-sensitive operations (secret handling, policy evaluation).
- A **first-class CLI** (`nasaq`) built on the same core crates and contracts.
- A **Python + JavaScript tool ecosystem**. NASAQ ships and manages its own Python and Node runtimes and a shared, content-addressed package cache, so agents can install and use the full PyPI and npm ecosystems without touching the user's system setup.
- A **provider-independent model gateway**. Pasting an API key is enough to start using OpenRouter, OpenAI, Anthropic, Google, Mistral, Groq, DeepSeek, xAI, any OpenAI-compatible endpoint, or local models.
- Context, memory, knowledge, and execution-state engines, kept as separate systems.
- Repository intelligence through Tree-sitter, LSP, symbol graphs, and runtime evidence.
- OS-native sandboxing, a permission engine, approvals, and audit.
- Durable workflows, checkpoints, rewind, and multi-agent coordination.
- Independent verification, observability, cost controls, and evaluation.
- **Windows and Linux delivery**, with a platform abstraction layer and CI that keep both building and tested on every change. macOS follows later through the same layer.

---

# 2. What Changed from v1

| Area | v1 (Tauri draft) | v2 (NASAQ) | Why |
|---|---|---|---|
| UI framework | Tauri + React/TS | **Flutter (Dart)** | One codebase for desktop, mobile, and web; GPU-rendered UI; consistent across operating systems; strong RTL support |
| Native bridge | Tauri commands | **`flutter_rust_bridge` FFI** + local IPC to daemon | Typed zero-copy calls for hot paths; durable work survives UI exit |
| Execution owner | Ambiguous | **`nasaqd` daemon owns execution** | Closing the UI must never kill tasks |
| Tool languages | Unspecified | **Python + JS/TS as main tool ecosystems**, with Rust for built-ins and WASM for sandboxed plugins | Access to the largest library ecosystems |
| Runtimes | System-provided | **Managed runtimes** (uv-managed CPython, pinned Node LTS) with a shared package cache | Reproducible, isolated, works on clean Windows machines |
| Providers | Adapter list | **Paste-a-key onboarding**, provider manifests, auto model discovery, pricing sync | Under 30 seconds from install to first model call |
| Platforms | Implicit | **Windows first**; platform abstraction layer; CI on all 3 OSes | Ship Windows without painting Linux/macOS into a corner |
| Environments | Dev / Prod | **Dev / Staging / Prod** | Safe rollout of model-routing policies and tools |
| Locale | English | **Arabic + English, RTL-first** | Product identity and market |

---

# 3. Product Principles

1. **Model independence.** Providers and models can be swapped. No feature depends on one vendor.
2. **Interface independence.** The CLI, desktop, and future mobile apps are clients of one core with one set of contracts.
3. **The daemon owns execution.** Durable state lives in `nasaqd`, never in a UI process.
4. **Workspace first.** Projects, tasks, artifacts, knowledge, and environments outlive any single conversation.
5. **Context is built, not dumped.** Each model request gets task-relevant, budgeted context with provenance.
6. **Real state wins.** Filesystem, Git, process, and environment state are reconciled before work resumes.
7. **Tools are capabilities.** Agents discover and request capabilities. They never get unrestricted machine access.
8. **Policy lives outside the model.** Models cannot grant themselves permissions.
9. **Evidence over claims.** "Done" means passing checks and captured evidence, not a model saying it is done.
10. **Human control.** Risky actions need policy checks and, where configured, explicit approval.
11. **Durable execution.** Work survives app closure, worker restarts, reboots, and provider outages.
12. **Ecosystem leverage.** Use PyPI and npm instead of rebuilding tools. Isolate them instead of trusting them.
13. **Windows and Linux are first-class platforms,** not ports. Cross-platform behavior comes from abstraction, not `#ifdef` sprawl. macOS joins later the same way.
14. **Measured improvement.** Models, prompts, routing, tools, and workflows are judged on repeatable benchmarks.
15. **Local-first.** Core features work offline with local models and no cloud control plane.

---

# 4. Product Experience

## 4.1 CLI — `nasaq`

The CLI is the automation and power-user interface.

**Capabilities**

- Interactive TUI session (default `nasaq`), with streaming, inline diffs, and approvals.
- Headless mode for CI: `nasaq -p "<prompt>" --output-format stream-json`.
- Project, session, agent, model, environment, and tool management.
- Plan inspection, task graphs, approvals, logs, artifacts.
- Delegation and background-run monitoring.
- Toolchain management (Python/Node runtimes, packages, tool packs).
- Context export/import (portable handoff packages).
- Shell completion for PowerShell, bash, zsh, and fish.

**Illustrative commands**

```bash
nasaq init                                  # create .nasaq/ in the repo
nasaq                                       # interactive session
nasaq -p "Fix the failing auth tests" --max-cost 2.00 --output-format stream-json
nasaq session list | resume <id> | fork <id>
nasaq task list | inspect <id> | cancel <id>
nasaq rewind --to checkpoint_42             # restore files + conversation

nasaq provider add openrouter               # prompts for API key (hidden input)
nasaq provider add --base-url http://localhost:11434/v1 --name ollama
nasaq model list --provider openrouter --tools --min-context 128k
nasaq model set default anthropic/claude-sonnet-x

nasaq agent list | create --template reviewer | delegate --to tester --task <id>
nasaq approve <approval_id> | deny <approval_id> --reason "..."

nasaq tools runtime list                    # managed python/node versions
nasaq tools add pdf-tools                   # install a tool pack (py or js)
nasaq tools exec py "import pandas; ..."    # run in managed sandboxed runtime
nasaq tools cache stats | gc

nasaq env use development | staging | production
nasaq mcp add github -- npx -y @modelcontextprotocol/server-github
nasaq logs --follow --task <id>
nasaq export <session_id> --format nasaq-handoff
nasaq doctor                                # platform, runtimes, keys, sandbox health
```

On Windows, `nasaq` works the same in PowerShell, cmd, Windows Terminal, and Git Bash.

## 4.2 NASAQ Desktop (Flutter)

A visual engineering workspace, not a chat window with side panels.

| Area | Contents |
|---|---|
| **Home** | Recent projects, active/queued tasks, running agents, pending approvals, spend today, provider health |
| **Workspace** | File tree, multi-tab editor/viewer, multiple agent threads, task board, integrated terminal, Git changes and diff review, browser/app preview, tests, logs, artifacts, project knowledge |
| **Agent Manager** | Agent directory and templates; role, instructions, model, tools, permissions, budgets; status and workload; delegations |
| **Mission Control** | Live task graph, workflow runs, parallel agents, blockers, retries, approvals; pause/resume/cancel/steer |
| **Model Ops** | Providers and keys, model registry and capability profiles, traces, tokens, latency, cost, routing decisions, fallbacks, quality scores |
| **Context Inspector** | The exact context of any request, token allocation by section, provenance, included/excluded items, compaction history, cache hits |
| **Toolchain** | Managed Python/Node runtimes, installed tool packs, package cache, MCP servers, per-tool permissions and health |
| **Settings & Admin** | Environments, policies, sandbox profiles, storage, backups, retention, quotas, notifications, language (Arabic/English) |

**Interaction model:** split views and resizable panels, command palette (`Ctrl+K`), fuzzy file finder (`Ctrl+P`), symbol navigation, inline diff accept/reject per hunk, mid-turn steering (type while the agent works), approval toasts with previews, a timeline of agent activity, and global search across sessions, artifacts, decisions, and knowledge.

**Invariant:** the desktop is a client. Closing it never terminates durable tasks unless the user explicitly chooses "stop all on exit".

## 4.3 Mobile Companion (Phase 5)

Flutter makes this cheap: monitor runs, read diffs and reports, and **approve or deny actions from a phone**. The companion connects to the user's `nasaqd` through an authenticated relay or the user's own network. It never runs tools itself.

---

# 5. System Architecture and Process Model

## 5.1 Processes

```text
┌──────────────────────────┐     ┌──────────────────────────┐
│  NASAQ Desktop (Flutter) │     │      nasaq CLI / TUI      │
│  Dart UI isolate         │     │  (Rust binary)            │
│  + nasaq_ffi (Rust lib)  │     │                           │
│    hot paths, secrets UI │     │                           │
└────────────┬─────────────┘     └─────────────┬─────────────┘
             │  Local IPC: gRPC over named pipe (Win) / UDS (Unix)
             │  + event stream (server-streaming)
             └───────────────┬─────────────────┘
                             ▼
┌───────────────────────────────────────────────────────────────┐
│                     nasaqd  (Rust daemon)                     │
│  Application API · Agent Runtime · Task/Workflow Engine       │
│  Context · Memory · Knowledge · State · Evidence              │
│  Model Gateway · Router · Inference Optimizer                 │
│  Policy · Approvals · Secrets · Audit · Identity              │
│  Capability Registry · Tool Hosts Supervisor · MCP Client     │
│  Platform Abstraction Layer (Windows / Linux / macOS)         │
└──────┬───────────────┬──────────────────┬─────────────────────┘
       │               │                  │
       ▼               ▼                  ▼
┌────────────┐  ┌──────────────┐  ┌───────────────────────────┐
│ Sandboxed  │  │ Tool Hosts   │  │ Workers                   │
│ processes  │  │ py-host(s)   │  │ browser (CDP), LSP pool,  │
│ shells,    │  │ js-host(s)   │  │ indexer, embedder,        │
│ builds,    │  │ MCP servers  │  │ remote workers (Phase 4+) │
│ tests      │  │ WASM plugins │  │                           │
└────────────┘  └──────────────┘  └───────────────────────────┘
                             │
             ┌───────────────┴────────────────┐
             ▼                                ▼
   Local: SQLite + sqlite-vec,       Server (Phase 5): PostgreSQL +
   filesystem object store,          pgvector, S3, NATS, Temporal-class
   OS keychain                       workflows, secrets manager
```

## 5.2 Why a daemon plus FFI (both, not either)

| Concern | Goes through | Reason |
|---|---|---|
| Agent loops, tasks, tools, approvals, secrets usage, durable state | **IPC to `nasaqd`** | Must outlive the UI; shared by CLI and desktop; one source of truth |
| Diffing, syntax highlighting, fuzzy find, text search, terminal VT parsing, tokenization, Markdown parsing, large-log rendering | **FFI (in-process)** | Latency-critical (under 1 frame); no round trip through IPC; zero-copy buffers |
| API key entry, key fingerprinting, zeroization | **FFI → keychain, never stored in Dart** | Keeps secrets out of the Dart heap, logs, and crash dumps |
| Local policy preview ("would this command be allowed?") | **FFI (same policy crate)** | Instant UI feedback; the daemon remains the enforcement point |

**Lifecycle:**

- The desktop starts → it connects to `nasaqd` over IPC → if the daemon is absent, it spawns it (or the OS service manager starts it).
- `nasaqd` runs as a per-user background process. Optional autostart: a Windows logon task or per-user service, a macOS `launchd` agent, or a Linux `systemd --user` unit.
- The CLI connects to the running daemon. With `--embedded`, it hosts the core in-process for CI and containers.
- **Embedded mode** (core linked into the app) is kept for the mobile companion and tests only.

## 5.3 Control plane and data plane

**Control plane** (configuration and authority): registries for agents, models, providers, tools, and extensions; workspaces; permission policies; environments; quotas; workflow definitions; secret metadata; versioned configuration.

**Data plane** (doing the work): inference, tool calls, processes, terminals, browsers, sandboxes, file operations, document processing, workflows, background jobs, remote workers.

**Shared infrastructure:** storage, events, audit, telemetry, secrets, artifacts, backup, search and indexing.

---

# 6. Flutter + Rust FFI Strategy

## 6.1 Boundary decision rule

> **Dart owns pixels and interaction. Rust owns truth, speed, and secrets.**

| Put in **Dart** | Put in **Rust (FFI)** | Put in **Rust (daemon via IPC)** |
|---|---|---|
| Widgets, layout, animation, theming | Diff (Myers/histogram, `imara-diff`) | Agent runtime, tasks, workflows |
| UI state (Riverpod) | Syntax highlighting (Tree-sitter → span runs) | Model gateway and streaming |
| Navigation, shortcuts, panels | Fuzzy matching (`nucleo`) | Tool execution and sandboxing |
| Form validation (cosmetic) | Text search (`grep-*` / `ignore` crates) | Policy enforcement, approvals |
| Localization strings | Terminal emulation (`alacritty_terminal` VT state) | Secrets use and injection |
| View models from streams | Tokenizers (`tiktoken-rs`, HF `tokenizers`) | Context assembly, memory, knowledge |
| | Markdown/CommonMark parse (`pulldown-cmark`) | Indexing, embeddings, LSP pool |
| | Key capture → keychain, zeroize | Audit, telemetry export |
| | Policy *preview* (read-only) | Persistence (SQLite/Postgres) |

## 6.2 Bridge technology

- **`flutter_rust_bridge` v2** generates typed Dart bindings from Rust signatures. It supports async functions, `Stream`s (`StreamSink`), opaque handles (`RustOpaque`), and zero-copy `Uint8List` and typed arrays.
- The FFI crate (`nasaq-ffi`) is a **thin façade**. It re-exports hot-path functions from `nasaq-text`, `nasaq-term`, `nasaq-policy`, and `nasaq-secrets-client`. It contains no business logic of its own.
- The IPC client to the daemon is **also implemented in Rust** and exposed through FFI. Dart never speaks the wire protocol directly, which gives one client implementation for the CLI and desktop.

## 6.3 FFI engineering rules (non-negotiable)

1. **No panics cross the boundary.** All exports return `Result<T, NasaqError>`. Panics are caught, converted, and logged.
2. **Never block the Dart UI isolate.** Anything over about 1 ms is `async` and runs on the Rust Tokio runtime or a Rayon pool.
3. **Stream, don't poll.** Terminal output, agent events, and log tails use `StreamSink` with backpressure (bounded channels, coalescing).
4. **Zero-copy for bulk data.** Large buffers (file content, terminal grids, highlight spans) pass as typed data or shared handles, not JSON.
5. **Opaque handles for long-lived objects** (terminal sessions, highlight trees, search indexes). Dart holds only handles, and finalizers free the Rust side.
6. **No secrets in Dart.** Key input widgets hand bytes to Rust immediately. Rust zeroizes buffers (`zeroize`) and stores the key in the OS keychain.
7. **Versioned API.** `nasaq-ffi` exposes `api_version()`. The desktop refuses mismatched native libraries.
8. **Codegen in CI.** Bindings are regenerated and diff-checked on every PR. Drift fails the build.
9. **Benchmarked.** Each hot-path function has a Criterion benchmark and a budget (§6.4). Regressions fail CI.
10. **Fuzzed.** Parsers exposed over FFI (VT, Markdown, diff input) are fuzzed with `cargo-fuzz`.

## 6.4 Performance budgets

| Operation | Budget |
|---|---|
| UI frame (60 Hz / 120 Hz) | ≤ 16 ms / ≤ 8 ms, no jank on 100k-line logs |
| Desktop cold start to interactive | ≤ 1.5 s (Windows, mid-range SSD) |
| Fuzzy file find, 200k files | ≤ 30 ms per keystroke |
| Diff of a 10k-line file | ≤ 20 ms |
| Syntax highlight, incremental edit | ≤ 2 ms |
| Terminal throughput | ≥ 50 MB/s VT parse without dropping UI frames |
| IPC round-trip (local) | p50 ≤ 1 ms, p99 ≤ 5 ms |
| Gateway overhead added to time-to-first-token | ≤ 30 ms |
| Daemon idle memory | ≤ 150 MB |

## 6.5 Rendering-heavy widgets

| Widget | Approach |
|---|---|
| **Terminal** | Rust `alacritty_terminal` keeps the VT state. The PTY comes from the platform layer (ConPTY on Windows). Dart paints dirty cell regions through a `CustomPainter` with a cached glyph atlas. |
| **Code view/editor** | Rope buffer in Rust (`ropey`) and Tree-sitter highlight spans. Dart renders virtualized lines. Full IDE editing is a non-goal; review, edit, and accept is the goal. |
| **Diff viewer** | Rust computes hunks and intra-line word diffs. Dart renders side-by-side or unified views with per-hunk accept/reject. |
| **Log/test output** | Virtualized list over a Rust ring buffer with server-side filtering. |
| **Browser/app preview** | Windows: WebView2 for interactive preview. All platforms: Chromium driven through CDP with a screencast streamed as frames into a Flutter texture, which is also what agents "see". |
| **Markdown/reports** | Rust parses to an AST, Dart renders natively, with RTL-aware layout. |
| **Task graph** | Dart canvas with layout computed in Rust (Sugiyama/dagre-style) for large graphs. |

---

# 7. Platform Strategy: Windows and Linux First, Cross-Platform by Design

## 7.1 Strategy

- **Ship Windows and Linux together** (Windows 10 22H2+ and Windows 11 x64; Ubuntu 22.04+/Debian 12+/Fedora 40+ x64). ARM64 for both comes later.
- **Both are required in CI from the first commit.** Every pull request builds and tests on Windows and Linux; a change that breaks either does not merge.
- **macOS is deferred.** Code stays portable (no Windows- or Linux-only assumptions outside `nasaq-platform`), but macOS backends, CI and packaging start in a later milestone.
- All OS-specific code lives behind traits in **one crate, `nasaq-platform`**, with `windows/`, `linux/`, and `macos/` modules. No other crate may use `#[cfg(target_os)]` except through this layer (enforced by a lint and a CI grep check).

## 7.2 Platform Abstraction Layer (PAL)

```rust
pub trait Platform: Send + Sync {
    fn pty(&self) -> &dyn PtyFactory;              // ConPTY | openpty
    fn sandbox(&self) -> &dyn SandboxBackend;      // AppContainer+Job | Landlock+seccomp+bwrap | Seatbelt
    fn secrets(&self) -> &dyn SecretStore;         // Credential Manager+DPAPI | Secret Service | Keychain
    fn ipc(&self) -> &dyn IpcTransport;            // Named pipes | Unix domain sockets
    fn processes(&self) -> &dyn ProcessSupervisor; // Job Objects | cgroups v2 / process groups | posix_spawn+pgroups
    fn fs(&self) -> &dyn FsExt;                    // long paths, junctions/symlinks, ACLs, case rules
    fn watcher(&self) -> &dyn FileWatcher;         // ReadDirectoryChangesW | inotify/fanotify | FSEvents
    fn service(&self) -> &dyn ServiceManager;      // Task Scheduler/per-user service | systemd --user | launchd
    fn shell(&self) -> &dyn ShellDiscovery;        // pwsh, powershell, cmd, Git Bash, WSL | bash/zsh/fish
    fn paths(&self) -> &dyn KnownPaths;            // %LOCALAPPDATA% | XDG dirs | ~/Library
    fn notify(&self) -> &dyn Notifier;             // Toasts | libnotify | UserNotifications
    fn net(&self) -> &dyn NetPolicy;               // egress enforcement hooks
}
```

Every trait has a **conformance test suite** (`tests/platform-conformance/`) that each backend must pass. Adding Linux or macOS means implementing the traits and turning the suite green.

## 7.3 Windows specifics (designed in, not patched later)

| Topic | Decision |
|---|---|
| **Paths** | Use `\\?\` long-path forms internally; normalize to forward slashes in agent-facing text; preserve the original casing; treat paths as case-insensitive for comparisons on NTFS |
| **Line endings** | Detect per file (`.gitattributes`, existing content) and preserve. Edit tools never silently convert CRLF↔LF. |
| **Shells** | Detect and prefer PowerShell 7 (`pwsh`), then Windows PowerShell, Git Bash, cmd. The agent is told which shell it is using. The bash tool can target Git Bash or WSL when the project needs POSIX. |
| **WSL** | Optional execution target: projects inside WSL run tools in WSL through a remote-worker adapter (Phase 3). |
| **Terminal** | ConPTY (Windows 10 1809+). Proper Ctrl+C / Ctrl+Break delivery to process groups. |
| **Process control** | Every spawned tree goes in a **Job Object** with kill-on-close, CPU/memory limits, and accounting. No orphaned `node.exe` or `python.exe`. |
| **Sandbox** | AppContainer or a restricted token with low integrity, plus a Job Object. Filesystem access is granted through ACLs on workspace directories. Network goes through the egress proxy. |
| **Secrets** | Windows Credential Manager, with DPAPI-protected blobs for larger material |
| **IPC** | Named pipes with a security descriptor restricted to the current user SID |
| **Symlinks** | Prefer junctions and hardlinks (no admin needed). Detect Developer Mode for true symlinks. |
| **Antivirus** | Package installs and `node_modules` trees are slow under Defender real-time scanning. `nasaq doctor` detects this and suggests a **Dev Drive** (Windows 11) or an exclusion for the NASAQ cache. NASAQ never changes Defender settings itself. |
| **File locking** | Windows locks open files. Edit tools retry with backoff, report the locking process (Restart Manager API), and never force-kill editors. |
| **Encoding** | UTF-8 everywhere. Set `PYTHONUTF8=1` and code page 65001 for child processes. Handle UTF-16 PowerShell output. |
| **Packaging** | MSIX (Store and sideload) plus a per-user MSI/EXE installer. No admin rights required. |
| **Signing** | Authenticode for all binaries and the installer (EV or Azure Trusted Signing) |
| **Updates** | Delta updates; daemon and UI updated atomically; rollback on failed health check |

## 7.4 Linux (now) and macOS (later) backends

| Item | Linux (required now) | macOS (later) |
|---|---|---|
| PTY | `openpty` | `openpty` |
| Sandbox | Landlock (5.13+) + seccomp-bpf, bubblewrap when available | Seatbelt profiles (`sandbox-exec`, deprecated but used by current coding agents; monitor), plus containers as the strong option |
| Secrets | Secret Service (libsecret), encrypted file fallback for headless | Keychain |
| IPC | UDS in `$XDG_RUNTIME_DIR`, mode 0600 | UDS in a per-user temp dir, mode 0600 |
| Process control | Process groups + cgroups v2 when delegated | Process groups + `posix_spawn` attributes |
| Service | `systemd --user` | `launchd` LaunchAgent |
| Packaging | AppImage, `.deb`, `.rpm`, Flatpak (later) | `.dmg` / `.pkg`, notarized, hardened runtime |
| Architectures | x64, ARM64 | Apple Silicon (ARM64), x64 |

## 7.5 CI matrix (from day one)

| Job | Windows | Linux | macOS |
|---|---|---|---|
| Rust fmt, clippy, unit tests | ✅ required | ✅ required | later |
| Layer rules check (`cargo xtask check`) | ✅ required | ✅ required | later |
| Platform conformance suite | ✅ required | ✅ required | later |
| Flutter build + widget tests | ✅ required | ✅ required | later |
| E2E scenarios (mock model) | ✅ required | ✅ required | later |
| Release binaries | ✅ | ✅ | later |
| Installer + signing | M6 | M6 | later |

Workflows live in `.github/workflows/`; the process is in [`../process/git-workflow.md`](../process/git-workflow.md) and [`../process/releases.md`](../process/releases.md).

---

# 8. Technology Stack

| Area | Choice | Notes |
|---|---|---|
| Core runtime | **Rust** (stable, 2024 edition), Tokio | |
| Desktop UI | **Flutter** (stable channel), Dart 3 | Windows first, then Linux/macOS |
| State management | Riverpod (code-gen) | Immutable view models fed by Rust streams |
| UI ↔ Rust | **`flutter_rust_bridge` v2** | FFI hot paths + IPC client |
| CLI/TUI | Rust, `clap` + `ratatui` | Shares core crates |
| Local IPC | gRPC (`tonic`) over named pipes / UDS | Protobuf contracts, versioned |
| Local DB | **SQLite** (WAL) + `sqlite-vec` | Per-user; per-workspace where useful |
| Server DB | PostgreSQL + pgvector | Phase 5 control plane |
| Object storage | Filesystem CAS locally; S3-compatible on servers | |
| Events | In-process bus → NATS JetStream when distributed | |
| Durable workflows | Own durable-execution engine on SQLite; Temporal-class adapter for servers | |
| Model gateway | Native Rust adapters + OpenAI-compatible generic adapter | No mandatory proxy; LiteLLM optional as an external provider |
| Local inference | Ollama, llama.cpp server, LM Studio, vLLM via adapters | |
| **Python runtime** | **uv-managed CPython (python-build-standalone)** | Pinned versions; isolated from the system Python |
| **JS runtime** | **Pinned Node.js LTS** (official binaries), pnpm store | Bun optional for speed experiments |
| Tool protocol | JSON-RPC 2.0 over stdio; **MCP-compatible** | Same host speaks native NASAQ and MCP |
| Plugin sandbox | WebAssembly (Wasmtime, component model) | For untrusted lightweight extensions |
| Browser automation | Chromium via CDP (`chromiumoxide`) in Rust; Playwright tool pack (Python/JS) | |
| Code parsing | Tree-sitter | |
| Language intelligence | LSP client pool | Managed language servers |
| Embeddings (local) | ONNX Runtime (`ort`) / `fastembed` models | Remote embeddings optional |
| Telemetry | OpenTelemetry traces, metrics, logs | Opt-in remote export |
| Testing | `cargo test`, `insta`, `proptest`, `cargo-fuzz`, Flutter widget/golden/integration tests | |

The stack is a direction, not a demand to adopt everything in Phase 1.

---

# 9. Rust Core Architecture

```text
crates/
  nasaq-domain/            # Entities, IDs, value types, errors (no I/O)
  nasaq-application/       # Use cases; orchestrates engines; transaction boundaries
  nasaq-platform/          # PAL: pty, sandbox, secrets, ipc, process, fs, service (§7)
  nasaq-agent-runtime/     # Agent loop, turn state machine, steering, budgets
  nasaq-model-gateway/     # Provider adapters, streaming normalization, retries
  nasaq-model-registry/    # Model catalog, capabilities, pricing, measured quality
  nasaq-providers/         # Provider manifests, key validation, discovery
  nasaq-inference-opt/     # Classification, routing, caching, token optimization
  nasaq-context/           # Context assembly, budgeting, compaction, handoff
  nasaq-memory/            # Durable memory & knowledge records
  nasaq-state/             # Execution state, reconciliation, checkpoints
  nasaq-tasks/             # Task graph, acceptance criteria, scheduling
  nasaq-workflow/          # Durable execution engine (activities, timers, signals)
  nasaq-comms/             # Agent messaging, envelopes, delivery
  nasaq-tools/             # Capability registry, schemas, dispatch
  nasaq-toolchain/         # Managed Python/Node runtimes, package cache, tool hosts
  nasaq-mcp/               # MCP client + server
  nasaq-wasm/              # Wasmtime plugin host
  nasaq-policy/            # Permission rules, autonomy, risk classification
  nasaq-secrets/           # Secret references, injection, redaction
  nasaq-approvals/         # Approval requests, previews, decisions
  nasaq-sandbox/           # Sandbox profiles over PAL backends + containers/VMs
  nasaq-exec/              # Process execution, shells, background jobs
  nasaq-code-intel/        # Tree-sitter, LSP pool, symbol/dependency graphs
  nasaq-git/               # Git ops (gix + git CLI fallback), worktrees, shadow repos
  nasaq-artifacts/         # Artifact store, versions, provenance
  nasaq-text/              # Diff, search, fuzzy, rope, highlight, markdown (FFI hot paths)
  nasaq-term/              # VT emulation state (FFI hot path)
  nasaq-observability/     # Tracing, metrics, audit, cost records
  nasaq-storage/           # SQLite/Postgres repositories, migrations, CAS
  nasaq-proto/             # Protobuf contracts + generated code
  nasaq-daemon/            # nasaqd: API server, supervisors, lifecycle
  nasaq-cli/               # nasaq binary
  nasaq-ffi/               # flutter_rust_bridge façade (thin)
```

**Rules:** explicit traits at engine boundaries; no global mutable state; `nasaq-domain` has no I/O; engines talk through `nasaq-application`, not to each other directly; every persisted type carries a schema version.

---

# 10. Flutter Application Architecture

```text
apps/desktop/
  lib/
    app/            # bootstrap, routing, DI, theming, locale
    core/
      bridge/       # generated FRB bindings + typed wrappers
      daemon/       # connection lifecycle, reconnect, version check
      design/       # NASAQ design system: tokens, typography (Arabic+Latin), components
      l10n/         # ARB files: ar, en
    features/
      home/  workspace/  editor/  diff/  terminal/  browser_preview/
      agents/  mission_control/  model_ops/  context_inspector/
      toolchain/  approvals/  settings/  onboarding/
    shared/         # widgets, hooks, formatters
  windows/  linux/  macos/   # Flutter runners; native lib bundling
  test/  integration_test/  goldens/
```

- **Data flow:** Rust event streams → repositories (Dart) → Riverpod providers → widgets. Commands go to Rust services. There are no optimistic writes to durable state without daemon acknowledgement.
- **Design system:** a custom token-based system (no stock Material look), dense engineering layout, light/dark/high-contrast themes, and Arabic and Latin typefaces with matched metrics.
- **Native library bundling:** `nasaq_ffi.dll` / `.so` / `.dylib` is built by Cargo per target and bundled by the Flutter runner. `nasaqd` ships alongside it as a separate executable.
- **Crash isolation:** a UI crash never affects the daemon. A daemon crash shows a reconnect banner while the supervisor restarts it, and tasks resume from checkpoints.

---

# 11. Providers and BYOK: Connect Any Model with an API Key

## 11.1 Goal

> **Install → paste a key → first model response in under 30 seconds.** No config files, no base URLs for known providers, no model IDs to memorize.

## 11.2 Onboarding flow

1. The user opens **Add Provider** (desktop) or runs `nasaq provider add` (CLI), or simply pastes a key anywhere in onboarding.
2. **Detection:** the key format is matched against provider manifests (known prefixes and patterns). The provider is suggested and the user confirms. Ambiguous keys show a picker.
3. **Secure capture:** the key goes directly to Rust through FFI, into the OS keychain. The DB stores only a `SecretReference` and a **fingerprint** (last 4 characters plus a hash) for display.
4. **Validation:** a cheap authenticated call (list models, or a minimal request) confirms the key, region, and account access.
5. **Discovery:** available models are fetched from the provider's models endpoint and merged with the NASAQ model registry (capabilities, context window, pricing, measured quality).
6. **Defaults:** the router proposes a default "smart", "fast", and "cheap" model from the available set. The user can accept or change them.
7. **Health:** the provider appears in Model Ops with status, rate-limit headroom, and today's spend.

Keys can also be imported from environment variables (`OPENAI_API_KEY`, `ANTHROPIC_API_KEY`, `OPENROUTER_API_KEY`, and so on) after explicit confirmation, and from a `.env` file the user points to.

## 11.3 Provider coverage

| Class | Providers (initial targets; verify APIs at implementation) | Adapter |
|---|---|---|
| **Native** | OpenAI, Anthropic, Google Gemini (AI Studio) | Dedicated adapters (tools, streaming, caching, reasoning controls) |
| **Aggregators** | **OpenRouter** (one key reaches hundreds of models), others as they matter | OpenAI-compatible + aggregator extensions (pricing, provider routing prefs) |
| **OpenAI-compatible clouds** | Mistral, Groq, DeepSeek, xAI, Together, Fireworks, Cerebras, Perplexity, Moonshot, Alibaba Qwen (DashScope), Nvidia NIM, Hugging Face Inference | Generic adapter + per-provider **quirk profile** |
| **Enterprise clouds** | Azure OpenAI (endpoint + key + deployment), AWS Bedrock (AWS credentials/SigV4), Google Vertex AI (service account) | Dedicated adapters; these need more than one key and say so in the UI |
| **Local** | Ollama, LM Studio, llama.cpp server, vLLM, any localhost OpenAI-compatible server | Auto-discovered on default ports; no key needed |
| **Custom** | Any base URL + key + optional headers | Generic adapter with a capability probe |

NASAQ uses **official API keys only**. It does not scrape consumer chat subscriptions or reuse web sessions.

## 11.4 Provider manifest (data, not code)

Adding a new OpenAI-compatible provider is a manifest change, not a release.

```yaml
# providers/groq.yaml
id: groq
display_name: Groq
kind: openai_compatible
base_url: https://api.groq.com/openai/v1
auth:
  type: bearer
  key_patterns: ["^gsk_[A-Za-z0-9]{20,}$"]
  env_vars: [GROQ_API_KEY]
validation:
  method: GET
  path: /models
discovery:
  path: /models
  id_field: id
quirks:
  supports_parallel_tool_calls: true
  supports_json_schema: partial      # probe + fall back to tool-forced JSON
  max_tools_per_request: 128
  stream_usage: final_chunk
rate_limit_headers:
  remaining_requests: x-ratelimit-remaining-requests
  remaining_tokens: x-ratelimit-remaining-tokens
pricing_source: registry              # or: provider_endpoint
docs_url: https://console.groq.com/docs
```

Manifests are signed, versioned, and updatable through the registry channel. Users can add local manifests for private endpoints.

## 11.5 Key management features

- Multiple keys per provider (personal/work, project-scoped), with labels.
- Key scopes: global, workspace, project, or environment (dev keys never usable in prod).
- **Spend caps** per key, per day, per session, and per task. Hard stop or ask-to-continue.
- Rotation and revocation; automatic disable on repeated 401/403.
- Rate-limit pooling across keys of the same provider (opt-in, where provider terms allow).
- A clear audit of which agent, task, and model used which key and what it cost.

## 11.6 Normalization

The gateway normalizes requests, streaming deltas, tool calls (including parallel calls), structured output, images and files, usage (input, output, cached, reasoning tokens), stop reasons, errors (auth, rate limit, overload, context overflow, content filter), and retry hints. **Provider-reported usage and local estimates are stored separately.** The canonical conversation format never assumes provider-hidden reasoning state or cache state can move between providers.

---

# 12. Agent Runtime

## 12.1 Agent definition (versioned)

```yaml
id: implementer
version: 3
role: "Implements scoped changes with tests"
instructions_ref: agents/implementer.md
model:
  preferred: [route:smart]
  fallback: [route:balanced]
tools: [fs.read, fs.edit, fs.write, search.*, shell.run, git.status, git.diff, tests.run, py.exec]
permissions_profile: workspace-write
budgets: { max_cost_usd: 5, max_turns: 80, max_wall_minutes: 60 }
context_policy: coding-default
autonomy: 3   # auto-run low-risk within policy
evaluation_profile: coding-v2
```

## 12.2 Turn loop

```text
loop {
  reconcile_state()                  // fs, git, processes, pending tools
  ctx  = context.assemble(task, budget, cache_layout)
  model = router.select(task, ctx, policy, health)
  stream = gateway.stream(model, ctx)
  for event in stream {
     emit_ui(event)                  // text deltas, tool-call deltas
     if user_steering_received() { inject_at_next_safe_point() }
  }
  calls = parse_tool_calls()
  for batch in schedule(calls) {     // parallel when independent & read-only
     decision = policy.evaluate(batch)       // allow | ask | deny
     if ask { await approvals.request(preview) }
     results = tools.execute(batch, sandbox_profile)   // with timeouts, checkpoints
     evidence.record(results)
  }
  if stop_condition() { break }      // done-with-evidence, budget, user stop, blocked
  budgets.charge(); checkpoint.maybe()
}
verify.independent(task.acceptance_criteria)   // separate verifier, not self-grading
report()
```

**Stop conditions:** acceptance criteria verified; the model ends its turn with no tool calls (then verification runs); a budget is exhausted; the user stops; blocked on approval or clarification; repeated-failure circuit breaker (same failing action N times).

**Modes:** *Plan* (read-only tools, produces a plan for approval), *Act*, *Auto* (autonomy level 3–4 within policy), *Review* (read-only critique).

**Steering:** user messages sent mid-turn are queued and injected at the next safe point (between tool batches). They never corrupt a streaming tool call.

**Subagents:** an agent can spawn scoped subagents (fresh context, narrower tools, their own budget) for search, review, or parallel subtasks. Results come back as structured summaries plus artifact references, not full transcripts.

---

# 13. Tool System and the Python/JS Toolchain

## 13.1 Tool tiers

| Tier | Language | Runs in | Use for |
|---|---|---|---|
| **Built-in** | Rust | `nasaqd` / sandboxed child | Filesystem, edit, search, shell, Git, processes, tests, context, tasks: the trusted core |
| **Tool packs** | **Python** or **JS/TS** | **Managed runtime tool hosts** | The main extension surface: documents, data, browser automation, cloud SDKs, scraping, media, ML, integrations |
| **MCP servers** | Any | Child process / remote | Interop with the MCP ecosystem |
| **WASM plugins** | Any → WASM | Wasmtime | Small, untrusted, deterministic transforms |
| **Code execution** | Python / JS | Ephemeral sandboxed runtime | Agents writing and running scripts on the fly |

## 13.2 Core built-in tools (parity targets with leading coding agents)

| Tool | Semantics |
|---|---|
| `fs.read` | Paged reads (offset/limit), binary detection, images/PDF pages to the model when the model supports vision |
| `fs.write` | Create/overwrite; requires a prior read for existing files; checkpoint first |
| `fs.edit` | Exact-string replacement that must be unique, or `replace_all`; preserves encoding and line endings |
| `fs.multi_edit` / `fs.apply_patch` | Atomic multi-hunk edits; all-or-nothing |
| `search.glob` / `search.grep` | `.gitignore`-aware, Rust `ignore`/`grep` crates, result caps |
| `shell.run` | Platform shell (§7.3), timeout, cwd, env allowlist, output truncation with full log as an artifact |
| `shell.background` / `process.*` | Start, list, tail, signal, and stop long-running processes (dev servers, watchers) |
| `git.*` | status, diff, log, blame, branch, worktree, commit (policy-gated), never force-push by default |
| `tests.discover` / `tests.run` | Framework detection, structured results (JUnit/TAP parse), failure context |
| `code.symbols` / `code.refs` / `code.diagnostics` | LSP + Tree-sitter backed |
| `web.fetch` / `web.search` | Egress-policy controlled; content marked untrusted |
| `todo.*` / `task.*` | Agent-visible plan state, synced to the task graph |
| `agent.spawn` / `agent.message` | Subagents and delegation |
| `py.exec` / `js.exec` | Run code in a managed, sandboxed runtime with selected packages |
| `browser.*` | Navigate, snapshot (accessibility tree), click, type, screenshot, console/network logs |
| `ask_user` | Structured clarification questions |

## 13.3 Managed runtimes

NASAQ **does not rely on the user's system Python or Node**. It installs and pins its own:

```text
%LOCALAPPDATA%\NASAQ\            (Windows; XDG / ~/Library equivalents on Linux/macOS)
  runtimes\
    python\3.12.x\               # python-build-standalone via uv
    python\3.13.x\
    node\22.x\                   # official Node LTS binaries
    uv\<ver>\uv.exe
    pnpm\<ver>\
  cache\
    uv\                          # content-addressed wheel cache (hardlinked into envs)
    pnpm-store\                  # content-addressed npm store (hardlinked into node_modules)
    downloads\                   # verified runtime archives (checksums/signatures)
  envs\
    tools\<pack>@<version>-<lockhash>\   # one isolated env per tool pack lock
    scratch\<session>\                   # ephemeral envs for py.exec / js.exec
  hosts\                          # tool host runtime state, sockets, logs
```

**Key properties**

- **Install once, reuse everywhere.** uv's wheel cache and pnpm's content-addressed store mean a package version is downloaded and unpacked once, then **hardlinked** into every environment that needs it. A new environment takes seconds and almost no extra disk.
- **Lockfile per tool pack.** `uv.lock` / `pnpm-lock.yaml` with hashes give reproducible environments across machines and operating systems.
- **Isolation.** Each tool pack has its own venv or `node_modules`. There is no global site-packages pollution and no version conflicts between packs.
- **Offline mode.** If the cache has the locked artifacts, environments build with no network.
- **Prewarmed base images.** Common stacks (data: pandas/numpy/pyarrow; docs: pypdf/python-docx/openpyxl; web: playwright; JS: zod/undici/cheerio) are optional "starter packs" installed in the background on first run.
- **Garbage collection.** `nasaq tools cache gc` removes unreferenced packages using reference counting from environments; it is size- and age-based.
- **Mirrors and private registries.** Configurable PyPI index and npm registry URLs, with credentials stored as secrets.
- **Windows care.** Avoid symlink-dependent layouts (hardlinks and junctions only); keep paths short by hashing env names; detect Defender slowness (§7.3).
- **Optional system runtimes.** The user can register a system Python/Node or a project's own `.venv` / `node_modules` for project-specific work. Tool packs still use managed runtimes by default.

## 13.4 Tool packs: authoring

A tool pack is a folder with a manifest plus code.

```toml
# nasaq-tool.toml
[pack]
id = "docs-tools"
version = "1.2.0"
language = "python"            # or "javascript" / "typescript"
runtime = ">=3.12,<3.14"       # or node = ">=22"
entry = "docs_tools.main:app"  # or "dist/index.js"
license = "MIT"
signature = "sigstore"         # verified on install

[permissions]
fs_read  = ["${workspace}/**"]
fs_write = ["${workspace}/out/**"]
network  = []                  # no egress
env      = []
subprocess = false

[resources]
max_memory_mb = 1024
timeout_s = 120
```

**Python SDK (`nasaq-tools` on PyPI)**

```python
from nasaq_tools import tool, App, Artifact
from pydantic import BaseModel

app = App("docs-tools")

class ExtractArgs(BaseModel):
    path: str
    pages: str | None = None

@app.tool(description="Extract text and tables from a PDF.", risk="read")
def pdf_extract(args: ExtractArgs, ctx) -> dict:
    ctx.progress(0.1, "opening")
    ...
    return {"text": text, "tables": [Artifact.from_df(df) for df in tables]}
```

**TypeScript SDK (`@nasaq/tools` on npm)**

```ts
import { app, tool } from "@nasaq/tools";
import { z } from "zod";

export default app("web-tools", [
  tool({
    name: "html_to_markdown",
    description: "Convert HTML to clean Markdown.",
    risk: "read",
    input: z.object({ html: z.string() }),
    run: async ({ html }, ctx) => ({ markdown: convert(html) }),
  }),
]);
```

The JSON Schema for each tool is **generated from type hints** (Pydantic for Python, Zod for TS). It is validated on registration and on every call.

## 13.5 Tool hosts

- Each tool pack runs in a **long-lived host process** (`py-host` / `js-host`) inside its sandbox profile, which removes cold starts. Hosts are spawned on demand, idle-terminated, and restarted on crash.
- Wire protocol: **JSON-RPC 2.0 over stdio**, a superset of MCP. A NASAQ tool host *is* an MCP server, so packs work in other MCP clients and MCP servers work in NASAQ.
- Supported features: streaming progress, cancellation, structured results, artifact handoff (large outputs written to the artifact store with references returned, not inlined), log forwarding, and heartbeats.
- Resource limits come from the PAL (Job Objects on Windows, cgroups/rlimits on Linux, process limits on macOS).
- **Host pooling:** read-only stateless tools can be served by a pool; stateful tools (browser sessions) get dedicated hosts bound to a session.

## 13.6 Agent-authored tools (the "build up the toolchain" loop)

Agents can **grow NASAQ's tool library** over time:

1. An agent writes a script during a task (`py.exec` / `js.exec`) and it works.
2. The agent proposes **promoting** it into a tool pack: name, schema, dependencies, permissions, and tests.
3. NASAQ creates the pack in the workspace's or the user's tool library, builds its locked environment from the cache, and runs its tests in the sandbox.
4. **Human approval** is required to register it. The permissions shown are the ones it will get. No pack can grant itself more permissions later without new approval.
5. The pack is versioned, signed locally, discoverable through the capability registry, and evaluated like any other tool (success rate, latency, errors).

## 13.7 Dynamic tool discovery

Hundreds of tools must not be sent with every request. The capability registry indexes tool descriptions (keyword + embedding search). Each request includes the **core tool set** plus a `tools.search` meta-tool. Agents load further tool schemas on demand. Recently used tools stay loaded, with ordering kept stable to protect prompt-cache prefixes.

---

# 14. Context Engineering Engine

## 14.1 Separate concepts

| Concept | Definition | Mutability |
|---|---|---|
| **Conversation** | Immutable record of interactions | Append-only |
| **Context** | What a specific model request receives | Built per request |
| **Memory** | Durable knowledge kept for future tasks | Versioned |
| **Knowledge** | Structured facts, decisions, evidence, relations | Versioned with provenance |
| **State** | The real current condition of files, Git, processes, environments | Observed and reconciled |

## 14.2 Context sources (priority order)

1. Platform and security instructions
2. Agent instructions
3. Workspace/project instructions: `NASAQ.md` (also reads `AGENTS.md` and `CLAUDE.md` for compatibility), with nested per-directory files
4. Current task, acceptance criteria, and plan
5. Recent conversation (verbatim)
6. Execution state summary (pending tools, running processes, dirty files)
7. Retrieved code/docs (with provenance and freshness)
8. Tool results and evidence
9. Project knowledge and decisions
10. Handoff packages
11. Relevant user preferences

## 14.3 Budgeting and cache-aware layout

Requests are laid out for **maximum prefix-cache reuse**:

```text
[ stable prefix ─────────────────────────────────────────┐
  platform instructions · agent instructions · tool schemas (stable order)
  project instructions · long-lived knowledge snapshot   ] ← cache breakpoint
[ semi-stable: session summary · plan · state summary    ] ← cache breakpoint
[ volatile: retrieved chunks · recent turns · new tool results ]
```

Example budget for a 200k-token model on a coding task: instructions and tools 12%; project knowledge 8%; plan and state 5%; retrieved code 30%; recent conversation 30%; tool results 10%; reserve for output 5%. Budgets adapt to the model's context window, the task class, and measured retrieval value.

## 14.4 Lifecycle

Construct → retrieve → rank → validate (freshness, permissions, contradictions) → budget → compress → serialize → snapshot → compact → restore → transfer → branch/compare.

**Compaction:** original history stays immutable. Hierarchical summaries reference their sources, and selective re-retrieval of originals is always possible. **Never compact away an unfinished tool operation, an unresolved error, a user constraint, or open acceptance criteria.** Compression must keep constraints, exceptions, uncertainty, and provenance.

**Transfer:** same-session continuation, cross-session handoff, agent-to-agent delegation, model-to-model switching, and export/import (`nasaq-handoff` package: manifest, summaries, references, state, checksums). The receiver validates references, permissions, resources, and the real filesystem/Git state before continuing.

**Governance:** every context item records source, authority, trust level, verification status, timestamps, validity, sensitivity, and lineage. Content from the web, repositories, documents, and other agents is **tainted as untrusted** (§22.4).

---

# 15. Memory and Knowledge Engine

- **Stores:** project facts, architecture decisions (ADRs), coding conventions, build/test commands, known bugs, verified discoveries, research findings, and user preferences (with permission).
- **Source of truth:** relational records. Vector search is used for retrieval only.
- **Write path:** agents *propose* memories with evidence. They are auto-accepted only when verified (for example, "tests run with `pnpm test`" is confirmed by a successful run). Otherwise they are queued for review.
- **Temporal validity:** facts carry valid-from/valid-to dates and are invalidated by contradicting evidence or by changes in the files they depend on.
- **Lineage and deletion propagation:** deleting a source invalidates the knowledge derived from it.
- **Poisoning defense:** memories that came from untrusted content cannot become instructions. They are stored as data with low authority.

---

# 16. State, Durable Execution, Checkpoints and Rewind

## 16.1 Tracked state

Active tasks, agent turns, tool calls (pending/running/done), process and terminal sessions, browser sessions, sandboxes, tool hosts, Git branches/worktrees, approvals, background jobs, checkpoints, and budgets.

## 16.2 Durable execution engine

- A workflow is a sequence of **activities** (model call, tool call, approval wait, timer) with persisted inputs and outputs in SQLite.
- **Idempotency keys** on every side-effecting activity. Retries use exponential backoff with jitter and per-error-class policies.
- Signals (pause, resume, cancel, steer) and timers survive restarts.
- **Reconciliation on resume:** compare the recorded state with reality (file hashes, Git HEAD, process liveness). Divergence produces an explicit "state changed while away" step for the agent and user, never silent continuation.
- A context snapshot is **not** a process snapshot. Running processes are recorded as resources with a restorability status (restartable, reattachable, or lost).

## 16.3 Checkpoints and rewind

- Before each edit batch, NASAQ snapshots the affected files into a **shadow Git repository** (outside the user's repo, under app data). This works even in non-Git folders and never pollutes the user's history.
- `rewind` restores **files, conversation, or both** to any checkpoint. Forking from a checkpoint creates a new session branch.
- External side effects (sent messages, deployments, database writes) **cannot be rewound**. The UI marks them clearly and the external action manager (§22.5) handles compensation where possible.

---

# 17. Planning and Task Graph Engine

- Hierarchical decomposition, dependencies, parallel branches, conditional steps, priorities, deadlines.
- **Every task has acceptance criteria** (tests to pass, behaviors to demonstrate, files that must not change) and a **definition of done** with the required evidence.
- Dynamic replanning when evidence contradicts the plan. Failures propagate to dependents.
- Ownership and locks: one owner per task, file-level soft locks between agents, and conflict detection on overlapping edits (worktrees for parallel agents).
- Progress estimation from completed tasks, remaining budget, and historical durations.

---

# 18. Multi-Agent Collaboration

## 18.1 Mechanisms

Direct messaging, structured delegation, request/response, pub/sub events, shared workspace, blackboard, proposals and objections, decision records, handoffs, targeted broadcasts.

> Communication is not shared memory, and communication is not orchestration. Messages record interactions; the coordinator owns task lifecycle; artifacts and knowledge have their own records.

## 18.2 Canonical envelope

`message_id`, `thread_id`, `sender {agent_id, version, session}`, `audience`, `type`, `intent`, `correlation_id`, `task_id`, `priority`, `payload` (schema-validated), `artifact_refs`, `evidence_refs`, `response_required`, `expires_at`, `timestamps`, `delivery_state`, `schema_version`.

Types: request, response, task_assignment, task_update, task_result, notification, proposal, objection, approval_request, approval_result, clarification, handoff, cancellation, failure.

Messages are **validated, versioned, permission-checked, and treated as untrusted input**.

## 18.3 Topologies

Start with hierarchical manager/worker, sequential pipelines, and blackboard. Add controlled peer-to-peer later.

## 18.4 Governance

Prevent message storms, loops, circular delegation, duplicate work, lost messages, stale context, conflicting ownership, and runaway cost. Use rate limits, delegation-depth limits, communication budgets, idempotency, acks, timeouts, dead-letter queues, and escalation to a human.

## 18.5 Identity

Each agent has an identity, version, workspace scope, capability set, and permission profile. **Delegated agents never automatically inherit the delegator's permissions.** Status values: idle, busy, blocked, waiting_approval, failed, offline.

## 18.6 Contract registry

Versioned OpenAPI specs, DB schemas, type definitions, interfaces, event schemas, acceptance criteria, and ADRs. Agents that depend on a contract are notified when it changes.

---

# 19. Inference Intelligence and Optimization

## 19.1 Request classification (cascade)

Deterministic rules → lightweight classifier → small model for ambiguous cases → strong model only when needed. Classifies intent, complexity, risk, required capabilities, context needs, expected tool use, reasoning effort, and freshness. **A classifier recommends routing; it never grants permissions.**

## 19.2 Routing

Chooses the model by measured task quality, modalities and tool support, context and output limits, privacy requirements (for example, "local-only" projects), latency, cost, provider health, and rate-limit headroom. Supports escalation, fallback, downgrade, circuit breakers, and provider failover. Every decision is recorded with its reason.

Named routes (`route:smart`, `route:fast`, `route:cheap`, `route:local`, `route:vision`) let agents state intent without hard-coding models.

## 19.3 Token and prompt optimization

Per-tokenizer counting, dynamic budgets, semantic deduplication, compression that keeps constraints, chunk retrieval, dynamic tool schema selection, **prefix stabilization**, output caps, adaptive reasoning effort, provider prompt caching, and incremental context diffing.

## 19.4 Inference techniques

Provider prompt caching; local KV/prefix cache reuse; quantization; speculative decoding (local backends); batching and dynamic concurrency; distillation for narrow tasks (Phase 5 research); semantic response caching **only** for safe, equivalent, non-sensitive, non-action queries with identical permissions. Prompt caching and KV caching are measured separately.

## 19.5 Observability per request

Trace IDs, provider, exact model version, routing reason, input/output/cached/reasoning tokens, time to first token, throughput, latency, retries, errors, estimated vs. reported cost, context composition, tool-call count, outcome, and evaluation result.

## 19.6 Experiments

A/B and offline replay of models, prompts, context strategies, classifiers, routing policies, tool definitions, reasoning settings, and cache strategies on identical tasks and environments.

---

# 20. Codebase Intelligence

- Repository structure, build systems, and package managers detected (Cargo, npm/pnpm/yarn, pip/uv/poetry, Maven/Gradle, .NET, Go, CMake, Flutter/Dart).
- Tree-sitter syntax trees with incremental re-parsing via the file watcher.
- **LSP pool:** managed language servers (rust-analyzer, typescript-language-server, pyright/basedpyright, gopls, clangd, dart analysis server, and others), lazily started per project, with crash recovery.
- Symbol index, definitions/references, dependency graph, call graph (where available), import graph.
- API and database contract extraction.
- Git history and blame, change-coupling analysis (files that change together).
- Test map: which tests cover which files and symbols (from coverage runs when available).
- Hybrid retrieval: lexical (BM25) + symbol graph + embeddings + recency + runtime evidence.

> Embeddings alone are not code intelligence.

---

# 21. Execution and Sandboxing

## 21.1 Sandbox profiles

| Profile | Filesystem | Network | Processes | Use |
|---|---|---|---|---|
| `read-only` | Read workspace | None | No spawn | Plan mode, review |
| `workspace-write` | R/W workspace, R tool caches | Allowlist (package registries) | Spawn in job | Default coding |
| `networked` | R/W workspace | Policy allowlist via egress proxy | Spawn | Web research, API testing |
| `container` | Mounted workspace copy | Configurable | Full in container | Untrusted builds, risky scripts |
| `microvm` (remote) | Ephemeral | Configurable | Full | Phase 4+ high isolation |

## 21.2 Backends

- **Windows:** AppContainer / restricted token + Job Object + ACL grants; egress forced through a local proxy (WinHTTP/WinINet proxy env + Windows Filtering Platform rules for enforcement in Phase 4); containers via Docker Desktop/WSL2 or Windows containers when present.
- **Linux:** Landlock + seccomp-bpf + namespaces (bubblewrap); cgroups v2 limits; containers via Docker/Podman.
- **macOS:** Seatbelt profiles; containers through a Linux VM provider.

## 21.3 Egress control

All sandboxed network traffic goes through a NASAQ egress proxy, which applies domain allowlists per profile and project, logs every request, blocks private/link-local ranges by default (SSRF), and can require approval for new domains.

## 21.4 Never

Grant unrestricted host access because an agent asks for it; run tool packs outside their declared permissions; inject secrets into a process that doesn't declare a need for them.

---

# 22. Security, Permissions, and Human Control

## 22.1 Threat model

Prompt injection (web, repos, docs, tool output, agent messages); data exfiltration; credential theft; tool abuse; SSRF; path traversal; sandbox escape; malicious packages (PyPI/npm typosquatting, install scripts); malicious extensions; resource exhaustion; unauthorized delegation; cross-workspace leakage; FFI memory-safety bugs; IPC hijacking by other local users or processes; supply-chain compromise of NASAQ itself.

## 22.2 Permission model

Least privilege at the user, workspace, project, environment, agent, tool, resource, and action levels. Separate capabilities: read, write, execute, network, deploy, admin, secrets.

```toml
# .nasaq/policy.toml
[defaults]
mode = "ask"                         # ask | allow-listed | plan | auto

[[allow]]
tool = "shell.run"
match = ["pnpm test*", "pnpm lint*", "cargo test*", "pytest*", "git status", "git diff*"]

[[ask]]
tool = "shell.run"
match = ["pnpm add *", "pip install *", "git commit*"]

[[deny]]
tool = "shell.run"
match = ["git push --force*", "rm -rf /*", "Remove-Item -Recurse C:\\*", "format *", "reg delete *"]

[[deny]]
tool = "fs.*"
paths = ["**/.env", "**/*.pem", "~/.ssh/**", "%APPDATA%/**/Credentials/**"]
```

Command matching parses commands (PowerShell AST, bash AST via Tree-sitter) instead of using naive string prefixes, so chaining (`&&`, `;`, `|`) and substitution cannot slip past rules.

## 22.3 Autonomy levels

0 Observe · 1 Suggest · 2 Execute after approval · 3 Auto-execute low-risk within policy · 4 Autonomous within explicit boundaries. **Autonomy never replaces per-action policy enforcement.**

## 22.4 Prompt-injection defense

- **Taint tracking:** content from untrusted sources is labeled. When untrusted content is in context, high-risk tools (network egress with data, sending messages, writing outside the workspace, using secrets) require approval regardless of autonomy level. This breaks the "private data + untrusted content + exfiltration channel" combination.
- Instructions found in data are never followed as instructions; they are surfaced to the user.
- Tool output is shown to models in delimited, labeled blocks.
- An independent classifier screens tool results for injection patterns as a signal, not a guarantee.

## 22.5 External action manager

For consequential actions (email, publishing, cloud deletion, production DB changes, DNS, deployments, payments): preview, risk classification, approval, idempotency key, execution record, post-action verification. Each action is classified as reversible, compensatable, or irreversible, and irreversible actions always require approval.

## 22.6 Secrets

Never expose raw credentials to models. Scoped secrets are injected only into approved execution environments (env vars or files that exist only for the process's lifetime). Secrets are redacted from logs, context, and artifacts (exact-value and pattern redaction). OAuth lifecycle and revocation are supported, every secret access is audited, and dev and prod credentials are separated.

## 22.7 Local hardening

IPC restricted to the current user (pipe DACL / socket mode 0600) with a per-session auth token; signed binaries; signed provider manifests and tool packs; dependency auditing (`cargo-deny`, `cargo-audit`, `pip-audit`, `npm audit` equivalents in CI); SBOM for every release; reproducible builds as a Phase 5 target.

---

# 23. Extensions: MCP, Skills, Plugins, Hooks

| Mechanism | What it is | Trust |
|---|---|---|
| **Tool packs** (Python/JS) | Typed tools with manifests, locks, permissions | Sandboxed, signed |
| **MCP servers** | External tool/resource servers (stdio or HTTP) | Sandboxed when local; scoped tokens when remote |
| **NASAQ as MCP server** | Expose NASAQ tools/tasks to other clients | Auth required |
| **Skills** | Folders of instructions + scripts + resources, loaded on demand when relevant | Scripts run as tool-pack code |
| **Agent & workflow templates** | Versioned agent definitions, pipelines | Data |
| **Slash commands** | User-defined prompt templates with arguments | Data |
| **Hooks** | Scripts on lifecycle events: `pre_tool`, `post_tool`, `pre_commit`, `on_stop`, `on_approval`, `session_start` | Run in a sandbox; can block or modify per policy |
| **WASM plugins** | Pure functions (formatters, validators, transforms) | Strongest isolation, no ambient authority |

The public marketplace is a non-goal for the first release. A curated, signed registry comes in Phase 5.

---

# 24. Environments: Development, Staging, Production

| Area | Development | Staging | Production |
|---|---|---|---|
| Database | Local SQLite / test Postgres | Prod-like Postgres | Hardened Postgres, backups, PITR |
| Credentials | Test keys | Staging keys | Secrets manager / OS keychain, prod-only |
| Data | Synthetic/sanitized | Sanitized copies | Approved real data |
| Logging | Verbose/debug | Structured | Structured, redacted, retained per policy |
| Sandboxes | Disposable | Hardened | Hardened, audited |
| Network | Controlled dev access | Allowlist | Explicit allowlists/egress controls |
| Model routing | Experimental | Candidate policies under eval | Approved, evaluated policies |
| Tool packs | Unsigned allowed (local) | Signed | Signed + approved |
| Approvals | Test policies | Enforced | Enforced |
| Backups | Snapshots | Scheduled | Scheduled, restore-tested |
| Updates | Continuous | Release candidates | Versioned, staged rollout, rollback |

Configuration is versioned; secrets are never committed; migrations are explicit; resource IDs are separate per environment; production changes go through release; feature flags allow gradual rollout; every deployment records application, schema, model-policy, tool-pack, and configuration versions.

**Production topology (Phase 5, optional):** Desktop/CLI → authenticated API → Rust control plane (Postgres, S3, NATS, secrets manager) → execution workers (sandbox, browser, document, remote, GPU) → model providers / local inference. The desktop and CLI keep working fully local; remote is opt-in.

---

# 25. Data Model and Storage

## 25.1 Entities

```text
Identity & scope:   User, Workspace, Project, Environment
Agents:             Agent, AgentVersion, AgentIdentity, AgentPermission, AgentTeam
Sessions:           Session, SessionBranch, Message, MessageAttachment, Checkpoint
Tasks & workflows:  Task, TaskDependency, TaskAssignment, AcceptanceCriterion,
                    Workflow, WorkflowRun, Activity, ExecutionCheckpoint
Execution:          ToolExecution, ProcessSession, TerminalSession, BrowserSession,
                    SandboxEnvironment, ToolHost, BackgroundJob
Context:            ContextItem, ContextSource, ContextManifest, ContextSnapshot,
                    ContextHandoff, ContextBranch
Knowledge:          ProjectMemory, DecisionRecord, KnowledgeDocument, KnowledgeChunk,
                    EvidenceReference
Comms:              AgentMessage, AgentConversation, AgentSubscription, AgentEvent, AgentHandoff
Models:             Provider, ProviderManifest, ProviderKey (SecretReference), Model,
                    ModelCapability, ModelPrice, ModelRequest, ModelResponse,
                    TokenUsage, ModelEvaluation, RoutingDecision
Toolchain:          Runtime, ToolPack, ToolPackVersion, ToolEnv, ToolLock, CacheEntry,
                    Tool, ToolVersion, ToolExecutionPolicy, McpServer, Extension
Artifacts:          Artifact, ArtifactVersion, ArtifactRelationship, Contract, ContractVersion
Governance:         Policy, PolicyVersion, ApprovalRequest, AuditEvent, SecretReference
Ops:                Trace, Metric, CostRecord, Budget, Backup, ConfigurationVersion
```

Stable ULID IDs, schema versions, timestamps, ownership, explicit relationships. Large blobs (artifacts, logs, screenshots, media) go in a **content-addressed store** referenced by hash and version.

## 25.2 Storage layout (local)

```text
%LOCALAPPDATA%\NASAQ\
  db\nasaq.sqlite            # global: providers, agents, settings, registry
  db\workspaces\<id>.sqlite  # per-workspace: sessions, tasks, context, knowledge
  cas\                       # content-addressed blobs
  shadow\<project-hash>\     # checkpoint shadow repos
  runtimes\ cache\ envs\     # toolchain (§13.3)
  logs\  traces\
<repo>\.nasaq\               # project config: NASAQ.md, policy.toml, agents/, tools/ (committable)
```

Migrations are forward-only with tested down-paths for the most recent version, plus automatic backup before migrating.

---

# 26. Protocols and APIs

| Interface | Protocol | Versioning |
|---|---|---|
| Desktop/CLI ↔ `nasaqd` | gRPC (Protobuf) over named pipe/UDS; server-streaming events | Semantic versioning; negotiated at connect |
| Flutter ↔ Rust in-process | `flutter_rust_bridge` generated API | `api_version()` check |
| Tool hosts / MCP | JSON-RPC 2.0 over stdio/HTTP; MCP-compatible | Capability negotiation |
| Remote workers | gRPC over mTLS | Versioned |
| Headless CLI output | JSON Lines event stream (`--output-format stream-json`) | Documented schema `nasaq.events.v1` |
| Handoff packages | Signed archive (manifest + summaries + references + checksums) | `nasaq-handoff.v1` |
| Public HTTP API (Phase 5) | REST/Connect + OpenAPI | `/v1` |

**Event stream example (headless):**

```json
{"type":"session.started","session_id":"ses_01J...","model":"openrouter/...","ts":"..."}
{"type":"assistant.delta","text":"Looking at the failing test..."}
{"type":"tool.call","id":"tc_1","tool":"tests.run","args":{"filter":"auth"}}
{"type":"tool.result","id":"tc_1","status":"failed","summary":"2 failed","artifact":"cas://..."}
{"type":"approval.required","id":"apr_7","action":"shell.run","preview":"pnpm add jose"}
{"type":"task.verified","task_id":"tsk_3","evidence":["cas://test-report"]}
{"type":"session.completed","cost_usd":0.84,"tokens":{"in":182340,"out":9211,"cached":121000}}
```

---

# 27. Observability and Operations

Every task can be traced end-to-end: request → planning → context assembly → model request/response → tool selection/execution → agent communication → approval → artifact → verification → result, with correlated trace IDs across agents, workflows, models, and tools.

**Metrics**

- **Agents:** success rate, duration, retries, stalls, tool calls, delegation depth, human interventions.
- **Models:** tokens, cost, latency, TTFT, throughput, error and rate-limit rates, routing/fallback frequency, quality by task class.
- **Toolchain:** env build time, cache hit rate, host cold-start rate, tool error rate, tool latency, disk use.
- **Execution:** CPU, RAM, GPU/VRAM, disk, network, sandbox duration, process count, queue depth, worker health.
- **Communication:** messages per task, delivery failures, latency, duplicate work, waiting time, communication cost overhead.
- **Context:** size, retrieval relevance, token efficiency, cache hit rate, compression ratio, transfer fidelity, stale-context incidents.
- **UI:** frame time, jank rate, startup time, IPC latency.

Telemetry is **local by default**. Remote export is opt-in, redacted, and documented. Crash reports are opt-in and scrubbed of paths and secrets.

---

# 28. Evaluation and Benchmarking

Build the benchmark suite **before** optimizing aggressively.

**Coding:** implement a feature in an unfamiliar repo; diagnose a complex bug; refactor without regressions; add missing tests; improve performance; review a security issue; migrate a DB schema; build and visually verify a UI; resume an interrupted task; switch models mid-task; coordinate parallel agents; diagnose a production incident; **Windows-specific tasks** (PowerShell scripts, MSBuild/.NET projects, path and CRLF edge cases).

**Toolchain:** create a tool pack from an agent script; install heavy Python/JS dependencies offline from cache; recover from a broken env; detect a malicious package install script.

**Platform resilience:** provider outage and fallback; rate-limit recovery; daemon crash and task restoration; malformed tool output; malicious doc/website content; concurrent file modification; denied approval; partial external action; context corruption; DB restore; Windows file locks; reboot mid-task.

**Dimensions:** correctness, completion rate, regression rate, cost per successful task, latency, human intervention, policy violations, recovery success, reproducibility, UX.

Compare against leading coding agents **using the same models, repositories, permissions, and criteria**. Feature count proves nothing.

---

# 29. Testing Strategy

| Layer | Tools | Gate |
|---|---|---|
| Rust unit/property | `cargo test`, `proptest`, `insta` snapshots | Every PR, 3 OSes |
| FFI contract | Generated-binding diff check + Dart ↔ Rust round-trip tests | Every PR |
| Platform conformance | PAL suite per backend | Every PR, 3 OSes |
| Fuzzing | `cargo-fuzz` on parsers, policy matcher, patch applier | Nightly |
| Flutter | Widget, golden (LTR + RTL), integration tests | Every PR |
| Provider adapters | Recorded-cassette tests + live smoke tests per provider | PR (cassette), nightly (live) |
| Tool hosts | Python/JS SDK tests; host crash/cancel/timeout tests | Every PR |
| Sandbox escape | Red-team suite (path traversal, symlink/junction tricks, env leaks, egress bypass) | Nightly + release |
| E2E agent scenarios | Scripted repos + mock/real models, deterministic graders | Windows per PR, others nightly |
| Performance | Criterion benchmarks + UI frame timing | Regression-gated |
| Upgrade/migration | Upgrade from N-1 and N-2 with real data | Release |

---

# 30. Distribution, Packaging, and Updates

- **Now:** standalone `nasaq` CLI archives for Windows x64 (`.zip`) and Linux x64 (`.tar.gz`) attached to each GitHub Release with SHA-256 checksums (see [`../process/releases.md`](../process/releases.md)).
- **Windows (with the desktop app):** per-user installer (no admin) + MSIX; Authenticode signing; `winget` manifest; portable ZIP.
- **Linux (with the desktop app):** AppImage and `.deb` first, `.rpm` next; Flatpak later.
- **macOS (later):** signed, notarized `.dmg`; Homebrew for the CLI.
- **Updates:** signed update manifests; staged rollout channels (nightly, beta, stable); daemon and UI updated together; automatic rollback on failed post-update health check; tasks drain or checkpoint before a daemon restart.
- **Runtimes and manifests** update independently of the app through signed channels.

---

# 31. Localization and Accessibility (Arabic-first RTL)

- Arabic and English from Phase 1, using Flutter `intl`/ARB with full **RTL layout mirroring**.
- **Bidirectional text done right:** code, paths, commands, and diffs always stay LTR inside RTL layouts; mixed Arabic/English prose uses correct bidi isolation.
- Arabic-capable fonts for UI and Markdown; Latin monospace for code; tested line heights.
- Agents respond in the user's language by default; code and identifiers are never translated.
- Accessibility: screen-reader semantics (Narrator/NVDA on Windows first), full keyboard navigation, focus management, high-contrast theme, scalable text, reduced-motion setting.
- Date, number, and currency formatting per locale (Hijri calendar display optional).

---

# 32. Five-Phase Implementation Roadmap

Each phase ships a **usable, testable product** with measurable exit criteria. Durations are indicative for a team of 4–6 senior engineers and will be re-planned after Phase 1.

## Phase 1 — Core Runtime, Windows Desktop, and BYOK *(≈ 3–4 months)*

**Goal:** a working model-independent coding agent on Windows and Linux, with CLI and Flutter desktop, connected to any major provider by API key.

**Week 0–3 spikes (de-risk first):** `flutter_rust_bridge` streaming terminal at 50 MB/s on Windows; ConPTY + Job Objects; named-pipe gRPC; uv-managed Python + pnpm store on a clean Windows VM with Defender on; AppContainer sandbox prototype.

**Deliverables**

- Rust workspace, `nasaq-platform` with **Windows and Linux backends** (PTY, IPC, secrets, process minimum).
- `nasaqd` daemon, gRPC API, event stream, autostart option.
- Flutter desktop shell (Windows) with design system, Arabic/English, RTL.
- `nasaq` CLI/TUI + headless `-p` mode with JSON event stream.
- **Provider system:** paste-key onboarding, detection, validation, discovery; OpenAI, Anthropic, Gemini, **OpenRouter**, generic OpenAI-compatible, Ollama/LM Studio local.
- Streaming, tool calls, usage, and cost tracking; spend caps.
- Agent loop with plan/act modes and mid-turn steering.
- Built-in tools: fs read/write/edit/multi-edit, glob/grep, shell (PowerShell/Git Bash/cmd), background processes, Git basics, `ask_user`, todo.
- **Managed Python runtime (uv) + `py.exec`** with cache; Node runtime install (tool packs come in Phase 2).
- Basic policy engine (allow/ask/deny rules, command parsing) and approvals.
- Sandboxing v1: Job Objects + restricted workspace profile.
- Checkpoints (shadow Git) and rewind.
- Session persistence, resume, fork.
- `NASAQ.md` (+ `AGENTS.md` / `CLAUDE.md` read compatibility).
- Basic tracing, logs, `nasaq doctor`.
- CI green on Windows and Linux for core + conformance; release archives for both.

**Desktop UI:** onboarding (paste key), home, workspace layout, chat with streaming, file explorer, terminal, model selector, diff viewer with hunk accept/reject, activity feed, approval prompts, spend indicator.

**Exit criteria**

- On a clean Windows 11 machine: install → paste an OpenRouter key → first response in **< 30 s**.
- A user opens an unfamiliar repo, asks for a change, the agent inspects and edits code, runs tests in PowerShell, the user reviews the diff, closes the app, reboots, and **resumes the same session with state reconciled**.
- Performance budgets in §6.4 met for startup, terminal, diff, and fuzzy find.
- Zero secrets found in logs, DB, or crash dumps (automated scan).

## Phase 2 — Context, Code Intelligence, and the Python/JS Toolchain *(≈ 3–4 months)*

**Goal:** durable project understanding, serious engineering workflows, and an extensible tool ecosystem.

**Deliverables**

- Context engine: budgeting, cache-aware layout, compaction, snapshots, handoffs, model switching; **Context Inspector** UI.
- Memory and knowledge engine with evidence-based writes and invalidation.
- Tree-sitter indexing, LSP pool, symbol/dependency graphs, hybrid code retrieval.
- Git worktrees, advanced diff management, change impact analysis.
- Test discovery and structured results; debugging and log inspection.
- **Tool packs:** manifest, Python SDK (`nasaq-tools`), TS SDK (`@nasaq/tools`), long-lived hosts, JSON-RPC/MCP protocol, locked envs from shared cache, offline builds, GC.
- `js.exec`; starter packs (docs, data, web).
- **Agent-authored tool promotion** with approval.
- MCP client (stdio + HTTP); dynamic tool discovery (`tools.search`).
- Skills, slash commands, hooks v1.
- Artifact manager; contract registry v1; documentation retrieval.
- Toolchain UI (runtimes, packs, cache, MCP servers).

**Exit criteria**

- The agent navigates a 500k-LOC repo through symbols, implements a nontrivial multi-file change with tests, and keeps verified knowledge across sessions **and across a mid-task model switch**.
- A heavy Python stack (pandas + pyarrow + playwright) builds into a new env in **< 10 s from warm cache** on Windows and works offline.
- An agent promotes a working script into a tool pack that passes its tests and is reused in a later session.

## Phase 3 — Multi-Agent Collaboration, Inference Intelligence, Linux & macOS *(≈ 3–4 months)*

**Goal:** efficient coordinated work across agents and models, and full cross-platform release.

**Deliverables**

- Agent registry, versions, identities, scoped permissions; Agent Manager UI.
- Communication protocol, durable messages, delegation, handoffs, pub/sub, blackboard, pipelines.
- Task graph with ownership and file soft-locks; **Mission Control** UI.
- Contract-change notifications.
- Request classifier cascade; model capability registry with measured quality; router with named routes, fallback, circuit breakers.
- Prompt caching integration, prefix stabilization, dynamic schema selection.
- Inference tracing and cost dashboards (**Model Ops**).
- Routing experiments and evaluation harness v1.
- Communication budgets and loop/storm protection.
- **macOS release (deferred):** Seatbelt sandbox backend, packaging, signing/notarization; ARM64 builds for Windows and Linux.
- WSL execution target on Windows.

**Exit criteria**

- Three agents on different providers (for example, one via OpenRouter, one native Anthropic, one local) complete a coordinated feature: they exchange structured artifacts, delegate, avoid duplicate ownership, and stay within cost and permission budgets.
- Router reduces cost per successful task by a measured margin against a fixed-model baseline at equal or better success on the internal suite.
- Identical E2E suite passes on Windows and Ubuntu LTS (macOS when it is added).

## Phase 4 — Full Engineering Environment and Reliable Execution *(≈ 4 months)*

**Goal:** move beyond code generation into running, testing, debugging, and deploying applications, with recoverable autonomy.

**Deliverables**

- Container and remote-worker adapters; microVM option for remote; WFP-enforced egress on Windows.
- Durable workflow engine hardening: timers, signals, long-running runs, recovery after reboot.
- Browser automation (CDP) + preview in the desktop; UI verification with screenshots and accessibility snapshots.
- Application run/preview management (dev servers, ports, health checks).
- Mobile emulator integration where available.
- Database engineering: schema analysis, migration testing on disposable DBs.
- API/integration testing; security analysis (SAST, dependency and secret scanning); profiling.
- Build, release, CI/CD integrations; deployment previews and rollback.
- **External action manager** with previews, compensation, and verification.
- **Independent verification engine** (separate verifier agent + deterministic checks).
- Environment discovery and portability; dev/staging/prod separation in the product.
- Backup and disaster recovery for local data.

**Exit criteria**

- Given a substantial feature request, NASAQ plans, implements, runs the app, reproduces and fixes failures, tests (unit + browser), prepares a deployment preview, and verifies outcomes, **surviving a forced daemon kill and a reboot mid-run** with permissions enforced throughout.

## Phase 5 — Production Platform, Ecosystem, and Continuous Improvement *(ongoing)*

**Goal:** robust, extensible, distributed, suitable for sustained daily team use.

**Deliverables**

- Optional production control plane (Postgres, S3, NATS, Temporal-class workflows, secrets manager); remote worker fleet; GPU workers.
- Multi-user workspaces, roles, shared agents and knowledge, SSO.
- **Mobile companion** (monitor, review, approve).
- Curated, signed registry for tool packs, skills, agent and workflow templates.
- WASM plugin host; NASAQ as MCP server; public API and SDKs.
- Quality-based routing optimization; local inference optimization; advanced caching/batching.
- Multimodal context continuity; research and evidence engine.
- Advanced code intelligence; technical-debt and maintenance intelligence.
- Production monitoring and alerting; configuration migration and rollback.
- Security hardening, external pentest, threat-testing program, reproducible builds, SBOMs.
- Full benchmark and regression suite; import/export and platform migration; extension developer docs.

**Exit criteria**

- Sustained multi-project engineering across local and remote environments, with published, measured reliability, cost, security, and quality targets met for 90 consecutive days.

---

# 33. Repository Structure

```text
nasaq/
├── apps/
│   ├── desktop/                 # Flutter app (windows/ linux/ macos/ runners)
│   ├── mobile/                  # Flutter companion (Phase 5)
│   ├── cli/                     # nasaq binary (thin, uses crates)
│   └── daemon/                  # nasaqd binary (thin, uses crates)
├── crates/                      # Rust core (§9)
├── toolchain/
│   ├── sdk-python/              # nasaq-tools (PyPI)
│   ├── sdk-js/                  # @nasaq/tools (npm)
│   ├── host-python/             # py-host runtime shim
│   ├── host-js/                 # js-host runtime shim
│   └── packs/                   # first-party tool packs (docs, data, web, browser, cloud…)
├── providers/                   # provider manifests (YAML) + JSON schema
├── protocols/
│   ├── proto/                   # gRPC/Protobuf
│   ├── events/                  # nasaq.events.v1 JSON schema
│   ├── tools/                   # tool manifest + JSON-RPC schema
│   ├── messages/ handoffs/ artifacts/
├── policies/                    # default policy & sandbox profiles
├── migrations/
├── configs/ development/ staging/ production/
├── evaluations/ coding/ toolchain/ context/ inference/ communication/ security/ windows/
├── tests/ e2e/ platform-conformance/ red-team/
├── docs/ architecture/ adr/ protocols/ security/ operations/ toolchain/ i18n/
├── scripts/                     # build, sign, release (PowerShell + bash equivalents)
├── .github/workflows/           # 3-OS matrix
├── Cargo.toml  melos.yaml  README.md  NASAQ.md
```

Early phases create only what they implement.

---

# 34. Architecture Decision Records

Record these as ADRs before or during implementation:

1. **Rust core, Flutter UI.** Domain logic, policy, state, and execution in Rust; presentation in Flutter.
2. **Daemon owns execution.** `nasaqd` is the single source of truth; UIs are clients.
3. **FFI for hot paths and secrets, IPC for everything durable.**
4. **Thin FFI façade with generated bindings,** versioned and CI-checked.
5. **Windows first, PAL for everything OS-specific,** with 3-OS CI from day one.
6. **Managed Python/Node runtimes with content-addressed caches;** no reliance on system runtimes.
7. **Python and JS/TS are the main tool ecosystems;** Rust for trusted built-ins; WASM for untrusted plugins.
8. **Tool hosts speak an MCP-compatible JSON-RPC protocol.**
9. **Paste-a-key provider onboarding with data-driven manifests.**
10. **Modular monolith first;** extract services only when scaling or isolation demands it.
11. **Canonical, provider-independent schemas** for conversations, tools, context, and handoffs.
12. **Context, memory, knowledge, and state are separate systems.**
13. **Durable execution with idempotent activities and reconciliation.**
14. **Shadow-Git checkpoints** for rewind without touching user history.
15. **Policy outside the model,** with AST-based command matching and taint tracking.
16. **Artifact-first collaboration** between agents.
17. **Independent verification** defines completion.
18. **Dev/staging/prod separation** for credentials, data, policy, and tools.
19. **Observability from day one, local by default.**
20. **Versioned, migratable contracts** for persistence and protocols.
21. **Local-first:** full function offline with local models.
22. **Arabic-first bilingual UI with RTL as a design constraint,** not a retrofit.

---

# 35. Risks and Mitigations

| Risk | Impact | Mitigation |
|---|---|---|
| Flutter desktop gaps (webview, IME, a11y on Windows) | UX holes | WebView2 on Windows; CDP screencast fallback; early IME/Narrator tests in Phase 1 spikes |
| FFI complexity / memory bugs | Crashes, security | Thin façade, no business logic in FFI, fuzzing, opaque handles, catch_unwind |
| Defender slowing npm/pip on Windows | Slow toolchain | Hardlinked caches, Dev Drive guidance, prewarmed envs, measured in CI on a Defender-enabled VM |
| Windows sandbox strength vs Linux | Weaker isolation | AppContainer + Job Objects + egress proxy; container profile for untrusted work; red-team suite |
| macOS Seatbelt deprecation | Future break | Abstracted backend; container/VM fallback; monitor Apple changes |
| Malicious PyPI/npm packages | Compromise | Sandboxed installs, install-script controls, lockfile hashes, typosquat detection, approval for new deps |
| Provider API churn | Broken adapters | Manifests + quirk profiles, cassette tests, nightly live smoke tests |
| Prompt injection via tools/web | Data exfiltration | Taint tracking, approval gates on risky tools under taint, egress allowlists |
| Context bloat and cost | Poor quality/cost | Budgets, compaction, routing, cost caps, Context Inspector |
| Scope creep (huge plan) | Late delivery | Strict phase exit criteria; non-goals; spikes first; re-plan after Phase 1 |
| Cross-platform drift | Costly ports later | PAL lint rule, conformance suite, 3-OS CI on every PR |
| Daemon single point of failure | Lost work | Supervisor restarts, durable activities, checkpoints, reconciliation |

---

# 36. Non-Goals for the Initial Release

- A public plugin marketplace (curated registry comes in Phase 5).
- Unrestricted peer-to-peer agent networks.
- Large-scale distributed microservices.
- Custom model training or a proprietary inference engine.
- Equal support for every programming language.
- Fully autonomous production deployments by default.
- Advanced knowledge graphs before relational knowledge is proven.
- Complex consensus algorithms.
- Replicating a full IDE editor (NASAQ focuses on review, edit, and accept).
- Using consumer chat subscriptions instead of API keys.
- Admin-required installation on Windows.

---

# 37. Definition of the First Complete Product

On **Windows**, then identically on Linux and macOS, NASAQ must reliably:

1. Install per-user with no admin and no system Python/Node.
2. Connect a provider by pasting an API key.
3. Open an existing Git repository and understand its architecture.
4. Create a project workspace with `NASAQ.md` and a policy.
5. Accept a nontrivial feature request.
6. Decompose it into tasks with acceptance criteria.
7. Assemble budgeted, provenance-tracked context.
8. Select a model by route and policy.
9. Read and modify code with checkpoints.
10. Execute commands in a sandboxed environment with the correct shell.
11. Install needed Python/JS libraries from the managed cache in isolated envs.
12. Run and interpret tests.
13. Launch the application where supported and inspect runtime behavior.
14. Fix discovered issues.
15. Produce a reviewable Git diff with per-hunk acceptance.
16. Verify acceptance criteria independently.
17. Preserve project knowledge and execution state.
18. Resume in another session, after a reboot, or with another model.
19. Optionally delegate an independent review to another agent.
20. Produce a traceable report of changes, tests, costs, and limitations.

> NASAQ is judged by how reliably it completes this workflow, not by how many buttons, models, or agents it exposes.

---

# 38. Glossary

| Term | Meaning |
|---|---|
| **nasaqd** | The per-user Rust daemon that owns execution and state |
| **PAL** | Platform Abstraction Layer (`nasaq-platform`) |
| **FFI** | Foreign Function Interface; in-process calls from Dart into Rust |
| **FRB** | `flutter_rust_bridge`, the binding generator |
| **BYOK** | Bring Your Own Key: users supply provider API keys |
| **Provider manifest** | Data file describing how to talk to a provider |
| **Route** | Named model intent (`smart`, `fast`, `cheap`, `local`, …) resolved by the router |
| **Tool pack** | A Python or JS/TS package of tools with a manifest, lockfile, and permissions |
| **Tool host** | Long-lived sandboxed process serving a tool pack over JSON-RPC/MCP |
| **Managed runtime** | NASAQ-installed, pinned Python or Node |
| **CAS** | Content-addressed storage |
| **Checkpoint** | Snapshot of files (shadow Git) and session state for rewind |
| **Taint** | A label marking context that came from untrusted sources |
| **Handoff package** | Portable, signed bundle for transferring work between sessions, agents, models, or machines |

---

# 39. Final Vision

NASAQ is a persistent AI engineering environment where:

- The user owns their projects, context, knowledge, tools, and execution history.
- Any supported model can take part, connected with nothing more than an API key.
- The whole Python and JavaScript ecosystem is available as safe, cached, reproducible tools, and agents can grow that tool library themselves under human approval.
- Agents collaborate through one common protocol.
- The platform understands codebases beyond text retrieval.
- Work moves between sessions, models, agents, and machines.
- Code changes are tested and verified, and applications can be run and inspected.
- Long-running work recovers from interruption.
- Risky actions are governed by explicit policy outside the model.
- Cost, latency, quality, and resource use are visible.
- Windows users get a first-class native experience, and Linux and macOS users get the same product.
- The CLI, desktop, and mobile apps are three windows onto one system.

> **The defining principle:**
> Build an engineering environment that uses AI models as **replaceable reasoning engines** and the world's open-source libraries as **governed capabilities**, not a chat application whose abilities depend on one model provider.

**نَسَق — order from many minds.**
