<p align="center">
  <img src="brand/assets/headers/github-social-en.png" alt="NASAQ" width="720">
</p>

# NASAQ · نسق

A model-independent agent engineering platform: a Rust core, a Flutter desktop app with a live
canvas (Al-Lawha), and the `nasaq` CLI. Windows and Linux now; macOS later.

> **Nasaq** means order: a system arranged by a pattern. NASAQ takes a task, plans it with the
> MIMAR method, assigns models and tools, prepares the environment, builds and verifies it brick by
> brick, and delivers it as a pull request or a merge, keeping every step visible.

## The six roles

| Role | Arabic | What it does | Commands | Gate |
|---|---|---|---|---|
| Al-Mukhattit | المخطِّط | Plans the task as a validated MIMAR plan | `nasaq plan` | G1 |
| Al-Muwazzi | الموزِّع | Gives each brick a model, Hiraf and a wave, within the budget | `nasaq assign` | G2 |
| Al-Muassis | المؤسِّس | Sets up the environment and reports readiness | `nasaq env` | G3 |
| Al-Munassiq | المنسِّق | Runs the plan in waves, integrates, keeps the budget, recovers | `nasaq run` | G4 (`nasaq deliver`) |
| Al-Banna | البنّاء | Builds one brick in its own Git worktree | `nasaq run <brick>`, `nasaq brick` | `approve_before` |
| Al-Mudaqqiq | المدقِّق | Verifies a brick in a clean checkout, then reviews it on another model | `nasaq review` | `review`, `approve_after` |

All six run today, in the terminal and the desktop app. A walkthrough from task to pull request:
[apps/cli/README.md](apps/cli/README.md#build-a-plan-end-to-end).

## Where things are

| Start here | |
|---|---|
| [NASAQ.md](NASAQ.md) | Project rules: where things live and how changes are made |
| [docs/plan/roadmap.md](docs/plan/roadmap.md) | What is done and what is next (generated from `status/`) |
| [docs/plan/pipeline.md](docs/plan/pipeline.md) | The pipeline up to a ready project: intake → plan → assign → environment |
| [docs/plan/execution.md](docs/plan/execution.md) | Execution: run, build, verify, review and deliver (Al-Munassiq, Al-Banna, Al-Mudaqqiq) |
| [docs/plan/architecture.md](docs/plan/architecture.md) | Long-term platform design |
| [brand/](brand/) | Brand system: tokens, components, icons, logos, fonts |
| [apps/hub/](apps/hub/) | NASAQ Hub: the owner workspace (progress, canvas, notes, docs) |
| [docs/README.md](docs/README.md) | Index of all documentation |

## Use NASAQ in the terminal

Install the `nasaq` command once, then run it in any project folder (same on Windows and Linux):

```powershell
powershell -ExecutionPolicy Bypass -File scripts\install.ps1    # Windows
```

```bash
scripts/install.sh                                             # Linux
```

```bash
nasaq provider add                    # paste any API key; the provider is detected
cd ~/code/my-app && nasaq             # interactive session in this folder
nasaq -c                              # continue the last conversation here (nasaq -r to choose)
nasaq --skip-permissions              # no approval prompts (deny rules still apply)
nasaq -p "How is this project structured?" --permission-mode plan
nasaq --help                          # every option
```

`nasaq setup` (or `/setup` in a session) shows what's left to set up: a model, role models, skill
packages, web search, tools and a first project. All options: [apps/cli/README.md](apps/cli/README.md).

## The desktop app, and one folder to hand out

The desktop app ([apps/desktop](apps/desktop/README.md)) draws the same engine: projects, chat, files,
roles, skills and connections, in Arabic and English. To build one folder with everything (engine,
built-in skills, desktop app) and a zip of it:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\package.ps1    # dist\nasaq-<version>-windows-x64.zip
```

```bash
scripts/package.sh                                             # dist/nasaq-<version>-linux-x64.tar.gz
```

Unzip anywhere and run `nasaq_desktop` (or `nasaq` in a terminal). On first run NASAQ copies the
bundled skills into the user's library; nothing needs admin rights.

The CLI stores keys in the OS keychain (Windows Credential Manager, Linux Secret Service) and works
with OpenRouter, OpenAI, Anthropic, Google Gemini, Groq, xAI, DeepSeek, Mistral, Ollama, LM Studio and
any OpenAI-compatible endpoint. Modes: `plan` (read-only), `ask` (default; approve changes and
commands), `auto` (within `.nasaq/policy.toml`), `bypass` (`--skip-permissions`).

## NASAQ Hub (owner workspace)

Progress, plan, open decisions, notes and docs, on your own machine. Notes and answers are saved to
`apps/hub/data/*.json`, where agents read them:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\hub.ps1     # Windows
```

```bash
scripts/hub.sh                                               # Linux
```

## Develop

```bash
cargo test --workspace          # all crates
cargo xtask check               # repository rules (layers, brand tokens, generated status)
cargo xtask status              # regenerate roadmap.md and hub data after editing status/*.yaml
cd apps/hub && npm test         # hub tests (no packages to install)
```

Contributing: [CONTRIBUTING.md](CONTRIBUTING.md). Security: [SECURITY.md](SECURITY.md).

## License

[MIT](LICENSE). The bundled IBM Plex fonts are under the SIL Open Font License ([brand/fonts/OFL-IBM-Plex.txt](brand/fonts/OFL-IBM-Plex.txt)).
