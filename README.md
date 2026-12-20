<p align="center">
  <img src="brand/assets/headers/github-social-en.png" alt="NASAQ" width="720">
</p>

# NASAQ · نسق

A model-independent agent engineering platform: a Rust core, a Flutter desktop app with a live
canvas (Al-Lawha), and the `nasaq` CLI. Windows and Linux now; macOS later.

> **Nasaq** means order: a system arranged by a pattern. NASAQ takes a task, plans it with the
> MIMAR method, assigns models and tools, prepares the environment, and keeps every step visible.

## Where things are

| Start here | |
|---|---|
| [NASAQ.md](NASAQ.md) | Project rules: where things live and how changes are made |
| [docs/plan/roadmap.md](docs/plan/roadmap.md) | What is done and what is next (generated from `status/`) |
| [docs/plan/pipeline.md](docs/plan/pipeline.md) | The current build plan: intake → plan → assign → environment |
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
