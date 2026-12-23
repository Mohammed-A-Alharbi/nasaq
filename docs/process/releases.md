# Releases

## Versioning

- One product version for the whole workspace: `[workspace.package] version` in `Cargo.toml`.
- [Semantic Versioning](https://semver.org). Before 1.0, a minor bump (`0.x`) may break things and is
  called out in the changelog.
- Tags are `vX.Y.Z`. Pre-releases are `vX.Y.Z-beta.N`.
- Formats with their own schema version (`mimar: 1`, `hirfa.toml`, config files) version separately and
  get a migration when they change.

## How a release happens

1. Conventional Commit PR titles land on `main`.
2. **release-please** keeps a release PR open with the next version and the generated `CHANGELOG.md`.
   It bumps the workspace version in `Cargo.toml` and the workspace crates in `Cargo.lock` together
   (`release-please-config.json`), so CI's `--locked` builds pass on the release PR. Its pushes use
   the workflow token, which starts no CI: close and reopen the release PR to run the checks.
3. The owner merges the release PR when ready. release-please tags `vX.Y.Z` and creates a GitHub Release.
4. The `release` workflow builds the CLI on Windows and Linux and attaches:
   - `nasaq-vX.Y.Z-x86_64-pc-windows-msvc.zip`
   - `nasaq-vX.Y.Z-x86_64-unknown-linux-gnu.tar.gz`
   - `SHA256SUMS.txt`
5. If the repository is public, each archive also gets a build-provenance attestation, which users can
   check with `gh attestation verify <file> --repo <owner>/nasaq`. (Attestations on private repositories
   need GitHub Enterprise Cloud, so the step is skipped there.)

Each archive holds `nasaq`, `README.md`, `LICENSE` and the built-in skills in `hiraf/`; `nasaq`
copies those into the user's library on first run (`nasaq hirfa sync`), never over a newer version
the user installed.

The desktop app isn't built by the release workflow yet. `scripts/package.ps1` / `package.sh` build a
complete local bundle (engine, skills and desktop app) in `dist/`.

Nothing is released by pushing a tag by hand.

## Channels

| Channel | Source | When |
|---|---|---|
| `stable` | Tagged releases | When the owner merges a release PR |
| `beta` | Pre-release tags (`-beta.N`) | Before larger releases (from M3 on) |
| `nightly` | Build artifacts from `main` CI runs (kept 7 days) | Every merge |

## Later

- Desktop installers (MSIX/MSI on Windows, AppImage/.deb on Linux) join the release workflow with the
  Flutter app, signed (Authenticode on Windows).
- macOS builds, signing and notarization when macOS is added.
- `winget` manifest once the Windows installer is signed.
- If packaging grows complex, evaluate [`dist`](https://github.com/axodotdev/cargo-dist) for installers and
  update channels (see ADR 0002).

## Owner hub

`apps/hub` is not released. It runs locally with `scripts/hub.ps1` / `scripts/hub.sh` (ADR 0004,
ADR 0007), saving notes into `apps/hub/data/`. Its files can be served by any static host as a read-only
view (notes then stay in that browser). **The hub shows internal plans, so put access control in front of
any hosted copy** (for example Cloudflare Access) or keep it local.
