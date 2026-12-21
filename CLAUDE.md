@NASAQ.md

## For Claude Code

- Read `status/roadmap.yaml` and `status/attention.yaml` at the start of a task to see where things stand.
- Every task happens on a branch named by NASAQ.md §4. Make commits there; never commit to `main`.
- Before finishing: run the checks in NASAQ.md §4.4, update `status/` and run `cargo xtask status`,
  and summarise what the owner needs to look at.
- Push and open PRs only when the owner asks. Never merge, approve or change rulesets.
- The owner writes notes and answers in NASAQ Hub, which saves them to `apps/hub/data/notes.json` (git-ignored)
  and `replies.json`. Read them at the start of a task as input, reflect decisions in
  `status/attention.yaml`, and keep both files valid (`npm test` in `apps/hub`).
- You may edit the hub's data files directly (notes, `docs.json`); `status.json` is generated.
