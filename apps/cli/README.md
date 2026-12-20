# `nasaq` — the terminal app

Run NASAQ as a coding agent in any folder, on Windows (PowerShell) or Linux (bash). The desktop app
uses the same engine and project state ([pipeline.md §3.4](../../docs/plan/pipeline.md)).

## Install

```powershell
powershell -ExecutionPolicy Bypass -File scripts\install.ps1    # Windows
```

```bash
scripts/install.sh                                             # Linux
```

Both run `cargo install --path apps/cli --locked`, which puts `nasaq` in `~/.cargo/bin`. During
development, `cargo run -- <options>` works the same way.

Then connect a model once: `nasaq provider add` (paste a key; the provider is detected and the key goes
to the OS keychain: Windows Credential Manager, or the Secret Service on Linux).

## Start

```bash
cd ~/code/my-app
nasaq                                   # session in this folder
nasaq "explain the auth flow"           # session that starts with this message
nasaq -C ~/code/other-app               # work in another folder
nasaq --skip-permissions                # never ask (see Permissions)
nasaq -p "fix the failing test"         # answer once and exit
git diff | nasaq -p "review this diff"  # piped text is added to the prompt
```

## The interface

In a terminal, `nasaq` opens an interactive session in the NASAQ brand colours:

- **Banner**: provider, model, folder and permission mode.
- **Input box**: rules above and below, with the **mode line** under it, for example
  `▸▸ bypass permissions on (shift+tab to cycle)`. **Shift+Tab** cycles ask → auto → plan, plus
  bypass if the session started with `--skip-permissions` or you typed `/mode bypass`.
- **Tab title**: an icon showing the session state, so you can tell from another tab:
  `◐ ◓ ◑ ◒` turning while NASAQ works, `◉ … needs you` while an approval waits, `●` when the request
  finished, `✗` when it failed or was interrupted, `○` before the first request.
- **Spinner line** while it works: a pulsing dot, what it is doing (`Running cargo test…`), the time
  so far.
- **Tool lines**: `● Run(cargo test)` followed by `⎿` and the first line of the result (`--verbose` for all).
- **Approvals**: a menu (arrow or number keys): Yes · Yes, and don't ask again this session · No, and
  say what to do instead.
- **After each request**: `◆ Worked for 12s · 3.4k in · 210 out`.

| Key | What it does |
|---|---|
| Enter | Send (pasted text keeps its line breaks) |
| Ctrl+J, Shift+Enter, Alt+Enter | New line |
| Shift+Tab | Change permission mode |
| ↑ ↓ | History |
| Tab | Complete a `/command` |
| Esc | Clear the line |
| Ctrl+C | Interrupt NASAQ while it works; on an empty line, twice to quit |
| Ctrl+D | Quit on an empty line |

With piped input, or `--output-format json|stream-json`, NASAQ uses plain lines instead.

**Installs and setup.** NASAQ may install what a task needs (project package managers, and `winget` or
`scoop` on Windows, `apt`, `dnf` or `pacman` on Linux). Each install is a command, so `ask` mode shows it
for approval and `bypass` runs it. Commands get no keyboard input: NASAQ uses non-interactive flags
and `sudo -n`, and gives you the command when a password is needed.

## Options

| Option | Env var | What it does |
|---|---|---|
| `[PROMPT]` | | First message; with `-p`, the whole task |
| `-p`, `--print` | | Answer once and exit. Piped stdin is appended to the prompt |
| `-C`, `--cwd <DIR>` | | Folder to work in (default: current folder) |
| `--provider <NAME>` | `NASAQ_PROVIDER` | Which connected provider to use |
| `--model <ID>` | `NASAQ_MODEL` | Model ID (default: the provider's default) |
| `--permission-mode <MODE>` (alias `--mode`) | `NASAQ_PERMISSION_MODE` | `plan`, `ask` (default), `auto`, `bypass` |
| `--skip-permissions` (alias `--dangerously-skip-permissions`) | | Same as `--permission-mode bypass` |
| `--allowed-tools <RULES>` (alias `--allowedTools`) | | Rules that run without asking; repeatable |
| `--ask-tools <RULES>` | | Rules that always ask, even in `auto`; repeatable |
| `--disallowed-tools <RULES>` (alias `--disallowedTools`) | | Rules that are always refused, even in `bypass`; repeatable |
| `--system-prompt <TEXT>` | | Replace the built-in system prompt |
| `--append-system-prompt <TEXT>` (alias `--system`) | | Add to the end of the system prompt |
| `--max-tokens <N>` | | Output tokens per model call (default 8192) |
| `--max-turns <N>` | | Model calls per request before stopping (default 50) |
| `--no-tools` | | Plain chat; the model gets no tools |
| `--output-format <F>` | | `text` (default), `json` (one result object at the end, with `-p`), `stream-json` (one event per line) |
| `--verbose` | | Show tool output in full |
| `--theme <T>` | `NASAQ_THEME` | `night` (dark terminals, default) or `day` (light terminals) |
| `--color <WHEN>` | `NASAQ_COLOR` | `auto` (default), `always`, `never`. `NO_COLOR` also turns colour off |
| | `NASAQ_CONFIG` | Use another config file (tests, separate profiles) |

Subcommands: `nasaq provider add | list | models | default | remove | catalog`, `nasaq doctor`.

## Permissions

| Mode | Reads | File changes and commands |
|---|---|---|
| `plan` | run | refused |
| `ask` | run | ask, unless an allow rule matches |
| `auto` | run | run, unless an ask or deny rule matches |
| `bypass` | run | run without asking; only deny rules stop them |

Order of checks for every tool call: **deny rules → plan mode → bypass → ask rules → allow rules →
mode default**. Deny rules always win. The built-in deny rules block `.env` and key files, `.ssh`,
`.git/` internals, force-push and disk or system tools; `--disallowed-tools` and `[[deny]]` in
`.nasaq/policy.toml` add to them.

`bypass` has no sandbox yet (attention item A5): commands run with your user permissions. Use it in
folders under Git or that you can restore.

When nobody can answer a prompt (piped input, CI), `ask` refuses what needs approval. Use
`--allowed-tools`, `--permission-mode auto` or `--skip-permissions` there.

### Tool rules

A rule is `tool` or `tool(pattern, pattern…)`. Several rules can go in one argument, separated by spaces.

```bash
nasaq --allowed-tools "shell_run(cargo test*, cargo build*) fs_write(src/**)"
nasaq --disallowed-tools "shell_run(npm publish*)" --skip-permissions
```

- Tool names: `fs_read`, `fs_write`, `fs_edit`, `search_glob`, `search_grep`, `shell_run`, `todo_write`;
  globs work (`fs_*`), and `fs.write` means `fs_write`.
- For `shell_*` tools, patterns match commands (`*` is a wildcard). A chained command (`a && b`) is
  allowed only if every part is; anything with `$(…)` or backticks never auto-runs.
- For other tools, patterns are path globs relative to the workspace.

The same rules can live in `.nasaq/policy.toml` (`[[allow]]`, `[[ask]]`, `[[deny]]` with `tool`, `match`
and `paths`).

## In a session

| Command | What it does |
|---|---|
| `/help` | List the commands |
| `/mode <plan\|ask\|auto\|bypass>` | Change the permission mode |
| `/model [id]` | Show or change the model |
| `/clear` | Start the conversation over |
| `/usage` | Tokens used in this session |
| `/exit` | Quit (also Ctrl+D on Linux, Ctrl+Z then Enter on Windows) |

At an approval prompt: `y` once, `a` always for this session, `n` no, or type what to do instead.

## Output and colour

Answers go to stdout; tool activity, prompts and errors go to stderr, so `nasaq -p … > answer.md`
captures only the answer. Colours are the brand roles (primary, muted, warning, danger…) from
`brand/tokens.json`, checked by a test in `src/style.rs`.
