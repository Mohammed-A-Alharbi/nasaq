# Documentation index

| Folder | Contents |
|---|---|
| [plan/](plan/) | [roadmap.md](plan/roadmap.md) (generated), [pipeline.md](plan/pipeline.md) (intake to a ready project, M0–M7), [execution.md](plan/execution.md) (run, build, verify, review and deliver: M8–M10 built, M11 hardening next), [mimar.md](plan/mimar.md) (delivery method), [engine-protocol.md](plan/engine-protocol.md) (front ends ↔ engine), [benchmarks.md](plan/benchmarks.md) (the benchmark suites), [architecture.md](plan/architecture.md) (long-term design) |
| [process/](process/) | [git-workflow.md](process/git-workflow.md), [releases.md](process/releases.md), [ci.md](process/ci.md), [exit-runs.md](process/exit-runs.md) (the clean-machine exit run, `scripts/exit-run.*`) |
| [adr/](adr/) | Architecture decision records ([how to write one](adr/README.md)) |
| [../brand/](../brand/) | [DESIGN-GUIDE.md](../brand/DESIGN-GUIDE.md), tokens, components, assets |
| [../status/](../status/) | Source files for progress, attention items and the work log |
| [../scripts/](../scripts/) | `hub.*`: start NASAQ Hub locally; `site.*`: start the landing page; `install.*`: install the `nasaq` command; `exit-run.*`: the clean-machine exit run ([exit-runs.md](process/exit-runs.md)) ([ADR 0004](adr/0004-local-hub-and-scripts.md)) |
| [../apps/cli/](../apps/cli/README.md) | The `nasaq` terminal app: install, building a plan end to end through the six roles, options, permissions, tool rules |
| [../apps/hub/](../apps/hub/README.md) | NASAQ Hub: pages, data files, how to run it and edit it |
| [../apps/site/](../apps/site/README.md) | The landing page: how to run and build it, Thmanyah for local preview only ([ADR 0013](adr/0013-landing-page.md)) |

Add a new document to the matching folder and link it here in the same PR.
