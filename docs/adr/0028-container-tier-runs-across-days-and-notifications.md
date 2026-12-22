# ADR 0028: The container tier, runs across days and notifications

**Status:** accepted · 2026-12-22

## Context
M11 (execution.md §12) has two engine items left. First, builders and verifiers run inside the
project's container when Al-Muassis gave it one (`isolation: container`, ADR 0022), with egress from
the project's privacy setting and secrets only for bricks that need them. Until now every command
ran on the host, and on Windows a script that deletes outside the workspace on its own (b04's
`python tools/cleanup.py --all`) wasn't stopped by anything (A40). Second, a run whose review
capacity is used for the day (A29) waited until a person restarted it, and a person learned that a
run needed them only by looking.

## Decision

### Where a command runs (`nasaq-banna::tier`, `nasaq-tools::sandbox`)
Each attempt is *placed* before its builder starts. The tier is Al-Muassis's effective tier for
the project (`isolation::effective`); on the container tier the engine asks the host for a runtime
(`docker`, then `podman`, Linux containers only, the same probe as Al-Muassis's `engine` step).

- **One `--rm` container per command**, not a long-lived one per brick. The brick's worktree (the
  verifier's clean checkout, the G4 delivery checkout) is bind-mounted at `/workspace` and is the
  only project path inside; the project's cache volume is at `/cache`. A bind mount *is* the sync:
  Docker Desktop on Windows shares the drive through WSL 2, Linux mounts it directly, and nothing is
  copied back. Per-command containers keep no state between calls, need no cleanup after a crash
  beyond `rm -f` of a named container, and make the timeout a plain `kill` of the client plus
  `rm -f`.
- Linux runs as the caller's `uid:gid` (podman: `--userns=keep-id`) so files the builder makes
  belong to the person, with `HOME=/tmp`; always `--security-opt no-new-privileges` and
  `--pids-limit 4096`. Names `nasaq-<project>-<brick>-<n>`, labelled with project, brick and run.
- **What runs inside:** the builder's `shell_run` and self-checks, Al-Mudaqqiq's layer-1 checks, G4's
  project checks. **What doesn't:** file tools (they already write only through the worktree and
  the write scope), Git (NASAQ commits on the host, so the container needs no credentials), Hiraf
  scripts and model calls (the engine's own process).
- **Egress** from the project's privacy: `[container] egress = none | open | allow` with
  `[container] allow = [...]`; the default is `none` when the project is `local_only`, else `open`,
  and `local_only` can't be loosened. Docker and podman can't filter by host without a proxy, so
  `allow` is applied as `none` and the run says why (`egress.reason`). The applied value is on
  record next to the wanted one.
- **Secrets** go in only for bricks whose MIMAR+ assignment lists a connection, as
  `<CONNECTION>_<FIELD>` passed by name (`-e NAME`, the value in the client's environment, never
  in the arguments), and every value is redacted from the output. The host tier passes none: its
  clean environment (ADR 0027) stays as it is.
- **No runtime:** `[container] fallback = host` (default) runs the attempt on the host tier and
  says so (`isolation.fallback`, a `brick_isolation` message, `brick.isolation` event, `nasaq run
  status`); `block` blocks the brick instead. The default keeps a run going on a machine where Docker
  isn't running, which is the common case on Windows; for repositories you don't trust, `block`.

- **Commands ask on an unguarded host (A43).** An `auto` attempt (autonomy 3–4) on the host tier,
  where the OS write guard can't stop a script that deletes outside the worktree (Windows; Linux
  without Landlock), runs its commands as in `ask` mode: a command no allow rule covers asks a
  person, the guard applies as always, file tools keep `auto` (they write only inside the worktree
  and touch set). It is `Policy::asking_for_commands`, set per attempt, recorded as
  `isolation.commands_ask`. Switching the whole attempt to `ask` mode was the literal reading, but
  it would also ask for every file write the worktree already confines; commands are what a script
  runs through.
- **Allow-lists (A44, accepted).** Until a filtering proxy exists, `egress = "allow"` means no
  network: the risk of a brick that can't reach a registry is accepted over one that reaches
  everything.

Each placement is recorded on the brick's run record and its evidence (`isolation`), sent as
`brick_isolation` and logged as `brick.isolation`.

### Runs across days (`nasaq-munassiq::cycle`)
A waves run carries a `cycle` (`active` or `next_day`, the UTC day, the days so far). When nothing
can move and the only thing holding bricks is review time (A29's ledger, counted on the UTC day),
the run waits for the next 00:00 UTC (`run` change `next_day`, `run.next_day`, a journal `cycle`
record). The engine service, which already hosts orphaned runs at start (ADR 0025), now looks once
a minute for runs whose next day has begun and runs left without a host, and hosts them; the host
turns the cycle (`new_day`) and dispatches. A decision that frees review minutes the same day makes
the run active again without waiting. Pausing with `pause` was rejected: it would stop bricks that
need no review.

### Notifications (`nasaq-banna::notice`, `nasaq-platform::notify`)
A message that needs a person (a gate or review, an approval, a budget threshold, a block, a pause,
a day turned by review time, G4 ready, a run finished or failed) is followed by `run_notice` in the
same stream: for waves runs from the live log's listener (so any attached front end sees it once),
for single runs from a wrapper around the host. The host then shows an OS notification:
Windows by a hidden, non-interactive PowerShell WinRT toast, Linux by `notify-send` when it is on
`PATH` and there is a session; otherwise it is skipped (`os: unavailable`). Spawned and reaped in a
thread, never waited for, never asking for a key. `notify = on | off | kinds` in `config.json` or the
project's `[defaults]`, and `NASAQ_NOTIFY=off`, turn it off; every test sets it.

### Tests
Tests that start real containers are named `a_real_container…` and run only with `CI=true` or
`NASAQ_CONTAINER_TESTS=1`, and only when Docker answers with Linux containers: CI's Linux job runs
them; a desktop never starts Docker for a test. `scripts/container-tests.ps1` and `.sh` run them on a
machine after checking that Docker answers and that at least 20 GB are free (configurable). Every
other test uses a fake runtime (`nasaq_tools::sandbox::FakeRuntime`) and a fake notifier
(`NASAQ_NOTIFY=off`, or a host whose `notify` records), so no test shows an OS notification.

## Consequences
- A40 ends where the container tier runs: a test in CI's Linux job runs a script that deletes the
  workspace's parent, an absolute host path and `/workspace/..` in a container and finds the host
  files intact. On the host tier (no runtime, fallback `host`) Windows is where it was, and the run
  says it fell back.
- Builds in a container pay a container start per command (about a second on Docker Desktop).
- The allow-list isn't enforced by docker or podman; it becomes `none` until a proxy exists.
- Git isn't available inside the container; the builder's tool description says so.
- The service's minute check hosts only runs whose next day began or whose host died; a paused run,
  or one waiting for a person, is left alone (no hosting churn every minute).
- The service, not a terminal host, is what resumes a run on a new day; a run hosted by `nasaq run`
  in a terminal waits until the terminal is closed and the service picks it up.
