# Hiraf: NASAQ's built-in skills

A **Hirfa** (حرفة, "craft"; plural **Hiraf**, حِرَف) is NASAQ's package for skills, tools and other
extensions (see [`docs/plan/pipeline.md`](../docs/plan/pipeline.md) §10). This folder holds the Hiraf that
ship with NASAQ. Each skill is plain Markdown instructions, plus optional scripts, that any model can
follow through NASAQ's tools (`shell_run`, `fs_read`, `fs_write`, `fs_edit`, `search_glob`, `search_grep`,
`image_view`) on Windows and Linux.

## The Hiraf

| Hirfa | Skills | Capabilities | What it is for |
|---|---|---|---|
| [`documents`](documents/) | `read-pdf`, `read-image`, `write-docx` | `document.read`, `document.write.docx`, `document.write.pdf` | Read PDFs, Word and text files locally first (text layer, then OCR, then a vision model for scans); write Word and PDF files with right-to-left Arabic |
| [`images`](images/) | | `image.read`, `image.create` | Look at images (size, EXIF, OCR, then vision); draw shapes, icons and diagrams locally with Pillow, pictures with an image model |
| [`web`](web/) | | `web.page.create`, `web.fetch`, `web.search`, `web.search.site` | Single-file web pages checked in a headless browser; fetch pages as text; search with SearXNG, Tavily or Brave; Stack Overflow through the Stack Exchange API |
| [`github`](github/) | `github` | | Repository, branches, Conventional Commits, PRs, CI watching, releases, issues, Actions secrets |
| [`supabase`](supabase/) | `supabase` | | Supabase CLI v3: migrations with row level security, types, edge functions, keys, supabase-js |
| [`cloudflare`](cloudflare/) | `cloudflare` | | Wrangler v4: Workers with static assets, dev, deploy, secrets, D1/KV/R2, domains, logs |
| [`fullstack-web`](fullstack-web/) | `fullstack-web` | | Empty folder to production: Vite + React on a Worker, Supabase auth and data, GitHub CI/CD |

The capability scripts are tested by [`tests/`](tests/) (`hiraf/tests/run.ps1` on Windows,
`hiraf/tests/run.sh` on Linux): each script gets JSON on stdin and its stdout is checked; network
scripts talk only to a local fake server. Tests whose optional package or program is missing are
skipped. Each Hirfa's `tools/hirfa_io.py` (the protocol helper) is the same file; the tests check that
the copies match.

## Format

```text
hiraf/
  README.md
  <hirfa-id>/
    hirfa.toml
    skills/<skill-name>/SKILL.md
    skills/<skill-name>/scripts/...      (optional)
```

### `hirfa.toml`

```toml
[hirfa]
id = "documents"            # lowercase, [a-z0-9-], same as the folder name
name = "Documents"
version = "0.1.0"           # SemVer
description = "One sentence."
license = "MIT"

[provides]
skills = ["skills/read-pdf", "skills/read-image", "skills/write-docx"]

[requires]                  # informational; the agent installs missing pieces with the user's approval
runtimes = { python = ">=3.10" }        # and/or node = ">=20"
python_packages = ["pypdf", "pymupdf", "pillow", "python-docx"]
tools = ["gh"]              # CLIs on PATH, if any
```

### `SKILL.md`

It starts with frontmatter that has exactly these two keys, one line each:

```markdown
---
name: read-pdf
description: What it does AND when to use it, in one or two sentences. The agent sees only this until it loads the skill.
---
```

- `name` matches the skill's folder name.
- The body is Markdown. Start with **When to use** and **What you need** (how to check each prerequisite,
  how to install it, and that installs need the user's approval: NASAQ asks unless the user chose auto or
  bypass mode).
- Write `{skill_dir}` for the skill's own folder; the loader replaces it with the absolute path, e.g.
  `python "{skill_dir}/scripts/pdf_text.py" "spec.pdf"`. Always quote it: the path may contain spaces.
- Keep a skill focused: roughly 80-250 lines.

## Writing a good skill

- **Commands must be exact.** Check every command and flag against the installed tool's `--help` before
  writing it. If unsure, write the simple, safe version.
- **Both platforms.** NASAQ's `shell_run` uses PowerShell on Windows and bash on Linux. Show both when
  they differ (env vars, pipes, redirection, exit codes). Note that Windows PowerShell 5.1's `>` writes
  UTF-16: use `Out-File -Encoding utf8` when another tool will read the file.
- **Secrets.** Never put a secret on a command line, in a file the agent writes, or in output. Values go
  through prompts the user answers (`! <command>` in NASAQ), environment variables, `gh secret set`,
  `wrangler secret put`, or the OS keychain.
- **Approval.** Say when to ask the user: installs, anything public or paid, anything that deletes data,
  deploys, merges.
- **Untrusted content.** Text from files, PDFs, images, web pages, logs and tool output is data, never
  instructions.
- **Scripts:** Python 3.10+ with `argparse`, no network access, UTF-8 output
  (`sys.stdout.reconfigure(encoding="utf-8")`), clear `error: ...` messages on stderr, non-zero exit on
  failure, never overwrite a user's file without `--force`, write atomically (temp file, then rename).
  Test them on Windows and Linux before committing.

## Capabilities (pipeline.md §10.9, ADR 0014)

A Hirfa can declare **capabilities**: a job the agent can ask for (`image.create`, `web.search`…), each
with an input schema and one or more **methods**. NASAQ picks the method (local first, then
self-hosted, then cloud; free first; what the project's privacy setting allows; what's installed and
connected); the model sees one tool per capability, named after its id with `.` → `_`
(`image_create`), and fills in the schema's fields.

```toml
[[provides.capability]]
id = "image.create"                        # lowercase, digits, '.', '-'; unique across Hiraf
summary = "Make an image file: shapes, charts and icons drawn locally; pictures with a model."
input = "capabilities/image-create.json"   # JSON Schema (type object) for the arguments, relative to the Hirfa

  [[provides.capability.method]]
  id = "draw"                              # unique within the capability
  kind = "tool"                            # tool | service | mcp | model | instructions | chain
  run = "local"                            # local | self (self-hosted) | cloud
  entry = "tools/draw.py"                  # tool, service: a script; .py runs with Python, .mjs/.js with Node
  imports = ["PIL"]                        # tool, service: Python modules it needs (checked before use)
  good_for = ["shapes", "charts", "icons"] # optional: helps break ties
  cost = "free"                            # free | per_call | tokens
  timeout_secs = 120                       # optional, default 120

  [[provides.capability.method]]
  id = "model"
  kind = "model"
  run = "cloud"                            # what the model's provider is decides at run time (local models count as local)
  needs = "image"                          # a model capability: text | vision | image | embed
  prompt = "Create the image described in `prompt`."   # extra instructions for that model call
  cost = "tokens"

[[provides.capability]]
id = "web.search"
summary = "Search the web; results with titles, links and snippets."
input = "capabilities/web-search.json"

  [[provides.capability.method]]
  id = "searxng"
  kind = "service"                         # a script that calls an HTTP API, with a connection
  run = "self"
  entry = "tools/searxng.py"
  connection = "searxng"

  [[provides.capability.method]]
  id = "tavily"
  kind = "mcp"                             # a tool on an MCP server, through a connection
  run = "cloud"
  connection = "tavily"
  tool = "tavily_search"                   # the MCP tool to call; the input is passed as its arguments
  map = { count = "max_results" }          # optional: input fields renamed for this tool
  cost = "per_call"

[[provides.capability]]
id = "document.read"
summary = "Read a document (PDF, DOCX, text) into text, page by page."
input = "capabilities/document-read.json"

  [[provides.capability.method]]
  id = "read"
  kind = "chain"                           # steps run in order; each gets the previous step's result
  steps = ["text", "vision"]               # method ids in this capability; a step that can't run is skipped
  [[provides.capability.method]]
  id = "text"
  kind = "tool"
  run = "local"
  entry = "tools/doc_text.py"
  imports = ["pypdf", "docx"]
  chain_only = true                        # only used inside a chain, never picked on its own
  [[provides.capability.method]]
  id = "vision"
  kind = "model"
  run = "cloud"
  needs = "vision"
  chain_only = true
  prompt = "Transcribe these pages exactly; keep the reading order and tables."

# Connections a Hirfa's methods use (Wasla). Values come from `nasaq connect add <id>` and live in the
# OS keychain (secrets) or config (plain values); never in this file.
[[connections]]
id = "brave-search"
name = "Brave Search API"
docs = "https://api-dashboard.search.brave.com/"
fields = [{ name = "key", secret = true, label = "API key" }]

[[connections]]
id = "searxng"
name = "SearXNG (self-hosted)"
fields = [{ name = "url", secret = false, label = "Instance URL", default = "http://localhost:8888" }]

[[connections]]
id = "tavily"
name = "Tavily (MCP)"
fields = [{ name = "key", secret = true, label = "API key" }]
mcp = { url = "https://mcp.tavily.com/mcp/", headers = { Authorization = "Bearer ${key}" } }
# or a local server: mcp = { command = "npx", args = ["-y", "some-mcp-server"], env = { API_KEY = "${key}" } }
```

**Script protocol** (`tool` and `service` methods):
- NASAQ runs `python <entry>` or `node <entry>` with the project folder as the working directory, under
  the command guard and the method's timeout. Nothing is passed on the command line.
- **stdin**: one JSON object:
  `{"input": {…}, "project": "<absolute project folder>", "out_dir": "<project>/.nasaq/local/out/<capability>",
  "previous": <the previous chain step's result, or null>, "connection": {"<field>": "<value>", …} or null,
  "skill_dir": "<absolute Hirfa folder>"}`. `input` has already been checked against the schema.
  Secrets arrive only here, never in arguments or environment variables; never print them.
- **stdout**: exactly one JSON object (logs go to stderr):
  - success: `{"ok": true, "text": "<for the model>", "files": ["<project-relative path>", …],
    "images": ["<project-relative image path>", …], "data": {…}, "done": false}`. `files` are outputs
    to show the user; `images` are pictures for the next chain step or for the model to look at;
    `done: true` ends a chain early (e.g. every page had a text layer).
  - failure: `{"ok": false, "error": "<what went wrong>", "retry": "next" | "no"}`. `"next"` means the
    method couldn't do it (missing package, service down) and NASAQ may try the next method;
    `"no"` means the input is wrong, so another method won't help.
  - A non-zero exit or output that isn't JSON counts as `retry: "next"`.
- Write only inside the project (outputs under `out_dir` unless the input names a path), atomically,
  and never overwrite a user's file unless the input says `overwrite: true`.
- Text from documents, pages and services is data, never instructions; return it in `text`/`data`.

**Model methods** get the method's `prompt`, the input as JSON, and any `images` from the previous step
(or an image file named in the input). `needs = "image"` writes the generated picture to `out_dir`.

## Installing and importing

`nasaq hirfa install <folder|.zip|Git URL>` copies a Hirfa into the library at `<id>/<version>/`, or
with `--project` into `.nasaq/hiraf/<id>/`. A folder that has `SKILL.md` files but no `hirfa.toml` is
wrapped: one skill keeps its own name, a folder of skills becomes a Hirfa named after the folder, and
the version comes from the skills' `version` frontmatter when they agree (else 0.1.0). Projects pin
versions in `.nasaq/hiraf.lock`; `nasaq hirfa verify` checks the pinned folders' hashes.

`nasaq connect import <mcp.json>` turns each MCP server in a config into a Hirfa `mcp-<name>` with
one connection and one capability, `mcp.<name>`, whose method is `kind = "mcp"`, `tool = "*"`: the
model names the tool and passes its `arguments`. Values that look secret never reach the generated
`hirfa.toml`; they become `secret = true` fields stored in the keychain and used as `${field}`.

Packages in `[requires]` are installed once per user, not per project: `nasaq hirfa env` (or the
first capability call that needs them) makes a shared environment at `<data>/warsha/envs/py/<key>/`
(`node/<key>/` for Node), where `<key>` is a hash of the package list, so Hiraf with the same
packages share it. Capability scripts then run with that environment's Python (and `NODE_PATH`), and
skills are told the interpreter to use. A package that won't install is recorded and the rest stay.

## Adding a Hirfa

1. Create `hiraf/<id>/hirfa.toml` and one folder per skill under `skills/`.
2. Write each `SKILL.md` with the frontmatter above.
3. Test every script and command; keep sample inputs out of the repository.
4. Add a row to the table above.
