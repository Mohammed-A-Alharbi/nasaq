#!/usr/bin/env bash
# Runs the same checks as CI on this machine (NASAQ.md §4.4, docs/process/ci.md).
#   scripts/check.sh            everything
#   scripts/check.sh rust       only some parts: rust, desktop
set -euo pipefail
# Tests never show a notification or play a sound.
export NASAQ_NOTIFY=off NASAQ_SOUND=off
root="$(cd "$(dirname "$0")/.." && pwd)"
parts=("$@"); [[ ${#parts[@]} -eq 0 ]] && parts=(rust desktop)
has() { local p; for p in "${parts[@]}"; do [[ $p == "$1" ]] && return 0; done; return 1; }
step() { printf '\n== %s\n' "$1"; }

cd "$root"
if has rust; then
  step "rust: fmt";     cargo fmt --all --check
  step "rust: clippy";  cargo clippy --workspace --all-targets --locked -- -D warnings
  step "rust: test";    cargo test --workspace --locked
  step "rust: xtask";   cargo xtask check
fi
if has desktop; then
  if command -v flutter >/dev/null; then
    step "desktop: format, analyze, test"
    (cd apps/desktop && flutter pub get \
      && dart format --set-exit-if-changed $(find lib test tool -name '*.dart' -not -path 'lib/brand/*') \
      && cmp lib/brand/nasaq_theme.dart ../../brand/flutter/nasaq_theme.dart \
      && flutter analyze && flutter test)
  else
    echo "desktop: skipped (flutter not on PATH)"
  fi
fi
printf '\nAll checks passed: %s\n' "${parts[*]}"
