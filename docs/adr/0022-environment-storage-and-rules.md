# ADR 0022: Environment plans, the step journal and G3

**Status:** accepted · 2026-12-21

## Context
Al-Muassis (pipeline.md §8) turns MIMAR+ requirements into a working environment: a Git repository,
the `.nasaq/` scaffold, runtimes, Hiraf, connections, MCP servers, services and an isolation tier.
It then writes `env.lock` and a readiness report. §8 lists the steps and the files
(`env.toml`, `env.lock`). It doesn't settle these questions:
- where the environment plan and its history live;
- what is committed and what stays on one computer;
- how a crash in the middle of an install resumes;
- what policy may approve at G3 without a person;
- how the "never silently downgrade" isolation rule is enforced;
- what NASAQ installs itself and what it only guides.

Everything here touches a real computer. It has to be repeatable, per-user, and safe to run twice.

## Decision
**Storage.** Committed with the project, written atomically:

```text
.nasaq/env/
  env.toml                   desired environment; created from MIMAR+ when missing, then only added to
  env.lock                   what was set up: versions, pins, health, readiness (no paths, no secrets)
  plans/plan-NNNN.yaml       every environment plan; written once (same hard-link numbering as ADR 0018)
  reports/readiness-NNNN.md  the readiness report for people, with readiness-NNNN.json beside it
  container/devcontainer.json  the container tier's definition (devcontainer-compatible)
.nasaq/plans/gates.yaml      G3 entries next to G1 and G2: gate "G3", rev = environment plan id
.nasaq/mcp.toml              the project's enabled MCP servers (top-level `enabled = [...]`)
.nasaq/connections.toml      connection references and status only; values live in the config and
                             secrets in the OS keychain
```

Machine-specific state lives in `.nasaq/local/env/`, which is never committed. It holds:
- `detection.json`, the last detection;
- `journal-NNNN.json`, the step journal of plan NNNN;
- `env.local.toml`: tool paths, managed PATH folders, the container and volume names, the engine
  and the baseline commit.

**Plans hold only the difference.** Detection and the files are compared with what env.toml and
MIMAR+ ask for (§9.5). Anything that is already in place is listed as `unchanged` and gets no step.
The steps `workspace`, `isolation`, `readiness` and `lock` are always present. A plan with the same
steps as the current one is not saved again, so a second `env_plan` changes nothing.

**Journal and resume.** Each step has its own check and is idempotent. The journal is saved before
a step starts (`running`) and after it ends. On the next `env_apply`:
- `done` and `skipped` steps are left alone;
- a step left `running` by a crash is run again, and its own check finds what was already done.

`retry_env_step` resets one failed or waiting step. `skip_env_step` records a reason, and readiness
lists the step as `waived`. Four steps can't be skipped: `workspace`, `readiness`, `lock`, and
done steps.

**G3 policy, outside the model.** A plan needs a person when any step:
- installs (Python through uv, Node);
- uses the network or a secret (connections, MCP servers);
- starts a container (the container tier, services);
- is blocked, for example the container tier with no running engine.

Policy (`policy:auto`) approves only a plan where none of these is true. `[env] auto_approve =
false` in `.nasaq/project.toml` turns that off. As at G1 and G2:
- an agent that submitted the request can't decide its gate;
- approve is refused while something is blocked;
- `approve_with_edits` may remove steps except the four required ones, and saves a new plan.

The `muassis` role only diagnoses a failed step: one call per failure, structured output. Its answer
is shown to the person and never run. With `cloud = never` and no `local_only`, no diagnosis is
made, because step output can name folders and hosts.

**What NASAQ installs.** Only per-user installs with no admin rights:
- Python through `uv python install`, when uv is present;
- Node as the official nodejs.org build, checked against its SHA-256 list and unpacked into
  `<data>/runtimes/node/<version>`.

Git, uv, Rust, Flutter, Go, Docker, Podman and WSL are *guided*. The step ends as `needs_input` with
the exact command for Windows and for Linux, and is checked again on retry. NASAQ never changes the
system PATH or global Git settings. Managed folders are given to NASAQ's own processes through
`env.local.toml`.

**Isolation.** The tier is the highest of MIMAR+'s requirement, env.toml and `project.toml`
`isolation`, unless a person chose it (`set_isolation`, recorded as `source = "user"`). Rules:
- A plan may raise the tier; only a person may lower it.
- Lowering below what MIMAR+ asks for needs `confirm`.
- A container tier with no running Docker or Podman blocks G3. The options offered are guidance,
  switching to host (which is that same confirmed choice) or cancel. NASAQ never falls back to host
  on its own.

The container tier works like this:
- one long-lived container per project, `nasaq-<folder>-<hash>`, from a runtime image (or
  `[isolation] image`);
- the folder is bind-mounted at `/workspace`;
- `data` and `cache` named volumes per §8.4;
- devcontainer features for other tools;
- services are separate containers with ports bound to 127.0.0.1;
- secrets go in only as `-e NAME` when a process starts.

**Baseline.** `lock` writes env.lock and, in a repository with no commits, makes the baseline
commit. `user.name` and `user.email` are set for that one commit only when the repo has none. In an
existing history only HEAD is recorded; NASAQ doesn't commit over someone's work.

**Without MIMAR+.** `env_plan` also works from env.toml alone, or from the defaults, so a folder can
be set up before any plan exists. MIMAR+, once approved at G2, adds its requirements.

## Alternatives considered
- **Install system toolchains** (rustup, the Flutter SDK, Docker Desktop) automatically. It would be
  convenient, but these need admin rights, change PATH, or are large downloads with their own
  licences and prompts. Guiding with the exact command keeps the person in control.
- **Fall back to host when Docker is missing.** Simpler, but it would quietly weaken a project's
  isolation (pipeline.md §8.4 says never).
- **Keep the journal in the event log.** Events are for history. The journal must be read and
  rewritten per step, and it is per computer, so it is a small file in `.nasaq/local/`.
- **A separate `env-gates.yaml`.** One gates file keeps G1–G3 together, and so reviews, the hub and
  front ends need one reader.
- **Let the model write the plan.** Not repeatable, and a model shouldn't decide what gets installed.
  The plan comes from code; the model only explains failures.

## Consequences
- `.nasaq/env/plans/` grows by one small YAML file per changed plan.
- Drift (`env_drift`) compares env.lock with this computer: versions, missing tools, Hirfa pins and
  stopped services. It reports and never fixes; fixing is a new plan.
- Running inside the container (agent commands through `docker exec`) is defined here (`exec_args`,
  secrets at process start), but the execution stage (M7) is what uses it.
- macOS is detected as `macos`, but the guides cover only Windows and Linux for now.
