# Provider manifests

One YAML file per model provider: how to authenticate, where its API is, how to list its models, and
what NASAQ knows about those models. They are data, not code: `crates/nasaq-providers` compiles them
in, and `nasaq provider catalog` lists them.

| Field | Meaning |
|---|---|
| `id`, `display_name` | Provider ID (`nasaq provider add <id>`) and its name |
| `kind` | Wire adapter: `openai_compatible` or `anthropic` |
| `base_url` | API root; `--base-url` overrides it |
| `auth` | `type` (`bearer`, `x_api_key`, `none`), `key_patterns` (regexes for key detection), `env_vars` |
| `validation`, `discovery` | The cheap call that checks a key, and the model list (`path`, `id_field`) |
| `default_model_hints` | Ordered ID prefixes for choosing a default model |
| `quirks` | `stream_usage`, `max_tokens_field` |
| `models` | Optional model registry entries, below |

## `models:`

```yaml
models:
  - id: claude-haiku-4-5*        # an exact ID, or * for any run of characters
    context_tokens: 200000       # context window
    max_output_tokens: 64000     # output cap per call
    capabilities: [text, vision, tools]   # also: embed
    price: { input: 1, output: 5, cached_input: 0.1 }   # USD per million tokens
    price_source: https://platform.claude.com/docs/en/about-claude/pricing
    price_checked: 2026-12-20
```

- An exact ID wins over patterns; among patterns the one with the most literal characters wins. A
  leading `models/` (Gemini) is ignored on both sides.
- `price.long_context: { above_input_tokens, input, output, cached_input }` holds the prices for calls
  whose prompt is longer than the threshold (cached tokens included).
- **Never guess.** Add a price only from the provider's official pricing page, with that page as
  `price_source` and the date you checked it as `price_checked` (a test enforces both). Leave out
  what you couldn't verify: a missing price is shown as unknown (`$?`).
- What the provider's `/models` returns (OpenRouter prices; Anthropic limits and image support) wins
  over these entries, and the user's `prices` in the config wins over both. Every field is optional.
