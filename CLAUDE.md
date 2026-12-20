@NASAQ.md

## For Claude Code

- Read `status/roadmap.yaml` and `status/attention.yaml` at the start of a task to see where things stand.
- Every task happens on a branch named by NASAQ.md §4. Make commits there; never commit to `main`.
- Before finishing: run the checks in NASAQ.md §4.4, update `status/` and run `cargo xtask status`,
  and summarise what the owner needs to look at.
- Push and open PRs only when the owner asks. Never merge, approve or change rulesets.
- When the owner shares notes exported from the hub (`owner-notes*.json`), read them as input
  and reflect decisions in `status/attention.yaml`.
