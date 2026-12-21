# Git and GitHub workflow

NASAQ uses **trunk-based development**: `main` is always releasable, and every change arrives through
a short-lived branch and a squash-merged pull request.

## Branches

| Branch | Purpose | Lifetime |
|---|---|---|
| `main` | Always green on Windows and Linux; releases are cut from it | Permanent, protected |
| `<type>/<topic>` | One change: `feat/storage-sqlite`, `fix/keychain-linux`, `docs/hirfa-spec` | Hours to a few days |
| `release-please--branches--main` | Opened by the release bot | Until the release PR merges |

- Types: `feat`, `fix`, `docs`, `refactor`, `perf`, `test`, `build`, `ci`, `chore`, `revert`.
- One topic per branch. If a branch grows past one roadmap item, split it.
- Rebase on `main` before review (`git pull --rebase origin main`); don't merge `main` into branches.
- Parallel work by several agents uses one **git worktree** per branch (`git worktree add ../nasaq-<topic> -b <type>/<topic>`).
- Delete branches after merge (GitHub does this automatically once the setting below is on).

## Commits

[Conventional Commits](https://www.conventionalcommits.org): `type(scope): summary` in the imperative,
72 characters or fewer.

```text
feat(storage): add SQLite WAL store with migrations
fix(cli): redact keys from provider errors
docs(plan): mark M0 storage as in progress
```

- Scopes are crate or area names without the `nasaq-` prefix: `storage`, `gateway`, `cli`, `hub`, `brand`, `ci`, `plan`.
- `feat!:` or a `BREAKING CHANGE:` footer marks a breaking change.
- Commits by an AI agent end with a `Co-Authored-By:` trailer naming the model.
- Because PRs are squash-merged, the **PR title** is the commit that lands on `main`. CI checks its format.

## Pull requests

1. Push the branch and open a PR. The template asks for: what and why, the roadmap item, how it was
   verified (commands and platforms), screenshots for UI, and the definition-of-done checklist.
2. Keep PRs reviewable: under ~400 changed lines of hand-written code where possible. Generated files
   (lockfiles, `status.generated.json`, `roadmap.md`) don't count.
3. Draft PRs are welcome for early feedback; mark ready when the checklist is done.
4. Required checks must pass: `rust (windows-latest)`, `rust (ubuntu-latest)`, `hub`, `pr-title`, `secrets`.
5. The owner reviews and **squash-merges**. AI agents never merge or approve.
6. Follow-ups go in new PRs, not in amended merged ones.

## Labels

| Label | Meaning |
|---|---|
| `layer:L0` … `layer:L8` | Which layer the change touches |
| `area:hub`, `area:brand`, `area:ci`, `area:docs` | Non-crate areas |
| `platform:windows`, `platform:linux` | Platform-specific work or bugs |
| `needs-owner` | Waiting for a decision from the owner (mirrors `status/attention.yaml`) |
| `breaking` | Changes a format, CLI flag or API in a non-compatible way |
| `good-first-brick` | Small, well-defined, self-contained |

## Repository settings (apply once, when the repo is created)

**General → Pull requests**
- Allow squash merging only; default commit message "Pull request title and description".
- Turn off merge commits and rebase merging.
- Always suggest updating PR branches; automatically delete head branches.

**Rules → Rulesets → New branch ruleset** named `main`, target the default branch, enforcement Active:
- Restrict deletions; block force pushes.
- Require linear history.
- Require a pull request before merging (required approvals: 0 while the owner works alone, 1 once
  there is a second maintainer; dismiss stale approvals on new commits; require conversation resolution).
- Require status checks to pass: `ci-ok` and `pr-title`. `ci-ok` passes only when every CI job passed
  or was skipped because its files didn't change; requiring the individual jobs would leave a skipped
  one waiting forever. "Require branches to be up to date" stays off (a push to `main` runs every job).
- Allowed merge method: squash only.
- Bypass list: empty. Repository admin may be added "for pull requests only" for an emergency.

A second ruleset for tags `v*`: restrict creation, updates and deletion to admins and the release workflow.

**Security**: enable Dependabot alerts and security updates, secret scanning and push protection,
and private vulnerability reporting.

**Actions → General**: workflow permissions "Read repository contents"; allow Actions to create pull
requests (needed by release-please).

## Hotfixes

Hotfixes are ordinary `fix/` branches merged to `main` and released through the normal release PR.
There are no long-lived release branches before 1.0. After 1.0, a `release/1.x` branch is cut only
when an older line needs a fix.
