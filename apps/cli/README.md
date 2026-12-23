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

Then run `nasaq` and paste an API key when asked, or use `nasaq provider add` (the provider is detected, you pick a model from its list, and the key goes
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

## Build a plan end to end

The six roles take a task from text to a pull request (pipeline.md, execution.md). In a project
folder under Git, with a provider connected:

```powershell
cd ~\code\my-app
nasaq task "Add spend caps per API key" -a .\docs\spec.md   # Istilam: REQ-0001 and its sources
```

```bash
cd ~/code/my-app
nasaq task "Add spend caps per API key" -a ./docs/spec.md    # Istilam: REQ-0001 and its sources
```

Then, the same in PowerShell and bash:

```text
nasaq plan                      # Al-Mukhattit: the MIMAR plan; asks only questions that change it
nasaq plan show --tree          # read it
nasaq plan gate approve         # G1
nasaq assign                    # Al-Muwazzi: a model, Hiraf and a wave for each brick, within the budget
nasaq assign gate approve       # G2
nasaq env plan                  # Al-Muassis: what this computer and folder are missing
nasaq env approve               # G3
nasaq env apply                 # set it up, then the readiness report
nasaq run --dry-run             # the waves, lanes, budget and checks; writes nothing
nasaq run                       # Al-Munassiq runs the waves: Al-Banna builds, Al-Mudaqqiq verifies
nasaq review                    # the bricks waiting for you; approve or send back
nasaq run report                # first-pass yield, cost and review minutes against the estimates
nasaq deliver --pr              # G4: a pull request with the report (or --merge)
```

`nasaq flow "Add spend caps per API key"` does intake to environment in one go and stops at each
gate that waits for you (`nasaq flow --request REQ-0001` goes on). Every gate can pass on its own
only under a policy you set, and an agent never decides a gate on a task it submitted. Each step
is described below, and the desktop app shows the same pipeline on its Board.

## The interface

In a terminal, `nasaq` takes over the window it was started in (no new window and no full-screen
mode): it clears the screen and draws everything in the NASAQ brand colours. Output scrolls up as in
any terminal; the bottom of the window is redrawn in place.

- **First time in a folder**: NASAQ shows the folder and what's in it (`git · Rust, Node · 12 items`)
  and asks: *Work here* (remembered), *Only this time*, or *Not here*. Your home folder is never
  remembered.
- **Start screen**: the NASAQ mark beside `n a s a q`, the model and provider, the folder (`~` for
  home), and the version with the two keys to know (`/` for commands, Ctrl+Q to quit). The terminal
  shows only Latin text for the name: most terminals can't join or order Arabic letters.
- **No provider yet?** The input box asks for an API key (shown as dots). NASAQ works out the
  provider, checks the key, lists that provider's models to choose from, and saves the key to the OS
  keychain. `/provider` → *Add a provider* does the same later.
- **While it works**: the brand dot slides along a thread, beside a word in brand colours (`Weaving`,
  `Laying bricks`), the time, tokens so far and what it is doing:
  `╌╌╌●╌╌╌╌ Weaving · 12s · ↓ 1.2k · running cargo test`.
- **Around the input**: the rule above holds the permission mode and the model
  (`╶─ ask · approve changes · shift+tab ──── gpt-5 ─╴`); the rule below holds this conversation's tokens
  and cost (`↑ 12k ↓ 1.4k tokens · $0.0123`, or `$?` when a call's price is unknown) and the key that matters now (`/ for commands`, or `ctrl+s to stop` while it works). Shift+Tab cycles
  ask → auto → plan, plus bypass if the session started with `--skip-permissions` or you chose it in `/mode`.
- **Messages**: yours start with a bar (`▌`), answers with the brand diamond (`◆`).
- **Arabic**: most terminals (Windows Terminal, kitty, Alacritty, WezTerm, xterm) show Arabic reversed
  and unjoined, so NASAQ joins the letters, lays each line out right to left and aligns Arabic
  paragraphs to the right. GNOME Terminal and Konsole do this themselves, so NASAQ leaves the text alone
  there. `NASAQ_BIDI=on|off` overrides. Only the screen changes: copies and saved files keep the text
  as written.
- **Tool steps**: one line each, like a checklist: `✓ run   cargo test  12 passed  (+40 lines)`; `✗` in
  red when it failed (`--verbose` shows the whole output).
- **Approvals and every other choice are menus**: ↑ ↓ (or a number) and Enter; Esc to cancel. Long
  lists (models) filter as you type.
- **After each request**: `── 12s · ↓ 210 tokens`.
- **Tab title**: `◐ ◓ ◑ ◒` turning while NASAQ works, `◉ … needs you` while an approval waits, `●` when
  the request finished, `✗` when it failed or was stopped, `○` before the first request.

| Key | What it does |
|---|---|
| Enter | Send. While NASAQ works, the message is queued and sent next |
| Shift+Enter, Alt+Enter, Ctrl+J | New line |
| ← → | Move; Ctrl+← → jumps by word |
| ↑ ↓ | Move between lines; at the top or bottom, message history |
| Shift+arrows, Ctrl+A | Select text |
| Ctrl+C | Copy: the selection, else the line, else the last answer |
| Ctrl+V | Paste: copied files and a copied picture attach (see [Attaching files](#attaching-files)); text pastes as text |
| Backspace at the start of the input | Remove the last attached file |
| Ctrl+S, Esc | Stop NASAQ while it works |
| Ctrl+Q | Quit |
| Shift+Tab | Change permission mode |
| Tab | Complete a `/command` |
| Ctrl+W, Ctrl+Backspace | Delete the word before the cursor |
| Esc Esc | Clear the line |

Shift+Enter needs a terminal that reports it: Windows Terminal does; on Linux, kitty, WezTerm,
foot, Ghostty and recent GNOME Terminal do. Alt+Enter and Ctrl+J work everywhere. Copy uses the
system clipboard, or the terminal's own clipboard (OSC 52) over SSH.

With piped input, or `--output-format json|stream-json`, NASAQ uses plain lines instead.

### Attaching files

A file goes with your next message as a chip above the input (`▣ shot.png · 120.4 KB`):

- **Drop it on the terminal, or paste its path.** Terminals paste a dropped file as its path; NASAQ
  takes it when the whole paste is paths to existing files: quoted (`"C:\My Shots\a.png"`, `'…'`),
  with PowerShell's `& ` in front, as `file://` URLs, with `\ ` for spaces, `~/…`, or several at
  once (spaces or new lines between). Anything else, such as a path that doesn't exist or a folder,
  stays text.
- **Type `@path`** in the message: relative to the project, absolute or `~/…` (`@"my notes.md"` for
  spaces). It becomes a chip when you type the space after it, or when you send.
- **Ctrl+V** with files copied in Explorer, Files or Dolphin attaches them; with a copied picture (a
  screenshot) and no text, it attaches `pasted-image-1.png`, `-2`, …; with text, it pastes the text
  (office apps copy a picture of the text too, and that should paste as text).
- **Backspace** at the start of the input removes the last chip. Files over 200 MB, folders and
  unreadable files are refused with a one-line notice.

On send, a file inside the project is referred to where it is and one from elsewhere is copied into
`.nasaq/local/attachments/` (kept out of git), exactly as `nasaq serve` does; the message ends with an
`<attachments>` block, and the agent reads the files with its tools and skills (pictures through the
image skill, PDFs through the document skills). From the command line: `nasaq -p "what's wrong
here?" -a shot.png` or `nasaq "explain this" -a report.pdf -a notes.md`.

### Sounds

NASAQ plays gentle interface sounds (brand/sounds/) with what the OS has: Windows' own player, or
`pw-play`, `paplay` or `aplay` on Linux (none installed: no sound). In a session: a chime when it
opens (or `rewind` when it resumes a conversation), `send` when you send, `agent_done` when a reply
that took 8 s or more finishes, `approval_needed` when NASAQ asks to run something, `accept` or
`discard` for your answer, `error` when a request fails, `key_connected` when a key is added,
`toggle_on` / `toggle_off` for `/sound`. Runs play `approval_needed`, `checkpoint` (a brick merged),
`warning` (budget, blocked, paused), `run_complete` and `error` from the process that runs them.
`-p` plays nothing. Turn them off with `/sound`, `nasaq settings set sound off` (every project), `…
--project` (this project), or `NASAQ_SOUND=off` for one process.

**Installs and setup.** NASAQ may install what a task needs (project package managers, and `winget` or
`scoop` on Windows, `apt`, `dnf` or `pacman` on Linux). Each install is a command, so `ask` mode shows it
for approval and `bypass` runs it. Commands get no keyboard input: NASAQ uses non-interactive flags
and `sudo -n`, and gives you the command when a password is needed.

## Options

| Option | Env var | What it does |
|---|---|---|
| `[PROMPT]` | | First message; with `-p`, the whole task |
| `-p`, `--print` | | Answer once and exit. Piped stdin is appended to the prompt |
| `-a`, `--attach <FILE>` | | Attach a file to the first message (repeatable); with `-p` the prompt may be left out |
| `-c`, `--continue` | | Continue the most recent conversation in this folder |
| `-r`, `--resume [ID]` | | Resume a saved conversation by ID (or the start of it); with no ID, choose from a list |
| `--no-session-persistence` | | Don't save this conversation |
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
| `--no-command-guard` | `NASAQ_COMMAND_GUARD=off` | Turn off the Linux write guard for shell commands (see [Command guard](#command-guard)) |
| `--output-format <F>` | | `text` (default), `json` (one result object at the end, with `-p`), `stream-json` (one event per line) |
| `--verbose` | | Show tool output in full |
| `--theme <T>` | `NASAQ_THEME` | `night` (dark terminals, default) or `day` (light terminals) |
| `--color <WHEN>` | `NASAQ_COLOR` | `auto` (default), `always`, `never`. `NO_COLOR` also turns colour off |
| | `NASAQ_CONFIG` | Use another config file (tests, separate profiles) |
| | `NASAQ_DATA` | Use another data folder (conversations, events, projects, skills library) |
| | `NASAQ_HIRAF` | Extra folders to load skills from (a path list, like `PATH`) |
| | `NASAQ_BIDI` | `on`/`off`: lay out Arabic in NASAQ (default: on, except terminals that do it themselves) |
| | `NASAQ_SOUND` | `off`: no interface sounds from this process ([Sounds](#sounds)) |
| | `NASAQ_NOTIFY` | `off`: no OS notifications from this process |

Subcommands: `nasaq provider add | list | models | default | remove | catalog`,
`nasaq project new | list | add | open | remove`, `nasaq task [list | show | classify]`,
`nasaq source list | show | read | search | approve`,
`nasaq plan [answer | show | validate | revisions | diff | edit | propose | proposals | accept | reject | gate | modes]`,
`nasaq assign [show | waves | budget | pin | unpin | reassign | stale | revisions | diff | gate]`,
`nasaq env detect | plan | show | gate | approve | decide | apply | retry | skip | readiness | status | isolation | drift | files`,
`nasaq reconcile`, `nasaq impact`, `nasaq flow`, `nasaq adopt [show | approve | cancel]`,
`nasaq history [at | compare | facets]`,
`nasaq stage list | run`, `nasaq role list | set | reset | run`,
`nasaq route list | set | reset | strategy`, `nasaq sessions`,
`nasaq skills`, `nasaq events`,
`nasaq serve --stdio`, `nasaq doctor`.

## Projects

`nasaq project new "My Shop"` creates `~/NasaqProjects/my-shop` (`--path <dir>` for elsewhere) with a
`.nasaq/` shell (`project.toml`, and a `.gitignore` for `.nasaq/local/`). `nasaq project add <folder>`
registers a folder you already have; `list` shows them, `remove` forgets one and leaves the folder.
`nasaq project open <id or name>` starts a session in a project's folder, the same as `nasaq -C <folder>`
(other options still apply: `nasaq project open shop --skip-permissions`); `--path` only prints the folder,
for `cd (nasaq project open shop --path)` in PowerShell or `cd "$(nasaq project open shop --path)"` in bash.
Every command takes `--json`; the desktop app uses them. A project's id is the same key that names its
database, so a folder you used with `nasaq` before registering it keeps its conversations and events.

## Skills

Skills are tested instructions and scripts for specific jobs (read PDFs and images, write Word files,
GitHub, Supabase, Cloudflare, full-stack web apps). NASAQ sees each skill's name and description and
loads the full skill with the `skill_read` tool only when a request needs it. They come from, in order:
the project's `.nasaq/hiraf/`, folders in `NASAQ_HIRAF`, and the library
(`%LOCALAPPDATA%\nasaq\warsha\hiraf\` or `~/.local/share/nasaq/warsha/hiraf/`), which
`scripts/install` fills from the repository's [`hiraf/`](../../hiraf/) folder. `nasaq skills` lists what's
available. The format is in [`hiraf/README.md`](../../hiraf/README.md).

### Capabilities and connections

Skills also declare **capabilities**: jobs such as `document.read`, `image.create` or `web.search`,
each with one or more ways to do it (a local script, a service, an MCP server, a model by ability).
The model sees one tool per capability (`image_create`…) and fills in its fields; NASAQ picks the
way: local before self-hosted before cloud, free before paid, and never cloud when this project says
`cloud = never`. With `cloud = ask` (the default) any call that would send data to a cloud service or
model asks you first, even in auto mode. Each call is recorded as a `capability.used` event with what
ran, what it cost and why other ways were skipped.

```bash
nasaq capabilities                         # what each capability would use here, and why not the others
nasaq connect list                         # services the skills can use, and which are set up
nasaq connect add brave-search             # asks for the key (hidden); it goes to the OS keychain
nasaq connect add searxng --set url=http://localhost:8888
nasaq connect remove brave-search
nasaq settings set cloud never --project   # keep this project's data on this machine
nasaq settings set pin.image.create draw   # always use this method when it can run
nasaq settings set model.vision openrouter:qwen/qwen3-vl --project
```

### Installing Hiraf and importing MCP servers

```bash
nasaq hirfa list                           # every Hirfa here: version, on/off, pinned, what it provides
nasaq hirfa install ./my-skills            # a folder (SKILL.md folders are wrapped), a .zip, or a Git URL
nasaq hirfa install https://github.com/me/kit.git --project   # into .nasaq/hiraf/ (commit it)
nasaq hirfa disable web-search             # off for every project; --project for this one only
nasaq hirfa pin documents 1.2.0            # this project keeps 1.2.0 (.nasaq/hiraf.lock, with a hash)
nasaq hirfa verify                         # pinned versions installed and unchanged?
nasaq hirfa remove documents --version 1.1.0
nasaq hirfa env                            # install Hiraf's Python/Node packages once, for every project

nasaq connect import ~/.cursor/mcp.json    # each server becomes a Hirfa; secrets go to the keychain
nasaq connect test github                  # connect, list its tools, note them for the model
```

Packages a Hirfa lists (`python_packages`, `node_packages`) are installed once per user into a
shared environment (`<data>/warsha/envs/`, a venv made with `uv` when it's there, else `venv` + `pip`;
`npm install --prefix` for Node) and reused by every project and every Hirfa that needs the same set.
`nasaq hirfa env` prepares them ahead of time; otherwise the first capability call that needs a
missing package prepares them. Nothing is installed system-wide and nothing needs admin rights.

Web search works as soon as one search connection is set up: `nasaq connect add langsearch`,
`brave-search`, `tavily` or `searxng` (keys go to the keychain). `nasaq capabilities` shows which one
`web.search` will use.

Installing shows what the Hirfa provides, what it needs, which services it connects to and whether
it sends data to the cloud, and asks first (`--yes` skips the question). Versions sit side by side in
the library; a project uses the newest unless its lock pins one.

Model steps ask for an ability (`vision`, `image`, `text`, `embed`), never a model name: the model set
for it with `model.<ability>`, else the session's model when it can, else a connected model that
can (local first).

`image_view` lets the model look at a PNG, JPEG, GIF or WebP file in the project (up to 3.5 MB), for
screenshots, photos, charts and rendered PDF pages. It needs a model that accepts images; the picture
goes to the same provider as the rest of the conversation.

## Roles and their models

Each role (Istilam, Al-Mukhattit, Al-Muwazzi, Al-Muassis, Al-Banna, Al-Mudaqqiq, Al-Munassiq, and a
`test` role) has a model you choose (pipeline.md §15.1). A choice is a specific model, `provider:model`, or a route, `route:fast`,
`route:balanced` or `route:smart`, and you say which model each route stands for:

```text
nasaq route set smart anthropic:claude-opus-5-5
nasaq route set fast anthropic:claude-haiku-5-5
nasaq role set muwazzi route:smart              # for all projects
nasaq role set muassis openai:gpt-5 --project   # this project only (.nasaq/project.toml)
nasaq role list                                 # what each role is set to and the model it uses now
nasaq role reset muwazzi                        # back to the role's default
```

You don't have to set routes. A route you haven't set is filled from the models you have connected,
whether they are all Claude, all OpenAI, all local or a mix: by the tier in the provider manifest,
else the price, else a local model's size (`qwen3:32b`). With Claude connected you get Haiku, Sonnet
and Opus. `nasaq route list` shows each route, `auto` for a filled one, and why it was chosen.
`nasaq route strategy cost` prefers the cheapest model of each tier (free local models first),
`local` uses only local models (a project with `local_only = true` always does), and `off` leaves
unset routes unset (ADR 0021).

The narrowest setting wins: a one-off `--model` on `nasaq role run`, then the project, then all
projects, then the role's default route. A model you can't reach (its provider isn't connected) is
skipped along the role's fallbacks, ending at your default provider and model, and `nasaq role list`
says what was skipped and why. Changes are recorded in the folder's events. In a session, `/role`
picks a role and then its model.

Each role runs inside its stage (`nasaq task`, `nasaq plan`, `nasaq assign`, `nasaq env`,
`nasaq run`); a brick is built on the model MIMAR+ assigned it, and reviewed on its verifier route,
which must differ from the builder's model. `nasaq role run` runs a role on its own: the `test` role
here, to try a model. A run returns
output checked against the role's JSON schema; if the model's answer doesn't match, the errors go
back to it and it tries again (up to 3 times):

```text
nasaq role run test "NASAQ helps teams build apps with AI"
nasaq role run test --model anthropic:claude-haiku-5-5 --json < notes.txt
```

## Tasks and sources (intake)

`nasaq task` hands NASAQ a task with its files. Intake (Istilam, pipeline.md §5) records the request as
`.nasaq/requests/REQ-0001/`, gives each file a source id (`SRC1`…) with a one-line digest in
`.nasaq/sources/index.yaml`, and classifies the request (size, risk, type) to pick the planning mode.
Copies and extracted text stay in `.nasaq/local/sources/` and are never committed (ADR 0017); the same
file attached again is the same source.

```text
nasaq task "Add spend caps per API key" -a spec.md -a theme.json -a requirements.pdf -a screen.png
nasaq task "أصلح خطأ عرض الحد" --mode mujaz --cloud never --skip-questions
nasaq task list                      # newest first, with size, risk and mode
nasaq task show REQ-0001             # classification with its reasons, and the sources
nasaq source list [--request REQ-0001]
nasaq source show SRC3               # how each page was read, flags, suspicious lines
nasaq source read SRC3 --pages 4-6 [--max-chars 5000]
nasaq source search "payment terms" [--source SRC3] [--limit 10]
nasaq source approve SRC3 [--pages 2]   # gate G0: read the unread pages with a model
```

Text-like files (Markdown, text, JSON, YAML, TOML, CSV, XML, HTML, `.env.example`, code) are read by
NASAQ itself. PDFs and Word files use the `documents` Hirfa, images the `images` Hirfa, on this computer
first (text layer, then OCR). Pages that still have no text are never dropped: they are listed as unread
with low confidence. Whether they may go to a vision model is the sources setting: `--cloud`, else
`[sources] cloud` in `.nasaq/project.toml`, else your privacy setting (`ask` by default). With `ask`,
`nasaq task` asks once (file, pages, model, estimated cost) when it runs in a terminal; otherwise the
pages wait for `nasaq source approve`. A missing package comes with its fix (`nasaq hirfa env documents`).
Files that look like secrets (`.env`, keys) are refused, never copied. Lines in a source that try to
instruct an AI are listed as suspicious, never followed. Agents read sources with the `source_read` and
`source_search` tools.

## Plans (Al-Mukhattit)

`nasaq plan` turns a request intake made ready into a MIMAR plan ([mimar.md](../../docs/plan/mimar.md)):
it asks only blocking questions (none in Lamha), plans Asas (pillar 0) when the project has no
foundation yet, decomposes the request down to bricks with the `mukhattit` role's model, runs the MIMAR
validator and sends its errors back, and in Mufassal and Shamil runs a critic pass. The result is a
revision in `.nasaq/plans/` (ADR 0018) and gate G1. A later request is added to the plan as a patch.

```text
nasaq plan                              # the newest ready request; questions asked here
nasaq plan REQ-0003 --mode mufassal     # lamha | mujaz | mufassal | shamil (default: the request's)
nasaq plan REQ-0003 --skip-questions    # no questions: the planner records assumptions
nasaq plan answer REQ-0003 --answer Q1="Per account" --skip Q2   # or --skip-all
nasaq plan show [REQ-0003 | --rev 4] [--tree | --md | --json]
nasaq plan validate [--rev 4 | --file plan.yaml]
nasaq plan revisions                    # newest first, with cause and validator counts
nasaq plan diff 3 4
nasaq plan edit patch.yaml              # add / update / move / supersede, as a new revision
nasaq plan propose "Split the rate-limit brick" [--node 1.2.1.3]
nasaq plan proposals | accept P-0001 | reject P-0001 --comment "…"
nasaq plan gate                         # where G1 stands
nasaq plan gate approve | send-back --comment "…" | cancel
nasaq plan gate approve-with-edits --patch patch.yaml
nasaq plan modes                        # the four modes and their limits
```

A patch file (YAML or JSON) is a list of operations; nothing is ever deleted and codes are never reused:

```yaml
summary: Split the rate-limit brick
ops:
  - { op: add, parent: "1.2.1", ref: a, node: { type: brick, title: "…", kind: code, … } }
  - { op: update, code: "1.2.1.4", set: { depends_on: ["@a"] } }
  - { op: supersede, code: "1.2.1.3", reason: "Split into 1.2.1.5 and 1.2.1.6" }
```

A revision with validator errors is saved as a draft and never becomes the live plan. Policy approves
G1 on its own only for a Lamha plan whose bricks are all low risk; an agent can never decide G1 on a
request it submitted. The modes are data: a project changes or adds them in `.nasaq/planning-modes.toml`.
The planner runs on the model bound to `mukhattit` (`nasaq role set mukhattit anthropic:claude-opus-5-5`),
else on the mode's route (`fast` for Lamha, `balanced` for Mujaz, `smart` for Mufassal and Shamil).

## Assignment (Al-Muwazzi)

`nasaq assign` assigns the live plan, once G1 has approved it, and writes MIMAR+ next to it in
`.nasaq/plans/` (pipeline.md §7, ADR 0020). For each brick it computes a difficulty score (1–10, with
the factors behind it) and picks a route by it (`fast`, `balanced`, `smart`, mapped by `[routes]`),
only from the models your keys reach and `[pool]` allows: high and critical risk never get less than
`balanced`, bricks that read images get a model that can, a `local_only` project gets local models
only. It also picks a fallback list and an escalation rule, a verifier on a different model, the Hiraf,
tools, MCP servers and connections the brick needs, the waves (Asas first, then by dependency, with
overlapping touch sets split apart), the coordinator, the estimated cost, and what Stage 3 must set up.
The `muwazzi` role's model then reviews the scores once and may move each by at most 2, with a reason;
if that call fails the computed scores stand. Gate G2 approves the result.

```text
nasaq assign                            # assign the approved plan (only stale bricks on later runs)
nasaq assign --dry-run                  # what it would write: nothing saved, no model call
nasaq assign --no-review                # no model call
nasaq assign show [1.2.1.3] [--rev 3] [--md | --json]
nasaq assign waves
nasaq assign budget [--choose O1]       # the estimate, the cap, and the cheaper options when over
nasaq assign pin 1.2.1.3 route:smart    # or provider:model, or human; kept on later runs
nasaq assign unpin 1.2.1.3
nasaq assign reassign 1.2.1.3 [--review]
nasaq assign stale                      # bricks the live plan changed under, and why
nasaq assign revisions | diff 2 3
nasaq assign gate                       # where G2 stands
nasaq assign gate approve | send-back --comment "…" | cancel
nasaq assign gate approve-with-edits --option O1 --pin 1.2.1.3=route:fast
```

When the plan changes, only bricks whose own fields changed (or whose dependency went away, or whose
model left the pool) are assigned again; every other assignment stays as it was, and `done` bricks are
never touched. A brick too large for one session or too vague to assign sends the plan back to the
planner with the reason (a send-back at G2 does the same with your comment). Project settings in
`.nasaq/project.toml`:

```toml
local_only = false              # true: local models only
isolation = "host"              # or "container"
[budget]
ai_cost_usd_cap = 20.0          # a request's own cap wins
per_brick_cap_usd = 3.0
[assign]
max_parallel_agents = 4
review_min_per_wave = 60
```

Policy approves G2 on its own only when there is a cap, every brick has a price, the estimate is within
the cap, and nothing is unassignable, stale or waiting to be connected; an agent can never decide G2
on a request it submitted.

## Environment (Al-Muassis)

Once G2 has approved MIMAR+, `nasaq env` sets up the project folder (pipeline.md §8, ADR 0022).
It works like this:
1. It detects what this computer has.
2. It plans only what is missing compared with MIMAR+ and `.nasaq/env/env.toml`. Nothing changes
   yet; `env.toml` is written from MIMAR+ the first time.
3. Gate G3 decides. Policy approves it on its own only when nothing is installed, connected or
   started, and nothing needs a secret.
4. It applies the steps one at a time.

A step that fails or needs you stops the run; `apply` again (or `retry`) goes on from there, and so
does a run after a crash.

```text
nasaq env detect                        # runtimes, tools, Docker/Podman, WSL, with versions
nasaq env plan [--dry-run]              # the steps; * = needs approval at G3
nasaq env approve [--remove service:redis] [--comment "…"]
nasaq env decide send_back --comment "…" | cancel
nasaq env apply [--no-diagnose]         # each step's result; a failure gets a suggested fix
nasaq env retry runtime:node | skip tool:flutter --reason "…"
nasaq env status | readiness [N] | files
nasaq env isolation [host | container] [--confirm]
nasaq env drift                         # env.lock compared with this computer now
```

NASAQ installs only per-user runtimes: Node (the official build, checked against its SHA-256, into
NASAQ's runtimes folder) and Python through `uv`. Git, uv, Rust, Flutter, Go, Docker, Podman and WSL
are guided. The step shows the command for Windows and for Linux and waits for you. NASAQ never runs
an admin install, changes the system PATH or changes your global Git settings. A connection that
needs a key waits for `nasaq connect add <id>`, which stores the key in the OS keychain.

The container tier writes `.nasaq/env/container/devcontainer.json` and creates the project's
container with data and cache volumes. Without a running Docker or Podman, G3 offers guidance,
switching to host, or cancel; NASAQ never lowers the tier on its own. Settings in
`.nasaq/project.toml`: `isolation = "host" | "container"`, and `[env] auto_approve = false` to make
every plan wait for you.

## Existing projects and adoption

For a project that already has a plan, NASAQ works on the difference (pipeline.md §9, ADR 0023).

```text
nasaq reconcile [--codemap]              # Git, the plan, bricks in flight, stale assignments, drift (reads only)
nasaq task classify "Fix the login crash" # type, size, risk, mode and lane, and why (saves nothing)
nasaq flow "Fix the login crash"         # intake → plan → assign → init, stopping at a gate that waits
nasaq flow --request REQ-0004            # go on after you decided a gate
nasaq impact REQ-0004                    # what it touches and where it overlaps bricks in flight
nasaq history [--kind plan] | at <unix> | compare plan 2 5 | facets
```

The plan only grows: nothing is renumbered, a removed node is superseded with a reason, and a
brick that is dispatched or done is never changed (a new brick `follows` it). The validator (E10)
refuses a revision that breaks this.

A **hotfix** on a ready project takes the fast lane: policy approves G1, G2 and G3 when the fix is
small (at most 3 bricks), costs at most $0.50 more, and installs or connects nothing. Turn it off
or change the limits in `.nasaq/project.toml`:

```toml
[fast_lane]
enabled = true      # false: every hotfix waits for you at each gate
max_bricks = 3
max_usd = 0.50
agents = false      # true: an agent's hotfix may take the fast lane too

[delta]
conflicts = "depend"  # or "ask": overlaps with bricks in flight wait at G1
```

**Adopting a repository** NASAQ hasn't seen: run `nasaq adopt` in it. NASAQ reads the languages,
build systems, test commands, layout, README, AGENTS.md/CLAUDE.md, CI and the variable names in
`.env.example` (never the values), and the runtimes the project pins or already has. It writes
nothing in the folder. The proposal (a NASAQ.md draft, a first plan with one rolling-wave pillar per
area, and the files approving writes) waits in NASAQ's data folder. `nasaq adopt approve [--nasaq-md
FILE]` writes NASAQ's files, records G1 and commits only those files as a baseline (the repository's
hooks don't run, and your own uncommitted work is left alone). The environment is planned, not
installed: `nasaq env apply` runs it after G3. `nasaq adopt cancel` drops the proposal.

## Building bricks (Al-Banna, Al-Mudaqqiq)

On a ready project (G1–G3 approved, the environment ready), NASAQ builds one brick at a time
(execution.md, ADR 0024). The brick is built in its own Git worktree in NASAQ's data folder, on
the branch `nasaq/run-NNNN-<brick>`, off a run branch `nasaq/run-NNNN` started at your `HEAD`.
Your branch and working tree never move.

```text
nasaq run 1.1.1.1 --dry-run              # the start rules, the models, limits, gates and checks; writes nothing
nasaq run 1.1.1.1                        # build, verify, review; waits at a gate or merges into the run branch
nasaq run status [RUN-0001] | list | stop [RUN-0001]
nasaq brick show 1.1.1.1 | retry 1.1.1.1 [--note "…"] | skip 1.1.1.1 --reason "…"
nasaq review                             # the bricks waiting for you, with today's review minutes
nasaq review 1.1.1.1                     # its diff summary, checks, the review and cost (--diff: the patch)
nasaq review 1.1.1.1 --approve [--comment "…"] [--minutes 6]   # merged into the run branch, or done
nasaq review 1.1.1.1 --send-back "Return 429, not 500"   # a new attempt with your note
```

- **The builder** runs on the brick's assigned model with its autonomy as the permission mode
  (2 asks, 3–4 `auto`, never bypass). Its file tools refuse writes outside the brick's touch set and
  to NASAQ's or Git's records; after each step what changed inside the touch set is committed
  (`nasaq(<brick>): …`), anything else a command wrote is left out. It hands over with a report;
  NASAQ then runs the acceptance checks itself (twice back to the builder at most).
- **Limits** per attempt: turns (the brick's estimate × 1.5 + 5), cost (MIMAR+'s per-brick cap, else
  three times the estimate, else $2) and time.
- **Verification** runs in a clean checkout: every acceptance check, the project's checks, the touch
  set, forbidden paths, a secret scan and a false-fix check (tests deleted, removed, skipped or made
  trivially true). Then a review on a **different model** from the builder's. With only one model
  connected the review still runs, and the brick waits for you.
- **Evidence** is in `.nasaq/evidence/<brick>/` (`evidence.yaml`, `diff.patch`, `README.md`); runs in
  `.nasaq/runs/`. Settings in `.nasaq/project.toml`:

```toml
[run]
max_attempts = 3     # per brick, before it is blocked
max_turns = 40       # default: from the brick's estimate
brick_minutes = 30
context_chars = 120000

[verify]
checks = ["cargo test"]   # default: the test commands adoption found
timeout_secs = 600
```

### Running a whole plan (Al-Munassiq)

`nasaq run` with no brick builds the whole plan in waves (execution.md §12 M9, ADR 0025). Bricks
are dispatched to builders in parallel, merged one at a time in dependency order into the run
branch, and paused for you when a gate, the budget or a failure needs you.

```text
nasaq run --dry-run                      # the waves, lanes, budget, coordinator and checks; writes nothing
nasaq run                                # the whole plan, live; Ctrl+C only stops following
nasaq run --bricks 1.1.1.1,1.1.1.2 --max-parallel 2 --detach   # some bricks, two builders, no live view
nasaq run attach [RUN-0002]              # follow a run again, from anywhere
nasaq run pause [RUN-0002] [--reason "…"] | resume [RUN-0002] | stop [RUN-0002]
nasaq run budget [RUN-0002] --raise-cap 8 | --cheap-only | --stop   # after the 100 % stop
nasaq run journal [RUN-0002]             # every step, as recorded before and after it ran
```

- **Where it runs:** in the engine service when it runs (`nasaq serve --socket`), else in the engine
  or terminal that started it. Closing the front end doesn't stop it; any front end can attach. After
  a crash or a reboot the next engine or `nasaq run resume` picks it up from the journal: finished
  bricks aren't built again and no brick is merged twice.
- **Dispatch:** at most `[run] max_parallel` builders (default `[assign] max_parallel_agents`); two
  bricks whose touch sets overlap never build at the same time; bricks that will wait for your review
  start only while their review minutes fit `[review] minutes_per_day` (90) less today's.
- **Conflicts:** a brick whose merge conflicts is rebased and resolved by its builder first; if that
  fails, NASAQ adds an integration brick `<code>-int`. Nothing is overwritten.
- **Failures:** retry, the route's fallback model, a stronger route, then `blocked`; a brick that
  fails verification every attempt is sent back to the planner as a plan proposal for you to approve
  at G1.
- **Budget:** new bricks pause at 80 % of `[budget] ai_cost_usd_cap` (`nasaq run resume` goes on),
  and everything stops at 100 % until you raise the cap, stop or continue only cheap bricks.

```toml
[run]
max_parallel = 2     # builders at once (at most 16)

[review]
minutes_per_day = 90
```

### Delivering a run (G4) and its report

When a run ends `done`, its report is written (`.nasaq/runs/RUN-NNNN/report.md` and `metrics.yaml`:
first-pass yield, cost and review minutes against the estimates, attempts, escapes) and it waits at
**G4** (execution.md §5, ADR 0026):

```text
nasaq run report [RUN-0003] [--json]     # the run report
nasaq deliver [RUN-0003]                 # the report summary and the options
nasaq deliver --pr [--title "…"] [--draft]   # push the run branch and open a pull request with the report
nasaq deliver --merge                    # merge the run branch into its target here
nasaq deliver --hold                     # keep it waiting
```

- **Options:** with a GitHub remote and `gh` signed in, a pull request first and a local merge
  second; otherwise a local merge. NASAQ never force-pushes, never merges a pull request and never
  changes branch protection.
- **Steps:** the target is merged into the run branch if it moved (a conflict stops it with the
  files), the project checks run, the run's records (report, evidence, reviews) are committed on the
  run branch, then it is merged or pushed, and the run's worktrees and merged brick branches are
  removed.
- **`approve_after`** bricks merge into the run branch first and wait for you; sending one back is
  counted as an escape. Your review minutes are kept in `.nasaq/local/reviews.yaml` and count
  against `[review] minutes_per_day` per UTC day, across runs.
- Bricks like ones that failed on their route before start one route up (Al-Muwazzi reads
  `.nasaq/local/history.yaml`).
- A delivered run leaves `git status` clean: its records are committed with the work, and NASAQ
  keeps its live copies in `.nasaq/local/live/`, so pulling a merged NASAQ pull request just works.

```toml
[delivery]
auto = false     # true: low-risk runs that passed every check and a different-model review deliver themselves
method = "pr"    # for auto-delivery: pr or merge (default: the recommended option)
remote = "origin"
draft = false
```

## Pipeline stages

The pipeline turns a request into a ready project in stages (istilam, plan, assign, init), then builds
it (build; pipeline.md §3.2). `nasaq stage list` shows them in order, what each reads and writes, and the gate after it.
`istilam`, `plan`, `assign`, `init` and `build` are built (`nasaq task`, `nasaq plan`, `nasaq assign`, `nasaq env apply` and `nasaq run` run them), and the `dummy`
test stage is there so the whole path can be tried now:

```text
nasaq stage run dummy                         # three steps, then writes .nasaq/local/runs/<run>/hello.yaml
nasaq stage run dummy --input '{"steps":5,"delay_ms":200}'
nasaq stage run dummy --input '{"ask":true}'  # ends with a question (needs input)
nasaq stage run dummy --json                  # the same messages the desktop app receives
```

Each run is recorded in the folder's events, so `nasaq events -f` in a second terminal, and the desktop
app's Board and Activity views, show it live, whichever process ran it.

## Engine for front ends

`nasaq serve --stdio -C <folder>` runs the engine for a front end such as the desktop app, speaking JSON
Lines on stdin/stdout. The protocol is in [`docs/plan/engine-protocol.md`](../../docs/plan/engine-protocol.md).

## Saved conversations and events

Each project folder has one SQLite database, `%LOCALAPPDATA%\nasaq\db\projects\<folder>-<hash>.sqlite`
(Windows) or `~/.local/share/nasaq/db/projects/…` (Linux); `nasaq doctor` shows its path. It holds:

- **Conversations**, saved after every request: the messages, model and token counts, never keys.
  Conversations saved as JSON files by NASAQ 0.1 are imported the first time (the files stay).
- **Events**, an append-only record of what happened: each request with its model, mode, outcome,
  tokens, cost (`cost_usd`, `null` when the price is unknown, and `price_source`) and time; each tool step; each approval and what you chose. `nasaq events` shows the last 20,
  `-n 50` more, `-f` keeps watching (open it in a second terminal while NASAQ works), `--json` prints
  one JSON object per line. `--no-session-persistence` turns off both.

 `nasaq sessions` lists them for the current folder;
`nasaq -c` continues the latest and `nasaq -r` lets you pick one. A resumed conversation keeps its own
provider and model unless you pass `--provider` or `--model`. With `-p --output-format json`, the result
includes `session_id` and `cost_usd` (`null` when a call had no known price).

## Models and prices

`nasaq provider models [name]` lists a provider's models with their context window, output cap,
capabilities (`text`, `vision`, `embed`, `tools`) and price in USD per million tokens, input · output.
`--json` prints the same as JSON; `--refresh` fetches the list again (it is cached for 24 hours in
`<data folder>/cache/models/<connection>.json`).

Each call's cost is worked out from the tokens the provider reports (cached input tokens at the cached
price, never twice) and the model's price, taken from the first of:

1. **`override`**: your own `prices` in the config file (`nasaq doctor` shows where it is), keyed
   `"<connection or provider>:<model>"`; `*` matches any run of characters:
   ```json
   "prices": {
     "ollama:*": { "input": 0, "output": 0 },
     "custom:my-model": { "input": 0.5, "output": 1.5, "cached_input": 0.05 }
   }
   ```
2. **`provider`**: what the provider's `/models` sends (OpenRouter sends prices).
3. **`manifest`**: the `models:` list in [`providers/<id>.yaml`](../../providers/README.md), copied from
   the provider's official pricing page with that page and the date it was checked.

A model with none of these has an unknown price: its cost shows as `$?`, never a guess.

## Defaults and project settings

Settings have two layers. Your **defaults** apply to every project; each **project** inherits them
or sets its own. The desktop app edits the same files (Settings and Rules).

| What | Default (every project) | This project | Combined |
|---|---|---|---|
| Instructions | `NASAQ.md` beside `config.json` | `NASAQ.md` in the folder | Both are read; the project's wins where they differ |
| Permission rules | `policy.toml` beside `config.json` | `.nasaq/policy.toml` | Rules add up; `inherit = false` in `[defaults]` drops your default rules |
| Start mode | `policy.toml` `[defaults] mode` | `.nasaq/policy.toml` `[defaults] mode` | The project's wins |
| Provider, model | `nasaq provider default` | `.nasaq/project.toml` `[defaults]` | The project's wins |
| Role models | `nasaq role set …` | `nasaq role set … --project` | The narrowest wins |
| AI cost cap per request | `nasaq settings set budget_cap 20` | `nasaq settings set budget_cap 5 --project` | The request's, then the project's, then yours; none means G2 waits for you |
| OS notifications when a run needs you | `nasaq settings set notify off` | `nasaq settings set notify review,delivery --project` | The project's wins; `on` when unset; `NASAQ_NOTIFY=off` turns them off for one process |
| Interface sounds | `nasaq settings set sound off` | `nasaq settings set sound on --project` | The project's wins; `on` when unset; `NASAQ_SOUND=off` turns them off for one process |

When the project's environment is on the container tier (`nasaq env`), a brick's commands and checks
run in a container with only its worktree mounted; `[container] egress`, `allow` and `fallback` in
`.nasaq/project.toml` set its network and what happens without Docker or Podman (ADR 0028), and
`nasaq run status` says where each attempt ran. A waves run whose review minutes are used for the day
waits for the next UTC day; the engine service (`nasaq serve --socket`) resumes it then.
`egress = "allow"` means no network until a filtering proxy exists (Docker and Podman can't allow
single hosts). On the host tier, where nothing stops a script that deletes outside the worktree
(Windows, or Linux without Landlock), a brick in `auto` mode asks before each command no allow rule
covers, as in `ask` mode.

```bash
nasaq settings show                     # each setting: default, this project, in force
nasaq settings set mode auto            # default for every project
nasaq settings set mode plan --project  # this project only
nasaq settings set model gpt-5 --project
nasaq settings reset mode               # this project inherits the default again
```

`nasaq doctor` shows where `config.json` is; the default `NASAQ.md` and `policy.toml` sit beside it.
Flags (`--permission-mode`, `--provider`, `--model`) win over both layers for one run.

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

`bypass` has no sandbox: commands run on your machine with your user permissions, inside the light
command guard below (owner decision A5). Use it in folders under Git or that you can restore.

### Command guard

Every `shell_run` command runs inside a light OS layer ([ADR 0011](../../docs/adr/0011-command-guard.md)):

- **It stops with everything it started.** A timeout, a stop (Ctrl+C, or Stop in a front end) or the
  command finishing also stops the programs it started, such as a dev server or a background `sleep`.
  Windows uses a Job Object; Linux uses a process group (a program that detaches itself with `setsid`
  is not followed).
- **Linux only: writes stay in known places.** With Landlock (Linux 5.19 or later), a command may write
  only below the project folder, the temp folder, `/dev`, and the tool folders in your home:
  `~/.cache`, `~/.npm`, `~/.cargo`, `~/.rustup`, `~/.local`, `~/.pub-cache`, `~/.bun`, `~/.deno`,
  `~/.gradle`, `~/.m2`, `~/.nuget`, `~/.config`. Reading is not restricted. When the kernel can't do
  this, commands run unguarded and the first command's output says so. A home folder that doesn't
  exist yet when the command starts can't be created by it.
- **Windows has no write guard**, only the Job Object.

`nasaq doctor` shows what the guard does on this machine. To let commands write anywhere you can, pass
`--no-command-guard` or set `NASAQ_COMMAND_GUARD=off`:

```powershell
$env:NASAQ_COMMAND_GUARD = "off"; nasaq
```

```bash
NASAQ_COMMAND_GUARD=off nasaq
```

When nobody can answer a prompt (piped input, CI), `ask` refuses what needs approval. Use
`--allowed-tools`, `--permission-mode auto` or `--skip-permissions` there.

### Tool rules

A rule is `tool` or `tool(pattern, pattern…)`. Several rules can go in one argument, separated by spaces.

```bash
nasaq --allowed-tools "shell_run(cargo test*, cargo build*) fs_write(src/**)"
nasaq --disallowed-tools "shell_run(npm publish*)" --skip-permissions
```

- Tool names: `fs_read`, `fs_write`, `fs_edit`, `image_view`, `search_glob`, `search_grep`, `shell_run`,
  `skill_read`, `todo_write`;
  globs work (`fs_*`), and `fs.write` means `fs_write`.
- For `shell_*` tools, patterns match commands (`*` is a wildcard). A chained command (`a && b`) is
  allowed only if every part is; anything with `$(…)` or backticks never auto-runs.
- For other tools, patterns are path globs relative to the workspace.

The same rules can live in `.nasaq/policy.toml` (`[[allow]]`, `[[ask]]`, `[[deny]]` with `tool`, `match`
and `paths`).

Some commands ask in every mode but `bypass`, whatever an allow rule says
([ADR 0027](../../docs/adr/0027-guard-audit-context-compression-and-cache-tracking.md)): deletes or
writes outside the workspace, anything that reads secrets or prints the environment, changes to
approval records, `nasaq` itself, publishing, deploys, production migrations, DNS and payments.
One exception: an allow rule you wrote whose pattern names `git push` lets a plain push run.

```toml
[[allow]]
tool = "shell.run"
match = ["git push*"]
```

That covers `git push`, `git push -u origin feat/x` or `git push origin HEAD`, but a force-push
(`--force`, `-f`, `+branch`), `--delete`, `--mirror`, `--all` and a push to the default branch (`main`,
`master`, `trunk` or the remote's `HEAD`, also as `HEAD:main` or while it is checked out) still ask.

## In a session

Type `/` to open the command list; ↑ ↓ and Enter (or Tab) to pick.

| Command | What it does |
|---|---|
| `/model` | Choose from the provider's models (filter by typing); saved as the default. `/model <id>` sets one directly |
| `/provider` | Switch to another connected provider, or add one by pasting an API key |
| `/mode` | Choose the permission mode (`/mode auto` sets it directly) |
| `/resume` | Choose an earlier conversation in this folder (`/resume <id>` opens one directly) |
| `/clear` | Start a new conversation and clear the screen (the old one stays saved) |
| `/copy` | Copy the last answer |
| `/sound` | Turn interface sounds on or off for every project (`/sound on`, `/sound off`) |
| `/usage` | Tokens and cost of each request in this session, and the conversation's total |
| `/task <text>` | Record a task with intake (`REQ`, classification, planning mode); attach files with `nasaq task -a` |
| `/setup` | The getting-started checklist (also `nasaq setup`): model, role models, skill packages, web search, tools, a first project |
| `/help` | Commands and keys |
| `/exit` | Quit (also Ctrl+Q) |

With plain lines (piped input), approvals are `y` once, `a` always for this session, `n` no, or text
saying what to do instead.

## Output and colour

Answers go to stdout; tool activity, prompts and errors go to stderr, so `nasaq -p … > answer.md`
captures only the answer. Colours are the brand roles (primary, muted, warning, danger…) from
`brand/tokens.json`, checked by a test in `src/style.rs`.
