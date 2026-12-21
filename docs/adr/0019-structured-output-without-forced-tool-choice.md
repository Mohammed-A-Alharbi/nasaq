# ADR 0019 — Structured output on models that refuse a forced tool call

**Status:** accepted · 2026-12-21 · amends [ADR 0012](0012-structured-output-as-a-forced-tool-call.md)

## Context
ADR 0012 makes a role answer by calling one tool whose input schema is the role's output schema,
forced with `tool_choice`. Newer Anthropic models (Claude Opus 5.5, Sonnet 5.5, Fable 5.1 and 5.2,
Mythos 5.1 and 5.2) answer a forced `tool_choice` (`any` or `tool`) with HTTP 400, and their
thinking can't be turned off. The owner may bind Opus 5.5 to Al-Mukhattit, so the planner has to
work there. Anthropic's options are `tool_choice: auto` with the tool and an instruction (optionally
`strict: true`), or structured outputs (`output_config.format`). Other providers (OpenAI-compatible,
Ollama) must keep working as before.

## Decision
- A provider manifest marks a model `forced_tool_choice: false` when it refuses forced tool calls;
  `providers/anthropic.yaml` marks the six models above. For those, the role runner sends the tool
  with `tool_choice` left out (`auto`) and the system prompt says to answer only by calling it.
- For a model the manifest doesn't know, the runner still forces the tool; if the answer is a 400
  that names `tool_choice`, it asks once more with `auto` (that refusal doesn't count as an attempt).
- The runner checks every answer with JSON Schema, as before. With `auto` the model may answer in
  text: JSON in the text (whole, fenced or between the outermost braces) is taken as the answer;
  no call and no JSON is a rejected attempt with feedback.
- On Anthropic, a rejected answer goes back as one new user turn that quotes the earlier answer and
  lists the errors, instead of replaying the assistant's tool call. Nothing of the model's turn is
  replayed, so its thinking blocks never have to be sent back. OpenAI-compatible providers keep the
  tool-call/tool-result replay.
- Small models sometimes put a nested value in a tool call as JSON text inside a string (Haiku 5.5
  does it with the planner's pillars). The runner parses such strings back, dropping a bracket
  closed too early where that makes it parse; if it still can't, the next attempt asks for the
  object as JSON in a text answer with no tool, which these models write correctly.
- An answer cut off at `max_tokens` (thinking counts toward it) gets the errors plus "cut off", and
  the retry asks for twice the tokens, up to the model's `max_output_tokens` (at most 64,000).

## Alternatives considered
- **`strict: true` on the tool**: guarantees the schema, but strict schemas allow no `minLength`,
  `minimum`, `pattern`-heavy or recursive shapes, need `additionalProperties: false` everywhere,
  and the planner's schema would have to be rewritten for one provider. Local validation already
  catches what strict mode would.
- **`output_config.format`** (structured outputs): the same schema limits, a second code path only
  for Anthropic, and the answer is text, not a tool call, so the runner's tool path wouldn't be
  shared with other providers.
- **Turning thinking off to keep forcing**: not possible on these models.

## Consequences
- Every role, not only the planner, works on these models; nothing changes for OpenAI-compatible
  and Ollama providers or for models that accept forcing (Haiku 5.5 is still forced).
- A model that ignores the instruction costs a retry; the planner's own fix rounds come on top.
- When Anthropic adds more such models, a line in the manifest (or the 400 fallback) covers them.
