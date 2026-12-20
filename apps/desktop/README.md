# NASAQ desktop

The NASAQ (نسق) desktop app for Windows and Linux, in Flutter. It is a front end over the same engine
as the terminal app ([`apps/cli`](../cli/README.md)): for each open project it starts
`nasaq serve --stdio -C <project folder>` and talks JSON Lines over stdin/stdout, as defined in
[`docs/plan/engine-protocol.md`](../../docs/plan/engine-protocol.md). Projects come from the one-shot
`nasaq project list | new | add | remove --json` commands.

The app is only UI over the engine (engine-protocol.md, "Logic lives in the engine"): every read or
write of project data — rule files, the board layout, events, stage runs — goes through a protocol
command, so the engine's tests cover it. The app adds layout and input handling.

## What it does

- **Projects** (home): every registered folder with its path and when it was last opened; missing
  folders are greyed out. *Create project* (name, optional folder; default `~/NasaqProjects/<slug>`),
  *Open folder* (a path, checked before it is added); both folder fields have *Choose…* for the
  system folder dialog (`file_selector`), and typing or pasting a path still works, *Remove from list* (the folder is not touched).
- **Workspace**, one engine per project:
  - Top bar: the mark (back to projects), project name, permission mode badge (bypass in the danger
    colour, with a confirmation), model menu, and the state: *Idle*, *Working* (the live dot),
    *Needs you* (an approval waits) or *Failed*.
  - **Chat**: your messages, the streamed answer (paragraphs, headings, lists, bold, inline code and
    code blocks in Mono), tool steps as rows (✓/✗, tool, subject; click to see the output in the
    inspector), the task list, approval cards (*Yes* / *Yes, don't ask again this session* /
    *No, and tell NASAQ what to do instead*), retries, and a footer per request
    (`Worked 12s ↑ 2.4k ↓ 180`). Saved conversations to resume, and *New conversation*.
  - Composer: Enter sends, Shift+Enter adds a line; while NASAQ works, Enter queues the message and
    *Stop* is shown; the conversation's token count.
  - **Attachments**: drop files anywhere on the workspace, press Ctrl+V with files or a screenshot
    on the clipboard, or use *Attach files*. PDFs, images, documents, code, anything. They show as chips
    above the text, each with an × (Backspace on an empty box removes the last one). Text pasted with
    more than 12 lines (or 2,000 characters) becomes a *Pasted text +464 lines* chip instead of filling
    the box; it's sent as part of the request. The engine copies files from outside the project into
    `.nasaq/local/attachments/` (never committed) and lists them for the agent, which reads them with
    its tools and skills on the model you chose. Sent messages show their files as chips, and long
    messages are folded.
  - **Sidebars**: the left one (sections and recent conversations) collapses to icons; both it and
    the inspector on the right are resized by dragging their edge (double-click resets). Sizes are
    remembered.
  - **Board** (Al-Lawha, first form): the pipeline stages from `list_stages` as nodes on a pan-and-zoom
    canvas, joined in order; stages not built yet are dimmed and say *Not built yet*. Each node shows
    its status live from `stage_started` / `stage_progress` / `stage_finished`: not run yet, running
    (the live dot, step N of M and the progress message), done ✓, failed ✗, needs input, sent back.
    *Run test stage* sends `run_stage` with `dummy` (one run at a time). Drag nodes to arrange them;
    positions and the view come from `get_layout` and are saved with `save_layout` 0.6 s after the
    last move. A minimap in the corner shows the visible part (click to move there); *Fit to view*.
    Selecting a node shows what it consumes and produces, its gate and its last run (outcome, error,
    questions, artifacts) in the inspector. The canvas stays left to right; labels follow the language.
  - **Roles** (pipeline.md §15.1): one card per role from `list_roles`, in order, with its name in
    the app's language and its purpose; the model it is *set to* (`provider:model` or `route:<name>`)
    and where (*This project*, *All projects*, *Default*); the model it *uses now* and the route it
    came through, each choice the engine skipped (a route that isn't set, a provider that isn't
    connected) as a warning line, or why nothing can be used as an error. Roles whose stage isn't
    built say *Runs once its stage is built*; their model can still be chosen. *Change model* lists
    the routes and every connected provider's models (`list_providers`, then `list_models` for each)
    and *Use default* (`binding: null`); the change goes to `set_role` with the scope chosen at the
    top (*This project* → `project`, *All projects* → `global`), and the engine's error (such as a
    folder that isn't a project) shows under the card. **Routes** (fast, balanced, smart and any
    others) show their model or *Not set* and change the same way with `set_route` (*Clear route*
    sends `null`). After any change the view lists roles and routes again. Each role that can run
    (`test` for now) gets a panel: text, *Run test role* → `run_role`, then each attempt
    (`role_attempt`) and each rejected answer with the schema errors (`role_rejected`) live, and at
    the end (`role_finished`) the output JSON in Mono, left to right, with the model used, attempts
    and tokens. One run at a time; `busy` and other errors show beside the button. The app only
    sends commands and draws replies: resolving, checking and writing settings files is the engine's.
  - **Rules**: the project's instructions (`NASAQ.md`, plus `AGENTS.md` / `CLAUDE.md` when present),
    its permission rules (`.nasaq/policy.toml`) and the project file, read with `read_rule` and saved
    with `write_rule`. *Create* asks the engine for its starter (`write_rule` with `create: true`).
    The engine checks permission rules when saving; a problem shows under the editor.
  - **Activity**: the folder's event log, live: the history comes from `events`, then
    `subscribe_events` pushes each new event (from this app, a terminal session or a stage run) until
    the view closes (`unsubscribe_events`); after an engine restart it subscribes again. Filter by kind.
  - **Notices**: on a tab other than the one it concerns, an approval, a finished request or a finished
    stage run shows a toast with *Open chat* / *Open board*. Successes close after 5 s; approvals and
    failures stay until dismissed, and an approval's toast goes when it is answered.
  - **Skills**: what `list_skills` returns.
  - **Settings**: providers and *Connect provider* (the key field is masked; the engine keeps the key
    in the OS keychain), model, permission mode with what each one means, theme (Night, Day, System),
    language (English, العربية), engine path, *Restart engine*.
  - First run without a provider (`ready.connected` is false): paste an API key, then choose a model.
  - If the engine can't start or exits: what happened, the last lines it wrote to stderr, and
    *Restart engine*.
- Keys: **Ctrl+S** stop, **Ctrl+N** new conversation, **Ctrl+K** focus the composer,
  **Shift+Tab** cycle ask → auto → plan (bypass only when chosen in the mode menu or Settings).
- Night is the default theme; Arabic lays everything out right to left. Colours, type, radius and
  spacing come from the brand theme; the fonts (IBM Plex Sans Arabic, IBM Plex Mono, SIL OFL) and
  icons are bundled.

Not yet: the rest of the canvas (pipeline.md §14: request, source and plan nodes, gates), OS
notifications, macOS.

## How it finds the engine

In this order, and Settings shows which one is used:

1. the path set in Settings (or *App settings* on the projects screen),
2. the `NASAQ_BIN` environment variable,
3. `nasaq.exe` (Windows) or `nasaq` (Linux) next to the desktop executable, so a release folder can
   ship both side by side,
4. `nasaq` on `PATH` (`cargo install --path apps/cli` puts it in `~/.cargo/bin`).

App settings (theme, language, engine path) are saved in `%APPDATA%\nasaq\desktop.json` on Windows
and `$XDG_CONFIG_HOME/nasaq/desktop.json` (default `~/.config/nasaq/desktop.json`) on Linux.

## Run in development

Needs the Flutter SDK with desktop support (exactly Flutter 3.47.8, pinned in `pubspec.yaml` and used by CI; change it there and in the lock file together when moving to a newer release). On Linux also
`clang cmake ninja-build pkg-config libgtk-3-dev`.

```powershell
cd apps\desktop
flutter pub get
flutter run -d windows
```

```bash
cd apps/desktop
flutter pub get
flutter run -d linux
```

### Without the real engine

`tool/fake_engine.dart` speaks the same protocol with canned answers: it streams text, keeps a task
list, asks one approval, runs fake tools (one fails), lists conversations, providers, models, skills
and events, pushes events after `subscribe_events`, lists roles and routes and resolves them like the
engine (project bindings in memory, global ones in `FAKE_NASAQ_HOME`; `set_role --scope project`
fails in a folder that isn't a registered project), runs `run_role test` with one rejected attempt
before the answer (text containing `fail` is rejected three times and fails), lists stages and runs `dummy` in four steps
(`FAKE_NASAQ_STAGE_OUTCOME` = `done`, `needs_input`, `send_back` or `failed` picks the ending), reads
and writes rule files in the project folder (with starters and a rough policy check) and the layout
in `.nasaq/canvas/layout.json`, and implements `project list | new | add | remove`. A message containing `fail` fails,
`retry` shows a retry, `slow` streams slowly. Projects it creates live in `FAKE_NASAQ_HOME`
(default: the temp folder); `FAKE_NASAQ_DISCONNECTED=1` starts without a provider to show onboarding.

```powershell
dart compile exe tool/fake_engine.dart -o build/fake_nasaq.exe
$env:NASAQ_BIN = "$PWD\build\fake_nasaq.exe"; flutter run -d windows
```

```bash
dart compile exe tool/fake_engine.dart -o build/fake_nasaq
NASAQ_BIN=$PWD/build/fake_nasaq flutter run -d linux
```

`tool/drive_main.dart` is the app plus debug service extensions (`ext.nasaq.tapText`, `ext.nasaq.tap`,
`ext.nasaq.type`) so a script can click through it over the VM service and take screenshots with
`_flutter.screenshot`, without a mouse: `flutter run -d windows -t tool/drive_main.dart`.

## Checks

```bash
flutter analyze
flutter test
```

Tests cover parsing and encoding every protocol message, the session reducer (streaming, tools,
todos, approvals, queueing, history, events, live events and resubscribing, stage runs, debounced
layout saves, rules, errors, engine exit), engine lookup, the Markdown subset, and the workspace with
a fake engine (`test/fake_link.dart` answers the board, roles, rules and event commands like the engine): a
full request with an approval, Arabic right-to-left, onboarding, engine exit, keyboard shortcuts, the
Board (nodes from `stages`, *Run test stage*, live status, dragging saves the layout, details, Arabic,
Day), Roles (`test/roles_test.dart`: parsing lines captured from the real engine, the session's roles,
routes and role runs, cards from `roles`, *Change model* sending `set_role` / `set_route` with the
scope and refreshing, inline errors, the test panel's attempts, rejections and output, `busy`,
Arabic, Day), Rules through `read_rule` / `write_rule`, live Activity, notices and the folder picker.

## Build

```powershell
flutter build windows --release
# build\windows\x64\runner\Release\nasaq_desktop.exe (ship the whole Release folder)
```

```bash
flutter build linux --release
# build/linux/x64/release/bundle/nasaq_desktop (ship the whole bundle folder)
```

To ship the engine with the app, copy `nasaq.exe` / `nasaq` into that folder.

## Layout

```text
lib/
  main.dart, app.dart     settings load, MaterialApp with the brand theme and locale
  brand/                  copy of brand/flutter/nasaq_theme.dart (keep in step with brand/)
  engine/                 protocol.dart (typed messages and commands), engine_link.dart (interface,
                          reply routing by req), engine_process.dart (child process, engine lookup),
                          projects_cli.dart (nasaq project …)
  state/                  settings.dart, projects_model.dart, workspace_session.dart (the reducer),
                          chat_items.dart
  l10n/strings.dart       English and Arabic side by side
  ui/                     projects/, workspace/ (top bar, chat, composer, inspector, board, roles,
                          activity, rules, skills, settings, onboarding, engine down), widgets/ (mark and live dot,
                          icons, Markdown, settings pickers)
assets/                   fonts (TTF), icons and the mark from brand/assets
tool/                     fake_engine.dart, drive_main.dart
test/                     unit and widget tests
```

## What it looks like

- **Projects**: the lockup at the start of the top bar with the language, theme and app-settings
  buttons at the end; a *Projects* title, *Create project* (Tea Green on Night, Pine on Day) beside
  *Open folder*; one card per project with a folder tile, the name, the path in Mono and
  "Opened 2 h ago".
- **Workspace**: a 200-wide rail (Chat, Board, Roles, Activity, Skills, Rules, Settings) on the start side, the
  conversation in the middle with the composer at the bottom, and the inspector (380 wide,
  collapsible) on the end side showing the selected tool step's output on Pitch Black, or on the
  Board the selected stage.
- **Board**: the canvas on `sunken` with a dot grid, stage cards (`surface`, `focus` outline when
  selected, gate as an `info` pill), curved edges with arrowheads, the minimap at the bottom end and
  one primary action, *Run test stage*.
- **Roles**: cards on `surface` with the source as a pill (`primarySoft` when set in a project or
  globally), skipped choices in `warning`, errors in `danger`, *Change model* as an outlined button;
  the routes in one card; the run panel's *Run test role* is its one primary action, the live dot
  shows while a run is going, and the output is a sunken Mono code block.
  In Arabic the rail moves to the right and the inspector to the left; code, paths and tool output
  stay left to right.
