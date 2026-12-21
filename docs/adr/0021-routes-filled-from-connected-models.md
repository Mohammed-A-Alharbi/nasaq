# ADR 0021 — Routes the user hasn't set are filled from the models they have

**Status:** accepted · 2026-12-21

## Context
Roles and bricks pick a model through routes: `fast`, `balanced` and `smart` (pipeline.md §15.1).
Until now a route did nothing until the user pointed it at a model, so with no routes set every role
and every brick fell back to the default model, and Al-Muwazzi's verifier ran on the same model as
the work (A18). NASAQ must work the same way whatever the user connects: only Claude, only OpenAI,
only local models (Ollama, LM Studio), a router such as OpenRouter, or a mix. NASAQ can't assume any
model exists, and it must never send work to a cloud model in a project that is local only.

## Decision
**Fill unset routes from the connected models**, recomputed each time the settings are read, so
connecting or removing a provider changes them at once. A route the user sets, in the project or for
all projects, always wins; filled routes are never written to a file.

**Candidates** are the models of every connected provider that `[pool]` allows. When NASAQ has the
provider's own model list, only models on it count, since a manifest can name models a key can't use.
A connection to its own server (an OpenAI-compatible URL) with no list offers only its default model.
Image- and embedding-only models are left out, and models known to call tools come before models
whose tools are unknown.

**How strong a model is**, in order:
1. the manifest's `tier` (`fast`, `balanced`, `smart`, `frontier`), data next to the prices;
2. a router's `vendor/model` borrows the vendor manifest's tier (`anthropic/claude-opus-5.5`);
3. else the price, blended 3:1 input to output: below $1.50 fast, below $6 balanced, below $12 smart,
   above that frontier;
4. else a local model's size in its name (`8b`, `32b`, `70b`): up to 14B fast, up to 40B balanced,
   above that smart;
5. else balanced.

**Choosing per route.** The exact tier first. With none, the nearest: `smart` falls up to frontier and
then down, `fast` falls up. Within a tier, by the **strategy** (`route_strategy`, for all projects or
per project; `quality` by default):
- `quality`: the default provider first, then a model with a recorded tier, then cloud before local,
  then the manifest's order (newest first), then the pricier model;
- `cost`: the cheapest first, so free local models win;
- `local`: local models only; a project with `local_only = true` always uses this;
- `off`: routes stay unset, the old behaviour.

Every filled route has a reason ("smart by its manifest tier; anthropic is your default provider"),
shown by `nasaq route list`, `list_routes` and the desktop Roles view.

**Cost cap.** There is still no cap unless you set one, because estimates are formulas that haven't
been calibrated against real runs yet (A19). `nasaq settings set budget_cap 20` sets one for every
project (`config.json` `budget_cap_usd`). A project's `[budget] ai_cost_usd_cap` or a request's
budget wins over it. G2 approves itself under your default cap just as it does under a project cap.

## Consequences
- With only a key pasted, roles and bricks already spread across tiers: on Claude, Haiku, Sonnet and
  Opus. The verifier runs on another model. Al-Mukhattit's large modes (Mufassal, Shamil) go to
  `smart`, which avoids the weaker-model failures seen in the planning benchmark (A16, A17).
- With one model connected, every route is that model, and `nasaq route list` says only one is known.
- Only Anthropic's models carry tiers today. Other providers are judged by price, which is good enough
  within one provider's line but rough across providers. Adding `tier` to a manifest refines it with
  no code change.
- Local models are judged by size only, which says nothing about quality between families.
  Benchmarks per model would refine this later.
