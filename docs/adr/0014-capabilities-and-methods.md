# ADR 0014 — Skills declare capabilities and methods; code picks the method

**Status:** accepted · 2026-12-20

## Context
The owner wants every skill to work with whatever model they pick, and not to send work to a model
when a script or a local library can do it ("create a white circle on a green background doesn't need
a model, it needs a Python skill"). Some jobs need a third-party service (web search), some run
locally (reading a PDF's text layer), and some are split between the two (a scanned PDF: local text
where there is a text layer, a vision model for the rest). Today a skill is a `SKILL.md` that the model
reads and then drives with general tools (`shell_run` with the right script and flags). Strong models
manage that; small and local models often don't. Skills are also found by name, so NASAQ can't ask
"what can create an image here?" or prefer a free local method over a paid cloud one.

## Decision
- A Hirfa declares **capabilities** (`image.create`, `web.search`, `document.read`…), each with an
  input JSON Schema and one or more **methods**: `tool` (a script with a typed input), `instructions`
  (a `SKILL.md`), `service` (HTTP through a Wasla connection), `mcp` (a tool on an MCP server), `model`
  (a model *capability* such as `vision` or `image`, never a model name), or `chain` (methods in
  sequence over parts of the job). Format and catalog: pipeline.md §10.9.
- **Code picks the method**, not the model: drop methods that can't run (runtime, package,
  connection, model capability, privacy setting, permissions), prefer local → self-hosted → cloud and
  free → paid, then the Hirfa's order; the owner can pin a method per capability, globally or per
  project. A failed method falls through to the next when the failure is the method's, and every
  choice is recorded with the reasons others were skipped.
- The model sees **one typed tool per capability** with that schema, so it fills in fields instead of
  composing command lines. `SKILL.md` stays for detail and for capabilities that are pure
  instructions.
- The model registry gets an `image` capability (image generation) beside `text`, `vision`, `embed`.

## Alternatives considered
- **Skills as instructions only** (today). Simple and portable, but weak models misuse scripts, there's
  no way to prefer local or free methods, and search-type skills can't switch provider.
- **One skill per provider** (`brave-search`, `tavily-search`…). The model has to choose between
  near-duplicates and knows nothing about cost or privacy; switching provider means changing prompts.
- **Let the model pick the method.** Spends tokens on a decision code can make from facts (what's
  installed, connected, allowed, and its cost), and can't enforce privacy.

## Consequences
- `hirfa.toml` grows `[[provides.capability]]`; the existing `skills = […]` keeps working (each skill
  is an `instructions` method of an implied capability).
- `nasaq-warsha` needs a capability index and the method picker; the tool host needs typed script
  tools; Wasla (M2) provides the service and MCP connections; the gateway needs image generation for
  `model: image`.
- The built-in Hiraf are rewritten as capabilities (documents, images, web), and new ones are added for
  search, web pages, PDF writing and image creation.
