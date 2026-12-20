# ADR 0009 — The owner chooses each role's model

**Status:** accepted · 2026-12-20

## Context
The plan bound each role (Al-Mukhattit, Al-Muwazzi, Al-Muassis…) to a route (`fast`, `balanced`,
`smart`) resolved automatically from the user's keys. The owner wants to pick the model for each role
themselves and change it later, for example Al-Muwazzi on Claude Opus, and have Al-Muwazzi assign the
bricks of a MIMAR plan from the models that are available.

## Decision
- Each role has a **model binding**: a specific model (`provider:model`) or a route. Set globally in
  `config.toml [roles]`, overridden per project in `.nasaq/project.toml`, and per request on the command
  line. A role with no binding uses its default route.
- `[routes]` lets the user say what `fast`, `balanced` and `smart` mean; `[pool]` (allow/deny patterns)
  limits which models Al-Muwazzi may give to bricks.
- The role's own model and the bricks' models are separate decisions. Al-Muwazzi's model chooses within
  limits enforced by code: the pool, capabilities, `local-only`, budgets. Bricks can be pinned by hand.
- Bindings that point at unreachable models fall back visibly. Binding changes are recorded events; the
  resolved model and the source of the choice are stored on every artifact.
- Commands: `nasaq role list | set | reset`, `nasaq route set`, and a `/role` picker; a Roles screen in
  the desktop app. Built in M1 with the role runner and model registry.

## Alternatives considered
- **Routes only (the previous plan):** least configuration, but the owner can't say "this role runs on
  Opus", and a key added later could silently change a role's model.
- **Fixed models in the role files:** simple, but ties shipped roles to one provider and breaks for users
  without that key.

## Consequences
- The model registry must list reachable models with capabilities and prices so pickers and the pool can be
  shown and checked.
- Comparisons across models stay possible because each artifact records the resolved model.
