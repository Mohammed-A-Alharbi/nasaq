# Contributing

The rules are in [NASAQ.md](NASAQ.md). This page is the short version of the daily loop.

1. Pick or add an item in `status/roadmap.yaml`.
2. `git switch main && git pull --rebase && git switch -c feat/<topic>`
3. Make the change with tests. Keep it to one topic.
4. Run the checks:
   ```bash
   cargo fmt --all
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   cargo xtask status && cargo xtask check
   (cd apps/hub && npm run check)        # if you touched the hub
   ```
5. Update `status/` (roadmap item, log entry, attention items) and any docs the change affects.
6. Push and open a PR with a Conventional Commit title. Fill in the template.
7. The owner reviews and squash-merges.

Process details: [docs/process/git-workflow.md](docs/process/git-workflow.md) and
[docs/process/releases.md](docs/process/releases.md).
