# ADR 0011 — Command guard: Job Objects and process groups, plus Landlock on Linux

**Status:** accepted · 2026-12-20

## Context
`shell_run` runs the agent's commands on the host with the user's permissions. NASAQ has to work
inside people's existing projects with the tools they already installed (Flutter, npm, cargo…), so
the owner decided against Docker by default (attention item A5): commands run on the host, behind the
permission modes, the project-folder boundary and the blocked-command list, plus a light OS layer.

Two gaps remained. A command that timed out or was stopped only lost its shell: PowerShell or bash
was killed, but a dev server or watcher it started kept running. And nothing at OS level kept a
command's writes near the project.

## Decision
The guard lives in `nasaq-platform::process` (the only crate allowed OS-specific code) and
`shell_run` uses it for every command.

- **Process tree, always on.**
  - Windows: each command gets its own Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`. The
    child is created with `CREATE_SUSPENDED`, assigned to the job, and only then resumed, so nothing
    it starts can run outside the job. Stopping terminates the job; closing its handle does too.
  - Unix: the command leads a new process group (`process_group(0)`); stopping sends `SIGKILL` to
    the group.
  - The tree is stopped on timeout, when the request is stopped (the tool's future is dropped:
    Ctrl+C, or a stop from a front end), and when the command finishes, so leftovers don't hold its
    output pipes open or keep running unseen.
- **Write guard, Linux only.** When the kernel supports Landlock ABI 2 or later (Linux 5.19+), the
  command restricts itself between `fork` and `exec` so it, and everything it starts, may write only
  below:
  - the project folder,
  - the temp folder,
  - `/dev` (null, tty, pts…),
  - per-user tool folders that ordinary builds write to: `~/.cache`, `~/.npm`, `~/.cargo`,
    `~/.rustup`, `~/.local`, `~/.pub-cache`, `~/.bun`, `~/.deno`, `~/.gradle`, `~/.m2`, `~/.nuget`,
    `~/.config`.

  Reading is not restricted. ABI 1 is treated as unavailable because it forbids moving files between
  folders, which breaks builds inside the project. When Landlock is unavailable the command runs
  unguarded and the first command's output says why; `nasaq doctor` shows the state.
- **No write guard on Windows** (or macOS, later): Windows gets the Job Object only.
- **Opt-out:** `--no-command-guard` on `nasaq`, or `NASAQ_COMMAND_GUARD=off`, turns off the write
  guard. The process tree stays, because it is what makes timeouts and stops work.

## Alternatives considered
- **Docker or another container by default:** strong isolation, but the user's installed toolchains,
  caches and editors aren't inside it, and Docker isn't installed everywhere. Stays an opt-in for the
  later execution stage.
- **bubblewrap on Linux:** can also hide files from reads, but it is a separate program that isn't
  installed everywhere and needs user namespaces, which some distributions turn off. Landlock is in
  the kernel and needs no privileges.
- **Assigning the Job Object after a normal spawn:** simpler, but the child could start a process
  before it joins the job; creating it suspended closes that gap. `PROC_THREAD_ATTRIBUTE_JOB_LIST`
  would also do it but isn't reachable through the standard library's process API.
- **cgroups on Linux for the tree:** also follow processes that call `setsid`, but need a delegated
  cgroup (systemd) that isn't available everywhere. Process groups cover ordinary commands.

## Consequences
- `cfg(windows)`/`cfg(unix)` left `nasaq-tools`; its `platform-cfg` exception in `layers.toml` is gone.
- A command can no longer start something meant to outlive it (`nohup server &`, `Start-Process`);
  long-running servers are run outside NASAQ for now, as the tool description already said.
- On Linux, writing outside the listed folders fails with "Permission denied"; a tool folder that
  doesn't exist yet can't be created by a command. Users who need it pass `--no-command-guard`.
- A process that leaves its process group on purpose (daemons, `setsid`) is not stopped on Unix.
