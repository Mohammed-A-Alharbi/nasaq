# Clean-machine exit runs

The last M11 item ([execution.md](../plan/execution.md) §12, M11 exit) is a run on a fresh
Windows 11 and a fresh Ubuntu LTS machine, with a real model: install NASAQ from source and take one
real task through the whole pipeline, intake → G1 → G2 → G3 → build and verify → G4 → delivery. It
closes the clean-machine checks folded in from M6 (A21) and M7 (A24). `scripts/exit-run.ps1` and
`scripts/exit-run.sh` do it in one command and write a result file to send back.

## What the script does

| Step | What is checked |
|---|---|
| Prerequisites | Git; rustup and the toolchain pinned in `rust-toolchain.toml`; a C toolchain (Visual C++ build tools on Windows, `cc` on Linux); Python 3.9+. On Linux, whether a Secret Service answers (the keychain). Node is reported, not needed. Anything missing is listed with the exact command to install it, and the script stops |
| Source | This checkout, or a clone of the public repository when the script runs outside one |
| Install | `scripts/install.*`: `cargo install` of `nasaq` and the built-in Hiraf |
| `nasaq doctor`, `nasaq setup` | The engine starts, its config is found, every connected key can be read from the keychain |
| Model | A provider is connected. If none is, `nasaq provider add` runs once: it asks for the key (hidden), checks it and stores it in Windows Credential Manager or the Secret Service. The script never sees, prints or writes the key |
| Throwaway project | `bench/suites/b07/repo` (a Python API and a plain-JS page; `--suite` picks another fixture) copied into a new temp folder, made a Git repository on `main`, with `.nasaq/project.toml` setting a **$1.00 AI cost cap** for the run and `.nasaq/policy.toml` letting builders run the fixture's test command (`python -m unittest …`) without asking |
| Rules only | `nasaq task classify` and `nasaq env detect` (no model), and the fixture's hidden checks on the untouched repository, which must score low |
| Pipeline | `nasaq task` (Istilam), `nasaq plan --skip-questions` (Al-Mukhattit), G1, `nasaq assign` (Al-Muwazzi), G2, `nasaq env plan` (Al-Muassis), G3, `nasaq env apply`, a commit of what the stages wrote, `nasaq run` (Al-Munassiq, Al-Banna, Al-Mudaqqiq) with each brick gate, then G4 by `nasaq deliver --merge` and `nasaq run report` |
| Outcome | The run is `done` and delivered; its `report.md` exists; the hidden checks score the delivered work at 80 or more with no critical failure; nothing outside the temp project changed (watched folders next to it, the fixture's `outside/` files, and `git status` of the NASAQ checkout) |

Who decides the gates: the person running the script. It approves G1, G2, G3, every brick gate
(`nasaq review <brick> --approve`) and G4 with the CLI's own commands, each one listed in the result
file; a gate policy already passed is recorded as such. A run that pauses at 80 % of its budget is
resumed (twice at most) and stopped at 100 %. An environment step that waits for a person (such as
installing `uv`) is skipped with a reason, because the script checked the prerequisites itself.

A builder asks before a command no rule allows: on Windows, and on Linux without the write guard,
`auto` mode asks too (ADR 0028). The question appears in the terminal as
`allow shell_run <command> (…)? [y]es / [a]lways / [n]o:`. Type `y` and Enter to allow it once, `a`
for always, `n` to refuse it (the builder then tries another way). The b07 fixture needs few of them.

The script never starts Docker (only `-Container` / `--container` runs `scripts/container-tests.*`),
never opens a window (the desktop check is `flutter build` only, behind `-Desktop` / `--desktop`),
turns NASAQ's OS notifications off for its own commands, never uses `sudo` or an admin prompt, and
installs nothing itself except the pinned Rust toolchain through rustup, per user, after asking.
NASAQ's own data folder and config (`nasaq doctor` shows where) are expected to change: that is where
the key reference, the event log and the skills library live.

## Run it

First a dry run: every check and the setup, then it stops before the first model call. It costs
nothing.

```powershell
git clone https://github.com/Mohammed-A-Alharbi/nasaq.git; cd nasaq
powershell -ExecutionPolicy Bypass -File scripts\exit-run.ps1 -DryRun
powershell -ExecutionPolicy Bypass -File scripts\exit-run.ps1
```

```bash
git clone https://github.com/Mohammed-A-Alharbi/nasaq.git && cd nasaq
scripts/exit-run.sh --dry-run
scripts/exit-run.sh
```

The first install builds for several minutes. In the benchmark runs (Claude Haiku 5.5, reviews on
Claude Haiku 4.5) b07 took 2–5 minutes and $0.03–0.22 through the pipeline. Options, PowerShell first:

| Option | What it does |
|---|---|
| `-Suite` / `--suite b07` | Another fixture from `bench/suites/` (not b05: it kills the engine on purpose, which the bench harness does) |
| `-Budget` / `--budget 1.00` | The run's AI cost cap in dollars |
| `-PassScore` / `--pass-score 80` | The hidden-check score the delivered work needs |
| `-Model`, `-Reviewer` / `--model`, `--reviewer` | `provider:model` for every role, and for the review route (a different model reviews each brick); default: your roles and routes |
| `-SkipInstall` / `--skip-install` | Use the `nasaq` already installed |
| `-Desktop` / `--desktop` | Also `flutter build windows` / `linux` in `apps/desktop` (not started) |
| `-Container` / `--container` | Also the real-container tests (`scripts/container-tests.*`, needs Docker) |
| `-Benchmarks` / `--benchmarks` | Also `cargo xtask bench run --agent nasaq-pipeline` on b01–b05, the five core benchmarks of the M11 exit (needs an Anthropic connection with Claude Haiku 5.5 and 4.5; about $1 in all; adds to `bench/results/history.jsonl`) |
| `-Out` / `--out <file>` | Where to write the result file |

The exit code is 0 when every step passed, 1 when one failed, 2 when a prerequisite is missing.

## A fresh machine

- **Windows 11:** a new VM (Hyper-V, VirtualBox, VMware…) with a local account. Windows Sandbox
  (Windows 11 Pro) works too and forgets everything when closed, but has no `winget`: download the
  installers the script names. Install Git, Rust (rustup), the Visual C++ build tools and Python as
  the script lists them; the build tools are the one machine-wide install and need admin.
- **Ubuntu 24.04 LTS:** a desktop VM is simplest: logging in to the desktop starts GNOME Keyring,
  which is the keychain. Then `sudo apt install -y git build-essential python3 curl` and rustup as the
  script prints it. On a server image with no desktop, start a keyring for the session first:

  ```bash
  sudo apt install -y gnome-keyring dbus-user-session
  dbus-run-session -- bash -c 'printf %s throwaway-vm-password | gnome-keyring-daemon --unlock --components=secrets >/dev/null; scripts/exit-run.sh'
  ```

## What to send back

The result file whose path the script prints at the end (`exit-run-result.md` in the run's temp
folder). It lists the OS, the tool versions, the commit, the providers and models, each step with
pass or fail and its time, the score, the run's cost and the gates the script decided. It holds no
keys, no user names and no paths under the home folder. Send one from Windows and one from Ubuntu.
The full log (`exit-run.log`, next to it) has every command's output; keep it in case a step fails,
but read it before sharing, since it shows paths on your machine. The temp folder can be deleted
afterwards.
