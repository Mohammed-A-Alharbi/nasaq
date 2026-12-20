# Engine protocol: `nasaq serve --stdio` (v1)

How a front end (the desktop app today, `nasaqd` clients later) drives the NASAQ engine. The front end
starts one engine process per open project folder and talks to it with **JSON Lines over stdin/stdout**:
one JSON object per line, UTF-8, `\n` line endings. stderr is free-form log text, never protocol.

```text
desktop app ──stdin (commands)──► nasaq serve --stdio -C <project folder>
            ◄─stdout (messages)──
```

This is the same engine as the terminal app, so a feature added to the engine shows up in both.

## The engine service: `nasaq serve --socket`

`nasaq serve --socket` is the first form of `nasaqd` (pipeline.md §3.4): one long-running service per
user, listening on a local socket only that user can reach: `\\.\pipe\nasaq-<user>-nasaqd` on Windows,
`$XDG_RUNTIME_DIR/nasaq/nasaqd.sock` on Linux (else a 0700 folder in the temp dir). A connection's
first line chooses:

| First line | Then |
|---|---|
| `{"cmd":"open","dir":"<folder>"}` | The connection is an engine for that folder: the same messages and commands as `--stdio`, starting with `ready`. Closing the connection ends that engine |
| `{"cmd":"ping"}` | `{"type":"pong","protocol","version","pid"}`, then the connection closes |

`nasaq serve --socket --status` reports whether the service is running (exit code 1 when it isn't).
Every engine records into its folder's event log, so `subscribe_events` shows work from any engine,
service or terminal, in that folder. The desktop app still starts `--stdio` engines itself; moving it
to the service is a later step.

## Rules

- Every command has `"cmd"`; every message from the engine has `"type"`.
- A command may carry `"req"` (any string); replies to it (`ok`, `error`, lists) echo it.
- Unknown fields are ignored; unknown commands get `{"type":"error","req":…,"message":"unknown command"}`.
- A tool step that needs approval sends `tool_start` first, then `approval`; the step's `tool_end`
  follows the answer (an `approval` belongs to the latest `tool_start` without a `tool_end`).
- The engine runs one request at a time. `send` while busy is queued and runs next.
- Keys never travel in messages from the engine. `add_provider` is the only command that carries one.
- `"protocol": 1` in `ready`; a breaking change bumps it.

## Projects (one-shot commands, not the stdio protocol)

| Command | Output (stdout, JSON) |
|---|---|
| `nasaq project list --json` | `{"projects":[{"id","name","path","created_unix","last_opened_unix","exists"}]}` |
| `nasaq project new <name> [--path <dir>] --json` | `{"project":{…same fields…}}`. Default folder: `~/NasaqProjects/<slug>` |
| `nasaq project add <dir> --json` | Registers an existing folder; same output |
| `nasaq project remove <id> --json` | `{"removed":"<id>"}` (the folder is not touched) |

## Engine → front end

| `type` | Fields | When |
|---|---|---|
| `ready` | `protocol`, `version`, `cwd`, `project`, `provider`, `model`, `mode`, `modes` (list), `conversation`, `connected` (bool: a provider with a model is set up) | Once, at start |
| `state` | `provider`, `model`, `mode`, `conversation`, `busy` (bool), `connected` (bool) | After anything above changes |
| `request_started` | `conversation`, `text` | A queued or new request begins |
| `text` | `text` (a piece of the answer) | While the model answers |
| `tool_start` | `id`, `tool`, `subject` | A tool step begins |
| `tool_end` | `id`, `tool`, `ok` (bool), `output` (at most 4000 chars) | A tool step ends |
| `todos` | `todos`: `[{"content","status"}]` (`pending`, `in_progress`, `completed`) | The task list changed |
| `usage` | `input_tokens`, `output_tokens`, `total_cost_usd` (this conversation so far), `cost_usd` (the request that just ended); a cost is USD, `null` when a call had no known price | After each request |
| `retry` | `attempt`, `wait_secs`, `error` | Rate limit or network retry |
| `approval` | `id`, `tool`, `subject`, `reason` | The engine waits for an `approve` with this `id` |
| `request_finished` | `outcome` (`completed`, `max_turns`, `repeated_failure`, `failed`, `stopped`), `error` (if failed), `input_tokens`, `output_tokens`, `cost_usd` (USD, `null` when unknown), `ms` | A request ends |
| `conversations` | `req`, `items`: `[{"id","title","updated_unix","requests"}]` | Reply to `list_conversations` |
| `history` | `conversation`, `messages`: `[{"role":"user"|"assistant","text","tools":[{"tool","subject","ok"}]}]` (an assistant message's tools ran after its text) | After `resume`, followed by `state` with the `req` |
| `providers` | `req`, `items`: `[{"name","kind","default_model","is_default"}]` | Reply to `list_providers` |
| `models` | `req`, `provider`, `items`: `["id", …]` | Reply to `list_models` |
| `skills` | `req`, `items`: `[{"name","hirfa","description","source"}]` | Reply to `list_skills` |
| `event` | `item`: one event record, as in `events` | After `subscribe_events`, for each new event in the folder's log, whoever wrote it (this engine, a terminal session, a stage run in another process); in `seq` order |
| `stages` | `req`, `items`: `[{"id","title","consumes":[…],"produces":[…],"gate","available"}]` in pipeline order; `gate` is `null` or a gate id (`G1`…); `available` is false for stages not built yet | Reply to `list_stages` |
| `stage_started` | `run`, `stage` | A stage run begins |
| `stage_progress` | `run`, `stage`, `step`, `total`, `message` | A stage reports progress |
| `stage_finished` | `run`, `stage`, `outcome` (`done`, `needs_input`, `send_back`, `failed`), `artifacts` (paths relative to the project), `questions` (for `needs_input`), `error` (for `failed`) | A stage run ends |
| `roles` | `req`, `items`: `[{"id","display":{"en","ar"},"purpose","available","binding","source","default","fallback":[…],"resolved"}]`; `binding` is what's set (`provider:model` or `route:<name>`), `source` where (`project`, `global`, `default`); `resolved` is `{"provider","model","binding","source","route","skipped":[…]}` (the model used now, and each choice skipped with its reason) or `{"error"}` | Reply to `list_roles` |
| `routes` | `req`, `items`: `[{"route","model","source"}]`; `model` is `null` when unset, `source` is `project`, `global` or `unset` | Reply to `list_routes` |
| `role_started` | `role` | A role run begins |
| `role_attempt` | `role`, `attempt`, `max` | An attempt begins |
| `role_rejected` | `role`, `attempt`, `errors`: `[…]` | The answer didn't match the role's schema; the errors go back to the model |
| `role_finished` | `role`, `outcome` (`done`, `failed`), `provider`, `model`, `source`, `skipped`, `output` (for `done`, valid against the role's schema), `attempts`, `input_tokens`, `output_tokens`, `cost_usd` (`null` when the price is unknown), `error` (for `failed`) | A role run ends; also recorded as `role.started` / `role.finished` events |
| `rule` | `req`, `scope`, `name`, `path`, `text` (empty when the file doesn't exist), `read_only` (true for `.nasaq/project.toml`) | Reply to `read_rule` |
| `settings` | `req`, `project` (whether the folder is a project), `items`: `[{"key","default","project","effective","choices"?,"error"?}]` for `mode`, `inherit_rules`, `provider`, `model`, `cloud`, and each `pin.<capability>` and `model.<ability>` that is set in either layer; `project` is `null` when the project inherits the default; `files`: where each layer lives | Reply to `get_settings` |
| `dir` | `req`, `path` (relative, `""` for the project folder), `items`: `[{"name","path","kind":"dir"\|"file","size","ignored","secret","link"}]` (folders first; `ignored`: left out by `.gitignore`; `secret`: never previewed), `truncated` (over 2000 entries) | Reply to `list_dir` |
| `file` | `req`, `path`, `name`, `size`, `kind`: `text` (`text`, `language`, `lines`, `truncated`), `image` (`media_type`, `data` base64; SVG also has `text`), `pdf` (`media_type`, `data` base64), `binary`, `secret` or `too_large` | Reply to `read_file`. Limits: text 512 KB by default (`max_bytes` up to 4 MB), images 8 MB, PDFs 32 MB |
| `layout` | `req`, `layout`: `{"schema":1,"nodes":{"<id>":{"x","y"}},"viewport":{"x","y","zoom"}}` | Reply to `get_layout`: the canvas layout from `.nasaq/canvas/layout.json` (defaults when missing) |
| `rules` | `req`, `items`: `[{"scope","kind","name","path","exists","truncated","starter","inherit"?}]`. `scope: default` items are your defaults for every project, beside `config.json`: `NASAQ.md` and `policy.toml`. `scope: project` items are this project's: `kind` is `instructions` (NASAQ.md, AGENTS.md, CLAUDE.md, all read when present, after the default NASAQ.md), `policy` (`.nasaq/policy.toml`, adds to the default rules; `inherit: false` when it ignores them) or `project` (`.nasaq/project.toml`). `starter`: `write_rule` can create it from a starter; `truncated`: longer than the agent reads | Reply to `list_rules` |
| `events` | `req`, `items`: event records as in `nasaq events --json` | Reply to `events`; a finished request's events are in the log before its `request_finished` is sent |
| `ok` | `req` | A command without a list reply succeeded |
| `error` | `req` (if any), `code` (`busy`, `bad_json`, `unknown_command`, `warning`, `startup`, `failed`), `message` | Something failed; the engine keeps running. `warning`: saving or recording failed |

## Front end → engine

| `cmd` | Fields | Effect |
|---|---|---|
| `send` | `text`, `attachments` (optional): `[{"path"}]` for files, `[{"name","data"}]` (base64) for content without a file | Start a request (queued if busy). Files from outside the project are copied into `.nasaq/local/attachments/` (up to 200 MB each; folders are refused); the request text ends with an `<attachments>` block of `- <path> (<name>, <size>)` lines that `request_started` and `history` carry too. `text` may be empty when there are attachments |
| `stop` | | Stop the running request (like Ctrl+S) |
| `approve` | `id`, `decision` (`once`, `always`, `deny`), `feedback` (optional, with `deny`) | Answer an `approval` |
| `set_mode` | `mode` (`plan`, `ask`, `auto`, `bypass`) | Change the permission mode |
| `set_model` | `model`, `provider` (optional) | Switch model, keeping the conversation |
| `new_conversation` | | Start fresh; the old one stays saved |
| `list_conversations` | | → `conversations` |
| `resume` | `id` | → `history`, then `state` |
| `list_providers` | | → `providers` |
| `list_models` | `provider` (optional) | → `models` |
| `add_provider` | `key`, `provider` (optional; detected from the key), `model` (optional) | Saves the key in the OS keychain, checks it → `ok` + `state`, or `error` |
| `list_skills` | | → `skills` |
| `list_rules` | | → `rules` (also while busy) |
| `check_policy` | `text` | → `ok`, or `error` with what's wrong in these permission rules (also while busy) |
| `read_rule` | `name` and `scope` (`project`, the default, or `default`) from `rules` | → `rule` (also while busy) |
| `write_rule` | `name`, `scope`, `text`; or `create: true` to write the starter, with `from: "default"` to start a project's NASAQ.md or policy from a copy of your default | → `ok`, or `error`. Permission rules are checked first; the file is written atomically (also while busy). Front ends never write rule files themselves |
| `delete_rule` | `name`, `scope` | → `ok`; a project's file is removed and the project inherits the default again (also while busy) |
| `get_settings` | | → `settings` (also while busy) |
| `set_setting` | `key` (`mode`, `inherit_rules`, `provider`, `model`, `cloud`, `pin.<capability>`, `model.<text\|vision\|image\|embed>`), `scope` (`default` or `project`), `value` (text, or `null` to remove: a project then inherits the default) | → `ok` with `from`, or `error` (a bad value, or a project setting outside a project). Files are edited in place, keeping comments; recorded as `setting.changed`. New sessions use it; the open one keeps going (use `set_mode` / `set_model` for it) |
| `remove_provider` | `name` | → `ok`; the provider and its keychain entry are removed |
| `list_capabilities` | | → `capabilities`: `items` of `{id, tool, summary, hirfa, effect, pinned: {default, project}, methods: [{id, kind, run, connection, needs, chain_only, steps, good_for}], picked: {method, steps, runs} \| null, skipped: [{method, reason}]}`: what each would use now, and why the others wouldn't (also while busy) |
| `list_connections` | | → `connections`: `items` of `{id, name, docs, hirfa, kind (service\|mcp), connected, fields: [{name, label, secret, default, value, set}]}`. Secret values are never sent, only whether they're `set` (also while busy) |
| `add_connection` | `id`, `values` (`{field: text}`) | → `ok`; plain values go to `config.json`, secrets to the OS keychain; a field left out keeps its saved value (no need to type a key again to change a URL); recorded as `connection.added` |
| `remove_connection` | `id` | → `ok`; its secrets are deleted from the keychain; recorded as `connection.removed` |
| `test_connection` | `id` | → `connection_tested`: `result: {id, ok, kind, server: {name, version, protocol}, tools: [{name, description}], summary_updated}` for an MCP connection (it connects, lists the tools and, for an imported server, writes them into the capability's summary for the model); `{id, ok, kind: "service", detail}` for a service. Replies when done; secrets are hidden from errors (also while busy) |
| `import_mcp` | `text` (an MCP config's JSON), `scope` (`project`, else the library) | → `mcp_imported`: `items` of `{id, name, hirfa, capability, transport (stdio\|http), connected, missing: [field], secrets: [field], notes: [text]}`. Accepts `mcpServers` (Claude Desktop, Claude Code, Cursor), `servers` (VS Code `mcp.json`) and `mcp.servers`. Each server becomes a Hirfa `mcp-<id>` (replaced on re-import); secret-looking values go to the keychain, never into a file. A server whose config refers to values it doesn't hold (`${input:…}`) is installed but not connected: `missing` names the fields for `add_connection` |
| `list_hiraf` | | → `hiraf`: `items` of `{id, name, version, description, source (project\|env\|library), dir (the version in use), folder (every version: what removing all deletes), can_pin, can_remove, env ({state: none\|ready\|missing, packages, failed, python}), enabled, disabled_everywhere, project_enabled (true\|false\|null), versions: [newest first], pinned, note, skills, capabilities, connections}`. An off Hirfa lists no skills, capabilities or connections (also while busy) |
| `inspect_hirfa` | `source` (folder, `.zip` or Git URL), `scope` | → `hirfa_preview`: `hirfa: {id, name, version, description, skills, capabilities: [{id, runs}], connections, needs, imported, uses_cloud, destination, exists}`; nothing is installed. Show it and ask before `install_hirfa` |
| `install_hirfa` | `source`, `scope` (`project` → `.nasaq/hiraf/<id>/`, else the library's `<id>/<version>/`), `replace` | → `hirfa_installed` (the preview, with the final `destination`); an installed version fails unless `replace`; recorded as `hirfa.installed` |
| `set_hirfa_enabled` | `id`, `enabled`, `scope` (`project` → this project's lock, else every project) | → `ok`; a project's choice wins over the library-wide one |
| `remove_hirfa` | `id`, `version` (else every version), `scope` | → `ok` with `removed: [path]` |
| `pin_hirfa` / `unpin_hirfa` | `id`, `version` (pin; else the newest installed) | → `ok` (`pin: {id, version, sha256}`); written to `.nasaq/hiraf.lock` |
| `setup_status` | `lang?` (`en`, `ar`) | → `setup_status`: `{items, done, total, ready}`; each item `{id (provider\|roles\|skills\|search\|tools\|project), title, ok, required, detail, fix?: {label, command, action?: {cmd}, view?}}`. The getting-started checklist; `ready` once every required item is done |
| `prepare_hirfa_env` | `id?` | → `hirfa_env_prepared`: `items` of `{id, kind (python\|node), ok, dir, failed, tool, secs}` or `{id, kind, ok: false, error}`. Installs the Hiraf's packages once per user (all enabled Hiraf when `id` is left out); can take minutes |
| `verify_hiraf` | | → `hiraf_verified`: `items` of `{id, version, state (ok\|missing\|changed\|unreadable), detail}` for the project's pins |
| `list_dir` | `path` (relative; `""` for the project folder) | → `dir` (also while busy). Only inside the project |
| `read_file` | `path`, `max_bytes` (optional) | → `file` (also while busy). Secret files (per the permission rules) are never sent |
| `open_path` | `path`, `reveal` (optional: show it in the file manager) | → `ok`: opens it in the system's app |
| `subscribe_events` | `after` (optional `seq`; default: only new events) | → `ok`, then `event` messages until `unsubscribe_events` (also while busy) |
| `unsubscribe_events` | | → `ok` |
| `list_stages` | | → `stages` (also while busy) |
| `run_stage` | `stage` (an available stage id; `dummy` for now), `input` (optional object) | → `ok` with `run`, then `stage_started`, `stage_progress`…, `stage_finished`, alongside any chat request. One stage run at a time per engine (another gives `error` with code `busy`); the events also go to the folder's log (`stage.started`, `stage.progress`, `stage.finished`) |
| `list_roles` | | → `roles` (also while busy) |
| `list_routes` | | → `routes` (also while busy) |
| `set_role` | `role`, `binding` (`provider:model`, `route:<name>`, or `null` for the default), `scope` (`global`, default, or `project`) | → `ok` with `from` (the previous value); recorded as `role.binding_changed` |
| `set_route` | `route`, `binding` (`provider:model` or `null`), `scope` | → `ok` with `from`; recorded as `route.binding_changed` |
| `run_role` | `role` (an available role; `test` for now), `input` (text), `model` (optional binding for this run only) | → `ok`, then `role_started`, `role_attempt`, `role_rejected`…, `role_finished`. One role run at a time (`busy` otherwise) |
| `get_layout` | | → `layout` (also while busy) |
| `save_layout` | `layout` | → `ok`; written atomically to `.nasaq/canvas/layout.json` (also while busy) |
| `events` | `after` (seq, default 0), `limit` (default 200) | → `events` |
| `shutdown` | | Saves and exits |

## Defaults and projects

Settings have two layers. Your **defaults** apply to every project; a **project** either inherits
them or sets its own:

| What | Default | Project | How the layers combine |
|---|---|---|---|
| Instructions | `NASAQ.md` beside `config.json` | `NASAQ.md` (and AGENTS.md, CLAUDE.md) | Both are read, defaults first; the project's wins where they differ |
| Permission rules | `policy.toml` beside `config.json` | `.nasaq/policy.toml` | Rules add up (built-in, then default, then project); `[defaults] inherit = false` drops the default rules |
| Start mode | `policy.toml` `[defaults] mode` | `.nasaq/policy.toml` `[defaults] mode` | The project's wins; flags win over both |
| Provider and model | `config.json` default provider and its model | `.nasaq/project.toml` `[defaults] provider`, `model` | The project's wins; `--provider` / `--model` win over both |
| Role and route models | `config.json` `roles`, `routes` | `.nasaq/project.toml` `[roles]`, `[routes]` | The narrowest wins (`set_role`, `set_route`) |
| Privacy (`cloud`: never, ask, allow) | `config.json` `capabilities.cloud` (`ask` when unset) | `.nasaq/project.toml` `[capabilities] cloud` | The project's wins. `ask` makes every call that sends data to a cloud service or model need approval, in any mode but bypass |
| Pinned methods, a model per model capability | `config.json` `capabilities.pins`, `capabilities.models` | `[capabilities.pins]`, `[capabilities.models]` | The project's wins, key by key |

## Logic lives in the engine

Everything a front end shows comes from these messages, and everything it changes goes through
these commands: it never reads or writes project files itself (rules, layout, attachments) and holds
no project logic. So the engine's tests, run with `cargo test` against `nasaq serve --stdio`, cover
what both front ends do; a front end adds only layout and input handling.

## Example

```jsonl
→ {"type":"ready","protocol":1,"version":"0.2.0","cwd":"C:\\Users\\me\\NasaqProjects\\shop","project":"shop-1a2b3c4d","provider":"anthropic","model":"claude-sonnet-5-5","mode":"ask","modes":["plan","ask","auto","bypass"],"conversation":"1a29-f6d6","connected":true}
← {"cmd":"send","text":"add a README"}
→ {"type":"request_started","conversation":"1a29-f6d6","text":"add a README"}
→ {"type":"text","text":"I'll create "}
→ {"type":"tool_start","id":"t1","tool":"fs_write","subject":"README.md"}
→ {"type":"approval","id":"a1","tool":"fs_write","subject":"README.md","reason":"writes a file"}
← {"cmd":"approve","id":"a1","decision":"once"}
→ {"type":"tool_end","id":"t1","tool":"fs_write","ok":true,"output":"Created README.md (12 lines)"}
→ {"type":"request_finished","outcome":"completed","input_tokens":2410,"output_tokens":180,"ms":5300}
```
