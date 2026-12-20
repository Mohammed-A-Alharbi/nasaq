# نَسَق · NASAQ

A model-independent agent engineering platform: Rust core, Flutter desktop, `nasaq` CLI.
Full design: [docs/architecture/NASAQ_Architecture_Plan.md](docs/architecture/NASAQ_Architecture_Plan.md).

## Status: Phase 1 (working coding agent in the CLI)

| Done | Next |
|---|---|
| Cargo workspace (Rust 2024) | Session persistence, resume, fork (SQLite) |
| Provider manifests (`providers/*.yaml`) + key detection | Checkpoints (shadow Git) + rewind |
| Keys in the OS keychain; only a fingerprint on disk | Sandboxing v1 (Job Objects) |
| Streaming gateway with tool calls: OpenAI-compatible + native Anthropic | `nasaqd` daemon + gRPC |
| Agent loop: tools, approvals, retries, repeated-failure breaker | Flutter desktop shell (RTL, ar/en) |
| Tools: `fs_read/write/edit`, `search_glob/grep`, `shell_run`, `todo_write` | Spend caps, cost tracking |
| Policy engine: plan/ask/auto, `.nasaq/policy.toml`, chained-command checks | Steering mid-turn, `ask_user` |
| `NASAQ.md` / `AGENTS.md` / `CLAUDE.md` loaded as project instructions | |

## Quick start

```powershell
cargo build --release
.\target\release\nasaq provider add        # paste any key; the provider is detected
.\target\release\nasaq -p "Hello"          # one-shot
.\target\release\nasaq                     # interactive coding session in the current folder
```

Modes: `--mode plan` (read-only, proposes a plan), `--mode ask` (default: approve file changes
and commands), `--mode auto` (runs within policy). Switch inside a session with `/mode`.
Per-repo rules live in `.nasaq/policy.toml` (see this repo's own for an example).

Other commands:

```powershell
nasaq provider catalog                     # providers NASAQ knows
nasaq provider add ollama                  # local, no key
nasaq provider add --base-url https://my-host/v1 --name mine
nasaq provider add --from-env              # import $OPENROUTER_API_KEY etc.
nasaq provider list | models | default <name> --model <id> | remove <name>
nasaq -p "Hi" --output-format stream-json  # JSON event stream for scripts/CI
nasaq doctor
```

Adding an OpenAI-compatible provider = adding a YAML file in `providers/` and listing it in
`crates/nasaq-providers/src/lib.rs` (`BUILTIN`).

## Layout

```text
apps/cli/                  nasaq binary
crates/nasaq-domain/       value types (no I/O)
crates/nasaq-providers/    manifests, key detection, validation, discovery
crates/nasaq-secrets/      OS keychain, fingerprints, redaction
crates/nasaq-model-gateway/ streaming adapters, SSE, tool-call normalization
crates/nasaq-policy/       allow/ask/deny rules, modes, command splitting
crates/nasaq-tools/        built-in tools, workspace path confinement
crates/nasaq-agent-runtime/ turn loop, approvals, system prompt
providers/                 provider manifests (data, not code)
docs/                      architecture plan, ADRs
```

## Develop

```powershell
cargo test --workspace
$env:NASAQ_CONFIG = "$env:TEMP\nasaq-dev.json"   # use a throwaway config
```
