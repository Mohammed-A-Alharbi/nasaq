@NASAQ.md

## For Claude Code

- Read `status/roadmap.yaml` and `status/attention.yaml` at the start of a task to see where things stand.
- Every task happens on a branch named by NASAQ.md §4. Make commits there; never commit to `main`.
- Before finishing: run the checks in NASAQ.md §4.4, update `status/` and run `cargo xtask status`,
  and summarise what the owner needs to look at.
- Push and open PRs only when the owner asks. Never merge, approve or change rulesets.
- NASAQ Hub and the landing page live outside this repository, in the owner's private workspace
  (`nasaq-workspace`, next to this repository in `C:\Users\mo\Desktop\DEV\nasaq-dev`;
  `apps/hub` and `apps/site`; ADR 0030). The hub saves notes and answers to
  its `apps/hub/data/notes.json` and `replies.json`: read them at the start of a task as input and
  reflect decisions in `status/attention.yaml`. Its `status.json` comes from
  `cargo xtask status --hub-json <path>`. Never add the hub or the site back to this repository.
