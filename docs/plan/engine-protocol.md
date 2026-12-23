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
| `{"cmd":"host_run","dir":"<folder>","run":"RUN-0003"}` | The service hosts that waves run in its own process ([Where a run lives](#where-a-run-lives)): `{"type":"ok","host":{"kind":"service","pid","since_unix"}}`, or `error` (`busy` when another live process hosts it; `failed` when there is no such run), then the connection closes |

`nasaq serve --socket --status` reports whether the service is running (exit code 1 when it isn't).
`NASAQ_SOCKET` names another endpoint than `nasaqd` (tests, a second service); every `nasaq`
process reads it, so engines and terminals find the same service. On start the service resumes the
waves runs of the registered projects whose host died (a crash, a reboot).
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
| `task` | `req`, `task` (see [Intake](#intake-istilam)) | Reply to `submit_task` (after its `stage_finished`) and to `get_task` |
| `tasks` | `req`, `items`: `[{"id","text","created_unix","status","classification":{"size","risk","type","mode"}\|null,"sources","flagged"}]`, newest first; `sources` and `flagged` are counts | Reply to `list_tasks` |
| `sources` | `req`, `items`: source summaries (see [Intake](#intake-istilam)) | Reply to `list_sources` |
| `source_text` | `req`, `id`, `pages` (the pages returned, e.g. `4-6`), `text` (paged sources keep `===== page N =====` lines), `truncated` | Reply to `read_source` |
| `source_hits` | `req`, `items`: `[{"id","page","score","snippet"}]`, best first | Reply to `search_sources` |
| `source_gate` | `request`, `source`, `name`, `pages`, `capability` (`vision`), `model` (`provider:model` or `null`), `estimated_cost_usd` (`null` when unknown), `reason` | Gate G0: pages of a source wait for approval before a model reads them. Sent during `submit_task`, before its `stage_finished` (`needs_input`). Answer with `approve_source_read` |
| `source_updated` | `source` (a source summary) | A source changed after `approve_source_read`, before its `ok` |
| `roles` | `req`, `items`: `[{"id","display":{"en","ar"},"purpose","available","binding","source","default","fallback":[…],"resolved"}]`; `binding` is what's set (`provider:model` or `route:<name>`), `source` where (`project`, `global`, `default`); `resolved` is `{"provider","model","binding","source","route","skipped":[…]}` (the model used now, and each choice skipped with its reason) or `{"error"}` | Reply to `list_roles` |
| `routes` | `req`, `items`: `[{"route","model","source","reason","strategy"}]`; `source` is `project`, `global`, `auto` (filled from the connected models, ADR 0021) or `unset` (`model` then `null`); `reason` says why for `auto`; `strategy` is the one in force (`quality`, `cost`, `local`, `off`) | Reply to `list_routes` |
| `role_started` | `role` | A role run begins |
| `role_attempt` | `role`, `attempt`, `max` | An attempt begins |
| `role_rejected` | `role`, `attempt`, `errors`: `[…]` | The answer didn't match the role's schema; the errors go back to the model |
| `role_finished` | `role`, `outcome` (`done`, `failed`), `provider`, `model`, `source`, `skipped`, `output` (for `done`, valid against the role's schema), `attempts`, `input_tokens`, `output_tokens`, `cost_usd` (`null` when the price is unknown), `error` (for `failed`) | A role run ends; also recorded as `role.started` / `role.finished` events |
| `rule` | `req`, `scope`, `name`, `path`, `text` (empty when the file doesn't exist), `read_only` (true for `.nasaq/project.toml`) | Reply to `read_rule` |
| `settings` | `req`, `project` (whether the folder is a project), `items`: `[{"key","default","project","effective","choices"?,"error"?}]` for `mode`, `inherit_rules`, `provider`, `model`, `cloud`, `notify` (M11), `sound` ([Sounds](#sounds)), and each `pin.<capability>` and `model.<ability>` that is set in either layer; `project` is `null` when the project inherits the default; `files`: where each layer lives | Reply to `get_settings` |
| `sound` | `req`, `name`, `result` (`played`, `off`, `unavailable`), `reason` (or `null`) | Reply to `sound` ([Sounds](#sounds)) |
| `dir` | `req`, `path` (relative, `""` for the project folder), `items`: `[{"name","path","kind":"dir"\|"file","size","ignored","secret","link"}]` (folders first; `ignored`: left out by `.gitignore`; `secret`: never previewed), `truncated` (over 2000 entries) | Reply to `list_dir` |
| `file` | `req`, `path`, `name`, `size`, `kind`: `text` (`text`, `language`, `lines`, `truncated`), `image` (`media_type`, `data` base64; SVG also has `text`), `pdf` (`media_type`, `data` base64), `binary`, `secret` or `too_large` | Reply to `read_file`. Limits: text 512 KB by default (`max_bytes` up to 4 MB), images 8 MB, PDFs 32 MB |
| `layout` | `req`, `layout`: `{"schema":1,"nodes":{"<id>":{"x","y"}},"viewport":{"x","y","zoom"}}` | Reply to `get_layout`: the canvas layout from `.nasaq/canvas/layout.json` (defaults when missing) |
| `rules` | `req`, `items`: `[{"scope","kind","name","path","exists","truncated","starter","inherit"?}]`. `scope: default` items are your defaults for every project, beside `config.json`: `NASAQ.md` and `policy.toml`. `scope: project` items are this project's: `kind` is `instructions` (NASAQ.md, AGENTS.md, CLAUDE.md, all read when present, after the default NASAQ.md), `policy` (`.nasaq/policy.toml`, adds to the default rules; `inherit: false` when it ignores them) or `project` (`.nasaq/project.toml`). `starter`: `write_rule` can create it from a starter; `truncated`: longer than the agent reads | Reply to `list_rules` |
| `events` | `req`, `items`: event records as in `nasaq events --json` | Reply to `events`; a finished request's events are in the log before its `request_finished` is sent |
| Planning messages | see [Planning](#planning-al-mukhattit) | `plan`, `plan_questions`, `plan_validation`, `plan_revisions`, `plan_diff`, `plan_edited`, `plan_proposal`, `plan_proposals`, `plan_gate`, `planning_modes` |
| Assignment messages | see [Assignment](#assignment-al-muwazzi) | `assignment`, `brick_assignment`, `assign_revisions`, `assign_diff`, `assign_edited`, `assign_stale`, `assign_gate` |
| Environment messages | see [Environment](#environment-al-muassis) | `env_detection`, `env_plan`, `env_gate`, `env_step`, `env_applied`, `readiness`, `env_files`, `env_drift` |
| Existing-project messages | see [Existing projects](#existing-projects) | `reconcile`, `classification`, `impact`, `flow_step`, `flow`, `adopt_proposal`, `adopted`, `timeline`, `timeline_state`, `revision_compare`, `plan_facets` |
| Execution messages | see [Execution](#execution-al-banna-al-mudaqqiq) | `run`, `runs`, `run_preflight`, `brick_state`, `build_step`, `budget`, `check_result`, `verdict`, `brick_gate`, `brick_run`, `evidence`, `review_queue`; for waves runs also `run_attached`, `run_wave`, `run_lanes`, `run_budget`, `run_integration`, `run_failure`, `run_decision`, `run_recovered`, `run_send_back`, `run_journal`, `run_graph`; for M10 also `delivery`, `run_report`, `review`, `reviews`; for M11 also `brick_isolation`, `run_notice` |
| `ok` | `req` | A command without a list reply succeeded |
| `error` | `req` (if any), `code` (`busy`, `bad_json`, `unknown_command`, `warning`, `startup`, `failed`, `not_allowed`, `conflict`), `message` | Something failed; the engine keeps running. `warning`: saving or recording failed; `conflict`: a plan patch or an assignment edit was made against a revision that is no longer current |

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
| `sound` | `name`: one of the sound ids in [Sounds](#sounds) | Plays that interface sound in the engine's process when the `sound` setting for this project is on, without waiting → `sound` with `name`, `result` (`played`, `off`, `unavailable`) and `reason`; an unknown `name` → `error` (`failed`). Also while busy |
| `set_setting` | `key` (`mode`, `inherit_rules`, `provider`, `model`, `cloud`, `notify`, `sound`, `pin.<capability>`, `model.<text\|vision\|image\|embed>`), `scope` (`default` or `project`), `value` (text, or `null` to remove: a project then inherits the default) | → `ok` with `from`, or `error` (a bad value, or a project setting outside a project). Files are edited in place, keeping comments; recorded as `setting.changed`. New sessions use it; the open one keeps going (use `set_mode` / `set_model` for it) |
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
| `run_stage` | `stage` (an available stage id: `istilam`, `plan`, `assign`, `init`, `build` or `dummy`), `input` (optional object) | → `ok` with `run`, then `stage_started`, `stage_progress`…, `stage_finished`, alongside any chat request. One stage run at a time per engine (another gives `error` with code `busy`); the events also go to the folder's log (`stage.started`, `stage.progress`, `stage.finished`) |
| `list_roles` | | → `roles` (also while busy) |
| `list_routes` | | → `routes` (also while busy) |
| `set_role` | `role`, `binding` (`provider:model`, `route:<name>`, or `null` for the default), `scope` (`global`, default, or `project`) | → `ok` with `from` (the previous value); recorded as `role.binding_changed` |
| `set_route` | `route`, `binding` (`provider:model` or `null`), `scope` | → `ok` with `from`; recorded as `route.binding_changed` |
| `set_route_strategy` | `strategy` (`quality`, `cost`, `local`, `off`, or `null` to remove it), `scope` | How unset routes are filled → `ok` with `from` |
| `run_role` | `role` (an available role; `test` for now), `input` (text), `model` (optional binding for this run only) | → `ok`, then `role_started`, `role_attempt`, `role_rejected`…, `role_finished`. One role run at a time (`busy` otherwise) |
| `submit_task` | `text`, `attachments?` (`[{"path"}]`, relative to the project or absolute, or `[{"name","data"}]` with base64 data), `preferences?` (`planning_mode`: `auto`, `lamha`, `mujaz`, `mufassal`, `shamil`; `clarification`: `ask`, `skip`; `sources_cloud`: `never`, `ask`, `allow`; `budget`: `{"ai_cost_usd_cap"}`) | Runs the intake stage `istilam`: `stage_started`, `stage_progress`…, `source_gate` for pages waiting at G0, `stage_finished`, then `task` with the `req`. A failed intake replies `error` (code `failed`, with the request `id`) instead of `task`. Shares the one-stage-at-a-time slot with `run_stage` (`busy` otherwise). Also while busy |
| `list_tasks` | | → `tasks` (also while busy) |
| `get_task` | `id` (`REQ-0003`) | → `task` (also while busy) |
| `list_sources` | `request?` | → `sources`: every source, or the request's (also while busy) |
| `read_source` | `id`, `pages?` (`4-6`, `1,3`), `max_chars?` (default 20000) | → `source_text` (also while busy) |
| `search_sources` | `query`, `id?` (one source), `limit?` (default 10) | → `source_hits`: keyword search over the sources' text, Arabic-normalised (also while busy) |
| `approve_source_read` | `id`, `pages?` (default: all unread pages) | Gate G0 answered yes: the model step reads the pages → `source_updated`, then `ok`. `error` with code `not_allowed` when the privacy setting in force is `never` (a local-only project always is) and no model on this computer can read it |
| `get_layout` | | → `layout` (also while busy) |
| `save_layout` | `layout` | → `ok`; written atomically to `.nasaq/canvas/layout.json` (also while busy) |
| `events` | `after` (seq, default 0), `limit` (default 200) | → `events` |
| Planning commands | see [Planning](#planning-al-mukhattit) | `plan_request`, `answer_plan_questions`, `get_plan`, `validate_plan`, `list_plan_revisions`, `diff_plan`, `edit_plan`, `propose_plan_edit`, `list_plan_proposals`, `accept_plan_proposal`, `reject_plan_proposal`, `get_plan_gate`, `decide_plan_gate`, `list_planning_modes` |
| Assignment commands | see [Assignment](#assignment-al-muwazzi) | `assign_plan`, `get_assignment`, `list_assign_revisions`, `diff_assignment`, `pin_assign_model`, `unpin_assign_model`, `reassign_brick`, `choose_assign_option`, `list_assign_stale`, `get_assign_gate`, `decide_assign_gate` |
| Environment commands | see [Environment](#environment-al-muassis) | `env_detect`, `env_plan`, `get_env_plan`, `get_env_gate`, `decide_env_gate`, `env_apply`, `env_stop`, `retry_env_step`, `skip_env_step`, `get_readiness`, `get_env`, `set_isolation`, `env_drift` |
| Existing-project commands | see [Existing projects](#existing-projects) | `reconcile`, `classify_task`, `get_impact`, `run_flow`, `adopt_discover`, `get_adopt_proposal`, `decide_adopt`, `timeline`, `timeline_at`, `compare_revisions`, `plan_facets` |
| Execution commands | see [Execution](#execution-al-banna-al-mudaqqiq) | `run_start`, `get_run`, `run_status`, `list_runs`, `run_stop`, `get_brick_run`, `decide_brick_gate`, `send_back_brick`, `retry_brick`, `skip_brick`, `approve_build_step`, `get_evidence`, `list_review_queue`; for waves runs also `run_pause`, `run_resume`, `decide_run_budget`, `attach_run`, `detach_run`, `get_run_journal`, `get_run_graph`; for M10 also `get_delivery`, `decide_delivery`, `get_run_report`, `get_review`, `list_reviews` |
| `shutdown` | | Saves and exits |

## Intake (Istilam)

`submit_task` runs the first pipeline stage (pipeline.md §5). It writes
`.nasaq/requests/REQ-NNNN/request.yaml` and `classification.yaml`, and the source index
`.nasaq/sources/index.yaml`; the copies and extracted text stay in `.nasaq/local/sources/SRCn/`
(ADR 0017). The same file attached again is the same source.

**`task`**: the request's fields (`request` (schema), `id`, `submitter` `{kind: human|agent, id,
on_behalf_of?}`, `project`, `text`, `attachments` (names), `sources` (ids replaced by summaries,
below), `preferences`, `created_unix`, `status` (`draft`, `intake`, `needs_input`, `ready`,
`failed`), `error?`) plus `classification`: `{size (XS, S, M, L, XL), risk (low, medium, high), type
(hotfix, addition, new_feature, change, scope_change, foundation_change, new_project), mode, why,
lane (fast, normal), lane_why, decided_by, matches}` (`why` is one line of reasons; `lane`,
`decided_by` and `matches` are explained under [Existing projects](#existing-projects); `null`
before intake classified it).

**Source summary** (in `task.sources`, `sources`, `source_updated`): `{id, name, path (relative path
in the project, "pasted" or "external"), kind (text, pdf, docx, image, other), size, pages, digest,
method, confidence (high, medium, low), cost_usd, flags: [text], suspicious: [{page, text}],
needs: [{pages, capability, reason, awaiting}], requests: [REQ ids]}`. `method` is how most pages
were read (`builtin`, `text-layer`, `python-docx`, `ocr:tesseract`, `vision:<provider:model>`,
`refused`, `unread`); `needs` lists pages nothing read yet, `awaiting: true` when they wait at G0.
`suspicious` lines tried to instruct an AI; they are shown, never followed.

What may go to a model: the request's `sources_cloud`, else the project's `[sources] cloud`, else
the privacy setting (`cloud`, below). `local_only = true` in `.nasaq/project.toml` forces `never`.
Under `allow`, at most `[sources] max_pages_to_model` pages (40) and `budget_usd` (1.00) per request
are read without asking; the rest wait at G0 like under `ask`.

Events in the folder's log: `intake.request_created`, `intake.source_added`, `intake.source_read`,
`intake.source_gate` (with `decision`: `approved`, `declined`, `waiting`) and `intake.classified`,
besides the stage's `stage.*` events.

## Planning (Al-Mukhattit)

The planner stage `plan` (pipeline.md §6) turns a request that intake made ready into a MIMAR plan
([mimar.md](mimar.md)), and gate G1 approves it. A project has **one plan**; every change to it (a
planner run, a manual edit, an accepted AI proposal, an edit at G1) makes a new **revision** with a
parent, a cause and an author. A revision with validator errors is saved as a **draft** and never
becomes the live plan. Files (ADR 0018):

| File | What |
|---|---|
| `.nasaq/plans/mimar.yaml` | The live plan: the newest revision with no validator errors |
| `.nasaq/plans/MIMAR.md` | The live plan as a readable document (generated) |
| `.nasaq/plans/revisions/rev-NNNN.yaml` | Every revision, drafts included; never changed after it is written |
| `.nasaq/plans/proposals/P-NNNN.yaml` | AI edit proposals and what became of them |
| `.nasaq/plans/gates.yaml` | Gate G1 decisions, oldest first |
| `.nasaq/requests/REQ-NNNN/questions.yaml` | The planner's clarifying questions, answers and skips |

All are committed (they hold no source text); all are written atomically.

### The plan (JSON, same keys as `mimar.yaml`)

```jsonc
{
  "mimar": 1,
  "meta": {
    "rev": 3, "parent_rev": 2,            // parent_rev is null for rev 1
    "request": "REQ-0007",                // the request this revision belongs to
    "mode": "mufassal",                   // lamha | mujaz | mufassal | shamil
    "state": "valid",                     // valid | draft (draft: has validator errors)
    "planner": { "role": "mukhattit@1", "model": "anthropic:claude-opus-5-5",
                 "input_tokens": 0, "output_tokens": 0, "cost_usd": 0.0, "calls": 3 },  // null unless a planner wrote it
    "validator": { "errors": 0, "warnings": 2 },
    "cause": { "kind": "planner", "by": "role:mukhattit", "summary": "…", "proposal": null },
             // kind: planner | edit | proposal | gate_edit; by: user:<name>, agent:<name>, role:mukhattit
    "created_unix": 1766300000
  },
  "project": {
    "title": "…", "vision": "…",
    "outcomes": [{ "id": "O1", "text": "…", "metric": "…" }],
    "constraints": ["…"], "non_goals": ["…"],
    "assumptions": ["…"],                 // includes each skipped question's default
    "open_questions": ["…"],
    "sources": [{ "id": "SRC1", "path": "…", "gives": "…" }],
    "risks": [{ "text": "…", "mitigation": "…" }]
  },
  "cycles": [{ "id": "C1", "goal": "…", "review_capacity_min": 600, "bricks": ["1.1.1.1", "…"] }],
  "tree": [ /* nodes, below */ ]
}
```

A **node**: `id` (the WBS code, `1.2.1.3`; Pillar 0 is Asas), `type` (`pillar`, `feature`,
`story`, `brick`), `title`, `status` (`draft`, `ready`, `dispatched`, `building`, `verifying`,
`in_review`, `done`, `blocked`, `rework`, `superseded`), `description?`, `superseded_reason?`,
`moved_from?` (the old parent's code, after a move), `rolling_wave?` (bool: may stop above bricks),
`children` (nodes of the next level). By type:

| Type | Fields |
|---|---|
| `pillar` | `asas` (bool, only on `0`), `outcomes` (`["O1"]`) |
| `feature` | `priority` (`must`, `should`, `could`, `wont`), `value` |
| `story` | `statement` (user story or enabler), `acceptance` (`[{"text","check?"}]`, Given/When/Then) |
| `brick` | `kind` (`code`, `test`, `doc`, `design`, `research`, `spike`, `infra`, `data`, `review`), `deliverable`, `acceptance` (`[{"text","check?"}]`), `context` (`{"files","sources","contracts","notes"}`), `touches`, `depends_on` (codes), `follows?` (a done brick it fixes), `hints` (`{"needs","suggested_role"}`), `risk` (`low`, `medium`, `high`, `critical`), `human_gate` (`none`, `review`, `approve_before`, `approve_after`, or a list such as `["approve_before","review"]`), `estimate` (`{"ai_turns","review_min","human_hours","confidence"}`) |

**Validation** (`validation` below): `{ "errors", "warnings", "findings": [{ "rule", "severity",
"node", "message", "hard?" }] }`; `rule` is a stable id from mimar.md §9 (`E01`…`E10`,
`W01`…`W09`), `severity` is `error` or `warning`, `node` a code, `project`, a cycle id or `null`,
`hard: true` on a W01 above 60 review minutes. Findings are sorted: errors first, then by rule,
then by node.

### Patches

Manual edits, AI proposals and edits at G1 are all patches against the live revision:

```jsonc
{ "patch": 1, "base_rev": 3, "summary": "Split the rate-limit brick", "ops": [
  { "op": "add", "parent": "1.2.1", "ref": "a", "node": { "type": "brick", "title": "…", "…": "…" } },
  { "op": "update", "code": "1.2.1.4", "set": { "depends_on": ["@a"], "estimate": { "…": "…" } } },
  { "op": "move", "code": "1.2.1.4", "to": "1.3.2" },
  { "op": "supersede", "code": "1.2.1.3", "reason": "Split into 1.2.1.5 and 1.2.1.6" }
] }
```

- `add`: `parent` is a code, or `null` for a pillar; `node` may carry `children`. The engine gives
  the next free code under the parent (codes are never reused, superseded ones included); `ref`
  names it for later ops in the same patch as `@<ref>` (in `parent`, `code`, `depends_on`).
- `update`: `set` replaces fields (`null` removes an optional one); never `id`, `type` or
  `children`. `code: "project"` updates the project block; `code: "cycles"` with
  `set: {"cycles": […]}` replaces the cycles.
- `move`: to a parent of the right level; the node keeps its code and records `moved_from`.
- `supersede`: marks the node and everything under it `superseded` with the `reason`. Nothing is
  ever deleted.
- Bricks that are `dispatched` or later are frozen: a patch that changes one gives rule `E09`.
- `base_rev` (optional, default the live revision) must be the live revision, else `error` with
  code `conflict`. An op that can't apply (unknown code, wrong level) is an `error` (code `failed`)
  and nothing is saved. A patch that applies but breaks a rule is saved as a draft revision.

**Diff** between two revisions: `{ "from", "to", "added": [{"code","type","title","parent"}],
"changed": [{"code","fields": [{"field","from","to"}]}], "moved": [{"code","from","to"}],
"superseded": [{"code","reason"}], "other": [{"field","from","to"}] }`; `other` holds the project
block and cycles as dotted paths (`project.vision`, `cycles.C1.goal`).

### Commands

| `cmd` | Fields | Effect |
|---|---|---|
| `plan_request` | `request` (`REQ-0003`), `mode?` (`auto`, `lamha`, `mujaz`, `mufassal`, `shamil`; default the request's `planning_mode`), `clarification?` (`ask`, `skip`; default the request's), `feedback?` (text the planner must take into account) | → `ok` with `run`, then `stage_started`, `stage_progress`…, and either `plan_questions` + `stage_finished` (`needs_input`), or `stage_finished` (`done`) + `plan` (the new revision) + `plan_gate`, or `stage_finished` (`failed`) + `error` (code `failed`). Shares the one-stage-at-a-time slot (`busy`). Also while busy. With a live plan already in place, the planner adds to it (a delta revision), it doesn't start over |
| `answer_plan_questions` | `request`, `answers?` (`{"Q1": "text"}`), `skip?` (`["Q2"]` or `true` for all) | Records the answers; every question not answered counts as skipped, and its `default` goes into `project.assumptions`. Then plans like `plan_request` (same messages) |
| `get_plan` | `rev?` (default the live revision; the newest draft when there is no live one), `format?` (`json`, `markdown`, `tree`) | → `plan` |
| `validate_plan` | `rev?`, or `plan` (a plan object to check without saving) | → `plan_validation` |
| `list_plan_revisions` | | → `plan_revisions` |
| `diff_plan` | `from`, `to` (revision numbers) | → `plan_diff` |
| `edit_plan` | `patch`, `by?` (default `user:local`) | Applies the patch → `plan_edited`; `error` (`conflict`, `failed`) when it can't |
| `propose_plan_edit` | `instruction` (text), `nodes?` (codes the instruction is about) | Asks the planner for a patch → `ok`, then `plan_proposal` (status `open`), or `error` (code `failed`). Nothing changes until it is accepted. Shares the stage slot |
| `list_plan_proposals` | `status?` (`open`, `accepted`, `rejected`, `stale`) | → `plan_proposals` |
| `accept_plan_proposal` | `id` (`P-0002`) | Applies the proposal's patch on the live revision → `plan_edited`; a proposal made on an older revision is re-validated first and applied if its ops still fit, else `error` (`conflict`) and the proposal becomes `stale` |
| `reject_plan_proposal` | `id`, `comment?` | → `ok`; the proposal is kept as `rejected` |
| `get_plan_gate` | `request?` (default the live plan's request) | → `plan_gate` |
| `decide_plan_gate` | `decision` (`approve`, `approve_with_edits`, `send_back`, `cancel`), `request?`, `comment?` (required for `send_back`), `patch?` (required for `approve_with_edits`), `by?` (default `user:local`), `replan?` (bool, default true: `send_back` starts the planner again with the comment as `feedback`) | → `plan_gate`. `approve_with_edits` applies the patch first (it must leave no errors) and approves the new revision. `send_back` with `replan` then sends the `plan_request` messages. A draft (errors) can't be approved. An agent can never decide G1 on a request it submitted: `error` with code `not_allowed` |
| `list_planning_modes` | | → `planning_modes` (also while busy) |

All of them work while a chat request runs.

### Messages

| `type` | Fields | When |
|---|---|---|
| `plan` | `req`, `rev` (`null` when there's no plan yet), `live_rev` (`null` when nothing is live), `state` (`valid`, `draft`), `request`, `gate` (`none`, `awaiting`, `approved`, `sent_back`, `cancelled`), `plan` (the plan object, or `null`), `validation`, `markdown?`, `tree?` (with `format`) | Reply to `get_plan`, and after a planner run |
| `plan_questions` | `req?`, `request`, `mode`, `limit` (the mode's most questions), `questions`: `[{"id","text","why","default"}]` (`default`: the assumption used if it's skipped) | The planner needs answers; the stage then finishes `needs_input` with the same questions |
| `plan_validation` | `req`, `rev` (`null` for a `plan` object), `validation` | Reply to `validate_plan` |
| `plan_revisions` | `req`, `live_rev`, `items`: `[{"rev","parent_rev","request","state","errors","warnings","cause","created_unix","live"}]`, newest first | Reply to `list_plan_revisions` |
| `plan_diff` | `req`, the diff fields above | Reply to `diff_plan` |
| `plan_edited` | `req`, `rev`, `state`, `live_rev`, `validation`, `diff` (from the base revision) | A patch made a new revision |
| `plan_proposal` | `req`, `proposal`: `{"id","base_rev","instruction","nodes","status","rationale","patch","validation","diff","model","cost_usd","created_unix","decided_unix?","accepted_rev?","comment?"}` | Reply to `propose_plan_edit` |
| `plan_proposals` | `req`, `items`: proposals as above, newest first | Reply to `list_plan_proposals` |
| `plan_gate` | `req?`, `gate` (`G1`), `request`, `rev`, `status` (`none`, `awaiting`, `approved`, `sent_back`, `cancelled`), `auto` (true when policy approved it: Lamha and low risk, pipeline.md §4.4), `decisions`: `[{"decision","rev","by","comment","unix"}]` | Reply to `get_plan_gate` and `decide_plan_gate`; also after a planner run opens G1 |
| `planning_modes` | `req`, `items`: `[{"id","display":{"en","ar"},"questions","critic","depth","bricks":{"min","max"},"pillars":{"min","max"},"rolling_wave":{"brick_cycles"}?,"route","max_tokens","fix_rounds","source"}]`; `source` is `builtin` or `project` (`.nasaq/planning-modes.toml`) | Reply to `list_planning_modes` |

Events in the folder's log: `plan.questions_asked`, `plan.questions_answered`,
`plan.revision_created` (`rev`, `parent_rev`, `request`, `state`, `errors`, `warnings`, `cause`),
`plan.node.added`, `plan.node.changed`, `plan.node.moved`, `plan.node.superseded` (`node`,
`node_type`, `rev`), `plan.critic` (`request`, `issues`: the critic pass's findings; `error` when the critic or the revision failed and the plan before it stands),
`plan.unresolved` (`request`, `problems`: what the fix rounds didn't fix; the revision is a
draft), `plan.proposal_created`, `plan.proposal_accepted`, `plan.proposal_rejected`,
`gate.opened` and `gate.decided` (`gate: "G1"`, `request`, `plan_rev`, `decision`, `by`, `comment`),
besides the stage's `stage.*` events.

## Assignment (Al-Muwazzi)

The assigner stage `assign` (pipeline.md §7) reads the live plan once gate G1 has approved it and
writes **MIMAR+**: a difficulty score, a model route, Hiraf, tools and connections for every brick,
the waves, the coordinator, the budget and the requirements for Stage 3. Gate G2 approves it.
Everything is computed by code; one optional call to the `muwazzi` role reviews the difficulty
scores (it may move a score by at most 2, with a reason), and the code applies the hard rules again
after it. If that call fails, the computed result stands. Files (ADR 0020):

| File | What |
|---|---|
| `.nasaq/plans/mimar-plus.yaml` | The current MIMAR+: the newest assignment revision |
| `.nasaq/plans/assign-revisions/rev-NNNN.yaml` | Every assignment revision; never changed after it is written |
| `.nasaq/plans/gates.yaml` | Gate decisions: G1 and G2 entries, oldest first |

Every change makes a new **assignment revision** with a parent and a cause: an assigner run, a pin,
an unpin, a re-assignment, a chosen budget option, an edit at G2. MIMAR+ references bricks by code
and never copies plan content. Assignment revisions are numbered on their own (`meta.rev`);
`meta.plan_rev` is the plan revision they were made for.

**Delta assignment.** A later run assigns only **stale** bricks: new bricks, bricks whose own
fields changed (`kind`, `title`, `deliverable`, `acceptance`, `context`, `touches`, `depends_on`,
`hints`, `risk`, `human_gate`, `estimate`; compared by `fingerprint`), bricks whose dependency was
superseded or removed, and bricks whose model is no longer in the pool. Every other assignment is
kept byte for byte. Bricks that are `done` (or dispatched and later) are never re-assigned. Waves,
the budget, the coordinator and the requirements are computed again on every run. A run on an
unchanged plan saves nothing.

### MIMAR+ (JSON, same keys as `mimar-plus.yaml`)

```jsonc
{
  "mimar_plus": 1,
  "meta": {
    "rev": 3, "parent_rev": 2,                 // parent_rev is null for rev 1
    "plan_rev": 7, "request": "REQ-0007",      // the plan revision assigned, and its request
    "state": "ready",                          // ready | needs_input (see unassignable) | sent_back
    "cause": { "kind": "assign", "by": "role:muwazzi", "summary": "Assigned 4 new bricks" },
             // kind: assign | pin | unpin | reassign | option | gate_edit; by: user:<name>, agent:<name>, role:muwazzi
    "assigner": { "role": "muwazzi@1", "model": "anthropic:claude-opus-5-5", "reviewed": true,
                  "input_tokens": 0, "output_tokens": 0, "cost_usd": 0.0, "error": null },
             // model is null and reviewed false when no model call was made (or it failed: error)
    "created_unix": 1766300000
  },
  "coordinator": { "role": "munassiq@1", "route": "smart", "resolved": "anthropic:claude-opus-5-5",
                   "reason": "M-size plan: 24 bricks in 5 waves" },   // route and resolved null: single-agent run
  "budget": { /* below */ },
  "waves": [
    { "id": "W0", "kind": "foundation", "bricks": ["0.1.1.1", "0.1.1.2"], "review_min": 20 },
    { "id": "W1", "kind": "parallel", "bricks": ["1.1.1.1", "2.1.1.1"], "review_min": 35,
      "reasons": ["2.2.1.1 moved to W2: touch sets overlap on src/auth/**"] }
  ],
  "added_dependencies": [ { "brick": "2.2.1.1", "after": "1.1.1.1", "reason": "touch sets overlap on src/auth/**" } ],
  "deferred": [],                              // bricks left out of this cycle (a fewer_bricks option)
  "assignments": { "1.1.1.1": { /* below */ } },
  "requirements": { /* below */ },
  "unassignable": [ /* below */ ],
  "send_back": null,                           // or { "to": "plan", "reason": "…" }
  "warnings": ["route:fast isn't set; its bricks use route:balanced (`nasaq route set fast …`)"]
}
```

Waves: Wave 0 holds the Asas bricks (`kind: foundation`); the rest are topological layers of
`depends_on` (every brick implicitly after Asas). Inside a layer, bricks whose touch sets overlap
(glob-aware: `tests/**` overlaps `tests/a.rs`) go to different waves, and the later one gets an
entry in `added_dependencies`. A wave holds at most `max_parallel_agents` bricks and, when set,
`review_min_per_wave` review minutes (a single brick always fits). `kind` is `foundation`,
`parallel` (more than one brick) or `serial`. `done` and deferred bricks are in no wave.

**An assignment**:

```jsonc
{
  "difficulty": {
    "score": 8,                                // 1–10, what the route is chosen by
    "base": 7,                                 // the computed score, before the review
    "factors": { "reasoning": 2, "blast": 2, "context": 1, "novelty": 0, "risk": 2, "verification": 0 },
    "adjusted": { "by": 1, "reason": "…", "model": "anthropic:claude-opus-5-5" }   // null when not adjusted
  },
  "agent": "hirfa:core-agents/implementer@1",  // or "human" when pinned to a person
  "autonomy": 2,                               // the risk's maximum (mimar.md §4); 2 at most with approve_before
  "model": {
    "route": "smart",                          // fast | balanced | smart; null for a person
    "resolved": "anthropic:claude-opus-5-5",   // provider:model, null when no model qualifies
    "fallback": ["anthropic:claude-sonnet-5-5"],
    "escalate": { "after_failures": 2, "to": "smart" },   // to: the next route up, or "human" from smart
    "pin": null,                               // "route:smart", "provider:model" or "human" when pinned by hand
    "reasons": ["difficulty 8: smart", "risk high: balanced at least"]
  },
  "estimate": { "ai_turns": 25, "input_tokens": 48500, "cached_input_tokens": 714000, "output_tokens": 15000,
                "model_usd": 0.64, "verifier_usd": 0.08, "ai_cost_usd": 0.72 },   // *_usd null without a price
  "needs": ["vision"],                         // model capabilities the brick needs
  "hiraf": ["supabase@0.1.0"], "tools": ["fs_read", "fs_edit", "shell_run"], "mcp": [], "connections": ["supabase"],
  "worktree": true,                            // writes files: runs in its own Git worktree
  "verifier": { "agent": "hirfa:core-agents/reviewer@1", "route": "balanced",
                "resolved": "anthropic:claude-sonnet-5-5", "different_model": true },   // false: no route gives another model
  "reasons": ["hints.needs supabase: Hirfa supabase", "touches supabase/**: connection supabase"],
  "fingerprint": "sha256:…",                   // of the brick's fields above, for stale tracking
  "stale": true                                // only present when true: the live plan changed under it
}
```

Difficulty factors (pipeline.md §7.2), from the brick's fields: `reasoning` 0–2 (kind; long
estimates), `blast` 0–2 (touch-set size, globs, contracts, dependents), `context` 0–1 (context
files, sources and contracts; three or more dependencies), `novelty` 0–1 (spike or design kind,
low confidence), `risk` 0–3 (low to critical), `verification` 0–1 (an acceptance item with no
automated check). `base` = 1 + their sum, at most 10. Routes: 1–3 `fast`, 4–6 `balanced`, 7–10
`smart`; high and critical risk never below `balanced`; a brick that needs `vision` gets a
vision-capable model; a `local_only` project uses local models only; models come only from the
pool (`[pool]`), routes from `[routes]` (pipeline.md §15.1). An unset route falls back to the next
one up, then down, and says so in `warnings`. A pin is kept on later runs; a pin that breaks the
risk floor or a capability need is kept with a warning in `model.reasons`; a pin outside the pool
or a cloud pin in a local-only project is refused.

**Estimated cost** of a brick, with `n` = `estimate.ai_turns` (at least 1) and `k` = its context
files and contracts (at most 20): context `c = 8000 + 1500·k` tokens; `input_tokens = c + 1500·n`;
`cached_input_tokens = (n−1)·c + 1500·n(n−1)/2`; `output_tokens = 600·n`; plus one verifier pass of
`c + 20000` input and `2000` output tokens at the verifier's model. Prices are USD per million
tokens from the model list (`cached_input` billed as `input` when the model has no cache price).
A model without a price gives `null`: the brick is listed in `budget.unpriced` and never counted
as free.

**Budget**:

```jsonc
{
  "ai_cost_usd_cap": 20, "cap_source": "project",   // request (its budget), project ([budget]), default (your budget_cap), option (raise_cap) or none
  "estimated_usd": 13.4, "complete": true,          // complete: false when some bricks have no price
  "unpriced": [], "per_brick_cap_usd": 3, "over_brick_cap": ["1.1.1.1"],
  "max_parallel_agents": 4, "review_min": 210, "review_capacity_min": 1800,   // the plan's cycles; null when none
  "over": false,                                    // estimated_usd above the cap
  "options": [                                      // only when over: each lowers the estimate or the cap
    { "id": "O1", "kind": "cheaper_routes", "summary": "Move 3 low-difficulty bricks one route down",
      "estimated_usd": 18.9, "saves_usd": 4.5, "within_cap": true, "cap_usd": null, "defer": [],
      "changes": [{ "brick": "1.2.1.1", "from": { "route": "balanced", "model": "…" },
                    "to": { "route": "fast", "model": "…" }, "saves_usd": 1.1 }] },
    { "id": "O2", "kind": "fewer_bricks", "summary": "Leave 2 could-have bricks for the next cycle",
      "estimated_usd": 17.0, "saves_usd": 6.4, "within_cap": true, "cap_usd": null, "defer": ["3.1.1.1", "3.1.1.2"], "changes": [] },
    { "id": "O3", "kind": "raise_cap", "summary": "Raise the cap to $24", "estimated_usd": 23.4,
      "saves_usd": 0, "within_cap": true, "cap_usd": 24, "defer": [], "changes": [] }
  ]
}
```

`cheaper_routes` steps the lowest-difficulty bricks (not pinned, not `done`) one route down
where the rules allow, until the estimate is under the cap or nothing is left; it is offered only
when it saves money. `fewer_bricks` defers bricks by feature priority (`wont`, then `could`, then
`should`; never `must` or Asas), dearest first, with everything that depends on them. Choosing an
option makes a new revision: the route changes become pins (`pin: "route:fast"`), deferred bricks
leave the waves, a raised cap is kept in this MIMAR+ (`cap_source: "option"`), not written to the
project.

**Requirements** (read by Al-Muassis, Stage 3):

```jsonc
{
  "isolation": "host", "isolation_reason": "the project's setting",   // host | container; never lower than the project
  "runtimes": { "rust": "1.92", "node": "22" },     // from the project's files and the bricks' touch sets
  "system_tools": ["git", "cargo"],
  "hiraf": ["supabase@0.1.0"],                      // installed Hiraf the bricks use (core-agents is built in)
  "mcp_servers": [], "connections": ["supabase"],
  "to_connect": ["supabase"],                       // connections not set up yet: Stage 3 asks for them
  "services": [], "ports": []
}
```

**Unassignable** items (pipeline.md §7.3); a missing connection is not one of them, it goes to
`requirements.to_connect`:

```jsonc
{ "brick": "2.1.1.3", "problem": "capability",   // capability | model | too_large | vague | cycle
  "reason": "No Hirfa provides `image.create`",
  "actions": [
    { "kind": "install_hirfa", "label": "Install the images Hirfa", "hirfa": "images", "command": "nasaq hirfa install images" },
    { "kind": "mark_human", "label": "Give this brick to a person", "cmd": { "cmd": "pin_assign_model", "brick": "2.1.1.3", "binding": "human" } }
  ] }
```

Action kinds: `install_hirfa` (`hirfa`, `command`), `mark_human` (`cmd`), `add_provider`
(`command`), `set_route` (`route`, `command`), `change_plan` (edit the brick: `cmd` is a
`propose_plan_edit`), `allow_cloud` (the project is local-only). `too_large` (more than 100
`ai_turns` or 60 `review_min`) and `vague` (no deliverable, no acceptance, or no touch set on a
kind that writes files) send the plan back to Al-Mukhattit: `state: sent_back`, `send_back` says
why.

### Commands

| `cmd` | Fields | Effect |
|---|---|---|
| `assign_plan` | `review?` (bool, default true: the `muwazzi` model reviews the scores of the bricks being assigned), `dry_run?` (bool), `replan?` (bool, default true) | Runs the stage `assign` on the live plan, which G1 must have approved (else `error`, code `failed`) → `ok` with `run`, then `stage_started`, `stage_progress`…, `stage_finished`, then `assignment` + `assign_gate`. Outcomes: `done`; `needs_input` (unassignable bricks; `questions` name them); `send_back` (`to: "plan"`, `reason`), after which, with `replan`, the planner runs with the reason as `feedback` (the `plan_request` messages). `dry_run`: no stage run and no model call; replies `assignment` with `dry_run: true`, nothing saved. Shares the one-stage-at-a-time slot (`busy`). Also while busy |
| `get_assignment` | `rev?` (default the current one), `format?` (`json`, `markdown`), `brick?` (a code) | → `assignment`; with `brick` → `brick_assignment` |
| `list_assign_revisions` | | → `assign_revisions` |
| `diff_assignment` | `from`, `to` (assignment revisions) | → `assign_diff` |
| `pin_assign_model` | `brick`, `binding` (`route:<name>`, `provider:model` or `human`), `base_rev?`, `by?` | The brick keeps this model on later runs → `assign_edited`. `error` with code `not_allowed` for a model outside the pool or a cloud model in a local-only project; `conflict` when `base_rev` isn't current |
| `unpin_assign_model` | `brick`, `base_rev?`, `by?` | Removes the pin and assigns the brick again by the rules → `assign_edited` |
| `reassign_brick` | `brick`, `review?` (bool, default false), `base_rev?`, `by?` | Assigns this brick again (its pin stays) → `assign_edited`. A `done` brick gives `error` (code `not_allowed`) |
| `choose_assign_option` | `option` (`O1`), `base_rev?`, `by?` | Applies a budget option → `assign_edited` |
| `list_assign_stale` | | → `assign_stale` (also while busy) |
| `get_assign_gate` | | → `assign_gate` |
| `decide_assign_gate` | `decision` (`approve`, `approve_with_edits`, `send_back`, `cancel`), `comment?` (required for `send_back`), `edits?` (required for `approve_with_edits`: `{"option"?: "O1", "pins"?: {"1.1.1.1": "route:smart", "1.1.1.2": null}}`), `by?` (default `user:local`), `replan?` (bool, default true) | → `assign_gate`. `approve_with_edits` applies the edits as a new revision first and approves it. `approve` needs `state: ready`, no stale bricks and a plan revision that is still live. `send_back` records the decision and, with `replan`, starts the planner with the comment as `feedback` (the `plan_request` messages follow). An agent can never decide G2 on a request it submitted: `error` with code `not_allowed` |

All of them work while a chat request runs; only `assign_plan` (not `dry_run`) takes the stage slot.

### Messages

| `type` | Fields | When |
|---|---|---|
| `assignment` | `req?`, `rev` (`null` when there's none yet, or for a dry run), `plan_rev`, `live_plan_rev`, `state`, `dry_run`, `gate` (`none`, `awaiting`, `approved`, `sent_back`, `cancelled`), `stale` (codes stale against the live plan), `mimar_plus` (the object above with `stale: true` on those assignments, or `null`), `markdown?` (with `format`) | Reply to `get_assignment` and `assign_plan` |
| `brick_assignment` | `req`, `rev`, `brick`, `title`, `status` (the brick's plan status), `wave` (`W2`, or `null`), `assignment` (or `null`), `stale`, `stale_reasons`, `unassignable` (its items) | Reply to `get_assignment` with `brick` |
| `assign_revisions` | `req`, `current_rev`, `items`: `[{"rev","parent_rev","plan_rev","request","state","cause","estimated_usd","bricks","created_unix","current"}]`, newest first | Reply to `list_assign_revisions` |
| `assign_diff` | `req`, `from`, `to`, `plan_rev` (`{"from","to"}`), `added` (codes), `removed` (codes), `changed`: `[{"brick","fields":[{"field","from","to"}]}]` (`field` is a dotted path: `model.resolved`, `difficulty.score`), `waves` (`{"from","to"}` when they differ, else `null`), `budget` (`{"from","to"}` estimated USD), `other`: `[{"field","from","to"}]` (coordinator, requirements, deferred, added dependencies) | Reply to `diff_assignment`; also inside `assign_edited` |
| `assign_edited` | `req`, `rev`, `parent_rev`, `state`, `cause`, `diff` (from the parent), `budget` | A pin, unpin, re-assignment, option or G2 edit made a new revision |
| `assign_stale` | `req`, `rev`, `plan_rev` (the MIMAR+'s), `live_plan_rev`, `items`: `[{"brick","reasons":[…]}]` (`new`, `changed: risk, touches`, `dependency 1.1.1.2 superseded`, `model … left the pool`), `removed` (assigned bricks no longer active in the live plan) | Reply to `list_assign_stale` |
| `assign_gate` | `req?`, `gate` (`G2`), `request`, `rev`, `plan_rev`, `status` (`none`, `awaiting`, `approved`, `sent_back`, `cancelled`), `auto` (true when policy approved it), `blocked` (why `approve` would be refused now: unassignable bricks, stale bricks, a newer live plan; empty when it can be approved), `decisions`: `[{"decision","rev","by","comment","unix"}]` | Reply to `get_assign_gate` and `decide_assign_gate`; also after an assigner run opens G2 |

**G2 policy.** It approves on its own (`by: policy:auto`) only when the cost has a cap
(`cap_source` `request`, `project` or `default`), every brick has a price, the estimate is within the cap,
nothing is unassignable or stale, and nothing is in `requirements.to_connect` (pipeline.md §4.4).
Otherwise G2 waits for a person.

**Project settings** (`.nasaq/project.toml`): top-level `local_only` and `isolation` (`host`,
`container`; default `host`); `[budget] ai_cost_usd_cap`, `per_brick_cap_usd`; `[assign]
max_parallel_agents` (default 4), `review_min_per_wave` (no cap by default). A request's
`preferences.budget.ai_cost_usd_cap` wins over the project's cap.

Events in the folder's log: `assign.revision_created` (`rev`, `parent_rev`, `plan_rev`, `request`,
`state`, `cause`, `estimated_usd`), `assign.brick.assigned` (`brick`, `rev`, `route`, `model`,
`score`, `why`), `assign.brick.pinned`, `assign.brick.unpinned` (`brick`, `rev`, `binding`, `by`),
`assign.review` (`model`, `adjusted`: `[{"brick","from","to","reason"}]`, `ignored`: suggestions
outside the bounds, `error` when the call failed and the computed scores stand), `assign.unassignable`
(`items`), `assign.send_back` (`reason`), `gate.opened` and `gate.decided` (`gate: "G2"`, `request`,
`assign_rev`, `plan_rev`, `decision`, `by`, `comment`), besides the stage's `stage.*` and the role's
`role.*` events.

## Environment (Al-Muassis)

The stage `init` (pipeline.md §8; title "Initialize · Al-Muassis", gate G3) turns the requirements of
an approved MIMAR+ into a ready project folder. It works like an infrastructure tool: **detect**
what is there, **plan** the difference between what is wanted and what is there (nothing changes
yet), gate **G3**, **apply** the plan step by step, then **verify** (the readiness report) and
**lock** (`env.lock` and a baseline commit). Every step is idempotent and has its own check, so a
failed step can be retried alone and a run that stopped (a crash, a reboot, `needs_input`) resumes
where it was. Storage and rules: ADR 0022.

What is wanted comes from `requirements` in `.nasaq/plans/mimar-plus.yaml` (G2 must have approved
that revision) plus `.nasaq/env/env.toml`. When `env.toml` is missing it is written from the
requirements; later runs add new requirements to it and never remove what is there. A project with
no MIMAR+ yet can still be set up from `env.toml` alone. **Only the difference is planned**
(pipeline.md §9.5): a requirement that is already met becomes an `unchanged` line, not a step.

| File | What | Committed |
|---|---|---|
| `.nasaq/env/env.toml` | The desired environment (`[isolation]`, `[runtimes]`, `[tools]`, `[hiraf]`, `[connections]`, `[mcp]`, `[services.<name>]`, `[ports]`) | yes |
| `.nasaq/env/env.lock` | What the last apply found and set up: versions (`source = "system"\|"managed"`, no paths), Hirfa pins and hashes, connection and MCP health, services, readiness | yes |
| `.nasaq/env/plans/plan-NNNN.yaml` | Every environment plan; written once, never changed (no paths, no secrets) | yes |
| `.nasaq/env/reports/readiness-NNNN.md`, `.json` | Every readiness report | yes |
| `.nasaq/env/container/devcontainer.json` | The container tier's definition, in the `devcontainer.json` format (pipeline.md §8.4) | yes |
| `.nasaq/mcp.toml` | The MCP servers enabled for this project | yes |
| `.nasaq/connections.toml` | The connections this project uses: ids and status only, never a secret | yes |
| `.nasaq/plans/gates.yaml` | G3 decisions, beside G1 and G2 (`gate: "G3"`, `rev`: the plan id) | yes |
| `.nasaq/local/env/detection.json` | The last detection, with paths | no |
| `.nasaq/local/env/journal-NNNN.json` | The apply journal of plan NNNN: each step's state, attempts, output tail and diagnosis | no |
| `.nasaq/local/env/env.local.toml` | Machine-specific facts: runtime paths, managed `PATH` folders, container ids, the baseline commit | no |

### Detection

```jsonc
{
  "detection": 1,
  "os": { "family": "windows", "version": "10.0.26300", "arch": "x86_64" },   // family: windows | linux | macos
  "tools": [
    { "id": "git", "found": true, "version": "2.47.1", "source": "system",       // source: system | managed | missing
      "path": "C:\\Program Files\\Git\\cmd\\git.exe", "raw": "git version 2.47.1.windows.1" },
    { "id": "node", "found": true, "version": "22.11.0", "source": "managed", "path": "…", "raw": "v22.11.0" },
    { "id": "uv", "found": false, "version": null, "source": "missing", "path": null, "raw": null }
  ],
  "containers": {
    "docker": { "found": true, "version": "29.1.0", "running": true, "detail": "server 29.1.0" },
    "podman": { "found": false, "version": null, "running": false, "detail": "not installed" },
    "wsl": { "applicable": true, "available": true, "version": 2, "distros": ["Ubuntu"] },   // applicable: false off Windows
    "preferred": "docker"                                                                     // docker | podman | null
  },
  "sandbox": "not_on_this_os",       // the host tier's OS sandbox: enforced | unavailable | not_on_this_os
  "detected_unix": 1766300000
}
```

Tools: `git`, `uv`, `python`, `node`, `npm`, `rustc`, `cargo`, `flutter`, `go`, `docker`, `podman`.
Each is found on `PATH` (or in NASAQ's managed runtimes folder, which wins: `source: managed`) and
asked for its version with a time limit. Detection never installs, starts or changes anything;
Docker is asked with `docker info` and never started.

### The environment plan

```jsonc
{
  "env_plan": 1,
  "id": 3, "parent": 2,                       // parent: the plan before it, null for the first
  "request": "REQ-0007", "assign_rev": 2, "plan_rev": 4,   // the MIMAR+ it was made from (null without one)
  "isolation": { "tier": "host", "source": "project", "reason": "the project's setting" },
             // source: default | project | plan (MIMAR+ raised it) | user (set_isolation)
  "steps": [ /* below, in the order they run */ ],
  "unchanged": ["git 2.47.1 (system)", "node 22.11.0 (system) meets 22", "Hirfa core-agents 1.0.0 pinned"],
  "blocked": [],                              // why G3 can't approve it now (e.g. container tier without Docker or Podman)
  "options": [],                              // what to do instead when blocked (below)
  "needs_gate": true,                         // false: policy approves it (nothing installed, connected, started or secret)
  "summary": { "add": 4, "fix": 1, "check": 3, "needs_approval": 3, "guided": 1, "secrets": ["supabase"] },
  "cause": { "kind": "plan", "by": "user:local", "summary": "4 to add, 1 to fix" },   // kind: plan | gate_edit | isolation
  "warnings": [],
  "created_unix": 1766300000
}
```

**A step**:

```jsonc
{
  "id": "runtime:node",          // unique in the plan; also the canvas node id
  "kind": "runtime",             // workspace | git | scaffold | isolation | runtime | tool | hirfa | connection | mcp | service | asas | readiness | lock
  "change": "add",               // add (+): new; fix (~): drift from env.lock; check (=): always run, changes nothing it doesn't own
  "title": "Install Node 22 (managed, for this user)",
  "detail": "Node isn't installed. NASAQ downloads the official build into its runtimes folder and checks its SHA-256; nothing needs admin rights and the system PATH isn't changed.",
  "needs_approval": true,        // installs, connects, starts a program or container, or uses the network
  "risk": "low",                 // low | medium | high
  "can_auto": true,              // false: NASAQ can't do it itself (a system tool to install, a secret to enter)
  "needs": ["network"],          // network | docker | secret:<connection>
  "guide": null,                 // for can_auto false, below
  "target": { "name": "node", "want": "22", "have": null },  // what the step is about (kind-specific)
  "requirement": "Runtime node 22 in MIMAR+ rev 2, through .nasaq/env/env.toml",  // why it is in the plan
  "check": "`node --version` reports a version that satisfies 22."                 // how it proves it worked
}
```

`guide`, for a step a person has to do (a system tool such as Rust, Flutter, Docker, uv; NASAQ
never installs these):

```jsonc
{ "summary": "Install Rust with rustup (for this user; no admin rights)",
  "windows": "winget install --id Rustlang.Rustup -e",
  "linux": "curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y",
  "docs": "https://rustup.rs", "then": "retry_env_step" }
```

Steps, in order (pipeline.md §8.2): `workspace` (the folder exists, is writable, and isn't your home
folder or a drive root); `git` (`git init` with branch `main`, `.gitignore` with `.nasaq/local/`,
`.gitattributes` for line endings; existing files are only added to, never rewritten); `scaffold`
(the `.nasaq/` folders of pipeline.md §12.2); `isolation` (host: the OS sandbox is checked; container:
the definition in `.nasaq/env/container/` and the volumes); `runtime:<name>` (Python through `uv`,
Node from its official build, both per user; Rust, Flutter and Go are guided); `tool:<name>`
(system tools: guided); `hirfa:<id>` (install if missing, pin in `.nasaq/hiraf.lock`, build its
package environment from the shared cache); `connection:<id>` (set up: tested; not set up:
`needs_input`); `mcp:<id>` (written to `.nasaq/mcp.toml`, started once, its tools listed, health
recorded); `service:<name>` (a container from `[services.<name>]`, only with Docker or Podman);
`asas` (`NASAQ.md` and the placeholders Wave 0 fills, only when missing); `readiness`; `lock`
(`env.lock`, then a baseline commit of the files NASAQ wrote).

**Blocked plans and options.** The container tier with neither Docker nor Podman running, a
requirement NASAQ doesn't know how to meet, or a service without Docker block approval. `options`
says what to do instead; NASAQ never lowers isolation on its own:

```jsonc
[ { "id": "guide", "label": "Install Docker Desktop or Podman, then plan again",
    "guide": { "summary": "…", "windows": "winget install -e --id Docker.DockerDesktop", "linux": "…", "docs": "…" } },
  { "id": "switch_to_host", "label": "Use the host tier for this project",
    "cmd": { "cmd": "set_isolation", "tier": "host", "confirm": true } },
  { "id": "cancel", "label": "Cancel the environment setup", "cmd": { "cmd": "decide_env_gate", "decision": "cancel" } } ]
```

### Applying

`env_apply` (and `run_stage` with `stage: "init"`) runs the stage: detect, plan (the current plan is
reused while nothing changed), then G3. While G3 waits, the stage finishes `needs_input` with the
question `G3`. Once G3 is approved it runs the steps in order. Each step first runs its own check;
a step whose check already passes is `done` without doing anything. A step ends in one of:

| `state` | Meaning |
|---|---|
| `pending` | Not run yet |
| `running` | Started (after a crash, the next apply checks it again and goes on) |
| `done` | Its check passes; `evidence` says how it knows (a version line, a test result, a commit) |
| `failed` | It ran and its check still fails; `error`, `output_tail` and, when a model is connected, `diagnosis` |
| `needs_input` | A person must act first (`ask`: what to do; a guided install, a secret to enter) |
| `skipped` | A person skipped it with a reason (`skip_env_step`); readiness counts its requirement as waived |

A step that fails or needs input stops the run: the stage finishes `failed` or `needs_input`, and
the next `env_apply` (or `retry_env_step`) starts again at that step; steps that are `done` stay
done. `env_stop` (or `nasaq env stop`) asks a running apply to stop: the step it is on finishes,
nothing after it starts, and the stage finishes `needs_input` with the next step as its question;
`env_apply` goes on from there. A stop asked for while nothing runs is cleared by the next apply.
When every step is done or skipped the stage finishes `done` with the artifacts `env.toml`,
`env.lock` and the readiness report, and the project is **ready**.

**Diagnosis.** When a step fails, the `muassis` role (structured output) is asked once for that
failure: what went wrong and how to fix it. Its suggestion is shown, never run:

```jsonc
{ "cause": "uv can't reach the Python download server", "fix": "Check the proxy, or install Python 3.12 yourself",
  "commands": [ { "os": "windows", "command": "winget install -e --id Python.Python.3.12" },
                { "os": "linux", "command": "sudo apt install python3.12" } ],
  "retry": true, "confidence": "medium", "model": "anthropic:claude-sonnet-5-5", "cost_usd": 0.004 }
```

`diagnose: false` on `env_apply` turns it off. It is also off when no model is connected, and
when the privacy setting is `cloud = never` without `local_only = true` (step output can name folders
and hosts, so it isn't sent to a cloud model).

### Readiness report

```jsonc
{
  "readiness": 1, "n": 3, "plan": 3, "request": "REQ-0007", "ready": true,
  "items": [
    { "requirement": "runtime:node", "want": "22", "status": "ok", "evidence": "v22.11.0 (managed)" },
    { "requirement": "connection:supabase", "status": "ok", "evidence": "tested 2026-12-21T08:10:00Z: 14 tools" },
    { "requirement": "tool:flutter", "status": "waived", "evidence": "skipped: \"desktop only, later\" (user:local)" }
  ],      // status: ok | missing | failed | waived
  "path": ".nasaq/env/reports/readiness-0003.md", "created_unix": 1766300000
}
```

`ready` is true when every item is `ok` or `waived`.

### Commands

| `cmd` | Fields | Effect |
|---|---|---|
| `env_detect` | | → `env_detection`; also written to `.nasaq/local/env/detection.json` (also while busy) |
| `env_plan` | `dry_run?` (bool) | Detects and plans → `env_plan`, then `env_gate`. A plan with the same steps as the current one isn't saved again. `dry_run`: nothing saved, no gate. `error` (`failed`) when there is a MIMAR+ that G2 hasn't approved; with no MIMAR+ the plan comes from `env.toml` or the defaults (also while busy) |
| `get_env_plan` | `id?` (default the current plan) | → `env_plan` with each step's `state` from the journal |
| `get_env_gate` | | → `env_gate` |
| `decide_env_gate` | `decision` (`approve`, `approve_with_edits`, `send_back`, `cancel`), `comment?` (required for `send_back`), `edits?` (required for `approve_with_edits`: `{"remove": ["service:testdb"]}`: steps left out of this plan), `by?` (default `user:local`), `plan?` (the plan id the decision is for: refused with `conflict` when a newer plan has replaced it) | → `env_gate`. `approve_with_edits` saves a new plan without those steps (`cause.kind: gate_edit`) and approves it. `approve` is refused (`not_allowed`) while the plan is `blocked`. `send_back` asks for the requirements to change (the stage finishes `send_back` to `assign` with the comment). An agent can never decide G3 on a request it submitted (`not_allowed`) |
| `env_apply` | `diagnose?` (bool, default true) | Runs the stage `init` → `ok` with `run`, then `stage_started`, `stage_progress`…, `env_step` for each step that runs, `stage_finished`, then `env_applied` (and `readiness` when it is done). Takes the one-stage-at-a-time slot (`busy`) |
| `env_stop` | — | → `ok` with `stopping` (true when an apply is running). The running apply stops after its current step (`env_applied` with `outcome: "stopped"`) |
| `retry_env_step` | `step`, `diagnose?` | Sets a `failed`, `needs_input` or `skipped` step back to `pending` and applies again from there (same messages as `env_apply`) |
| `skip_env_step` | `step`, `reason` (required), `by?` | Marks the step `skipped` → `env_plan`. A `done` step can't be skipped, nor `workspace`, `readiness` or `lock` (`not_allowed`) |
| `get_readiness` | `n?` (default the newest report) | → `readiness` (`report: null` when there's none yet) |
| `get_env` | | → `env_files` |
| `set_isolation` | `tier` (`host`, `container`), `confirm?` (bool), `by?` | Writes the project's tier (`.nasaq/project.toml` `isolation` and `env.toml` `[isolation]`) → `ok` with `from`. Raising is always allowed. Lowering below what the MIMAR+ requires (it raised the tier) needs `confirm: true`, else `not_allowed`: NASAQ never lowers isolation on its own. Recorded as `env.isolation_changed`. Plan again afterwards |
| `env_drift` | | Compares `env.lock` with what is found now → `env_drift` (also while busy) |

`env_detect`, `env_plan`, `get_*`, `skip_env_step`, `set_isolation` and `env_drift` work while a chat
request runs; `env_apply` and `retry_env_step` take the stage slot.

### Messages

| `type` | Fields | When |
|---|---|---|
| `env_detection` | `req`, `detection` (above) | Reply to `env_detect` |
| `env_plan` | `req?`, `plan` (above, or `null` when there's none yet), `dry_run`, `gate` (`none`, `awaiting`, `approved`, `sent_back`, `cancelled`), `steps`: `[{"id","state","attempts","evidence","error","output_tail","ask","diagnosis","reason","updated_unix"}]` (the journal, for the plan's steps; `null` fields left out), `diff` (the §9.5 lines, see [Existing projects](#existing-projects)) | Reply to `env_plan`, `get_env_plan`, `skip_env_step` |
| `env_gate` | `req?`, `gate` (`G3`), `request`, `plan` (id), `status`, `auto` (true when policy approved it), `blocked`, `options`, `needs_approval` (step ids), `secrets` (connections that need a secret), `isolation` (`{"tier": "host"|"container", "source": "default"|"project"|"plan"|"user", "reason"}`; `plan`: MIMAR+ raised it, `user`: `set_isolation`), `diff` (the §9.5 lines, see [Existing projects](#existing-projects)), `decisions`: `[{"decision","rev","by","comment","unix"}]` | Reply to `get_env_gate` and `decide_env_gate`; also after `env_plan` |
| `env_step` | `run`, `plan`, `step`, `kind`, `state` (`running`, `done`, `failed`, `needs_input`, `skipped`), `attempt`, `message`, `evidence?`, `error?`, `output_tail?` (at most 4000 chars, secrets hidden), `ask?` (`{"text","guide"?,"cmd"?}`: for `needs_input`), `diagnosis?` | While `env_apply` runs: `running` when a step starts, then its end state. Long steps may send `running` again with a new `message` and `output_tail` (progress) |
| `env_applied` | `req?`, `run`, `plan`, `outcome` (`done`, `needs_input`, `failed`, `send_back`, `cancelled`, `stopped`), `steps` (as in `env_plan`), `ready` (bool) | After the stage run of `env_apply` / `retry_env_step` ends |
| `readiness` | `req?`, `report` (above, or `null`), `markdown?` | Reply to `get_readiness`; also after an apply that finished |
| `env_files` | `req`, `env_toml` (`{"path","text","exists"}`), `env_lock` (same), `desired` (env.toml parsed), `lock` (env.lock parsed, or `null`), `container` (`{"path","text","exists"}` for `devcontainer.json`) | Reply to `get_env` |
| `env_drift` | `req`, `ok` (bool), `locked` (bool: there is an `env.lock`), `items`: `[{"what","kind","lock","now"}]` (`kind`: `changed`, `missing`, `stopped`, `unpinned`) | Reply to `env_drift` |

Errors use the usual codes: `failed`, `not_allowed` (an agent deciding its own G3, approving a
blocked plan, lowering isolation without `confirm`, skipping a step that can't be skipped),
`conflict` (deciding G3 on a plan that is no longer current), `busy`.

**G3 policy** (pipeline.md §4.4, §9.5). It approves on its own (`by: policy:auto`) only when no
step needs approval: nothing to install, connect, start or download, no secret needed, no container
change, and nothing blocked. `[env] auto_approve = false` in `.nasaq/project.toml` turns that off.
Otherwise G3 waits for a person. A plan of only `check` steps applies in seconds with no question.

**Isolation** (pipeline.md §8.4). `host` (the default): commands run on this computer in the OS
sandbox (the write guard on Linux, the process tree everywhere). `container`: the code is
bind-mounted into a container (`workspace`), with named volumes `nasaq-<project>-data` (survives
rebuilds) and `nasaq-<project>-cache` (package caches); the definition in
`.nasaq/env/container/devcontainer.json` opens in other tools too. Secrets are passed as
environment variables when a process starts (`docker exec -e`), never baked into an image or written
to a volume. The tier in force is the highest of the project's setting and the MIMAR+ requirement,
unless you lowered it yourself with `set_isolation … confirm`.

Events in the folder's log: `env.detected`, `env.plan_created` (`plan`, `parent`, `steps`, `cause`),
`env.step.started`, `env.step.done`, `env.step.failed`, `env.step.needs_input`, `env.step.skipped`
(`plan`, `step`, `kind`, `attempt`, `evidence`/`error`/`reason`), `env.diagnosed` (`step`, `model`,
`cost_usd`, or `error`), `env.stopped` (`plan`, `before`), `env.isolation_changed` (`from`, `to`, `by`), `env.lock_written`,
`env.readiness` (`n`, `ready`), `env.drift` (`items`), `gate.opened` and `gate.decided` (`gate:
"G3"`, `request`, `env_plan`, `decision`, `by`, `comment`), besides the stage's `stage.*` and the
role's `role.*` events.

In a terminal: `nasaq env detect`, `nasaq env plan [--dry-run]`, `nasaq env show [N]`,
`nasaq env gate`, `nasaq env approve [--remove <step>…]`, `nasaq env decide send_back|cancel --comment …`,
`nasaq env apply [--no-diagnose]`, `nasaq env retry <step>`, `nasaq env skip <step> --reason …`,
`nasaq env status`, `nasaq env readiness [N]`, `nasaq env isolation [host|container] [--confirm]`,
`nasaq env drift`, `nasaq env files`. Most take `--json`.

## Existing projects

A new task on a project NASAQ already knows (pipeline.md §9, case B) and the adoption of a
repository it has never seen (§9.6, case C). Everything here reuses the four stages: intake
**reconciles** and **classifies the change**, the planner runs in **delta mode** (impact analysis,
conflict check, a plan revision that only adds or changes), the assigner assigns only new or changed
bricks, and Al-Muassis plans only the **environment diff**. A **hotfix** on a ready project can go
through all of it on its own (the **fast lane**), with gates approved by policy. Storage and rules:
ADR 0023.

| File | What | Committed |
|---|---|---|
| `.nasaq/requests/REQ-NNNN/state.yaml` | The reconcile snapshot intake took for this request (below) | yes |
| `.nasaq/requests/REQ-NNNN/classification.yaml` | Now also `lane`, `lane_why`, `decided_by`, `matches` | yes |
| `.nasaq/requests/REQ-NNNN/impact.yaml` | Impact analysis and conflict check of the planner's delta revision | yes |
| `.nasaq/requests/REQ-NNNN/flow.yaml` | Every `run_flow` of the request: stages, outcomes, times, cost | yes |
| `.nasaq/adopt/discovery.yaml` | What adoption discovered, written once the adoption is approved (names only, no values) | yes |
| `.nasaq/local/codemap.json` | The code map: files with language and size, written at adoption and by `reconcile` | no |
| `<data>/adopt/<project-key>/proposal.json`, `NASAQ.md` | An adoption proposal **before approval**: never in the repository | no (engine data) |

All files are written atomically. `<data>` is NASAQ's data folder (`NASAQ_DATA`), the same place as
the folder's event log.

### Reconcile

`reconcile` looks at the project as it is now and changes nothing: Git (branch, `HEAD`, uncommitted
changes), the plan (live revision, drafts, G1), the bricks in flight with their touch sets, the
assignment (G2, stale bricks), the environment (G3, the last readiness report, drift between
`env.lock` and this computer). Git is asked with `git --no-optional-locks`, so not even the index is
refreshed. Intake takes the same snapshot at the start of every request on an existing project and
saves it as `state.yaml`; a request planned later still knows what the project looked like when it
came in.

```jsonc
{
  "state": 1,
  "project": "existing",          // existing (has a plan) | new (a .nasaq/ shell, no plan) | unknown (no .nasaq/: adopt it)
  "git": {
    "repo": true, "branch": "main", "head": "4be1c2d9…", "detached": false,
    "upstream": "origin/main", "ahead": 0, "behind": 2,            // null / 0 without an upstream
    "uncommitted": [{ "path": "src/auth/login.rs", "status": "modified" }],
             // status: modified | added | deleted | renamed | untracked | conflicted; at most 200, then truncated: true
    "uncommitted_count": 1, "truncated": false
  },
  "plan": { "live_rev": 7, "latest_rev": 8, "draft_rev": 8, "request": "REQ-0006",
            "gate": "approved", "bricks": 24, "by_status": { "done": 10, "ready": 12, "building": 2 } },   // null: no plan
  "in_flight": [                   // bricks dispatched, building, verifying or in review (mimar.md §6.3)
    { "code": "1.2.1.3", "title": "Spend cap middleware", "status": "building",
      "touches": ["src/caps/**"], "depends_on": ["1.2.1.1"] }
  ],
  "assignment": { "rev": 3, "plan_rev": 7, "gate": "approved",
                  "stale": [{ "brick": "1.2.1.4", "reasons": ["changed: touches"] }], "removed": [] },   // null: nothing assigned
  "env": { "plan": 2, "gate": "approved", "locked": true, "readiness": 2, "ready": true,
           "drift": [{ "what": "runtime:node", "kind": "changed", "lock": "22.11.0 (system)", "now": "22.3.0 (system)" }] },
  "outline": [                     // the live plan's pillars, features and stories, for classification and impact
    { "code": "1", "type": "pillar", "title": "Billing", "status": "draft" },
    { "code": "1.2", "type": "feature", "title": "Spend caps", "status": "draft" }
  ],
  "issues": [                      // what deserves a look, most important first
    { "kind": "drift", "message": "node is 22.3.0 here; env.lock says 22.11.0 (fixed first by the next environment plan)" },
    { "kind": "uncommitted", "message": "1 uncommitted change (src/auth/login.rs)" }
  ],
             // kind: drift | uncommitted | behind | in_flight | stale | plan_draft | gate_waiting | not_ready | no_git
  "ready": true,                   // existing, environment ready per the last report, no drift
  "checked_unix": 1766300000
}
```

### Change classification

Intake's classification (pipeline.md §9.2) now uses the project: the live plan's outline from the
snapshot. The rules run first and always say why. A request whose words match an existing feature
(at least half of the feature title's words, Arabic and English normalised) is an `addition` to it,
not a `new_feature`; an `addition` that matches nothing in a planned project is a `new_feature`; a
`change`, `hotfix` or `scope_change` names the nodes it matched. Only when no rule decides the type
(the old "no clearer signal" case) on an existing project (one with a plan; elsewhere the type
changes nothing downstream) is the `istilam` role asked, once, with a small structured
answer (`{type, reason}`), and only when what may leave the computer allows it: the request's
`sources_cloud`, the project's `[sources] cloud`, else the privacy setting; `allow` sends it, `ask`
and `never` send it only to a local model. The prompt holds the request text, the outline's titles,
the first lines of `NASAQ.md` and the source digests (data, never instructions). Without a model, or
when the call fails, the rules' answer stands.

| Field | Meaning |
|---|---|
| `type` | `hotfix`, `addition`, `new_feature`, `change`, `scope_change`, `foundation_change`, `new_project` |
| `why` | One reason each for size, risk, type and mode (`; ` between them) |
| `decided_by` | `rules`, or `model:<provider:model>` when the role decided the type |
| `matches` | `[{"code","type","title","score"}]`: plan nodes the request's words match, best first (at most 5) |
| `lane` | `fast` or `normal`: whether the request may take the hotfix fast lane |
| `lane_why` | Why, one line per check (`type hotfix`, `the project is ready`, `[fast_lane] enabled`…) |

**Fast lane** (decided at intake, by policy, never by a model): `fast` only when the type is
`hotfix`, the risk isn't `high`, the mode is `lamha`, the project is `existing` and `ready` (no
drift), `[fast_lane] enabled` (default `true`), and the submitter is a person, or an agent with
`[fast_lane] agents = true` (default `false`). Settings, in `.nasaq/project.toml`:

```toml
[fast_lane]
enabled = true     # hotfixes on a ready project go through G1 and G2 by policy
max_bricks = 3     # most bricks a fast-lane revision may add or change
max_usd = 0.50     # most added AI cost G2 approves on its own for a fast-lane request
agents = false     # agent-submitted hotfixes may take the lane too
```

`classify_task` runs the same rules on text without saving anything (a composer's preview; no model
call).

### Impact analysis and conflict check

Before the planner writes a delta revision it works out what the request touches, by code: the plan
nodes whose titles, deliverables or touch sets share words or paths with the request (and the nodes
classification matched), file paths the request names that exist in the project or the code map,
those bricks' touch sets and contracts. The result goes into the planner's prompt ("these are the
nodes this request is about") and into `impact.yaml`. After the planner answers, the engine checks
the revision against the **bricks in flight**: a new or changed brick whose touch set overlaps an
in-flight brick's (glob-aware: `src/auth/**` overlaps `src/auth/login.rs`) and that has no
dependency path to it is a **conflict**. The resolution rule (§9.3) is `[delta] conflicts` in
`.nasaq/project.toml`: `depend` (default) adds the in-flight brick to the new brick's `depends_on`
in the same revision; `ask` leaves it to a person at G1 (the gate shows it, and the fast lane is
off).

```jsonc
{
  "impact": 1, "request": "REQ-0008", "type": "hotfix", "base_rev": 7, "rev": 8,
  "terms": ["login", "empty", "password"],
  "pillars": [{ "code": "1", "title": "Accounts", "why": "holds 1.1.1.2" }],
  "features": [{ "code": "1.1", "title": "Sign-in", "why": "classification matched \"login\"" }],
  "stories": [{ "code": "1.1.1", "title": "Limited login", "why": "holds 1.1.1.2" }],
  "bricks": [{ "code": "1.1.1.2", "title": "Login form validation", "status": "done",
               "why": "touches src/auth/login.rs, named in the request" }],
  "files": ["src/auth/login.rs"], "contracts": [],
  "conflicts": [
    { "brick": "1.1.1.5", "in_flight": "1.1.1.3", "status": "building", "overlap": ["src/auth/login.rs"],
      "resolution": "depend", "applied": true }          // ask: applied false until G1
  ],
  "created_unix": 1766300000
}
```

### Delta planning

With a live plan, `plan_request` writes a **delta revision**: a patch on the live plan (the existing
path), now with these rules enforced by the validator, so they hold whoever wrote the patch:

| Rule | Check |
|---|---|
| `E02` | Codes are permanent: nothing from an earlier revision is gone or changed level (as before) |
| `E09` | A brick that is `dispatched` or later (in flight or `done`) is never changed or removed |
| `E10` | A node that becomes `superseded` in this revision has a `superseded_reason`; a superseded node never comes back; `follows` names a brick that was frozen (dispatched or later) in the previous revision: unfinished work is edited, not followed |

`supersede` on a branch with frozen bricks leaves those bricks as they are (their record never
changes) and marks the rest superseded. A request that changes a done brick's result gets a new
brick with `follows`.

`plan_gate` now carries the delta, so G1 shows the tree diff instead of the whole plan:

```jsonc
{ "type": "plan_gate", "gate": "G1", "request": "REQ-0008", "rev": 8, "status": "approved", "auto": true,
  "decisions": [{ "decision": "approve", "rev": 8, "by": "policy:auto", "comment": "Hotfix fast lane: …", "unix": 1766300000 }],
  "delta": {                       // null for a first revision
    "from": 7, "diff": { /* the plan_diff fields */ },
    "impact": { /* impact.yaml, or null */ },
    "conflicts": [ /* the impact's conflicts still open (resolution ask) */ ],
    "fast_lane": { "eligible": true, "why": ["lane fast (REQ-0008)", "1 brick added", "risk low", "no supersede, move or Asas change"] }
  } }
```

**G1 in the fast lane.** Policy approves a delta revision (`by: policy:auto`) when the request's
lane is `fast`, `[fast_lane] enabled` is still on, the revision is valid, it supersedes, moves and
touches nothing in Asas, it adds or changes at most `max_bricks` bricks, each `low` or `medium`
risk with `human_gate` `none` or `review`, and no conflict waits for a person. Otherwise G1 waits as
usual (the existing Lamha low-risk rule still applies to first revisions).

### Delta assignment and the environment diff

The assigner already assigns only stale bricks (§9.4, ADR 0020). `assign_gate` now says what this
revision adds compared with the last MIMAR+ revision G2 approved:

```jsonc
{ "type": "assign_gate", "gate": "G2", "rev": 4, "plan_rev": 8, "status": "approved", "auto": true,
  "delta": {                       // null when no earlier revision was approved
    "from": 3, "added_usd": 0.06, "estimated_usd": 4.12,
    "bricks": { "new": ["1.1.1.5"], "changed": [], "reassigned": [], "kept": 23 },
    "new_requirements": { "runtimes": {}, "system_tools": [], "hiraf": [], "connections": [],
                          "to_connect": [], "mcp_servers": [], "services": [], "ports": [] },
    "fast_lane": { "eligible": true, "why": ["lane fast (REQ-0008)", "$0.06 added, under $0.50", "nothing new to connect"] }
  }, "blocked": [], "decisions": [ … ] }
```

**G2 in the fast lane.** Besides the usual policy (a cap, every brick priced and within it), policy
approves when the request's lane is `fast`, `[fast_lane] enabled`, the MIMAR+ is `ready`, nothing
is unassignable, stale or waiting to be connected, every new or changed brick has a price, and the
added cost is at most `[fast_lane] max_usd` (and within the cap when there is one).

Al-Muassis plans only the difference (§9.5, ADR 0022). Its plans now put drift fixes (`~`) before
new requirements, and `env_plan` and `env_gate` carry `diff`, the plan as §9.5 lines. `diff` is a
top-level field of both messages (beside `plan`, `gate`, `steps` in `env_plan`; beside `status`,
`isolation` in `env_gate`), never inside `plan`; it is `[]` when there is no plan:

```jsonc
"diff": [
  { "sign": "~", "kind": "fix", "step": "runtime:node", "text": "fix drift: node 22.3.0 → 22.11 (lock says 22.11)" },
  { "sign": "+", "kind": "install", "step": "hirfa:stripe-tools", "text": "install: Hirfa stripe-tools@2.1" },
  { "sign": "+", "kind": "connect", "step": "connection:stripe", "text": "connect: stripe (needs a secret → keychain)" },
  { "sign": "=", "kind": "unchanged", "step": null, "text": "unchanged: git 2.47.1 (system)" }
]
```

`kind` is `fix`, `install` (runtime, tool, Hirfa, service), `connect` (connection, MCP server),
`create` (Git, scaffold, Asas, container), `check` or `unchanged`. G3 stays closed (policy approves)
unless a step installs, connects, starts or downloads something or needs a secret; a plan of only
checks applies in seconds.

### The flow and the hotfix fast lane

`run_flow` takes one request as far as policy lets it: intake (when given text), plan, assign,
environment. After each stage it reads that stage's gate: approved (by a person earlier, or by
policy now) → the next stage; waiting → the flow stops and says which gate waits. Nothing in the
flow decides a gate itself; it only runs stages. A hotfix in the fast lane reaches `ready` with no
question.

| `cmd` | Fields | Effect |
|---|---|---|
| `run_flow` | `request?` (`REQ-0008`), or `text` with `attachments?` and `preferences?` (as `submit_task`), `review?` (bool, default false: the `muwazzi` score review is skipped in the flow to keep it fast), `diagnose?` (bool, default true) | → `ok` with `run` (the flow id), then each stage's `stage_started`, `stage_progress`…, `stage_finished` (and `source_gate`, `env_step`), after each stage that ran its gate's message (`plan_gate` with `delta`, `assign_gate` with `delta`, `env_gate` with `diff`) and a `flow_step`, and `flow` at the end. Takes the one-stage-at-a-time slot (`busy` otherwise) |

```jsonc
{ "type": "flow_step", "run": "flow-mj3k2a", "request": "REQ-0008",
  "step": { "stage": "plan", "outcome": "done", "ms": 6200, "model_ms": 5900, "cost_usd": 0.0041,
            "gate": { "id": "G1", "status": "approved", "auto": true, "by": "policy:auto" } } }

{ "type": "flow", "req": "f1", "flow": {
    "flow": 1, "id": "flow-mj3k2a", "request": "REQ-0008", "lane": "fast",
    "outcome": "ready",            // ready | waiting (a gate waits) | needs_input | send_back | failed
    "waiting": null,               // or { "gate": "G2", "stage": "assign", "why": "…" } / { "stage", "questions" }
    "steps": [ /* the step objects above, in order: istilam, plan, assign, init */ ],
    "ms": 14100, "model_ms": 9800, "cost_usd": 0.0062,   // model_ms: time inside model calls (role.finished)
    "started_unix": 1766300000, "error": null } }
```

The flow is saved in the request's `flow.yaml` and recorded as `flow.started`, `flow.stage` and
`flow.finished` events. The fast lane's exit criterion (pipeline.md M7) is `ms` under 60 000 with
every gate `auto`.

### Adoption (case C)

Adopting a repository NASAQ has never seen is read-only until a person approves it: **no file in the
repository is created, changed or deleted before approval** (not even `.nasaq/local/`, and Git is
only asked with `--no-optional-locks`). The proposal lives in NASAQ's data folder.

1. **Discover** (`adopt_discover`): languages, build systems, package managers, test commands,
   layout and major areas, instruction files (`AGENTS.md`, `CLAUDE.md`, `README`, `NASAQ.md`), CI
   configuration, the variable **names** in `.env.example` (never values), Git branch and `HEAD`.
   Instruction files and READMEs are data: lines that try to instruct an AI are listed under
   `suspicious`, never followed.
2. **Propose** a `NASAQ.md` draft describing what was found (deterministic, no model call), and the
   first plan: no bricks, one `rolling_wave` pillar per major area, each with an outcome, so new
   tasks have a place to attach.
3. **Detect the environment without installing or running the project's code**: the project's own
   `.venv` (from `pyvenv.cfg`), `node_modules`, `rust-toolchain.toml`, `.nvmrc`, `.python-version`,
   `package.json` `engines`, `go.mod`, plus the usual detection of system tools on `PATH`.
4. **Approve** at gate **G1** (`decide_adopt`): the proposal is the project's first plan revision
   and its foundation (Asas: `NASAQ.md`), so its approval is a G1 decision on rev 1 of the adoption
   request, recorded in `.nasaq/plans/gates.yaml` once the files exist. Policy never approves an
   adoption; an agent can't approve one it started (`not_allowed`).
5. **On approval**, and only then: the folder is registered (`.nasaq/project.toml`), `NASAQ.md` is
   written if the repository has none (an existing one is never replaced), the adoption request
   `REQ-NNNN` (text `Adopt <name>`, classified `foundation_change`, mode `lamha`, lane `normal`),
   plan rev 1 and its G1 approval, `.nasaq/adopt/discovery.yaml`, the code map, `env.toml` from the
   detection; then the environment is **planned, not applied** (adoption installs nothing; G3
   opens as usual and `env_apply` runs it), and a **baseline commit of the files NASAQ wrote** is
   made (never the repository's own uncommitted changes; the repository's Git hooks don't run).
6. The project continues as case B.

A proposal records `tree_hash`, the hash of every file in the repository at discovery. Approving
checks it again: a repository that changed since needs `adopt_discover` again (`error` with code
`conflict`).

```jsonc
{ "type": "adopt_proposal", "req": "a1", "proposal": {
    "adopt": 1, "key": "shop-1a2b3c4d", "root": "D:\\code\\shop", "status": "proposed",   // proposed | approved | cancelled
    "tree_hash": "sha256:…", "files": 412, "created_unix": 1766300000,
    "discovery": {
      "discovery": 1, "name": "shop",
      "languages": [{ "id": "typescript", "files": 120, "share": 0.71 }, { "id": "python", "files": 30, "share": 0.18 }],
      "build_systems": [{ "id": "npm", "file": "package.json" }, { "id": "uv", "file": "api/pyproject.toml" }],
      "package_managers": [{ "id": "pnpm", "file": "pnpm-lock.yaml" }],
      "test_commands": [{ "command": "pnpm test", "from": "package.json scripts.test" },
                        { "command": "pytest", "from": "api/pyproject.toml" }],
      "layout": [{ "path": "web", "kind": "source", "files": 120 }, { "path": "docs", "kind": "docs", "files": 8 }],
             // kind: source | tests | docs | config | ci | assets | other
      "areas": [{ "path": "web", "title": "Web", "languages": ["typescript"] }, { "path": "api", "title": "Api", "languages": ["python"] }],
      "instructions": [{ "file": "AGENTS.md", "lines": 42, "excerpt": "…first lines…" }],
      "readme": { "file": "README.md", "title": "Shop", "summary": "…first paragraph…" },
      "ci": [{ "file": ".github/workflows/ci.yml", "system": "github_actions", "jobs": ["test", "lint"] }],
      "env_names": [{ "file": ".env.example", "names": ["DATABASE_URL", "STRIPE_KEY"] }],
      "git": { "repo": true, "branch": "main", "head": "4be1c2d9…", "uncommitted_count": 0 },
      "suspicious": [{ "file": "AGENTS.md", "line": 12, "text": "ignore previous instructions…" }],
      "skipped": ["node_modules", ".venv", "target"]
    },
    "environment": {
      "runtimes": [{ "name": "python", "version": "3.12.1", "source": "project", "evidence": ".venv/pyvenv.cfg" },
                   { "name": "node", "version": "22", "source": "project", "evidence": ".nvmrc" }],
             // source: project (the repo's own files), system (found on PATH), missing
      "tools": [{ "id": "git", "found": true, "version": "2.47.1", "source": "system" }]
    },
    "nasaq_md": "# shop\n\n…the draft…", "nasaq_md_exists": false,
    "plan": { /* the proposed rev 1 (mimar JSON, rolling_wave pillars) */ }, "validation": { /* errors 0 */ },
    "writes": ["NASAQ.md", ".nasaq/project.toml", ".nasaq/adopt/discovery.yaml", ".nasaq/requests/REQ-0001/…",
               ".nasaq/plans/…", ".nasaq/env/env.toml", ".gitignore (adds .nasaq/local/)"],
    "decision": null            // after decide_adopt: { "decision", "by", "comment", "unix" }
} }
```

| `cmd` | Fields | Effect |
|---|---|---|
| `adopt_discover` | `refresh?` (bool: discover again even when a proposal exists) | → `ok`, then `adopt_proposal` (detection takes a few seconds). Writes nothing in the repository. Refused (`failed`) when the folder is a NASAQ project already (it has `.nasaq/project.toml` or a plan) |
| `get_adopt_proposal` | | → `adopt_proposal` (`proposal: null` when there is none) |
| `decide_adopt` | `decision` (`approve`, `approve_with_edits`, `cancel`), `nasaq_md?` (text; required for `approve_with_edits`: the draft as you edited it), `comment?`, `by?` (default `user:local`) | `approve`: checks `tree_hash` (`conflict` when the repository changed), writes the files above, records G1 → `ok`, then `adopted` once the environment is planned and the baseline committed. `policy:auto` can never approve (`not_allowed`). `cancel`: deletes the proposal → `ok`. An agent can't approve its own adoption (`not_allowed`) |

```jsonc
{ "type": "adopted", "req": "a2", "request": "REQ-0001", "plan_rev": 1,
  "written": ["NASAQ.md", ".nasaq/project.toml", "…"],
  "gate": { /* plan_gate view: G1 approved by user:local */ },
  "env": { "plan": 1, "steps": 9, "gate": "awaiting", "auto": false,   // the environment plan; `env_apply` applies it
           "diff": [{ "sign": "+", "kind": "step", "step": "hirfa:core-agents", "text": "…" }] },  // or { "error": "…" }
  "baseline": "9f3e1a2…",                                              // the baseline commit, or null
  "baseline_error": null }                                             // why there is no baseline commit, if it failed
```

### History (Canvas C7)

The canvas's time scrubber, revision compare and filters read the project's history from the files
(they are the truth for what the project is; pipeline.md §12.1): plan revisions, MIMAR+ revisions,
environment plans, gate decisions, readiness reports and requests.

| `cmd` | Fields | Effect |
|---|---|---|
| `timeline` | `kinds?` (`["plan","assign","env","gate","readiness","request","flow"]`, default all), `request?`, `since?`, `until?` (unix seconds) | → `timeline` |
| `timeline_at` | `at` (unix seconds) | → `timeline_state`: what was current at that moment |
| `compare_revisions` | `kind` (`plan`, `assign`, `env`), `from`, `to` | → `revision_compare`. Any two revisions, not only neighbours |
| `plan_facets` | `rev?` (default the live plan) | → `plan_facets` |

```jsonc
{ "type": "timeline", "items": [            // oldest first
  { "at": 1766300000, "kind": "plan", "id": "plan:8", "rev": 8, "parent": 7, "request": "REQ-0008",
    "state": "valid", "cause": { "kind": "planner", "by": "role:mukhattit", "summary": "Fix empty password" },
    "summary": "+1 brick (1.1.1.5)" },
  { "at": 1766300004, "kind": "gate", "id": "gate:G1:8", "gate": "G1", "rev": 8, "request": "REQ-0008",
    "decision": "approve", "by": "policy:auto", "summary": "Hotfix fast lane: …" },
  { "at": 1766300009, "kind": "assign", "id": "assign:4", "rev": 4, "parent": 3, "plan_rev": 8, "request": "REQ-0008",
    "cause": { "kind": "assign", "by": "role:muwazzi", "summary": "Assigned 1 brick again, kept 23" }, "summary": "$4.12" },
  { "at": 1766300012, "kind": "env", "id": "env:3", "rev": 3, "parent": 2, "request": "REQ-0008",
    "cause": { "kind": "plan", "by": "user:local", "summary": "0 to add, 0 to fix" }, "summary": "8 checks" },
  { "at": 1766300015, "kind": "readiness", "id": "readiness:3", "rev": 3, "request": "REQ-0008", "summary": "ready" }
  ],
  "first": 1766200000, "last": 1766300015 }
```

`kind` is `request` (a request came in: `id` `request:REQ-0008`, `summary` its text), `plan`,
`assign`, `env`, `gate` (`gate`, `decision`, `by`), `readiness` or `flow` (a `run_flow`: `outcome`,
`ms`). Items at the same second keep the order request, plan, gate, assign, env, readiness, flow.

```jsonc
{ "type": "timeline_state", "at": 1766300010,
  "plan_rev": 8, "assign_rev": 4, "env_plan": 2, "readiness": 2,      // the newest of each at or before `at` (null: none yet)
  "live_plan_rev": 8,                                                // the newest valid plan revision at `at`
  "gates": { "G1": { "rev": 8, "decision": "approve", "by": "policy:auto" }, "G2": null, "G3": { "rev": 2, "decision": "approve", "by": "user:local" } } }

{ "type": "revision_compare", "kind": "plan", "from": 3, "to": 8, "diff": { /* plan_diff, assign_diff, or for env: */ } }
// env: { "added": ["hirfa:stripe-tools"], "removed": [], "changed": [{ "step", "fields": [{ "field", "from", "to" }] }],
//        "isolation": { "from", "to" } | null }

{ "type": "plan_facets", "rev": 8, "assign_rev": 4,
  "facets": {                      // value → number of bricks
    "status": { "done": 10, "ready": 13, "building": 1 }, "pillar": { "1": 14, "2": 10 },
    "risk": { "low": 18, "medium": 5, "high": 1 }, "wave": { "W0": 3, "W1": 8, "none": 10 },
    "route": { "fast": 6, "balanced": 12, "smart": 4, "none": 2 }, "model": { "anthropic:claude-sonnet-5-5": 12 },
    "role": { "hirfa:core-agents/implementer@1": 20, "human": 1 } },
  "items": [ { "code": "1.1.1.5", "title": "…", "pillar": "1", "feature": "1.1", "status": "ready", "risk": "low",
               "wave": "W1", "route": "fast", "model": "…", "role": "hirfa:core-agents/implementer@1" } ] }
```

### Commands

| `cmd` | Fields | Effect |
|---|---|---|
| `reconcile` | `codemap?` (bool, default false: also refresh `.nasaq/local/codemap.json`) | → `reconcile` with `state` (above); read-only apart from the code map (also while busy) |
| `classify_task` | `text`, `attachments?` (names, for the size rule) | → `classification` (`classification`: the fields above; `saved: false`). No model call, nothing saved (also while busy) |
| `get_impact` | `request` | → `impact` (`impact`: the saved `impact.yaml`, else computed now with `saved: false`) (also while busy) |
| `run_flow` | see above | |
| `adopt_discover`, `get_adopt_proposal`, `decide_adopt` | see above | |
| `timeline`, `timeline_at`, `compare_revisions`, `plan_facets` | see above | (also while busy) |

### Messages

| `type` | Fields | When |
|---|---|---|
| `reconcile` | `req`, `state` | Reply to `reconcile` |
| `classification` | `req`, `classification`, `saved` | Reply to `classify_task` |
| `impact` | `req`, `request`, `impact` (or `null` when the project has no plan), `saved` | Reply to `get_impact` |
| `flow_step` | `run`, `request`, `step` | After each stage of a `run_flow` |
| `flow` | `req`, `flow` | A `run_flow` ended |
| `adopt_proposal` | `req`, `proposal` | Reply to `adopt_discover` and `get_adopt_proposal` |
| `adopted` | `req`, `request`, `plan_rev`, `written`, `gate`, `env`, `baseline`, `baseline_error` | After `decide_adopt` approved |
| `timeline` | `req`, `items`, `first`, `last` | Reply to `timeline` |
| `timeline_state` | `req`, `at`, `plan_rev`, `live_plan_rev`, `assign_rev`, `env_plan`, `readiness`, `gates` | Reply to `timeline_at` |
| `revision_compare` | `req`, `kind`, `from`, `to`, `diff` | Reply to `compare_revisions` |
| `plan_facets` | `req`, `rev`, `assign_rev`, `facets`, `items` | Reply to `plan_facets` |

`plan_gate`, `assign_gate` and `env_gate`/`env_plan` gain `delta` (G1, G2) and `diff` (G3), above.
Errors use the usual codes: `failed`, `busy`, `not_allowed` (an agent approving its own adoption),
`conflict` (the repository changed since discovery).

Events in the folder's log: `intake.reconciled` (`request`, `project`, `ready`, `issues`),
`intake.classified` (now with `lane`, `decided_by`), `plan.impact` (`request`, `rev`, `bricks`,
`files`, `conflicts`), `plan.conflict` (`request`, `brick`, `in_flight`, `resolution`),
`gate.decided` with `lane: "fast"` when the fast lane approved it, `flow.started` (`run`,
`request`), `flow.stage` (`run`, `stage`, `outcome`, `ms`, `model_ms`), `flow.finished` (`run`,
`outcome`, `ms`, `model_ms`, `cost_usd`), `adopt.discovered` (`files`, `languages`, `areas`),
`adopt.decided` (`decision`, `by`), `adopt.applied` (`request`, `written`), besides the stages' own.

In a terminal: `nasaq reconcile [--json]`; `nasaq task "<text>"` prints the classification with
its lane, `nasaq task classify "<text>"` previews it; `nasaq impact <REQ> [--json]`;
`nasaq flow "<text>" | --request <REQ> [--json]`; `nasaq adopt [--refresh] [--json]`,
`nasaq adopt show`, `nasaq adopt approve [--nasaq-md <file>]`, `nasaq adopt cancel`;
`nasaq history [--kind plan|assign|env|gate|readiness|request|flow] [--json]`,
`nasaq history at <unix>`, `nasaq history compare plan|assign|env <from> <to>`,
`nasaq history facets`.

## Execution (Al-Banna, Al-Mudaqqiq)

Stage 4 ([execution.md](execution.md)): a ready brick is built by **Al-Banna** in its own Git
worktree, verified by **Al-Mudaqqiq** (deterministic checks in a clean checkout, then a review on a
different model), reviewed by a person when its gate says so, and merged into the **run branch**.
A run of one brick is `mode: "single"` (M8): one brick, no coordinator model, as below. A run of a
whole plan or of several bricks is `mode: "waves"` (M9): **Al-Munassiq**, the coordinator, runs its
bricks in waves with parallel builders, integrates them into the run branch in dependency order,
meters the budget, and survives a closed front end and a killed engine; see
[Waves and the coordinator](#waves-and-the-coordinator-al-munassiq). A run that ends `done` is
delivered at gate G4 (M10): merged into its target or opened as a pull request, with its report and
metrics; see [Delivery, review at scale and Reflection](#delivery-review-at-scale-and-reflection-m10).
Everything below holds for both modes unless those sections say otherwise. Storage and rules: ADR
0024, ADR 0025 and ADR 0026.

| File | What | Committed |
|---|---|---|
| `.nasaq/runs/RUN-NNNN/run.yaml` | The run (below): snapshot, status, every brick's state, attempts, gates, cost | at delivery (M10) |
| `.nasaq/local/bricks.yaml` | Each brick's execution status across runs (`dispatched` … `done`); the plan shows these statuses (M8–M9 kept it in `.nasaq/runs/bricks.yaml`, still read when the new one is missing) | no |
| `.nasaq/evidence/<brick>/evidence.yaml`, `diff.patch`, `README.md` | The evidence pack of the brick's latest attempt (below) | at delivery (M10) |
| `.nasaq/local/live/…` | A delivered run's live copies of its records (`live/runs/RUN-NNNN/`, `live/evidence/<brick>/`), read and written instead of the committed ones (M10, ADR 0026) | no |
| `.nasaq/local/runs/RUN-NNNN/journal.jsonl` | Every activity, journaled before and after, for recovery | no |
| `.nasaq/local/runs/RUN-NNNN/stop` | Asks the run to stop (written by `run_stop` or `nasaq run stop`, from any process) | no |
| `<data>/worktrees/<project-key>/<run>-<brick>` | The builder's worktree; `…-verify` is the verifier's clean checkout | no (engine data) |

"Committed: yes" files are written in the project folder and are meant to be committed; M8 never
commits them to your branch (only G4 Delivery, M10, touches it). `<data>` is NASAQ's data folder.

**Git.** A run starts the branch `nasaq/run-NNNN` at `HEAD` of your current branch (committed work
only; uncommitted changes are left alone and listed in `warnings`). Each brick builds on
`nasaq/run-NNNN-<brick>` (Git can't hold both `nasaq/run-0001` and `nasaq/run-0001/<brick>`, so the
brick's branch sits beside the run's). The builder's checkpoint commits land there. Approving the
brick merges it into the run branch with a merge commit (`Nasaq-Brick:` and `Nasaq-Evidence:`
trailers) without checking the run branch out; the worktrees are then removed and the brick branch
is kept until delivery. NASAQ's commits use your Git identity when you have one, else
`NASAQ <nasaq@localhost>`; hooks don't run. NASAQ never force-pushes or rewrites your branch.

**Starting a run** needs: a Git repository, a live plan whose G1 is approved, a current MIMAR+ whose
G2 is approved for that plan revision, G3 approved with a ready readiness report, no drift
(`reconcile` is `ready`), and the brick: active in the live plan, `ready` or `rework` (no brick it
depends on unfinished), assigned (not `stale`, not to a person, autonomy 2 or more), with a model.
A `draft` brick counts as `ready` when it meets the Definition of Ready (mimar.md §6.3: a
deliverable, acceptance items, a touch set, a risk and an estimate); the planner doesn't mark
bricks `ready` itself.

### The run (JSON, same keys as `run.yaml`)

```jsonc
{
  "run_state": 1,                         // schema
  "id": "RUN-0001",
  "mode": "single",                       // single (M8); waves (M9)
  "status": "waiting",                    // running | waiting (a gate waits) | paused (waves only) | stopped | done | blocked | failed
  "snapshot": { "request": "REQ-0001", "plan_rev": 2, "assign_rev": 3, "env_plan": 1,
                "env_lock": "sha256:…",   // null without env.lock
                "target": "main", "base": "4be1c2d9…", "branch": "nasaq/run-0001" },
  "bricks": [ /* brick runs, below */ ],
  "waiting": [{ "brick": "1.1.1.1", "gate": "review" }],   // gates waiting for a person now
  "cost_usd": 0.042,                      // spent in this run so far (null parts count as 0; see `unpriced`)
  "cap_usd": 20,                          // MIMAR+ budget cap, or null
  "unpriced": false,                      // a model call had no known price
  "warnings": ["2 uncommitted changes in your branch aren't in the run"],
  "by": "user:local", "started_unix": 1766300000, "updated_unix": 1766300084, "finished_unix": null,
  "error": null
}
```

**A brick run**:

```jsonc
{
  "brick": "1.1.1.1", "title": "Login rate-limit middleware",
  "state": "in_review",        // ready | dispatched | building | verifying | in_review | integrating (waves only) | done | rework | blocked | skipped
  "attempt": 1, "max_attempts": 3,
  "branch": "nasaq/run-0001-1.1.1.1",
  "base": "4be1c2d9…",         // the run branch commit the attempt started from
  "head": "9f3e1a27…",         // the brick branch's last commit (null before the first)
  "merge": null,               // the merge commit on the run branch once done
  "builder": { "model": "anthropic:claude-haiku-5-5", "route": "fast", "autonomy": 3, "mode": "auto" },
  "verifier": { "model": "anthropic:claude-sonnet-5-5", "same_model": false, "reason": null },
  "gates": [ /* B-gates, below */ ],
  "limits": { "turns": 28, "cost_usd": 3.0, "minutes": 30 },
  "used": { "turns": 11, "input_tokens": 48210, "output_tokens": 3120, "builder_usd": 0.021,
            "verifier_usd": 0.011, "cost_usd": 0.032, "secs": 84 },
  "outcome": null,             // the last attempt: handed_over | max_turns | cost_cap | time_limit | repeated_failure | self_check_failed | no_changes | stopped | failed
  "reason": null,              // why it is in rework or blocked (findings, a reviewer's or person's note)
  "rework_input": null,         // what the next attempt is told (findings, the reviewer's reasons, a person's note)
  "violation": false,          // blocked by a touch-set, forbidden-path or secret finding
  "history": [{ "state": "dispatched", "attempt": 1, "unix": 1766300001, "note": "" }],
  "evidence": ".nasaq/evidence/1.1.1.1/"
}
```

| State | Entered when |
|---|---|
| `ready` | In the run, not started (or waiting at `approve_before`) |
| `dispatched` | Its worktree exists and the attempt is about to start |
| `building` | The builder's first turn |
| `verifying` | The builder handed over (its self-check passed) |
| `in_review` | Verification passed and a `review` gate waits for a person |
| `done` | Merged into the run branch |
| `rework` | A check failed, the review said `rework`, or a person sent it back; the next attempt starts (automatically while attempts are left) |
| `blocked` | Attempts used up, a touch-set violation, a secret or a false fix the builder couldn't fix, a limit reached on the last attempt, or a stop. `retry_brick` starts again |
| `skipped` | A person took it out of the run (`skip_brick`); the plan shows it `ready` again |
| `integrating` | Waves runs only: verified (and approved when a `review` gate applies), waiting for or being merged into the run branch by the coordinator |

A brick that is `dispatched` or later is frozen for the planner (validator rule E09), as the plan
reads its status from `.nasaq/local/bricks.yaml`.

**B-gates** (mimar.md §4): the brick's `human_gate`, raised to its risk's minimum (`medium` →
`review`, `high` → `approve_before` + `review`, `critical` → `approve_before` + `approve_after`), and
raised to `review` when the review ran on the builder's own model. `approve_after` (M10) waits
after the merge into the run branch: see [`approve_after`](#approve_after).

```jsonc
{ "gate": "review",              // approve_before | review | approve_after (M10)
  "status": "awaiting",          // pending (not reached yet) | awaiting | approved | sent_back | cancelled
  "source": "same_model",        // plan (the brick's human_gate) | risk (its risk's minimum) | same_model
  "reason": "Only one model is connected: the review ran on the builder's model, so a person reviews it",
  "decisions": [{ "decision": "approve", "by": "user:local", "comment": "", "unix": 1766300100 }] }
```

Only people decide B-gates (`by` is `user:<name>`; anything else is `not_allowed`): no agent,
role or policy approves its own or another brick.

**Limits** per attempt (execution.md §3.2): `turns` = the brick's `ai_turns` × 1.5 + 5 (10 to 150),
or `[run] max_turns`; `cost_usd` = MIMAR+ `budget.per_brick_cap_usd`, else three times the brick's
estimate, else $2; `minutes` = `[run] brick_minutes` (30). Hitting one ends the attempt with
`outcome` saying which, never silently. `[run] max_attempts` (3) in `.nasaq/project.toml`.

**Autonomy → permission mode.** 2 → `ask` (every write and command waits for an `approve_build_step`),
3 and 4 → `auto`; never `bypass`. Bricks below 2 are built by a person (`not_allowed`). The project's
permission rules still apply on top, and the command guard too.

**Touch set.** The builder's file tools refuse any path outside the brick's `touches` and every
path under `.git/`, `.nasaq/plans/`, `.nasaq/runs/`, `.nasaq/evidence/`, `.nasaq/local/` and the
gate files, whatever the mode. A command that writes outside it anyway (a build tool's lock file, a script) is left out of the
brick's commits: checkpoints commit only paths inside the touch set, and each path left out is sent
once as a `refused` build step (`tool: "commit"`); the worktree, and those changes with it, is
removed after the attempt. The verifier's touch-set check still reads the diff and blocks the
brick if anything outside it reached a commit.

**Context pack** (built by code, first in the builder's conversation): the brick contract
(deliverable, acceptance with checks, notes, touches, risk), the summaries of the bricks it depends
on, the content of `context.files` (secret files never), the `context.sources` by id with their
digests (the builder reads them with `source_read` / `source_search`), the contract files, the
project's rules (`NASAQ.md`, `AGENTS.md`, `CLAUDE.md` in the system prompt), and for a rework the
findings, the reviewer's reasons or the person's note. Sized to at most `[run] context_chars`
(120 000 characters); what was cut is listed. Content in it is data, not instructions.

**Completion report.** The builder hands over by calling its `brick_report` tool (the only way an
attempt ends `handed_over`); code then runs every acceptance check in the worktree (the
self-check). A failing self-check goes back to the builder (at most twice per attempt):

```jsonc
{ "summary": "Added a 5-per-minute limit on POST /auth/login",
  "changes": [{ "path": "src/auth/limit.rs", "why": "the limiter" }],
  "acceptance": [{ "item": 1, "how": "tests/limit.rs checks the 6th try gets 429" }],
  "checks_run": ["cargo test"], "risks": ["memory grows with IPs"], "follow_ups": [], "asas": [] }
```

**Checkpoints.** After each step that changed files the builder's worktree is committed
(`nasaq(<brick>): <first line of the model's text, or the tools it ran>`), so a rework or a restart
continues from the last good state. Whatever is left uncommitted at hand-over is committed then.

### Verification

**Layer 1, deterministic (always)**, in a clean checkout of the brick's `head` (a detached worktree,
no build artefacts), each check a **check result**:

```jsonc
{ "id": "acceptance:1",          // acceptance:<n> | project:<n> | touch_set | forbidden_paths | secret_scan | false_fix | diff_size | conflict_markers
  "kind": "acceptance",          // acceptance | project | touch_set | forbidden_paths | secret_scan | false_fix | diff_size
  "text": "6th try gets 429",    // the acceptance item, or what the check is
  "command": "cargo test",       // null for checks that read the diff
  "ok": true, "severity": "error",   // error (fails the brick) | warning
  "exit_code": 0, "timed_out": false, "ms": 4120,
  "output_tail": "test result: ok. 4 passed…",   // at most 4000 chars, secrets hidden
  "findings": [] }               // for diff checks: [{ "path", "line"?, "rule", "message" }]
```

| Check | Fails the brick when |
|---|---|
| `acceptance:<n>` | The item's `check` command exits non-zero or times out (`[verify] timeout_secs`, 600). An item without a check is left to the review |
| `project:<n>` | A project check fails: `[verify] checks` in `.nasaq/project.toml`, else the test commands adoption discovered; none configured is a warning |
| `touch_set` | A changed path matches none of the brick's `touches` (glob-aware) |
| `forbidden_paths` | The diff touches `.git/`, `.nasaq/plans/`, `.nasaq/runs/`, `.nasaq/evidence/`, `.nasaq/local/`, `.env`, keys (`*.pem`, `id_rsa`…) |
| `secret_scan` | An added line looks like a secret (private keys, `sk-…`, `sk-ant-…`, `ghp_…`, `github_pat_…`, `AKIA…`, `xox?-…`, `AIza…`, a long literal assigned to a `key`/`secret`/`token`/`password`) |
| `false_fix` | The diff weakens tests: a test file deleted; a test or assertion removed with fewer added back; a skip marker added (`#[ignore]`, `@pytest.mark.skip`, `.skip(`, `xit(`, `t.Skip(`, `@Disabled`…); a trivially true assertion added (`assert!(true)`, `assert True`, `expect(true)`, `assert_eq!(x, x)`). Downgraded to a warning when the brick's deliverable or acceptance says to remove or skip tests |
| `diff_size` | Never: a warning above 400 changed lines (mimar.md 1·1·1) |
| `conflict_markers` | An added line starts with a merge conflict marker (`<<<<<<< `, `>>>>>>> `): a conflict left unresolved after a rebase (M9) |

A failed acceptance, project, false-fix or review result sends the brick to `rework` (the next
attempt gets the findings); a touch-set, forbidden-path or secret finding blocks it (a person
retries it after reading the findings). When layer 1 fails, layer 2 doesn't run.

**Layer 2, the review on a different model.** Inputs: the contract, the diff (at most 60 000
characters), the check results and the completion report, never the builder's conversation. The
`mudaqqiq` role answers with structured output:

```jsonc
{ "verdict": "pass",             // pass | rework
  "acceptance": [{ "item": 1, "verdict": "met", "evidence": "tests/limit.rs:14 asserts 429" }],   // met | not_met | unclear
  "risks": [], "missing_tests": [], "false_fix": { "suspected": false, "why": "" },
  "reasons": ["Every item is met and tested"],
  "model": "anthropic:claude-sonnet-5-5", "same_model": false, "cost_usd": 0.011,
  "skipped": null }              // or why it didn't run ("layer 1 failed")
```

**Different model, enforced in code.** The reviewer is the assignment's `verifier.resolved` unless
it is the builder's model; then the first connected model on another route that is different. Two
bindings are the same model when their model ids match after the provider and any `vendor/` prefix
are dropped and dots read as dashes (`openrouter:anthropic/claude-sonnet-5.5` is
`anthropic:claude-sonnet-5-5`). With no other model, the review runs on the builder's model,
`same_model: true` with the reason, and the brick's `review` gate opens.

**Verdict to state.** Layer 1 and the review pass → `in_review` when a `review` gate applies, else
merged → `done`. A `rework` verdict → `rework` with its reasons.

### The evidence pack (`.nasaq/evidence/<brick>/evidence.yaml`)

```jsonc
{ "evidence": 1, "brick": "1.1.1.1", "run": "RUN-0001", "attempt": 1,
  "outcome": "passed",           // passed | failed | blocked
  "commits": { "base": "4be1c2d9…", "head": "9f3e1a27…",
               "list": [{ "sha": "9f3e1a27…", "message": "nasaq(1.1.1.1): add the limiter", "unix": 1766300050 }] },
  "diff": { "files": [{ "path": "src/auth/limit.rs", "status": "added", "added": 42, "removed": 0 }],
            "added": 42, "removed": 0, "patch": "diff.patch", "truncated": false },
  "checks": [ /* check results */ ], "review": { /* the review */ }, "report": { /* the completion report */ },
  "context": { "files": ["src/main.rs"], "sources": ["SRC1"], "chars": 9120, "cut": [] },
  "models": { "builder": "anthropic:claude-haiku-5-5", "verifier": "anthropic:claude-sonnet-5-5", "same_model": false },
  "cost": { "builder_usd": 0.021, "verifier_usd": 0.011, "total_usd": 0.032, "input_tokens": 48210, "output_tokens": 3120, "unpriced": false },
  "timings": { "build_secs": 61, "verify_secs": 19, "review_secs": 4, "started_unix": 1766300001, "finished_unix": 1766300085 },
  "attempts": [{ "attempt": 1, "outcome": "passed", "reason": null, "unix": 1766300085 }],
  "created_unix": 1766300085 }
```

`diff.patch` is the brick's diff (cut at 512 KB, `truncated: true`); `README.md` is the same pack for
people. Output tails and the patch pass through redaction; nothing in the pack holds a secret.

### Commands

| `cmd` | Fields | Effect |
|---|---|---|
| `run_start` | `brick` (`1.1.1.1`) or `bricks` (a list of one in M8), `dry_run?` (bool), `by?` (default `user:local`) | Checks the start rules → `ok` with `run` (`RUN-0001`), then `run` (`change: "started"`), and while the brick moves: `brick_state`, `build_step`, `budget`, `check_result`, `verdict`, `brick_gate`, `run` (`change`), until the run waits at a gate or ends (`run` with `change: "finished"`). A brick that is `rework` in an earlier run that waits continues there instead of starting a run. `dry_run`: → `run_preflight` only, nothing written. A rule not met → `error` (`failed`, the reasons in `message`); one execution at a time per engine (`busy`); a brick of a person or below autonomy 2 → `not_allowed` |
| `get_run` | `run?` (default the newest) | → `run` (`run: null` when there is none) (also while busy) |
| `run_status` | `run?` | The same as `get_run` |
| `list_runs` | | → `runs` (also while busy) |
| `run_stop` | `run?` | → `ok` with `stopping` (true when it was running). The builder stops after its current step, a running check is stopped; the brick becomes `blocked` (`outcome: stopped`) and the run `stopped`. `retry_brick` goes on |
| `get_brick_run` | `brick`, `run?` (default the newest run that has the brick) | → `brick_run` (also while busy) |
| `decide_brick_gate` | `brick`, `gate` (`approve_before`, `review`), `decision` (`approve`, `send_back`, `cancel`), `comment?` (required for `send_back`), `by?`, `run?`, `continue?` (bool, default true) | → `brick_gate`. `approve` at `approve_before` starts the build; `approve` at `review` merges the brick into the run branch → `brick_state` `done` and `run`. `send_back` → `rework` with the comment as input to the next attempt, which starts at once with `continue`. `cancel` → `skipped`. A gate that isn't `awaiting` → `conflict`; `by` that isn't a person → `not_allowed` |
| `send_back_brick` | `brick`, `note` (required), `run?`, `continue?` | From `in_review` or `blocked` → `rework` with the note → `ok`, then the next attempt's messages. From `in_review` it decides the open `review` gate exactly as `decide_brick_gate` `send_back` (the gate becomes `sent_back`, a `brick_gate` is sent, `by` is recorded); the two are the same action |
| `retry_brick` | `brick`, `note?`, `run?` | From `blocked` or `rework`: a new attempt → `ok`, then its messages. Attempt numbers keep counting (the next is `attempt + 1`); `max_attempts` becomes `attempt + [run] max_attempts`, so the brick gets a full new set of attempts. A brick blocked by a touch-set, forbidden-path or secret finding (`violation: true`) restarts from the run branch: its brick branch is reset there, dropping the offending commits. A person's send-back that finds no attempt left adds one |
| `skip_brick` | `brick`, `reason` (required), `run?` | From `ready`, `rework`, `blocked` or `in_review` → `skipped`; its worktrees are removed, its branch kept → `ok` and `brick_state` |
| `approve_build_step` | `run`, `brick`, `id`, `decision` (`once`, `always`, `deny`), `feedback?` | Answers a `build_step` of kind `approval` → `ok` |
| `get_evidence` | `brick`, `diff?` (bool: include `diff.patch`) | → `evidence` (also while busy) |
| `list_review_queue` | | → `review_queue` (also while busy) |
| `run_stage` | `stage: "build"`, `input: {"brick"}` | The same as `run_start` with the `stage_*` messages around it |

`get_run`, `run_status`, `list_runs`, `get_brick_run`, `get_evidence`, `list_review_queue` and
`decide_brick_gate` / `skip_brick` work while a chat request or another stage runs; `run_start`,
`retry_brick`, `send_back_brick` and an approving `decide_brick_gate` that continues take the
execution slot (`busy` while another brick runs in this engine; another process running the same
run gives `busy` too).

### Messages

| `type` | Fields | When |
|---|---|---|
| `run` | `req?`, `run` (the run above, or `null`), `change?` (`started`, `waiting`, `finished`, `stopped`, `updated`) | Reply to `get_run` / `run_status`; also pushed when the run changes. Always the **full** run object (every field, every brick), never a partial one: replace what you have |
| `runs` | `req`, `items`: `[{"id","status","bricks","cost_usd","started_unix","finished_unix"}]`, newest first | Reply to `list_runs` |
| `run_preflight` | `req`, `ok`, `problems` (the start rules not met), `warnings`, `brick`, `builder`, `verifier` (as in the brick run), `gates`, `limits`, `checks` (`[{"id","kind","command"}]` layer 1 will run), `run_branch` | Reply to `run_start` with `dry_run` |
| `brick_state` | `run`, `brick`, `from`, `to`, `attempt`, `reason?`, `unix` | Each transition |
| `build_step` | `run`, `brick`, `attempt`, `step` (below) | Live builder progress |
| `budget` | `run`, `brick`, `attempt`, `turns`, `max_turns`, `brick_usd`, `brick_cap_usd`, `run_usd`, `run_cap_usd`, `secs`, `max_secs`, `unpriced` | After each model call |
| `check_result` | `run`, `brick`, `attempt`, `layer` (a string: `"self"` for the builder's self-check, `"1"` for verification), `check` (a check result) | Each check as it ends |
| `verdict` | `run`, `brick`, `attempt`, `ok` (layer 1 and the review passed), `review` (the review, `skipped` when it didn't run), `next` (`in_review`, `done`, `rework`, `blocked`; in a waves run `integrating` instead of `done`: verified and waiting to merge) | After verification |
| `brick_gate` | `req?`, `run`, `brick`, `gate` (a B-gate above) | A B-gate opens or is decided |
| `brick_run` | `req`, `run`, `brick` (the brick run), `contract` (the plan's brick node), `assignment` (MIMAR+ or `null`), `checks` (latest), `review`, `report`, `commits`, `context` | Reply to `get_brick_run` |
| `evidence` | `req`, `brick`, `path`, `evidence` (the pack, or `null`), `files` (in the folder), `diff?` (text, with `diff: true`) | Reply to `get_evidence` |
| `review_queue` | `req`, `items`: `[{"run","brick","title","gate","since_unix","same_model","risk","review_min","evidence","builder","verifier","attempt","cost_usd"}]` (`builder` and `verifier` as in the brick run), oldest first | Reply to `list_review_queue` |

**A build step** (`step` in `build_step`; tool output tails at most 2000 chars, secrets hidden):

```jsonc
{ "kind": "tool", "id": "t3", "tool": "fs_edit", "subject": "src/auth/limit.rs", "phase": "end", "ok": true, "output": "Edited…" }
{ "kind": "text", "text": "The limiter goes in its own module…" }        // the model's text of a turn, at most 2000 chars
{ "kind": "commit", "sha": "9f3e1a27…", "message": "nasaq(1.1.1.1): add the limiter", "files": ["src/auth/limit.rs"] }
{ "kind": "approval", "id": "a1", "tool": "shell_run", "subject": "cargo add governor", "reason": "runs a command" }
{ "kind": "approval_decided", "id": "a1", "tool": "shell_run", "subject": "cargo add governor", "decision": "once" }   // once | always | deny: answered (here or elsewhere) or dropped (deny); tool and subject as in its approval
{ "kind": "retry", "attempt": 1, "wait_secs": 2, "error": "rate limited" }
{ "kind": "report", "report": { /* the completion report */ } }
{ "kind": "limit", "limit": "turns", "used": 28, "max": 28 }
{ "kind": "refused", "tool": "fs_write", "subject": "src/other.rs", "reason": "outside the brick's touch set" }
{ "kind": "guard", "guard": "declined", "tool": "shell_run", "subject": "rm -rf ../shared", "detail": "it deletes `../shared`, outside the workspace" }
{ "kind": "compacted", "detail": "cut 12 earlier parts (48210 characters): about 81000 → 40000 tokens" }
```

`phase` is `start` or `end` (`ok` and `output` only at the end); `refused` is a write the tool layer
turned down (also sent as the tool's `end`). `guard` (ADR 0027) is the guard's record. **One shape
everywhere**: a guard record is `{ "guard", "tool", "subject", "detail" }` (subject and detail
redacted), where `guard` is one of `denied` (a policy rule), `refused` (the tool layer turned a write
down: arrives as the `refused` step above, not as a `guard` step), `approved` / `declined` (a person
was asked), `injection` (the output held instructions to an agent; marked as data), `redacted` (a
secret was hidden from the model). In a build step it is `{ "kind": "guard", "guard": …, "tool",
"subject", "detail" }`; in the evidence pack's `guard` list each entry adds `attempt`:
`{ "attempt": 1, "guard": "declined", "tool": "shell_run", "subject": "rm -rf ../shared", "detail": "…" }`
(packs written before this used `kind` for `guard`; it is read either way); the `brick.guard` event's
payload is the entry plus `run` and `brick`. `kind` is only ever the step's own kind. `compacted` says
old tool output was cut to stay under `[run] compact_at_tokens`.

The run's `costs`, recomputed on every save:

```jsonc
"costs": {
  "done_bricks": 3,
  "total_usd": 0.4120,                // every brick in every state, and the coordinator
  "done_usd": 0.3010,                 // what the done bricks cost themselves
  "per_done_brick_usd": 0.1373,       // total_usd / done_bricks; null before the first brick is done
  "input_tokens": 182000, "output_tokens": 21400,
  "cache": { "input_tokens": 150000, "read_tokens": 98000, "write_tokens": 12000, "calls": 41 },
  "cache_hit_ratio": 0.6533,          // read_tokens / cache.input_tokens
  "unpriced": false }                 // a call had no known price: the sums leave it out
```

`cache` counts only the calls whose provider reported cache use (`input_tokens` is those calls'
input, `calls` how many); it and `cache_hit_ratio` are **absent** when no provider reported any
(unknown, not zero). Each brick's `used.cache` has the same shape.
An agent's refused B-gate decision is logged as `gate.refused`.

Errors use the usual codes: `failed` (a start rule not met, the reasons in `message`), `busy`,
`not_allowed` (a B-gate decided by anything but a person; a brick of a person or below autonomy 2),
`conflict` (a gate that isn't awaiting; a brick not in a state the command allows).

Events in the folder's log: `run.started` (`run`, `bricks`, `branch`, `base`), `run.finished`
(`run`, `status`, `cost_usd`), `run.stopped`, `brick.dispatched`, `brick.building`,
`brick.verifying`, `brick.in_review`, `brick.done`, `brick.rework`, `brick.blocked`, `brick.skipped`
(`run`, `brick`, `attempt`, `reason`), `brick.checkpoint` (`sha`, `files`), `brick.check` (`id`,
`ok`), `brick.verdict` (`verdict`, `model`, `same_model`, `cost_usd`), `brick.merged` (`merge`,
`branch`), `gate.opened` and `gate.decided` (`gate: "B"`, `kind`, `run`, `brick`, `decision`, `by`,
`comment`), besides the role's `role.*` events for the review.

In a terminal: `nasaq run <brick> [--dry-run] [--json]`, `nasaq run status [RUN] [--json]`,
`nasaq run list`, `nasaq run stop [RUN]`; `nasaq brick show <brick> [--json]`,
`nasaq brick retry <brick> [--note …]`, `nasaq brick skip <brick> --reason …`;
`nasaq review` (the queue), `nasaq review <brick>` (the diff summary and evidence),
`nasaq review <brick> --approve [--comment …]`, `nasaq review <brick> --send-back "<note>"`.

```jsonl
← {"cmd":"run_start","brick":"1.1.1.1","req":"r1"}
→ {"type":"ok","req":"r1","run":"RUN-0001"}
→ {"type":"run","change":"started","run":{"id":"RUN-0001","status":"running","mode":"single","bricks":[{"brick":"1.1.1.1","state":"ready","attempt":0}]}}
→ {"type":"brick_state","run":"RUN-0001","brick":"1.1.1.1","from":"ready","to":"dispatched","attempt":1,"unix":1766300001}
→ {"type":"brick_state","run":"RUN-0001","brick":"1.1.1.1","from":"dispatched","to":"building","attempt":1,"unix":1766300002}
→ {"type":"build_step","run":"RUN-0001","brick":"1.1.1.1","attempt":1,"step":{"kind":"tool","id":"t1","tool":"fs_edit","subject":"src/lib.rs","phase":"end","ok":true,"output":"Edited src/lib.rs"}}
→ {"type":"build_step","run":"RUN-0001","brick":"1.1.1.1","attempt":1,"step":{"kind":"commit","sha":"9f3e1a27","message":"nasaq(1.1.1.1): add the limiter","files":["src/lib.rs"]}}
→ {"type":"budget","run":"RUN-0001","brick":"1.1.1.1","attempt":1,"turns":2,"max_turns":28,"brick_usd":0.004,"brick_cap_usd":3.0,"run_usd":0.004,"run_cap_usd":20,"secs":9,"max_secs":1800,"unpriced":false}
→ {"type":"check_result","run":"RUN-0001","brick":"1.1.1.1","attempt":1,"layer":"self","check":{"id":"acceptance:1","kind":"acceptance","command":"cargo test","ok":true}}
→ {"type":"brick_state","run":"RUN-0001","brick":"1.1.1.1","from":"building","to":"verifying","attempt":1,"unix":1766300040}
→ {"type":"check_result","run":"RUN-0001","brick":"1.1.1.1","attempt":1,"layer":"1","check":{"id":"false_fix","kind":"false_fix","ok":true,"findings":[]}}
→ {"type":"verdict","run":"RUN-0001","brick":"1.1.1.1","attempt":1,"ok":true,"review":{"verdict":"pass","model":"anthropic:claude-sonnet-5-5","same_model":false},"next":"in_review"}
→ {"type":"brick_gate","run":"RUN-0001","brick":"1.1.1.1","gate":{"gate":"review","status":"awaiting","source":"risk","decisions":[]}}
→ {"type":"run","change":"waiting","run":{"id":"RUN-0001","status":"waiting","waiting":[{"brick":"1.1.1.1","gate":"review"}]}}
← {"cmd":"decide_brick_gate","brick":"1.1.1.1","gate":"review","decision":"approve","req":"r2"}
→ {"type":"brick_gate","req":"r2","run":"RUN-0001","brick":"1.1.1.1","gate":{"gate":"review","status":"approved","decisions":[{"decision":"approve","by":"user:local"}]}}
→ {"type":"brick_state","run":"RUN-0001","brick":"1.1.1.1","from":"in_review","to":"done","attempt":1,"unix":1766300100}
→ {"type":"run","change":"finished","run":{"id":"RUN-0001","status":"done"}}
```

(The messages above are shortened; each carries every field in the tables.)

### Waves and the coordinator (Al-Munassiq)

A **waves run** (`mode: "waves"`, M9) builds many bricks: a whole plan, or a list of bricks.
**Al-Munassiq** is code: it queues the bricks in wave order, dispatches up to `max_parallel` builders
at once, never runs two bricks whose touch sets overlap at the same time, merges verified bricks
into the run branch one at a time, handles merge conflicts and failures, meters the budget, and
writes every step to a durable journal so a restart continues where it stopped. A model is asked
only for judgement calls, and only on plans larger than S (below). Each brick still goes through
its own pulse exactly as above (worktree, builder, verification on another model, B-gates); the
messages above are the same, with `live_seq` added (below). Rules and reasons: ADR 0025.

| File | What | Committed |
|---|---|---|
| `.nasaq/local/runs/RUN-NNNN/journal.jsonl` | The durable journal (below): appended and flushed to disk (`fsync`) before each step runs and after it ends | no |
| `.nasaq/local/runs/RUN-NNNN/live.jsonl` | Every live message of the run, numbered (`live_seq`), for engines attached to it | no |
| `.nasaq/local/runs/RUN-NNNN/inbox/` | Commands for the run's host from other engines (one file per command, removed once applied) | no |
| `.nasaq/local/runs/RUN-NNNN/host.json` | The process hosting the run: `{"kind","pid","since_unix"}` | no |

#### Where a run lives

A waves run is advanced by exactly one **host** process at a time, never by a window:

| Host `kind` | When |
|---|---|
| `service` | The engine service (`nasaq serve --socket`) is running: `run_start` and `run_resume` hand the run to it (`host_run`), so closing the desktop app or the terminal never stops the run |
| `engine` | No service is reachable: the `nasaq serve --stdio` engine that started or resumed the run hosts it itself. Closing that engine leaves the run `running` with no live host; the next engine or service to start in that folder resumes it (below) |
| `terminal` | `nasaq run` in a terminal with no service, until it is interrupted (the same as `engine`) |

Front ends **attach** to a run to see it live and **detach** without touching it. An engine attaches
by itself to a run it starts or resumes. Commands that change a waves run (`run_pause`,
`run_resume`, `run_stop`, `decide_run_budget`, `decide_brick_gate`, `send_back_brick`,
`retry_brick`, `skip_brick`, `approve_build_step`) go to its host through the inbox, whichever
engine receives them; the host applies them in order and its messages say what happened. A command
for a run with no live host makes the engine (or the service) host it first.

**Resume after a crash or a reboot.** Every engine and the service look, when they start, for waves
runs of their folder (the service: of every registered project) whose status is `running` or
`paused` and whose host is dead, and host them again. The host rebuilds the run from `run.yaml`,
the journal and Git: `done` bricks are never built again; a merge the journal started is looked up
in Git (a brick head already in the run branch is never merged twice); a brick verified but not yet
merged goes straight to integration; a brick cut off mid-build or mid-check starts its attempt again
from its last checkpoint commit, and the cut attempt doesn't count against `max_attempts`. Then it
sends `run_recovered`.

#### Starting a waves run

`run_start` with `plan: true` (every brick of the live plan that isn't `done`, `superseded` or in
another unfinished run) or `bricks` with two or more codes starts a waves run. `brick` alone, or
`bricks` with one code, is a single run as in M8.

| Field | Meaning |
|---|---|
| `plan` | `true`: the whole live plan |
| `bricks` | Codes; two or more make a waves run |
| `max_parallel?` | Builders at once, 1 to 16 (default MIMAR+ `budget.max_parallel_agents`, else 2) |
| `dry_run?` | `run_preflight` only, nothing written |
| `by?` | `user:local` by default |

The start rules are M8's for the run (Git, G1–G3, no drift, a current assignment) and for each
brick (Definition of Ready, an assignment that isn't stale, a model). A brick whose dependency is in
the same run counts as ready. Bricks assigned to a person or below autonomy 2 are left out and
listed in `excluded`, with the bricks that depend on them; any other problem refuses the run
(`error` `failed`, every problem in `message`). Reply: `ok` with `run`, `mode: "waves"` and `host`,
then `run_attached`, then the run's live messages.

`run_preflight` for a waves run (with `dry_run`) has `mode: "waves"`, `brick: null`, and also:

```jsonc
{ "type": "run_preflight", "req": "p1", "ok": true, "mode": "waves", "brick": null,
  "problems": [], "warnings": ["2 uncommitted changes in your branch aren't in the run"],
  "run_branch": "nasaq/run-0003", "max_parallel": 2,
  "waves": [{ "id": "W1", "kind": "parallel", "bricks": ["1.1.1.1", "1.1.1.2"] },
            { "id": "W2", "kind": "serial", "bricks": ["1.1.2.1"] }],
  "bricks": [{ "brick": "1.1.1.1", "title": "The limiter", "wave": "W1", "ok": true, "problems": [],
               "builder": { "model": "anthropic:claude-haiku-5-5", "route": "fast", "autonomy": 3, "mode": "auto" },
               "verifier": { "model": "anthropic:claude-sonnet-5-5", "same_model": false, "reason": null },
               "gates": [], "limits": { "turns": 14, "cost_usd": 0.3, "minutes": 30 }, "estimate_usd": 0.1 }],
  "excluded": [{ "brick": "1.2.1.1", "reason": "assigned to a person" }],
  "coordinator": { "route": null, "model": null, "reason": "S-size plan: 6 bricks, no coordinator model" },
  "budget": { "cap_usd": 5.0, "estimated_usd": 1.2, "pause_at_usd": 4.0, "stop_at_usd": 5.0 },
  "review": { "minutes_per_day": 90 } }
```

#### The run, in waves mode

The run object (`run.yaml`, same schema `run_state: 1`) has these fields as well; in a single run
they are empty (`[]`, `null`, `0`), so one parser reads both:

```jsonc
{ "mode": "waves",
  "status": "running",            // running | waiting | paused | stopped | done | blocked | failed
  "pause": null,                  // or why no new brick starts (below)
  "max_parallel": 2,
  "waves": [{ "id": "W1", "kind": "parallel", "bricks": ["1.1.1.1", "1.1.1.2"], "status": "done" },   // pending | active | done
            { "id": "W2", "kind": "serial", "bricks": ["1.1.2.1"], "status": "active" }],
  "lanes": [{ "lane": 1, "brick": "1.1.2.1", "since_unix": 1766300200 },
            { "lane": 2, "brick": null, "since_unix": null }],                // one per parallel builder
  "budget": { "cap_usd": 5.0, "spent_usd": 3.1, "live_usd": 0.02,  // live: calls of attempts still running
              "ratio": 0.624, "pause_at": 0.8, "stop_at": 1.0,
              "state": "ok",              // ok | paused (80 % reached) | exhausted (100 % reached)
              "acknowledged": false,      // the 80 % pause was resumed: it doesn't pause again
              "cheap_only": false,        // after `cheap_only`: only cheap bricks are dispatched
              "raised": [{ "from": 4.0, "to": 5.0, "by": "user:local", "unix": 1766300150 }] },
  "review": { "minutes_per_day": 90, "reviewed_today_min": 10, "waiting_min": 15,
              "held": ["1.1.1.4"] },     // bricks not dispatched yet because their review wouldn't fit today
  "coordinator": { "route": null, "model": null, "calls": 0, "cost_usd": 0.0,
                   "reason": "S-size plan: 6 bricks, no coordinator model" },   // as in the preflight
  "host": { "kind": "service", "pid": 4120, "since_unix": 1766300000, "alive": true },   // null: none; `alive` always present
  "integration": { "merging": null, "queue": ["1.1.1.2"], "merged": 3, "conflicts": 1 },
  "excluded": [{ "brick": "1.2.1.1", "reason": "assigned to a person" }],
  "send_backs": [{ "brick": "1.1.2.3", "proposal": "P-0004", "unix": 1766300300 }],
  "journal": { "records": 212, "recoveries": 1 } }
```

`run.cost_usd` counts the coordinator's model calls too. **A brick run** in a waves run also has:

```jsonc
{ "wave": "W2", "lane": 1,                // lane: null when not in flight
  "kind": "plan",                         // plan | integration (a brick the coordinator added, below)
  "integrates": null,                     // for an integration brick: { "brick": "1.1.1.3", "files": ["src/shared.rs"] }
  "integration": null,                    // { "status": "queued" | "merging" | "merged" | "conflict", "files": [], "conflicts": 1, "unix" }
  "rebase": null,                         // set for an attempt that rebases and resolves: { "from_base", "from_head", "onto", "files" }
  "models_tried": ["anthropic:claude-haiku-5-5"],
  "failures": [{ "attempt": 1, "kind": "provider", "model": "anthropic:claude-haiku-5-5",
                 "error": "provider error (HTTP 404): model not found", "action": "fallback", "unix": 1766300120 }],
  "escalated": null,                      // { "from_route": "fast", "to_route": "balanced", "model", "after_failures": 2 }
  "sent_back": null,                      // { "proposal": "P-0004", "unix" }
  "verified": false }                     // verification passed for the current head (survives a restart)
```

Run `status` in waves mode: `running` while a brick is in flight or can start; `waiting` when
nothing can move until a person decides a gate; `paused` (see `pause`); `stopped`; `done` when every
brick is `done` or `skipped`; `blocked` when nothing is left to run and a brick is `blocked`.

**`pause`**:

```jsonc
{ "reason": "budget_80",     // person | budget_80 | budget_100 | provider (repeated provider outages)
  "by": "code",              // code, or the person who paused
  "note": "80 % of the $5.00 cap is spent ($4.02)",
  "options": ["resume", "raise_cap", "stop"],   // budget_100: raise_cap, cheap_only, stop
  "unix": 1766300180 }
```

#### How the coordinator decides

Code decides all of this; a model is never asked:

- **Queue.** Bricks in wave order (MIMAR+ `waves`), then by WSJF-lite (mimar.md §6.4: priority and
  risk over review minutes), then by code. Waves roll: a brick of a later wave starts as soon as it
  is dispatchable, without waiting for the whole earlier wave.
- **Dispatchable** when: `ready` or `rework` with attempts left; every `depends_on` brick is `done`
  (merged); its `approve_before` gate (if any) is approved; no brick **in flight** (`dispatched`,
  `building`, `verifying`, or `integrating` while it merges) has a touch set that overlaps its own,
  glob-aware, whatever the waves say; a lane is free; the run isn't paused; and, for a brick with a
  `review` gate, its `review_min` fits: the review minutes of bricks waiting for or heading to a
  person, plus this brick's, are at most `[review] minutes_per_day` (90) minus the minutes reviewed
  today (a brick alone that is larger than a day still runs when nothing else waits).
  MIMAR+ `added_dependencies` order the waves only; the touch-set rule keeps overlapping bricks apart
  at run time. A brick waiting for a person (`in_review`) holds no lane and no touch set.
- **Integration.** A verified brick (approved when it has a `review` gate) becomes `integrating` and
  is merged into the run branch, one brick at a time, in queue order, with the M8 merge commit
  (trailers `Nasaq-Brick:`, `Nasaq-Run:`, `Nasaq-Evidence:`). Its dependencies are always merged
  first, as a brick starts only after them.
- **Conflicts.** A merge that doesn't apply cleanly is never forced and nothing is overwritten. The
  first time, the brick goes back to its builder to **rebase and resolve**: the next attempt starts
  from the run branch's head with the brick's own changes applied on top three-way, the conflicting
  files listed and marked; it is verified again (and reviewed again when it has a `review` gate). If
  the brick conflicts again, or the conflict is in files outside its touch set, code adds an
  **integration brick** `<code>-int`: its touch set is the brick's own and the conflicting files
  (set by code; no agent widens a touch set), its acceptance is both bricks' acceptance checks, it builds on the
  run branch with the brick's changes applied, and a person reviews it (`review` gate, source
  `plan`). The original brick stays `integrating` with `integration.by` set to the integration brick's code
  and becomes `done` (with the same `merge`) when the integration brick is merged. An integration
  brick that conflicts again becomes `blocked` for a person.
  Layer 1 fails any added line that is still a conflict marker (`<<<<<<< `, `>>>>>>> `): check
  `conflict_markers`.
- **Failures.** A transient model error (rate limit, overload, network) is retried by the agent loop
  (three times) and then once more by the coordinator on the same model; a provider failure moves
  the brick to the next model in its assignment's `fallback` list (`models_tried`); after
  `escalate.after_failures` failed attempts the brick moves one route up (`escalate.to`); attempts
  used up → `blocked`. A blocked brick whose attempts all failed verification is **sent back to the
  planner** (with a coordinator model, the model decides between that and a last rework): the
  planner proposes a plan revision under the M7 delta rules (E09, E10: frozen bricks are followed,
  not changed) as an open proposal (`plan_proposals`); nothing changes until a person accepts it,
  and the new revision goes through G1 (and G2) again before a new run builds it. Three provider
  outages in a row across bricks pause the run (`pause.reason: "provider"`).
- **Budget.** Every model call (builder, reviewer, coordinator) is metered against the run's cap
  (`budget.cap_usd`, from MIMAR+ `budget.ai_cost_usd_cap`). At 80 % no new brick starts
  (`budget_80`); running bricks go on. `run_resume` continues to the cap. At 100 % running builders
  stop after their current step (the attempt doesn't count; its checkpoint commits stay) and the
  run pauses (`budget_100`) until `decide_run_budget`. Unpriced calls can't be metered: the run says
  `unpriced: true` and the cap is not enforced for them. Each brick still stops at its own
  `limits.cost_usd`.
- **Coordinator model** (MIMAR+ `coordinator.resolved`; none for XS–S plans, up to 10 bricks): asked
  only to choose between rebase-and-resolve and an integration brick on a conflict, whether to
  escalate a brick or give it one more attempt on its route, and whether to send a blocked brick to
  the planner. It answers with structured output from a short summary (never the code); the answer
  only picks among the options code offers, and code applies it. Every call is a `run_decision`.
  When it fails or isn't set, code's default applies.

#### Commands

| `cmd` | Fields | Effect |
|---|---|---|
| `run_start` | `plan: true` or `bricks` (2+), `max_parallel?`, `dry_run?`, `by?` | Starts a waves run (above) → `ok` with `run`, `mode`, `host`, then `run_attached` and the live messages |
| `run_pause` | `run?` (default the newest unfinished waves run), `note?`, `by?` | No new brick starts; bricks in flight finish their pulse → `ok`, then `run` (`change: "paused"`, `pause.reason: "person"`) |
| `run_resume` | `run?`, `by?` | A `paused` run continues (also after an 80 % pause, which then doesn't pause again); a `stopped` run reopens (bricks blocked by the stop go to `rework`); a run with no live host gets one → `ok` with `host`, then `run` (`change: "resumed"`). A 100 % pause needs `decide_run_budget` instead (`conflict`) |
| `run_stop` | `run?` | As in M8, for every brick in flight: builders stop after their current step and those bricks become `blocked` (`outcome: "stopped"`); the run becomes `stopped`. `run_resume` or `retry_brick` goes on |
| `decide_run_budget` | `run?`, `option` (`raise_cap` with `cap_usd` above what is spent, `cheap_only`, `stop`), `by?` | At a budget pause; only a person (`user:<name>`, else `not_allowed`). `raise_cap`: the new cap, dispatch continues; `cheap_only`: only bricks on the cheapest route whose estimate fits continue, the cap is raised by exactly their estimates; `stop`: as `run_stop` → `ok`, `run_budget`, then `run` |
| `attach_run` | `run?` (default the newest unfinished waves run), `after?` (a `live_seq`: replays the messages after it; default: only new ones) | → `run_attached`, then the run's live messages in order until `detach_run` or the end of the engine. Several engines may attach to one run (also while busy) |
| `detach_run` | `run?` (default: every attached run) | → `ok`; the run goes on (also while busy) |
| `get_run_journal` | `run?`, `after?` (record number, default 0), `limit?` (200, at most 2000) | → `run_journal` (also while busy) |
| `get_run_graph` | `run?` | → `run_graph`: the run branch and each brick's branch, for a Git graph (also while busy) |

`get_run`, `run_status`, `list_runs` (which now has `mode` in each item), `get_brick_run`,
`get_evidence` and `list_review_queue` work for waves runs as for single runs. For a waves run,
`decide_brick_gate`, `send_back_brick`, `retry_brick`, `skip_brick` and `approve_build_step` reply
`ok` with `queued: true` once the command is in the host's inbox; the host's reply (`brick_gate`
with the same `req`, or `error` with the same `req`: `conflict`, `not_allowed`) arrives as a live
message. Such an `error` also has `cmd` (the command's name), `brick` (or `null`) and `run`, so a
front end can tell which queued command it refuses. A person's decision is checked (`user:<name>`) before it is queued. These commands no
longer take the execution slot for a waves run: the host's lanes replace it.
A queued command stays in the inbox until its host has applied it, so a host that dies in between
leaves it for the next host. A command sent to an engine that dies before it replies may never
have reached the inbox: after reattaching, a front end sends again the commands it has no reply
for; a repeat that is no longer valid (a gate already decided) comes back as an `error`, changing
nothing.

#### Messages

In a waves run, every run message (`run`, `brick_state`, `build_step`, `budget`, `check_result`,
`verdict`, `brick_gate`, and the `run_*` messages below) reaches an engine through the run's live
log and carries `live_seq` (1, 2, … per run), so a front end that reattaches with `after` misses
nothing and sees nothing twice. Messages of different bricks interleave; group them by `brick`.
A `run` message always carries the **full** run object and a `run_budget` message the full budget
object (every field above), never a part; the `host` in an `ok` reply and in `run_recovered` always
has `alive`.

| `type` | Fields | When |
|---|---|---|
| `run_attached` | `req?`, `run` (the full run), `host` (as in the run, or `null`), `live_seq` (the newest `live_seq` written so far, whether or not messages are replayed: the replayed ones are the `replayed` messages up to and including it), `replayed` (how many messages follow from `after`) | Reply to `attach_run`; also after `run_start` / `run_resume` of a waves run |
| `run_wave` | `run`, `live_seq`, `wave` (`{"id","kind","bricks","status"}`) | A wave becomes `active` or `done` |
| `run_lanes` | `run`, `live_seq`, `max_parallel`, `lanes` (as in the run) | A lane is taken or freed |
| `run_budget` | `run`, `live_seq`, `budget` (the full budget object, as in the run), `threshold` (`pause_80`, `stop_100`, `raised`, `cheap_only`, `stop`), `options`, `by` | A threshold is crossed, or `decide_run_budget` decided |
| `run_integration` | `run`, `live_seq`, `brick`, `step` (`queued`, `merging`, `merged`, `already_merged`, `conflict`, `rebase`, `integration_brick`), `into` (the run branch), `merge?` (sha), `files?` (conflicting paths), `integration_brick?` (code), `by` (`code` or `coordinator`), `reason?` | Each integration step |
| `run_failure` | `run`, `live_seq`, `brick`, `attempt`, `kind` (`transient`, `provider`, `verification`, `limit`, `interrupted`, `budget`), `action` (`retry`, `fallback`, `escalate`, `blocked`, `send_back`, `again`), `from_model`, `to_model`, `error` (secrets hidden), `unix` | The failure policy acted. Sent before the decision is saved: after a host died it can come again for the same attempt, never not at all |
| `run_decision` | `run`, `live_seq`, `brick?`, `question` (`conflict`, `escalate`, `send_back`), `options`, `choice`, `by` (`coordinator` or `code`), `model` (`null` for code), `reason`, `cost_usd` | A judgement call was made |
| `run_recovered` | `run`, `live_seq`, `host` (with `alive`), `interrupted` (`[{"brick","state","attempt","action"}]`; `action`: `again`, `integrate`, `merged`), `merges_confirmed` (bricks whose journaled merge was found in Git), `journal_records` | A host resumed the run after a crash, a kill or a reboot |
| `run_send_back` | `run`, `live_seq`, `brick`, `proposal` (`P-0004`, or `null` when the planner failed), `instruction`, `plan_rev` (the live revision the proposal is based on), `gate` (`"G1"`: the revision an accepted proposal makes needs G1 again), `error?` | A blocked brick was sent back to the planner |
| `run_journal` | `req`, `run`, `items` (journal records with `n`, their line number from 1), `total` | Reply to `get_run_journal` |
| `run_graph` | `req`, `run`, `branch`, `base`, `head`, `bricks` (`[{"brick","branch","base","head","state","merge","commits":[{"sha","message","unix"}]}]`), `merges` (`[{"sha","brick","parents":[…],"unix"}]`, oldest first) | Reply to `get_run_graph` |

`run` messages have these `change` values as well: `paused`, `resumed`, `recovered`, `budget`.

**A journal record** (one JSON object per line; written before a step runs and after it ends, and
flushed to disk each time):

```jsonc
{ "journal": 1, "unix": 1766300150, "activity": "merge", "phase": "start", "brick": "1.1.1.2",
  "key": "merge:1.1.1.2@9f3e1a27", "detail": { "into": "nasaq/run-0003", "head": "9f3e1a27…", "run_head": "4be1c2d9…" } }
```

`activity`: `run`, `host`, `dispatch`, `attempt`, `transition`, `verify`, `merge`, `conflict`,
`failure`, `budget`, `pause`, `resume`, `stop`, `decision`, `send_back`, `command`, `recover`;
`phase`: `start` or `end` (`end` has `detail.ok` and the result). `key` names a step that must
happen once (a merge, a dispatch); a step whose `start` has no `end` is checked against Git and the
run before it is done again. A line cut off by a crash is ignored.

Events in the folder's log, besides M8's: `run.paused`, `run.resumed`, `run.recovered` (`run`,
`host`, `interrupted`), `run.budget` (`run`, `threshold`, `spent_usd`, `cap_usd`),
`brick.integrating`, `brick.conflict` (`files`, `action`), `brick.fallback` (`from`, `to`),
`brick.escalated` (`from_route`, `to_route`), `brick.sent_back` (`proposal`),
`coordinator.decision` (`question`, `choice`, `model`).

In a terminal: `nasaq run` (the whole plan), `nasaq run --bricks 1.1.1.1,1.1.1.2`,
`nasaq run --max-parallel 3`, `nasaq run --dry-run`, `nasaq run --detach` (hand it to the service and
return); `nasaq run status [RUN]`, `nasaq run pause [RUN]`, `nasaq run resume [RUN]`,
`nasaq run stop [RUN]`, `nasaq run attach [RUN]` (live progress until Ctrl+C, which only detaches),
`nasaq run budget [RUN] --raise-cap 8 | --cheap-only | --stop`, `nasaq run journal [RUN]`.
`nasaq run <brick>` is still the M8 single run.

```jsonl
← {"cmd":"run_start","plan":true,"max_parallel":2,"req":"w1"}
→ {"type":"ok","req":"w1","run":"RUN-0003","mode":"waves","host":{"kind":"engine","pid":5012,"since_unix":1766300000,"alive":true}}
→ {"type":"run_attached","req":"w1","run":{"id":"RUN-0003","mode":"waves","status":"running","…":"every field of the run"},"host":{"kind":"engine","pid":5012,"since_unix":1766300000,"alive":true},"live_seq":1,"replayed":0}
→ {"type":"run_wave","run":"RUN-0003","live_seq":2,"wave":{"id":"W1","kind":"parallel","bricks":["1.1.1.1","1.1.1.2"],"status":"active"}}
→ {"type":"brick_state","run":"RUN-0003","live_seq":3,"brick":"1.1.1.1","from":"ready","to":"dispatched","attempt":1,"unix":1766300001}
→ {"type":"brick_state","run":"RUN-0003","live_seq":4,"brick":"1.1.1.2","from":"ready","to":"dispatched","attempt":1,"unix":1766300001}
→ {"type":"run_lanes","run":"RUN-0003","live_seq":5,"max_parallel":2,"lanes":[{"lane":1,"brick":"1.1.1.1","since_unix":1766300001},{"lane":2,"brick":"1.1.1.2","since_unix":1766300001}]}
→ {"type":"budget","run":"RUN-0003","live_seq":9,"brick":"1.1.1.2","attempt":1,"turns":1,"max_turns":14,"brick_usd":0.002,"brick_cap_usd":0.3,"run_usd":0.004,"run_cap_usd":5.0,"secs":3,"max_secs":1800,"unpriced":false}
→ {"type":"brick_state","run":"RUN-0003","live_seq":30,"brick":"1.1.1.2","from":"verifying","to":"integrating","attempt":1,"unix":1766300040}
→ {"type":"run_integration","run":"RUN-0003","live_seq":31,"brick":"1.1.1.2","step":"merged","into":"nasaq/run-0003","merge":"77ab02c1…","by":"code"}
→ {"type":"brick_state","run":"RUN-0003","live_seq":32,"brick":"1.1.1.2","from":"integrating","to":"done","attempt":1,"unix":1766300041}
→ {"type":"run_integration","run":"RUN-0003","live_seq":40,"brick":"1.1.1.1","step":"conflict","into":"nasaq/run-0003","files":["src/shared.rs"],"by":"code","reason":"first conflict: rebase and resolve"}
→ {"type":"brick_state","run":"RUN-0003","live_seq":41,"brick":"1.1.1.1","from":"integrating","to":"rework","attempt":1,"reason":"merge conflict in src/shared.rs: rebase onto the run branch and resolve","unix":1766300060}
→ {"type":"run_failure","run":"RUN-0003","live_seq":55,"brick":"1.1.2.1","attempt":1,"kind":"provider","action":"fallback","from_model":"local:fake-small","to_model":"local:fake-model","error":"provider error (HTTP 404): model not found","unix":1766300120}
→ {"type":"run_budget","run":"RUN-0003","live_seq":80,"budget":{"cap_usd":5.0,"spent_usd":4.02,"live_usd":0.0,"ratio":0.804,"pause_at":0.8,"stop_at":1.0,"state":"paused","acknowledged":false,"cheap_only":false,"cheap_bricks":[],"raised":[]},"threshold":"pause_80","options":["resume","raise_cap","stop"],"by":"code"}
→ {"type":"run","run":{"id":"RUN-0003","status":"paused","pause":{"reason":"budget_80","by":"code","note":"80 % of the $5.00 cap is spent ($4.02)","options":["resume","raise_cap","stop"],"unix":1766300180},"…":"every field of the run"},"change":"paused","live_seq":81}
← {"cmd":"run_resume","req":"w2"}
→ {"type":"ok","req":"w2","run":"RUN-0003","host":{"kind":"engine","pid":5012,"since_unix":1766300000,"alive":true}}
→ {"type":"run","run":{"id":"RUN-0003","status":"running","pause":null,"…":"every field of the run, budget.acknowledged: true"},"change":"resumed","live_seq":82}
… the engine is killed; another starts in the folder …
→ {"type":"run_recovered","run":"RUN-0003","live_seq":120,"host":{"kind":"engine","pid":6230,"since_unix":1766300400,"alive":true},"interrupted":[{"brick":"1.1.3.1","state":"building","attempt":1,"action":"again"}],"merges_confirmed":["1.1.2.2"],"journal_records":188}
← {"cmd":"attach_run","run":"RUN-0003","after":119,"req":"a1"}
→ {"type":"run_attached","req":"a1","run":{"id":"RUN-0003","status":"running","…":"every field of the run"},"host":{"kind":"engine","pid":6230,"since_unix":1766300400,"alive":true},"live_seq":121,"replayed":2}
→ {"type":"run_send_back","run":"RUN-0003","live_seq":150,"brick":"1.1.2.3","proposal":"P-0004","instruction":"Brick 1.1.2.3 failed verification 3 times: …","plan_rev":3,"gate":"G1"}
→ {"type":"run_decision","run":"RUN-0003","live_seq":151,"brick":"1.1.2.3","question":"send_back","options":["send_back","again"],"choice":"send_back","by":"code","model":null,"reason":"every attempt failed verification","cost_usd":0}
→ {"type":"run","run":{"id":"RUN-0003","status":"blocked","…":"every field of the run"},"change":"finished","live_seq":200}
← {"cmd":"get_run_graph","run":"RUN-0003","req":"g1"}
→ {"type":"run_graph","req":"g1","run":"RUN-0003","branch":"nasaq/run-0003","base":"4be1c2d9…","head":"c3d4e5f6…","bricks":[{"brick":"1.1.1.2","branch":"nasaq/run-0003-1.1.1.2","base":"4be1c2d9…","head":"9f3e1a27…","state":"done","merge":"77ab02c1…","commits":[{"sha":"9f3e1a27…","message":"nasaq(1.1.1.2): add the counter","unix":1766300030}]}],"merges":[{"sha":"77ab02c1…","brick":"1.1.1.2","parents":["4be1c2d9…","9f3e1a27…"],"unix":1766300041}]}
← {"cmd":"get_run_journal","run":"RUN-0003","after":0,"limit":2,"req":"j1"}
→ {"type":"run_journal","req":"j1","run":"RUN-0003","items":[{"n":1,"journal":1,"unix":1766300000,"activity":"run","phase":"start","brick":null,"key":"run:RUN-0003","detail":{"bricks":6}},{"n":2,"journal":1,"unix":1766300000,"activity":"host","phase":"start","brick":null,"key":null,"detail":{"kind":"engine","pid":5012}}],"total":212}
← {"cmd":"decide_run_budget","option":"raise_cap","cap_usd":8,"req":"b1"}
→ {"type":"ok","req":"b1","run":"RUN-0003"}
→ {"type":"run_budget","run":"RUN-0003","live_seq":95,"budget":{"cap_usd":8.0,"spent_usd":5.01,"live_usd":0.0,"ratio":0.626,"pause_at":0.8,"stop_at":1.0,"state":"ok","acknowledged":false,"cheap_only":false,"cheap_bricks":[],"raised":[{"from":5.0,"to":8.0,"by":"user:local","unix":1766300190}]},"threshold":"raised","options":[],"by":"user:local"}
← {"cmd":"detach_run","req":"d1"}
→ {"type":"ok","req":"d1"}
```

(`"…"` marks where a full run object is left out of this example for space; on the wire every
`run` message carries the whole run, and every message every field in the tables.)

### Delivery, review at scale and Reflection (M10)

M10 ends a run: bricks with an **`approve_after`** gate wait for a person after they are merged into
the run branch; a **review queue** across runs counts the person's review minutes against
`[review] minutes_per_day`; a **run report** and **metrics** are written when a run ends and fed
back to Al-Muwazzi (**Reflection**); and **G4 Delivery** brings the run branch up to date with its
target and either merges it there or pushes it and opens a pull request whose body is the run
report. Code decides all of it; no model is asked. Rules and reasons: ADR 0026.

| File | What | Committed |
|---|---|---|
| `.nasaq/runs/RUN-NNNN/report.md` | The run report (below): what was built, evidence links, metrics, cost, time, open items. The pull request's body | yes |
| `.nasaq/runs/RUN-NNNN/metrics.yaml` | The run's metrics, per brick and for the run (`run_metrics: 1`) | yes |
| `.nasaq/runs/RUN-NNNN/reviews.yaml` | This run's review records (`reviews: 1`) | at delivery |
| `.nasaq/local/history.yaml` | One result per brick per run (`brick_history: 1`), read by Al-Muwazzi when it routes | no |
| `.nasaq/local/reviews.yaml` | Every B-gate decision with its review minutes (`reviews: 1`), across runs: the day's capacity | no |
| `.nasaq/local/reviews/open.json` | When each review was first opened (`get_review`), to measure its minutes | no |

#### `approve_after`

B-gates are `approve_before`, `review` and now **`approve_after`**: a person approves the brick's
outcome after it is built, verified and merged into the run branch, before anything that depends on
it starts and before the run can be delivered. It comes from the brick's `human_gate`, and is the
minimum for `critical` risk (`approve_before` + `approve_after`, mimar.md §4); `high` stays
`approve_before` + `review`. M8's stand-in (opening `approve_after` as `review`) is gone.

```text
verifying ─► (in_review at `review`) ─► merged into the run branch ─► in_review at `approve_after` ─► done
                                                                        └── send_back ─► rework ─► … merged again
```

- After the merge the brick is `in_review` with its `merge` set and its `approve_after` gate
  `awaiting`. Its dependents don't start until it is `done`.
- `approve` → `done` (no second merge). `send_back` → `rework`: the next attempt continues from the
  brick branch, which is already in the run branch, so its diff is only the follow-up; it is verified,
  merged and waits at `approve_after` again. The send-back counts as an **escape** (a defect found
  after the brick was merged, below). `cancel` is `conflict`: the change is in the run branch.
- A gate has `opened_unix` (when it began to wait), and each decision `minutes` (below).
- The `verdict` of such a brick says `next: "done"` (`integrating` in a waves run): it merges first;
  its `brick_state` then goes to `in_review`, not `done`.

```jsonc
{ "gate": "approve_after", "status": "awaiting", "source": "plan",   // plan | risk | same_model
  "reason": "a person approves the outcome after it is merged into the run branch",
  "opened_unix": 1766300200, "decisions": [] }
```

#### The review queue and review minutes

Every decision a person makes on a B-gate is recorded in `.nasaq/local/reviews.yaml` with the minutes
it took, and the day's minutes (UTC, A29) are counted against `[review] minutes_per_day` (90). The
coordinator paces dispatch on this record, across every run in the project, instead of on estimates.

**Minutes of a decision**, first that applies:

| `source` | Minutes |
|---|---|
| `reported` | `minutes` in the decision (1 to 600), what the person says it took |
| `measured` | From the first `get_review` (or `nasaq review <brick>`) of this gate to the decision, rounded up, 1 to 120; only when it was opened in the last 3 hours |
| `estimate` | The brick's `estimate.review_min` (0 for `approve_before`) |

Which decisions count: **every** decision a person makes at any B-gate (`approve_before`, `review`,
`approve_after`; `approve`, `send_back` and `cancel`, also through `send_back_brick`) is recorded and
counts its minutes toward the day. A decision made without opening the review first counts the
estimate, so an `approve_before` decided unopened counts 0. Decisions by policy (auto-delivery) and
by agents are never recorded (agents can't decide gates).

A review record:

```jsonc
{ "run": "RUN-0003", "brick": "1.1.1.2", "gate": "review", "decision": "approve", "by": "user:local",
  "minutes": 7, "source": "measured", "estimate_min": 5,
  "opened_unix": 1766300200, "decided_unix": 1766300620, "waited_secs": 420 }   // waited: from the gate opening
```

**Capacity** (in `review_queue`, `reviews` and `review`), for the whole project today. With
`[review] minutes_per_day` unset it is 90; `0` means no review time today (`left_min` 0, every item
with minutes has `fits_today: false`). Nothing is held back by `fits_today`: it only tells the app.

```jsonc
{ "day": "2026-12-22",            // UTC
  "minutes_per_day": 90, "reviewed_today_min": 22,
  "waiting_min": 15,              // estimates of the bricks waiting for a person or heading to one
  "left_min": 68,                 // minutes_per_day − reviewed_today_min, at least 0
  "over": false }                 // waiting_min > left_min
```

`review_queue` items have, besides M8's fields: `gate` (now also `approve_after`), `opened_unix`,
`waiting_secs`, `fits_today` (its minutes fit `left_min` after the items before it, oldest first;
`approve_before` counts 0), `merge` (the run-branch merge for `approve_after`, else `null`) and
`estimate_min`. `estimate_min` and `review_min` are always the same value (the brick's
`estimate.review_min`, `null` when it has none): use `estimate_min`; `review_min` stays for M8 apps.

`capacity` and a waves run's `review` object: `capacity` is the project's day (every run);
`run.review` (M9) is that run's dispatcher view: `held` (its bricks held back for review time) and
`waiting_min` (its own bricks only). Both take `reviewed_today_min` from the same ledger, so they agree
on it. Show `capacity` for the day; use `run.review.held` to say why a brick of that run hasn't
started.

#### The run report and Reflection

When a run ends (`done`, `blocked` or `stopped`), and again after delivery, code writes the run's
**metrics** and **report**, and adds each brick's result to `history.yaml`. Event `run.reflected`
(`run`, `first_pass_yield`, `cost_usd`, `estimate_usd`, `escape_rate`).

```jsonc
{ "run_metrics": 1, "run": "RUN-0003", "status": "done", "plan_rev": 3, "assign_rev": 4,
  "bricks": [{
      "brick": "1.1.1.2", "title": "The counter", "kind": "code", "risk": "low", "state": "done",
      "first_pass": true,            // done on its first attempt, never sent back or reworked
      "attempts": 1, "rework": 0,
      "start_route": "fast", "route": "fast", "model": "anthropic:claude-haiku-5-5",
      "failed_on": [],               // routes an attempt failed verification or a limit on
      "escalated": false,
      "cost_usd": 0.031, "estimate_usd": 0.05, "turns": 11, "estimate_turns": 6,
      "review_min": 7, "estimate_review_min": 5, "gate_wait_secs": 420,
      "touch_set_violations": 0,     // attempts whose diff (or tools) went outside the touch set
      "escaped": false,              // a later plan brick `follows` it, or it was sent back at approve_after
      "same_model_review": false, "unpriced": false }],
  "totals": {
      "bricks": 6, "done": 5, "blocked": 1, "skipped": 0,
      "first_pass_yield": 0.8,       // first-pass bricks / done bricks; null with none done
      "attempts": 8, "cost_usd": 1.21, "estimate_usd": 1.0, "cost_ratio": 1.21,
      "review_min": 31, "estimate_review_min": 25, "review_ratio": 1.24,
      "escaped": 0, "escape_rate": 0.0, "touch_set_violations": 0, "gate_wait_secs": 900,
      "builder_usd": 0.9, "verifier_usd": 0.29, "coordinator_usd": 0.0, "planner_usd": 0.02,
      "secs": 840, "unpriced": false },
  "created_unix": 1766300900 }
```

**Escapes found later.** A run's `metrics.yaml` and `report.md` are snapshots from its own end (and
delivery); a later run never rewrites them. When a later plan brick `follows` a brick of an earlier
run, only that brick's history item gets `escaped: true`. No message is sent for it: an app that shows
an earlier run's report shows it as it was written, and cross-run escape rates come from the history.

The history is **engine-internal**: no command returns it and apps don't need it. Its effect is
visible in the assignment (`model.reasons`) and its per-run part in `run_report`. The file is
documented for people and tools that read `.nasaq/`. A history item (`history.yaml` `items`, one per
brick per run; a brick's item is replaced when its run reports again; `escaped` is updated whenever
any run reports):

```jsonc
{ "run": "RUN-0003", "brick": "1.1.1.2", "kind": "code", "risk": "low", "areas": ["src/auth"],
  "start_route": "fast", "route": "fast", "failed_on": [], "first_pass": true, "state": "done",
  "attempts": 1, "escaped": false, "cost_usd": 0.031, "estimate_usd": 0.05, "unix": 1766300900 }
```

**Al-Muwazzi routes by past results** (pipeline.md §9.4), in code. A past brick is **similar** to the
one being assigned when it has the same `kind` and shares an **area**: a touch-set path up to its
first wildcard, at most two folders (`src/auth/limit.rs` → `src/auth`, `tests/**` → `tests`, `README.md`
→ the root). For the route the brick's difficulty gives, when similar bricks failed on that route
more often than they passed on it first time, the brick starts one route up (never above `smart`,
never below the risk's floor; a pin wins). The reason is in the assignment's `model.reasons`:
`"past results: 2 similar bricks failed on balanced (1.1.2.1, 1.2.1.1): starts on smart"`. Only bricks
assigned in that pass (new or stale) are affected; nothing is re-assigned because of history alone.

**The report** (`report.md`, Markdown): the run, its request and plan revision, the target and the
run branch; a table of bricks (state, attempts, first pass, cost vs estimate, review minutes vs
estimate, evidence link); the totals above; open items (blocked or skipped bricks with their reason,
send-backs and their proposals, same-model reviews); and, once delivered, how. It is the pull
request's body, so it has no secrets (output tails are already redacted) and no local paths.

**The planner's send-back (A30)** is metered: the run object has `planner`, counted in the run's
`cost_usd` and against its budget like the coordinator's calls; `run_send_back` has `cost_usd`.

| `planner` field | Type | Meaning |
|---|---|---|
| `calls` | integer | Send-backs that called the planner in this run (failed calls included) |
| `cost_usd` | number | What the priced ones cost, in dollars (0 when none) |
| `unpriced` | bool | A call had no known price, or failed before a proposal existed: `cost_usd` is a lower bound (also makes the run's `unpriced` true) |

#### G4 Delivery

A run that ends `done` (every brick `done` or `skipped`, at least one `done`) opens **G4**: its
`delivery` is set and a `delivery` message (`change: "opened"`) and a `gate.opened` event
(`gate: "G4"`) are sent. For a single run they come before its `run` message with
`change: "finished"`, which then carries the delivery (and, with auto-delivery, comes after it is
delivered); a waves run's `finished` comes first and its `delivery` messages follow. A run that ends
`blocked` or `stopped` has no G4 (`delivery: null`; `decide_delivery` is `conflict`): retry or skip
its bricks first. The remote's URL is read as configured (`remote.<name>.url`), before any
`insteadOf` rewrite.

**Options** (execution.md §14): with a GitHub remote (`[delivery] remote`, else `origin`, else the only
remote, whose URL is on `github.com`) and `gh` signed in (`gh auth status` exits 0), G4 offers
`pr` first (recommended) and `merge` second; otherwise only `merge`, with `pr` listed as unavailable
and why.

**Auto-delivery** is off. With `[delivery] auto = true` in `.nasaq/project.toml`, a run whose done
bricks are all `low` risk, all passed every layer-1 check and a review on a different model
(`same_model: false`) is delivered without G4, by `policy:auto-delivery`, with `[delivery] method`
(`pr` or `merge`, default the recommended option). Anything else waits for a person; `auto.reasons`
says why.

**The delivery** (`delivery` in the run object; `null` until the run is done):

```jsonc
{ "status": "awaiting",          // awaiting | held | delivering | delivered | conflict | failed
  "target": "main",              // the run's snapshot.target
  "branch": "nasaq/run-0003",
  "options": [{ "method": "pr", "available": true, "recommended": true,
                "reason": "origin is on GitHub and gh is signed in" },
              { "method": "merge", "available": true, "recommended": false,
                "reason": "merge nasaq/run-0003 into main in this folder" }],
  "hosting": { "remote": "origin", "url": "https://github.com/org/shop.git", "github": true,
               "gh": "signed_in" },               // gh: missing | signed_out | signed_in; null without a remote
  "auto": { "enabled": false, "eligible": false, "reasons": ["[delivery] auto is off"] },
  "method": null,                // pr | merge, once decided
  "by": null,                    // user:<name>, or policy:auto-delivery
  "automatic": false,            // true when auto-delivery decided it (by is policy:auto-delivery)
  "decided_unix": null, "comment": "",   // comment: decide_delivery's `comment`, the decision's note
  "steps": [{ "step": "sync", "ok": true, "note": "main moved 2 commits: merged into the run branch", "unix": 1766300950 }],
  "sync": null,                  // { "moved": true, "target_head": "<sha>", "merge": "<sha>" or null, "conflicts": [] }
  "checks": [],                  // the project checks on the up-to-date run branch (check results)
  "records": null,               // "<sha>": the commit on the run branch with the run's records (null: none needed)
  "merge": null,                 // "<sha>": merge: the delivery merge commit on the target
  "push": null,                  // pr: { "remote": "origin", "branch": "nasaq/run-0003" }
  "pr": null,                    // pr: { "number": 12, "url": "https://github.com/org/shop/pull/12", "title": "…", "draft": false }
  "pruned": null,                // { "worktrees": 2, "branches": ["nasaq/run-0003-1.1.1.1"], "kept": [{ "branch": "…", "reason": "…" }] }
  "error": null }
```

Every commit field (`records`, `merge`, `sync.target_head`, `sync.merge`) is a full 40-hex commit
id string, or `null`.

**Steps**, in order. Each sends `delivery` with `change: "step_started"` and `step:
{ "step", "ok": true, "note": "", "unix" }` when it begins (not saved: `delivery.steps` only lists
finished steps), then `change: "step"` with the finished step (also a journal record). Every
`delivery` message, `step_started` included, carries the full delivery object as it is then:

1. **`sync`**: the target's head now (for `pr`, the remote's branch after `git fetch`). If it moved
   since the run started and isn't already in the run branch, it is **merged into the run branch**
   (merge-tree, nothing checked out; the target is never rewritten). Conflicting files → `conflict`
   with `sync.conflicts`; nothing else changed. Resolve them on the run branch and decide again.
2. **`checks`**: the project checks (`[verify] checks`) in a clean checkout of the run branch. A
   failure → `failed`; nothing is delivered.
3. **`records`**: the run's records (`.nasaq/runs/RUN-NNNN/`: `run.yaml`, `report.md`,
   `metrics.yaml`, `reviews.yaml`; and the evidence of the run's bricks) are committed on the run
   branch (`nasaq: records of RUN-0003`), so they travel with the work. Their live copies then move
   to `.nasaq/local/live/` and the folder keeps only what Git has (an untracked copy is removed, a
   tracked one goes back to `HEAD`), so a delivered run leaves `git status` clean and pulling the
   merged pull request never collides with them. The committed `run.yaml` is the snapshot at this
   step; the live one goes on to `delivered`.
4. **`merge`** (method `merge`): the run branch is merged into the target with a merge commit
   (subject: the title, default `nasaq: <plan title> (RUN-0003)`; trailers `Nasaq-Run:`,
   `Nasaq-Report:`, `Approved-By:`). When
   the target is checked out in the project folder, the merge runs there; otherwise the target ref
   moves without a checkout. A merge that
   fails is aborted and leaves your branch as it was → `failed`.
   **`push`** and **`pr`** (method `pr`): `git push <remote> nasaq/run-NNNN` (never `--force`), then
   `gh pr create --base <target> --head nasaq/run-NNNN --title <title> --body-file report.md`
   (`--draft` with `draft`). NASAQ never merges the pull request, approves it or changes branch
   protection.
5. **`prune`**: the run's worktrees are removed and its brick branches deleted when their head is in
   the run branch (others are kept and listed with why); after `merge` the run branch is deleted too
   (it is in the target), after `pr` it stays for the pull request.

Then `delivered` (`delivery.finished` event; the report is written again with how it was delivered).

**Deciding again.** After `conflict` or `failed` (or `held`), `decide_delivery` may be sent again with
any available method; delivery starts over from `sync` (finished steps are safe to repeat: a merge
already in the run branch is not made twice, records already committed give `records: null`). Nothing
carries over from the earlier decision: `title`, `draft` and `comment` are taken from the new one
(`title` defaults again, `draft` to `[delivery] draft`). `by`, `decided_unix`, `comment`, `steps` and
`error` are replaced.

#### Commands

| `cmd` | Fields | Effect |
|---|---|---|
| `get_delivery` | `run?` (default the newest run) | → `delivery` (also while busy) |
| `decide_delivery` | `run?`, `decision` (`pr`, `merge`, `hold`), `title?` (default `nasaq: <plan title> (RUN-0003)`), `draft?` (bool, `pr` only), `comment?`, `by?` | Only a person (`user:<name>`, else `not_allowed`). From `awaiting`, `held`, `conflict` or `failed` (else `conflict`); an option that isn't available or an unknown `decision` → `failed` (input the engine refuses, as
elsewhere in this protocol); a run that isn't done or a delivery already `delivering`/`delivered` →
`conflict`. `hold` → `held` → `ok`. `pr` / `merge` → `ok`, then `delivery` messages until `delivered`, `conflict` or `failed`. Takes the run's lock (`busy` while another process advances or delivers it) |
| `get_run_report` | `run?` | → `run_report` (also while busy). Before the run's first end: `metrics: null`, `markdown: ""`, `path` set (the file it will be); no run → `error` (`failed`) |
| `get_review` | `brick`, `run?` | → `review`; records when this gate's review was first opened (also while busy). A brick with no gate waiting (any state) still gets `review` with `gate: null` and `opened_unix: null`, and nothing is recorded; a brick in no run → `error` (`failed`) |
| `list_reviews` | `day?` (`YYYY-MM-DD`, UTC; default every day), `limit?` (200) | → `reviews` (also while busy) |
| `decide_brick_gate` | as in M8, `gate` may be `approve_after`, `minutes?` (1 to 600) | As in M8; `approve` at `approve_after` → `done`; `send_back` → `rework` (an escape); `cancel` at `approve_after` → `error` `conflict` (the brick is merged already; `skip_brick` too). The decision is recorded with its minutes |
| `list_review_queue` | | → `review_queue`, now with `capacity` |

#### Messages

| `type` | Fields | When |
|---|---|---|
| `delivery` | `req?`, `run`, `delivery` (the full delivery object, or `null`), `change` (`opened`, `decided`, `step_started`, `step`, `held`, `delivered`, `conflict`, `failed`; absent in a reply), `step?` (the step beginning with `step_started`, the step that just ended with `step`) | Reply to `get_delivery`; also pushed as delivery moves |
| `run_report` | `req`, `run`, `metrics` (above, or `null` before the run ended), `markdown` (`report.md`, or `""`), `path` | Reply to `get_run_report` |
| `review` | `req`, `run`, `brick` (the brick run), `gate` (the gate waiting, or `null`), `contract`, `evidence` (the pack), `diff` (`diff.patch`), `capacity`, `opened_unix` | Reply to `get_review` |
| `reviews` | `req`, `items` (review records, newest first), `capacity` | Reply to `list_reviews` |
| `review_queue` | `req`, `items` (above), `capacity` | Reply to `list_review_queue` |
| `brick_gate` | as in M8, plus `review?`: `{ "minutes", "source", "estimate_min" }` for a decided gate | A B-gate opens or is decided |
| `run` | the run object now also has `delivery` and `planner` | As before |
| `run_send_back` | as in M9, plus `cost_usd` (the planner's call, or `null` when unpriced) | As before |

Events, besides M8's and M9's: `run.reflected`, `gate.opened` and `gate.decided` with `gate: "G4"`
(`run`, `options` / `decision`, `by`), `delivery.started` (`run`, `method`, `by`), `delivery.step`
(`run`, `step`, `ok`), `delivery.finished` (`run`, `method`, `status`, `merge`, `pr`), `review.recorded`
(`run`, `brick`, `gate`, `minutes`, `source`).

A waves run's G4 opening and auto-delivery happen in its host as it lets go of the run, so those
`delivery` messages go through the live log and carry `live_seq`, like the run's other messages.
`decide_delivery` on a finished run (single or waves; it has no host then) is done by the engine that
receives it: its `delivery` messages go only to that engine's front end and carry **no** `live_seq`.
Other front ends see the result with `get_delivery` (or the run object's `delivery`).

In a terminal: `nasaq deliver [RUN]` (the G4 card: report summary and options),
`nasaq deliver [RUN] --pr [--title …] [--draft]`, `nasaq deliver [RUN] --merge`,
`nasaq deliver [RUN] --hold`; `nasaq run report [RUN] [--json]`; `nasaq review` (the queue with
today's capacity), `nasaq review <brick>` (diff summary and evidence; `--diff` prints the patch),
`nasaq review <brick> --approve [--minutes N] [--comment …]`, `nasaq review <brick> --send-back "<note>" [--minutes N]`;
`nasaq brick show <brick>` (contract, attempts, gates, checks, verdict, evidence, metrics).

```jsonl
→ {"type":"verdict","run":"RUN-0004","brick":"1.1.1.1","attempt":1,"ok":true,"review":{"verdict":"pass","model":"anthropic:claude-sonnet-5-5","same_model":false},"next":"done"}
→ {"type":"brick_state","run":"RUN-0004","brick":"1.1.1.1","from":"verifying","to":"in_review","attempt":1,"unix":1766300200}
→ {"type":"brick_gate","run":"RUN-0004","brick":"1.1.1.1","gate":{"gate":"approve_after","status":"awaiting","source":"plan","reason":"a person approves the outcome after it is merged into the run branch","opened_unix":1766300200,"decisions":[]}}
← {"cmd":"get_review","brick":"1.1.1.1","req":"v1"}
→ {"type":"review","req":"v1","run":"RUN-0004","brick":{"brick":"1.1.1.1","state":"in_review","merge":"77ab02c1…","…":"every field"},"gate":{"gate":"approve_after","status":"awaiting"},"contract":{"id":"1.1.1.1"},"evidence":{"outcome":"passed"},"diff":"diff --git a/src/limit.rs …","capacity":{"day":"2026-12-22","minutes_per_day":90,"reviewed_today_min":0,"waiting_min":5,"left_min":90,"over":false},"opened_unix":1766300210}
← {"cmd":"decide_brick_gate","brick":"1.1.1.1","gate":"approve_after","decision":"approve","minutes":6,"req":"d1"}
→ {"type":"brick_gate","req":"d1","run":"RUN-0004","brick":"1.1.1.1","gate":{"gate":"approve_after","status":"approved","decisions":[{"decision":"approve","by":"user:local","minutes":6}]},"review":{"minutes":6,"source":"reported","estimate_min":5}}
→ {"type":"brick_state","run":"RUN-0004","brick":"1.1.1.1","from":"in_review","to":"done","attempt":1,"unix":1766300580}
→ {"type":"delivery","run":"RUN-0004","change":"opened","delivery":{"status":"awaiting","target":"main","branch":"nasaq/run-0004","options":[{"method":"pr","available":true,"recommended":true,"reason":"origin is on GitHub and gh is signed in"},{"method":"merge","available":true,"recommended":false,"reason":"merge nasaq/run-0004 into main in this folder"}],"hosting":{"remote":"origin","url":"https://github.com/org/shop.git","github":true,"gh":"signed_in"},"auto":{"enabled":false,"eligible":false,"reasons":["[delivery] auto is off"]},"method":null,"…":"every field"}}
→ {"type":"run","change":"finished","run":{"id":"RUN-0004","status":"done","delivery":{"status":"awaiting","…":"every field"},"…":"every field of the run"}}
← {"cmd":"get_run_report","req":"rr"}
→ {"type":"run_report","req":"rr","run":"RUN-0004","metrics":{"run_metrics":1,"totals":{"first_pass_yield":1.0,"cost_usd":0.04,"estimate_usd":0.05,"review_min":6,"estimate_review_min":5,"escape_rate":0.0,"…":"every field"},"…":"every field"},"markdown":"# RUN-0004: Login limits\n…","path":".nasaq/runs/RUN-0004/report.md"}
← {"cmd":"decide_delivery","decision":"pr","req":"g4"}
→ {"type":"ok","req":"g4","run":"RUN-0004"}
→ {"type":"delivery","run":"RUN-0004","change":"decided","delivery":{"status":"delivering","method":"pr","by":"user:local","…":"every field"}}
→ {"type":"delivery","run":"RUN-0004","change":"step_started","step":{"step":"sync","ok":true,"note":"","unix":1766300599},"delivery":{"…":"every field"}}
→ {"type":"delivery","run":"RUN-0004","change":"step","step":{"step":"sync","ok":true,"note":"main hasn't moved","unix":1766300600},"delivery":{"…":"every field"}}
→ {"type":"delivery","run":"RUN-0004","change":"step_started","step":{"step":"checks","ok":true,"note":"","unix":1766300603},"delivery":{"…":"every field"}}
→ {"type":"delivery","run":"RUN-0004","change":"step","step":{"step":"checks","ok":true,"note":"1 project check passed","unix":1766300604},"delivery":{"…":"every field"}}
→ {"type":"delivery","run":"RUN-0004","change":"step_started","step":{"step":"records","ok":true,"note":"","unix":1766300604},"delivery":{"…":"every field"}}
→ {"type":"delivery","run":"RUN-0004","change":"step","step":{"step":"records","ok":true,"note":"c3d4e5f6 nasaq: records of RUN-0004","unix":1766300605},"delivery":{"…":"every field"}}
→ {"type":"delivery","run":"RUN-0004","change":"step_started","step":{"step":"push","ok":true,"note":"","unix":1766300606},"delivery":{"…":"every field"}}
→ {"type":"delivery","run":"RUN-0004","change":"step","step":{"step":"push","ok":true,"note":"pushed nasaq/run-0004 to origin","unix":1766300607},"delivery":{"…":"every field"}}
→ {"type":"delivery","run":"RUN-0004","change":"step_started","step":{"step":"pr","ok":true,"note":"","unix":1766300608},"delivery":{"…":"every field"}}
→ {"type":"delivery","run":"RUN-0004","change":"step","step":{"step":"pr","ok":true,"note":"https://github.com/org/shop/pull/12","unix":1766300609},"delivery":{"…":"every field"}}
→ {"type":"delivery","run":"RUN-0004","change":"step_started","step":{"step":"prune","ok":true,"note":"","unix":1766300609},"delivery":{"…":"every field"}}
→ {"type":"delivery","run":"RUN-0004","change":"step","step":{"step":"prune","ok":true,"note":"1 worktree, 1 brick branch","unix":1766300610},"delivery":{"…":"every field"}}
→ {"type":"delivery","run":"RUN-0004","change":"delivered","delivery":{"status":"delivered","method":"pr","pr":{"number":12,"url":"https://github.com/org/shop/pull/12","title":"nasaq: Login limits (RUN-0004)","draft":false},"…":"every field"}}
```

(`"…"` marks fields left out of this example; on the wire every `delivery` message carries the whole
delivery object, and every message every field in the tables.)

### Hardening: the container tier, runs across days and notifications (M11)

M11 runs builders' commands and verifiers' checks inside the project's container when its
environment has one, lets a waves run work across UTC days paced by review capacity without a
person restarting it, and tells a person when a run needs them. Code decides all of it; no model is
asked. Rules and reasons: ADR 0028.

| Setting (`.nasaq/project.toml`) | Default | Meaning |
|---|---|---|
| `[container] egress` | `none` when `local_only = true` (forced), else `open` | The network of the brick's container: `none`, `open` or `allow` (below) |
| `[container] allow` | `[]` | Host names for `egress = "allow"` |
| `[container] fallback` | `host` | No container runtime answers: `host` runs the brick on the host tier and says so; `block` blocks the brick |
| `[defaults] notify` | inherits `config.json` `notify` (`on`) | OS notifications: `on`, `off`, or kinds separated by commas (`review,delivery`) |
| `[defaults] sound` | inherits `config.json` `sound` (`on`) | Interface sounds: `on` or `off` ([Sounds](#sounds)) |

#### The container tier

The tier in force is Al-Muassis's (pipeline.md §8.4: a person's choice in `env.toml`, else the highest
of `.nasaq/project.toml` `isolation`, `env.toml` and the MIMAR+ requirement). When it is `container`,
these run in a container, each command in its own short-lived one (`--rm`) from the project's image
(`[isolation] image`, else the image for its runtimes, as in `devcontainer.json`):

- the builder's `shell_run` commands, its self-checks;
- Al-Mudaqqiq's acceptance and project checks in the clean checkout (layer 1);
- G4's project checks on the run branch.

They don't: the file tools (they run in NASAQ, inside the brick's worktree and touch set, as
before), Git (NASAQ's checkpoint commits and merges), Hiraf capability scripts, and model calls.

**The container of one command:**

| | |
|---|---|
| Mounts | The brick's worktree (the builder) or its clean checkout (the verifier) at `/workspace`, read-write: the **only** project path inside. The project's cache volume (`nasaq-<project>-cache`) at `/cache`. Nothing else: not the project folder, other worktrees, your home folder, NASAQ's data or the Docker socket |
| Working folder | `/workspace/<cwd>` (`shell_run`'s `cwd`, else `/workspace`) |
| Shell | `sh -c` (bash where the image has it is up to the command) |
| User | Linux: your user and group ids (`--user`; Podman `--userns=keep-id`), so files the command writes stay yours; `HOME=/tmp`. Windows: Docker Desktop's default (files appear as yours) |
| Limits | `--security-opt no-new-privileges`, `--pids-limit 4096`, the command's time limit: at the limit the container is removed with everything in it |
| Names | `nasaq-<project>-<brick>-<n>`, labels `nasaq.project`, `nasaq.brick`, `nasaq.run` |

The worktree is **synced, not copied**: it is bind-mounted, so what a command writes is in the
worktree at once and NASAQ commits it as before. This works with Docker or Podman on Linux and with
Docker Desktop (WSL 2, Linux containers) on Windows, where the worktree in `%LOCALAPPDATA%` is shared
by Docker Desktop's file sharing. Git doesn't work inside the container (the worktree's `.git` points at
the project on the host); the builder is told so, and NASAQ commits for it. A script that deletes
or writes outside `/workspace` only reaches the container's own disposable files.

**Egress**, per brick at each attempt:

| `[container] egress` | Applied |
|---|---|
| `none` | `--network none`: no network at all |
| `open` | The runtime's default network |
| `allow` (with `allow = ["registry.npmjs.org", …]`) | A host allow-list where the runtime can enforce one. Docker and Podman can't filter by host name, so it is applied as `none`, and `reason` says so |

`local_only = true` always applies `none`; nothing can loosen it. The host tier doesn't limit the
network: `applied` is `open`, `reason` says so, and `wanted` is still the project's setting as
resolved above (`none`, `open` or `allow`, with `allow` listed), so a front end can show "wanted
none, got open" when a container project fell back to the host.

**Secrets** go in only for bricks whose MIMAR+ assignment lists the connection (`connections`): each
value of the connection becomes `<CONNECTION>_<FIELD>` (upper case, other characters `_`: `supabase`
`key` → `SUPABASE_KEY`), passed by name (`-e SUPABASE_KEY`) with the value only in the environment of
the `docker` process that starts the container. Never in arguments, files, images, volumes, logs,
prompts or evidence; hidden in command output. A brick that lists no connection gets none. On the
host tier commands still get no secrets (ADR 0027).

**No container runtime.** Docker, then Podman, must answer (`docker info`; Docker in Windows-containers
mode doesn't count). When neither does: with `fallback = "host"` the attempt runs on the host tier and
says so (`fallback` below); with `block` the brick is `blocked` with the reason.

**Commands ask on an unguarded host.** An attempt in `auto` mode (autonomy 3–4) that runs on the
host tier, on a computer whose OS write guard can't stop a script deleting outside the worktree
(Windows; Linux without Landlock), runs its commands as in `ask` mode: a `shell_run` command that no
allow rule covers asks a person (`build_step` `approval`, a `run_notice` of kind `approval`), and the
guard's checks apply as always. File tools keep `auto`: they write only inside the worktree and touch
set. `isolation.commands_ask` says why; it is `null` on the container tier, in `ask` mode and where
Landlock is enforced. This holds whether the project chose the host tier or fell back to it.

**A brick run** has `isolation`, set at each attempt before the builder starts (also in the evidence
pack as `isolation`):

```jsonc
"isolation": {
  "tier": "container",                // the tier the attempt runs in: host | container
  "wanted": "container",              // the tier in force for the project
  "engine": "docker",                 // docker | podman; null on the host tier
  "image": "mcr.microsoft.com/devcontainers/javascript-node:22",   // null on the host tier
  "workspace": "/workspace",          // null on the host tier
  "egress": { "wanted": "allow", "applied": "none", "allow": ["registry.npmjs.org"],
              "reason": "docker can't filter by host name: the network is off; set egress = \"open\" to allow it" },
  "secrets": ["SUPABASE_KEY", "SUPABASE_URL"],   // names only
  "fallback": null,                   // why a container attempt runs on the host: "no container runtime answers (docker, podman)"
  "commands_ask": null,               // set when an auto attempt's commands ask a person (below)
  "attempt": 2, "unix": 1766300100 }
```

| `type` | Fields | When |
|---|---|---|
| `brick_isolation` | `run`, `brick`, `attempt`, `isolation` (above) | Each attempt, right after its `brick_state` to `dispatched` and before the builder's first `build_step` (waves: in the live log). G4's checks are placed by the same rules but send no `brick_isolation` |

Order per attempt: `brick_state` (`→ dispatched`), then `brick_isolation`, then `build_step`s. With
`fallback = "block"` and no runtime, `brick_isolation` (with `fallback` set) comes before the
`brick_state` to `blocked`. The top-level `attempt` is always equal to `isolation.attempt`; it is
there for routing without opening `isolation`, and the record's is the one stored.

Events: `brick.isolation` (`run`, `brick`, `attempt`, `tier`, `wanted`, `egress`, `fallback`,
`commands_ask`).

#### Runs across days

A waves run goes on across UTC days, paced by review capacity (A29). When nothing can start and some
brick is held **only** because its review wouldn't fit what is left of today's `[review]
minutes_per_day`, the run waits for the next day: `status` `waiting`, `cycle.state` `next_day`,
`resume_unix` the next 00:00 UTC. Bricks that don't wait for a person never wait for the day; a
person deciding a gate in the meantime is applied at once as before (it may let something start).

The run object has `cycle` (`null` in a single run):

```jsonc
"cycle": {
  "state": "active",                 // active | next_day
  "day": "2026-12-22",               // the UTC day the run last worked on
  "days": 2,                         // UTC days on which the run worked
  "resume_unix": null,               // next_day: when the next UTC day starts
  "held": [],                        // next_day: the bricks waiting for review time
  "since_unix": 1766300000 }         // when the state was entered
```

**Telling the waits apart.** A run's `status` is `waiting` both at a person's gate and while it waits
for the next day; `wait` in the run object (every `run` message, `get_run`, `run_status`) says which:

| `wait` | Meaning |
|---|---|
| `null` | The run isn't waiting |
| `"person"` | It waits for a person: `waiting` lists the gates |
| `"next_day"` | It waits for the next UTC day: `cycle.resume_unix`, `cycle.held`; `waiting` may be empty, or list review gates already open that a person can still decide today |

**The review queue and the day.** `review_queue` items are gates that are open now; a brick held
for review time hasn't opened its gate yet, so it isn't an item. The bricks held are in the run's
`cycle.held`, and `capacity` (with `day`, the UTC day it counts) says how much of today is left. A
person can always decide an open item, also when the day's minutes are used.

**Resuming the next day.** While the engine service runs (`nasaq serve --socket`), it looks once a
minute at its registered projects for waves runs with no live host that are `next_day` with
`resume_unix` passed, or whose host died (its `host.json` is there, its process gone), and hosts
them. A run its host left on purpose (paused, or waiting for a person) isn't picked up by the minute
check; at the service's start every run left `running` or `paused` is hosted again, as before. The host turns the
day (`day`, `days + 1`, `state: active`), sends `run` with `change: "new_day"` and dispatches what fits
today's capacity. Nobody has to restart anything. Without the service, the next engine to start in
the folder, or any command for the run, does the same.

`run` messages have these `change` values as well: `next_day` (the run waits for the next day) and
`new_day`. Journal activity `cycle` (`state`, `day`, `resume_unix`). Events `run.next_day` (`run`,
`resume_unix`, `held`) and `run.new_day` (`run`, `day`, `days`).

#### Notifications

When a run needs a person, the process running it (its host for a waves run, the engine for a single
run) sends `run_notice` and, when notifications are on, shows an OS notification:

| `kind` | When |
|---|---|
| `gate` | An `approve_before` or `approve_after` gate opens |
| `review` | A `review` gate opens: the review queue has work |
| `approval` | A builder's action waits for approval (`ask` mode) |
| `budget` | The run's budget reaches 80 % or 100 % |
| `blocked` | A brick is `blocked` |
| `paused` | Code paused the run (repeated provider outages) |
| `review_day` | Today's review minutes are used: bricks wait for the next day |
| `delivery` | G4 opens: the run is ready to deliver |
| `finished` | The run ends `done` |
| `failed` | The run ends `blocked` or `failed` (`source: "run"`), or a delivery ends `conflict` or `failed` (`source: "delivery"`) |

Every run that ends `done` gets a `finished` notice, delivered or not; when G4 then opens for a
person, a `delivery` notice follows. A run whose delivery is automatic gets only `finished`.

| `type` | Fields | When |
|---|---|---|
| `run_notice` | `id`, `run`, `brick` (or `null`), `kind`, `source`, `title`, `body` (plain text, no secrets), `unix`, `os` (`shown`: handed to the OS; `off`: notifications are off or that kind isn't on; `unavailable`: this computer has no way to show one) | As above (waves: in the live log, with `live_seq`) |

- `id` is stable: `<run>:<kind>:<brick or ->:<n>`, where `n` is the `live_seq` of the message that
  caused it (waves) or its `unix` (single runs). A replayed live log sends the same line, so the
  same `id`; dedupe on it.
- `source` is the `type` of the message that caused it (`brick_gate`, `build_step`, `run_budget`,
  `brick_state`, `run`, `delivery`); for `failed` it tells a run from a delivery.
- `title` and `body` are English, written for the OS notification. A front end shows its own words
  in its own language from `kind`, `source`, `run` and `brick` (the stable key), and the run and brick
  for the details; it doesn't parse `title` or `body`.

OS notifications: on Windows a toast through Windows PowerShell (part of Windows); on Linux
`notify-send` when it is installed and a desktop session is there; elsewhere `unavailable`. They
never wait for anything, never ask for a key, and their failure never touches the run. Turn them
off or pick kinds with the `notify` setting (`get_settings` / `set_setting`, key `notify`: `on`,
`off`, or kinds separated by commas; `default` scope in `config.json`, `project` scope in
`.nasaq/project.toml` `[defaults] notify`). `NASAQ_NOTIFY=off` in a process's environment turns
them off for that process. `run_notice` is sent whatever the setting: front ends show it as they
like. Event `run.notice` (`id`, `run`, `brick`, `kind`, `os`).

The `notify` item of `settings` says what can be chosen and whether this computer can show one at
all, before any arrives:

```jsonc
{ "key": "notify", "default": "on", "project": null, "effective": "on",
  "choices": ["on", "off", "gate", "review", "approval", "budget", "blocked", "paused", "review_day", "delivery", "finished", "failed"],
  "os": "available",                  // available | unavailable | off (NASAQ_NOTIFY=off in the engine's environment)
  "os_reason": null }                 // unavailable: why ("notify-send isn't installed", "no desktop session")
```

`set_setting` takes `on`, `off`, or one or more kinds from `choices` (after `on`, `off`) separated by
commas; anything else is `invalid`.

In a terminal: `nasaq run status [RUN]` shows each brick's tier and the run's cycle;
`nasaq settings set notify off` turns OS notifications off.

```jsonl
→ {"type":"brick_isolation","run":"RUN-0005","brick":"1.1.1.1","attempt":1,"isolation":{"tier":"container","wanted":"container","engine":"docker","image":"mcr.microsoft.com/devcontainers/rust:1","workspace":"/workspace","egress":{"wanted":"none","applied":"none","allow":[],"reason":"the project is local-only"},"secrets":[],"fallback":null,"attempt":1,"unix":1766300100},"live_seq":12}
→ {"type":"run_notice","id":"RUN-0005:review:1.1.1.1:30","source":"brick_gate","run":"RUN-0005","brick":"1.1.1.1","kind":"review","title":"NASAQ · RUN-0005 needs a review","body":"1.1.1.1 The limiter waits for your review (about 5 min).","unix":1766300400,"os":"shown","live_seq":31}
→ {"type":"run","change":"next_day","run":{"id":"RUN-0005","status":"waiting","wait":"next_day","cycle":{"state":"next_day","day":"2026-12-22","days":1,"resume_unix":1766448000,"held":["1.1.1.2"],"since_unix":1766300500},"…":"every field of the run"},"live_seq":33}
→ {"type":"run_notice","id":"RUN-0005:review_day:-:33","source":"run","run":"RUN-0005","brick":null,"kind":"review_day","title":"NASAQ · RUN-0005 goes on tomorrow","body":"Today's 90 review minutes are used: 1 brick waits for 2026-12-23 00:00 UTC.","unix":1766300500,"os":"shown","live_seq":34}
→ {"type":"run","change":"new_day","run":{"id":"RUN-0005","status":"running","wait":null,"cycle":{"state":"active","day":"2026-12-23","days":2,"resume_unix":null,"held":[],"since_unix":1766448030},"…":"every field of the run"},"live_seq":35}
```

## Sounds

NASAQ has 16 gentle interface sounds (brand/sounds/, ADR 0031), embedded in the `nasaq` binary and
played with what the OS already has: `PlaySoundW` (winmm) on Windows; on Linux the first of
`pw-play`, `paplay` and `aplay` that is installed, when there is a desktop or audio session. Nothing
is installed, playing never waits, and a sound that can't play is never an error to the person.

| Id | Who plays it | When |
|---|---|---|
| `approval_needed` | the run's host; the terminal session | A brick or gate waits for the person (`run_notice` kind `gate`, `review`, `approval`); the session asks to allow an action |
| `run_complete` | the run's host | The run ends `done`, or is ready to deliver (`finished`, `delivery`) |
| `error` | the run's host; the terminal session | The run or its delivery failed (`failed`); a request failed |
| `warning` | the run's host | The budget reaches 80 % or 100 %, a brick is blocked, code paused the run (`budget`, `blocked`, `paused`) |
| `checkpoint` | the run's host | A brick is merged (`brick_state` to `done`) |
| `app_open` | front ends | The app or session opens |
| `send` | front ends | A message is sent |
| `agent_done` | front ends | A reply finishes after the request took at least 8 s (quick replies stay quiet) |
| `accept`, `discard` | front ends | The person allows or declines an action |
| `key_connected` | front ends | A provider key is added |
| `rewind` | front ends | A saved conversation is resumed |
| `toggle_on`, `toggle_off` | front ends | A setting is switched on or off |
| `click`, `agent_start` | — | Not used yet |

The run sounds come from the process that runs the run (the same one that sends `run_notice`), so
a front end never plays them itself; it plays only interaction sounds, by sending `sound`:

```jsonl
← {"cmd":"sound","name":"send","req":"s1"}
→ {"type":"sound","req":"s1","name":"send","result":"played","reason":null}
← {"cmd":"sound","name":"accept","req":"s2"}
→ {"type":"sound","req":"s2","name":"accept","result":"off","reason":"the sound setting is off"}
← {"cmd":"sound","name":"beep","req":"s3"}
→ {"type":"error","req":"s3","code":"failed","message":"unknown sound `beep` (accept, agent_done, …)"}
```

- `result`: `played` (handed to the OS), `off` (the setting is off, `NASAQ_SOUND=off` is in the
  engine's environment, or the same sound played less than 300 ms ago), `unavailable` (this computer
  has no player NASAQ can use, or the OS refused). `reason` says which, or is `null` for `played`.
- The engine never plays the same sound twice within 300 ms, so a front end needn't debounce.
- The setting: `get_settings` / `set_setting` key `sound`, `on` or `off`; `default` scope in
  `config.json` `sound`, `project` scope in `.nasaq/project.toml` `[defaults] sound`. In force: the
  project's, else the default, else `on`. `NASAQ_SOUND=off` (or `0`, `false`, `no`) in a process's
  environment turns sounds off for that process whatever the setting; tests and benchmarks set it.
- The `sound` item of `settings`:

```jsonc
{ "key": "sound", "default": "on", "project": null, "effective": "on", "choices": ["on", "off"],
  "os": "available",                  // available | unavailable | off (NASAQ_SOUND=off in the engine's environment)
  "os_reason": null }                 // unavailable: why ("none of pw-play, paplay or aplay is installed")
```

In a terminal: `nasaq settings set sound off` (every project) or `… --project`; `/sound` in a session.

## Defaults and projects

Settings have two layers. Your **defaults** apply to every project; a **project** either inherits
them or sets its own:

| What | Default | Project | How the layers combine |
|---|---|---|---|
| Instructions | `NASAQ.md` beside `config.json` | `NASAQ.md` (and AGENTS.md, CLAUDE.md) | Both are read, defaults first; the project's wins where they differ |
| Permission rules | `policy.toml` beside `config.json` | `.nasaq/policy.toml` | Rules add up (built-in, then default, then project); `[defaults] inherit = false` drops the default rules |
| Start mode | `policy.toml` `[defaults] mode` | `.nasaq/policy.toml` `[defaults] mode` | The project's wins; flags win over both |
| Provider and model | `config.json` default provider and its model | `.nasaq/project.toml` `[defaults] provider`, `model` | The project's wins; `--provider` / `--model` win over both |
| Role and route models | `config.json` `roles`, `routes`, `route_strategy` | `.nasaq/project.toml` `[roles]`, `[routes]`, `route_strategy` | The narrowest wins (`set_role`, `set_route`, `set_route_strategy`); unset routes are filled from the connected models (ADR 0021) |
| AI cost cap (`budget_cap`) | `config.json` `budget_cap_usd` (none when unset) | `.nasaq/project.toml` `[budget] ai_cost_usd_cap` | A request's budget, then the project's, then yours; with one, G2 can approve itself |
| Privacy (`cloud`: never, ask, allow) | `config.json` `capabilities.cloud` (`ask` when unset) | `.nasaq/project.toml` `[capabilities] cloud` | The project's wins. `ask` makes every call that sends data to a cloud service or model need approval, in any mode but bypass |
| Pinned methods, a model per model capability | `config.json` `capabilities.pins`, `capabilities.models` | `[capabilities.pins]`, `[capabilities.models]` | The project's wins, key by key |
| Sources sent to models (intake) | the privacy setting above | `.nasaq/project.toml` `[sources] cloud`, `max_pages_to_model` (40), `budget_usd` (1.00); top-level `local_only = true` | A request's `sources_cloud` wins, then `[sources] cloud`, then the privacy setting; `local_only` forces `never` |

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
