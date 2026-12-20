# Hiraf: NASAQ's built-in skills

A **Hirfa** (حرفة, "craft"; plural **Hiraf**, حِرَف) is NASAQ's package for skills, tools and other
extensions (see [`docs/plan/pipeline.md`](../docs/plan/pipeline.md) §10). This folder holds the Hiraf that
ship with NASAQ. Each skill is plain Markdown instructions, plus optional scripts, that any model can
follow through NASAQ's tools (`shell_run`, `fs_read`, `fs_write`, `fs_edit`, `search_glob`, `search_grep`,
`image_view`) on Windows and Linux.

## The Hiraf

| Hirfa | Skills | What it is for |
|---|---|---|
| [`documents`](documents/) | `read-pdf`, `read-image`, `write-docx` | Read PDFs and images locally first (text, OCR, renders for `image_view`); write Word files with right-to-left Arabic |
| [`github`](github/) | `github` | Repository, branches, Conventional Commits, PRs, CI watching, releases, issues, Actions secrets |
| [`supabase`](supabase/) | `supabase` | Supabase CLI v3: migrations with row level security, types, edge functions, keys, supabase-js |
| [`cloudflare`](cloudflare/) | `cloudflare` | Wrangler v4: Workers with static assets, dev, deploy, secrets, D1/KV/R2, domains, logs |
| [`fullstack-web`](fullstack-web/) | `fullstack-web` | Empty folder to production: Vite + React on a Worker, Supabase auth and data, GitHub CI/CD |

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

## Adding a Hirfa

1. Create `hiraf/<id>/hirfa.toml` and one folder per skill under `skills/`.
2. Write each `SKILL.md` with the frontmatter above.
3. Test every script and command; keep sample inputs out of the repository.
4. Add a row to the table above.
