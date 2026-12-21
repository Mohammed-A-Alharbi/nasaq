# Continuous integration

The repository is public, so GitHub Actions on GitHub's standard machines cost nothing, Windows and
Linux alike. Workflows live in `.github/workflows/`.

| Workflow | When | What it runs |
|---|---|---|
| `ci` | Every PR, every push to `main`, merge queue | See the jobs below |
| `pr-title` | Every PR | The title is a Conventional Commit (it becomes the squash commit) |
| `release` | Push to `main` | release-please keeps the release PR current; merging it builds and uploads the Windows and Linux downloads with checksums and build provenance |

**`ci` jobs.** On a PR a job runs only when the files it checks changed (`changes` decides, with
`dorny/paths-filter`); a push to `main` runs every job.

| Job | Machines | Checks |
|---|---|---|
| `rust` | Windows, Linux | fmt (Linux), clippy `-D warnings`, `cargo test --workspace`, `cargo xtask check` |
| `hub` | Linux | `npm test` in `apps/hub` |
| `site` | Linux | `npm ci`, `npm test` (type check, Thmanyah font guard, tests), `npm run build` |
| `desktop` | Windows, Linux | format and brand-theme check (Linux), `flutter analyze`, `flutter test`; the release build only on `main` |
| `secrets` | Linux | gitleaks over the PR's commits |
| `ci-ok` | Linux | Passes when every job above passed or was skipped; the check the `main` ruleset requires |

**Locally.** `scripts/check.ps1` (Windows) and `scripts/check.sh` (Linux) run the same checks on your
machine; pass part names to run only some: `rust`, `hub`, `site`, `desktop`.

**Never in CI:** the Thmanyah font in any form (ADR 0016), secrets (they stay in the OS keychain), and
anything that needs the owner's accounts.
