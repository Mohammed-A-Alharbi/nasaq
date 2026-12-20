# NASAQ project instructions (for agents working in this repo)

- Design source of truth: `docs/architecture/NASAQ_Architecture_Plan.md`. Follow its crate
  boundaries (§9) and Phase 1 scope (§32). Create only what the current phase implements.
- Rust 2024, stable toolchain. `cargo test --workspace` must pass before any commit.
- `nasaq-domain` does no I/O. Engines talk through traits; no global mutable state except
  read-only registries.
- Secrets never touch disk, logs, or errors: store via `nasaq-secrets::SecretRef`, show only
  `Fingerprint`, pass error text through `redact`.
- Providers are data: prefer a manifest field/quirk over provider-specific code.
- Windows is first-class: test on PowerShell; no Unix-only assumptions in paths or shells.
- User-facing strings will be localized (ar/en, RTL); keep them simple and in one place
  per command.
