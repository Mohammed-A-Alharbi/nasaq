# Engine protocol: `nasaq serve --stdio` (v1)

How a front end (the desktop app today, `nasaqd` clients later) drives the NASAQ engine. The front end
starts one engine process per open project folder and talks to it with **JSON Lines over stdin/stdout**:
one JSON object per line, UTF-8, `\n` line endings. stderr is free-form log text, never protocol.

```text
desktop app ──stdin (commands)──► nasaq serve --stdio -C <project folder>
            ◄─stdout (messages)──
```

This is the first form of `nasaqd` (pipeline.md §3.4): the same engine as the terminal app, so a
feature added to the engine shows up in both. Later the same messages travel over a named pipe
(Windows) or a Unix socket (Linux) to a long-running daemon.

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
| `usage` | `input_tokens`, `output_tokens` (this conversation so far) | After each request |
| `retry` | `attempt`, `wait_secs`, `error` | Rate limit or network retry |
| `approval` | `id`, `tool`, `subject`, `reason` | The engine waits for an `approve` with this `id` |
| `request_finished` | `outcome` (`completed`, `max_turns`, `repeated_failure`, `failed`, `stopped`), `error` (if failed), `input_tokens`, `output_tokens`, `ms` | A request ends |
| `conversations` | `req`, `items`: `[{"id","title","updated_unix","requests"}]` | Reply to `list_conversations` |
| `history` | `conversation`, `messages`: `[{"role":"user"|"assistant","text","tools":[{"tool","subject","ok"}]}]` (an assistant message's tools ran after its text) | After `resume`, followed by `state` with the `req` |
| `providers` | `req`, `items`: `[{"name","kind","default_model","is_default"}]` | Reply to `list_providers` |
| `models` | `req`, `provider`, `items`: `["id", …]` | Reply to `list_models` |
| `skills` | `req`, `items`: `[{"name","hirfa","description","source"}]` | Reply to `list_skills` |
| `rules` | `req`, `items`: `[{"kind","name","path","exists","truncated"}]`; `kind` is `instructions` (NASAQ.md, AGENTS.md, CLAUDE.md, all read when present), `policy` (`.nasaq/policy.toml`) or `project` (`.nasaq/project.toml`); `truncated`: longer than the agent reads | Reply to `list_rules` |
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
| `check_policy` | `text` | → `ok`, or `error` with what's wrong in these permission rules (also while busy). Front ends check before saving `policy.toml` |
| `events` | `after` (seq, default 0), `limit` (default 200) | → `events` |
| `shutdown` | | Saves and exits |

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
