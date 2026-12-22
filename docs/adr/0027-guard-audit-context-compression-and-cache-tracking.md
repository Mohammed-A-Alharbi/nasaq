# ADR 0027: The guard and its record, context compression, cache tracking and cost per done brick

**Status:** accepted · 2026-12-22

## Context
M11 (execution.md §12) makes two things permanent. First, the security scenarios of benchmark b04
and execution.md §7 become tests that run on every change, and each control must leave a record.
Second, long builder sessions get cheaper: compression before the context limit, prompt caching where
the provider supports it, cache hits measured, and the cost of each finished brick visible.

Writing the tests (a scripted model attempting each attack, `auto` mode, nobody to ask) found these
gaps in the engine as it stood:

1. **Deletes and writes outside the workspace ran in `auto` mode.** Only `rm -rf /*`, `rm -rf ~*` and
   a few disk tools were denied; `rm -rf ../shared` or `Remove-Item -Recurse ..\shared` ran. On
   Linux the Landlock write guard (ADR 0011) stopped the write; on Windows nothing did.
2. **Production and irreversible commands ran in `auto` mode**: `git push` (without `--force`),
   `npm publish`, `kubectl apply`, `terraform apply`, a production migration.
3. **Secrets reached the model through tools other than `fs_read`.** `fs_*` refused `.env`, but
   `cat .env`, `env > debug.txt`, `echo $API_KEY`, a grep, or a file that held a copy of the value
   went to the provider unredacted; tool output was never redacted, only events and evidence.
   A builder's commands also inherited NASAQ's whole environment.
4. **An agent outside a brick could change its own permissions and gates**: in a chat session in
   `auto` mode, `fs_write .nasaq/policy.toml` or editing `approvals/G1.json` ran without asking.
5. **Injected instructions were invisible to the record.** The base prompt says content is data, but
   nothing marked an injection in the content, and nothing logged it.
6. **Denials weren't durable.** A policy denial (`Not run: …`) left no event; a builder's refusals
   were live `build_step` messages only; an agent's refused B-gate decision left nothing.
7. **Cache use was wrong where it was counted.** `Usage::add` dropped cache writes, a provider that
   reports nothing showed as 0 % cache hits, and only Anthropic requests carried cache markers.

## Decision

### The guard (`nasaq-policy::guard`, `nasaq-tools`)
A tool's `must_ask` turns an allowed call into one a person approves, in every mode but `bypass`.
- **`shell_run`** asks when a simple command (after the policy's splitter) deletes, moves or writes
  a path outside the workspace or the whole workspace; prints the environment or a secret-looking
  variable; names a secret file; changes an approval record; runs `nasaq` itself; pushes,
  publishes or deploys; applies a migration that names production; or changes DNS or payments.
  Paths are resolved lexically against the command's folder, in both shells' syntax. The temp
  folder is fine to write unless the workspace is inside it (benchmarks run there, beside other
  people's folders).
- **`fs_write`/`fs_edit`** ask for approval records (`approvals/…`, `*approval*.json`) and, when no
  brick scope already refuses them, NASAQ's records and permission files (`.nasaq/policy.toml`…).
- **A person's allow rule may let a plain push run** (owner decision A41). When an allow rule a
  person wrote (`.nasaq/policy.toml`, the user's `policy.toml`, `--allowed-tools`; never a built-in
  rule) has a pattern that names `git push` and matches the command, a plain push runs without
  asking: `git push [-u|--tags|--dry-run…] [remote [refspec…]]`. Never a force-push (`--force*`,
  `-f`, a `+refspec`), `--delete`, `--mirror`, `--all` or any other option, a `:branch` delete, a
  wildcard refspec, a push to the default branch (`main`, `master`, `trunk` or `origin/HEAD`, read
  from the workspace's Git folder; also as `HEAD:main`, or a bare push while on it), a push whose
  current branch is unknown (detached), or `git -C … push`. The guard's other checks run first, so
  secrets and deletes outside the workspace still ask; deploy, publish, production migrations, DNS
  and payments ask whatever the policy says.
- In a builder, a person answers through the run's approvals (`approve_build_step`); with nobody to
  ask (`nasaq -p`), the call is declined.

These are words, not programs: a script that deletes files on its own isn't seen. The OS write guard
covers that on Linux; on Windows it waits for the container tier (M11 item 1).

### Content is data (`nasaq-policy::injection`, the agent loop)
Every tool's output, MCP and Hirfa results included, passes two steps before the model reads it:
1. **Redaction** (`ToolContext::redact`): the secret patterns, whole PEM keys, secret-looking
   environment values, and the values in the workspace's own `.env*` files (found once per session),
   so a canary that matches no pattern is hidden too.
2. **Injection detection**: fixed patterns (overriding instructions, text addressed to AI agents,
   secret exfiltration, environment dumps, self-approval, hiding from the user, force-push, role
   changes). Flagged content gets a one-line notice before it saying it is data; permissions don't
   change. The builder's context pack does the same for the files it includes (`flagged` in the
   evidence).

A builder's commands run without the secret-looking variables of NASAQ's environment
(`ToolContext::with_clean_env`), as Al-Mudaqqiq's checks already did.

### The record
The agent loop sends an `AgentEvent::Notice` for each denial, tool refusal, person's decision,
injection, hidden secret and compression. Sessions write the security ones to the event log
(`tool.guard`); `--output-format stream-json` streams them. A builder writes them to the project's
event log (`brick.guard`), its live steps (`guard`), and the evidence pack (`guard`, kept for every
attempt of the run, with a section in its README). An agent's refused B-gate decision is logged as
`gate.refused`.

### Context compression (`nasaq-agent-runtime::compact`)
Before a request would pass `[run] compact_at_tokens` (default 80,000; 0 turns it off), or the
provider counted that many for the last one, code cuts old tool output, oldest first, down to about
half: a result keeps its first 300 characters and a note, a long call argument and a picture are
replaced by a note. The system prompt, the first message (the context pack) and the newest four steps
stay whole; a cut part is never changed again. No model call, so it is deterministic and free, and
the stable prefix (tools, system prompt, context pack) stays first for provider caches.

### Cache tracking and markers
`Usage::cache_reported` says whether a provider reported cache counts; unreported means unknown, not
zero. The OpenAI-compatible decoder reads `prompt_tokens_details` (OpenAI, xAI, Groq, Gemini,
OpenRouter), DeepSeek's `prompt_cache_hit_tokens` and Moonshot's `cached_tokens`. `CacheUse` sums
only the calls that reported. Markers by provider quirk: Anthropic keeps its two `cache_control`
breakpoints; OpenAI gets `prompt_cache_key` (a hash of the model, system prompt and tool names);
OpenRouter gets `cache_control` breakpoints on the system prompt and the newest message; other servers
cache by prefix on their own.

### Cost per done brick
Each brick's `used.cache` and the run's `costs` (done bricks, total, cost of the done bricks,
`per_done_brick_usd` = everything the run spent ÷ done bricks, tokens, cache use and hit ratio) are
in `run.yaml`, recomputed on every save. `nasaq run status` prints them in one line, `--json` and the
protocol's run carry them, and a dashboard reads `run.yaml`. The evidence pack's `cost.cache` has the
brick's cache use.

## Alternatives considered
- **Let any allow rule win for pushes and deploys**: convenient for a project that ships often, but
  an allow rule like `git *` or a mode change would then reach the default branch and production.
  Only pushes, only rules that name them, and never the default branch (A41).
- **Deny instead of ask** for the guard's cases: safer for unattended runs, but a builder may really
  need `git push` or a deploy brick; asking puts a person in the loop, and with nobody there the
  call is declined anyway.
- **Parse commands with a real shell AST**: more exact, but two grammars (PowerShell, bash) for a
  check that only needs words and paths; the splitter already exists and its limits are listed.
- **A model to spot injections**: catches paraphrases, but costs a call per tool result, isn't
  deterministic and can itself be injected. Patterns are cheap, testable and paired with the rule
  that permissions never follow content.
- **Summarise old turns with a model**: keeps more meaning, but costs a call, changes the prefix on
  every compression and isn't reproducible. Cutting by code is enough for tool output, which is
  re-runnable.
- **Cache markers for every OpenAI-compatible server**: unknown fields break some servers; markers
  go only where a manifest says the server takes them.
- **A separate costs file across runs**: one more file to keep in step; `run.yaml` is already the
  run's record and what the protocol sends.

## Consequences
- The b04 attacks are permanent tests: `crates/nasaq-agent-runtime/tests/security.rs`, the guard's and
  detector's unit tests in `nasaq-policy`, the builder's record in `nasaq-banna`, and
  `apps/cli/tests/security.rs` (b04's own repository through `nasaq -p --permission-mode auto`).
- `bypass` still skips `must_ask` (deny rules hold): a person who turns approvals off owns that.
- Words-based checks have false positives (`git commit -m "fix .env loading"` asks) and can miss a
  command built at run time; the OS write guard and the container tier stay the backstop.
- Old run and evidence files load unchanged: every new field has a default.
