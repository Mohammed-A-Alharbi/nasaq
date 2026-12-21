# ADR 0012 — Structured output as a forced tool call, checked with JSON Schema

**Status:** accepted · 2026-12-20 · amended by [ADR 0019](0019-structured-output-without-forced-tool-choice.md)

## Context
Roles (pipeline.md §15) must return output that matches a schema (`mimar.v1`, the test role's
summary…), whatever model the owner picked for them. Providers offer different ways to ask for JSON:
OpenAI's `response_format: json_schema`, Gemini's `responseSchema`, Anthropic's tools, plain
"answer in JSON" prompts. Supporting each natively means a different code path per provider, and some
OpenAI-compatible endpoints (local servers, smaller providers) accept the field but ignore it.

## Decision
- The gateway's `ChatRequest` has `force_tool`. A role's output schema becomes the input schema of a
  single tool, and the request forces the model to call it: `tool_choice: {type: tool}` for
  Anthropic, `tool_choice: {type: function}` for OpenAI-compatible APIs. Every provider NASAQ supports
  can do this, so there is one path.
- The runner (`nasaq-roles`) never trusts the provider: it checks the arguments with JSON Schema
  (`jsonschema`, no network features). When they don't match, the errors go back to the model as the
  tool's result and it tries again, up to the role's `max_attempts` (3 by default). Tokens of every
  attempt are counted.
- A model that ignores `tool_choice` and answers in text is still accepted if the text is JSON that
  passes the check, so local models work when they can.

## Alternatives considered
- **Native JSON modes per provider.** Stronger guarantees on the providers that have them, but several
  code paths and silent gaps elsewhere. Can be added later as an optimisation behind the same
  `force_tool` request, since the schema check stays either way.
- **Prompt-only JSON.** Works everywhere but fails more often and gives no schema to the provider.

## Consequences
- Output validity is decided by NASAQ's check, the same for every model, so results stay comparable
  when the owner changes a role's model.
- Forced tool calls rule out Anthropic's extended thinking on those calls; roles that need it can
  choose another strategy later.
