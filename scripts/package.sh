#!/usr/bin/env bash
# Build a ready-to-run NASAQ folder and tarball for Linux: the engine, the built-in skills and (when
# Flutter is available, unless --no-desktop) the desktop app. Counterpart of package.ps1.
# Output: dist/nasaq-<version>-linux-x64/ and .tar.gz. NASAQ copies the bundled `hiraf` skills into
# the user's library on first run; nothing needs root.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
desktop=1
[ "${1:-}" = "--no-desktop" ] && desktop=0

version="$(grep -m1 -E '^version\s*=' "$root/Cargo.toml" | sed -E 's/.*"([^"]+)".*/\1/')"
name="nasaq-$version-linux-x64"
out="$root/dist/$name"
rm -rf "$out" && mkdir -p "$out"

cargo build --release --locked -p nasaq-cli --manifest-path "$root/Cargo.toml"

if [ "$desktop" = 1 ]; then
  if command -v flutter >/dev/null; then
    (cd "$root/apps/desktop" && flutter build linux --release)
    cp -R "$root"/apps/desktop/build/linux/x64/release/bundle/. "$out/"
  else
    echo "warning: Flutter is not on PATH: packaging the terminal app only." >&2
  fi
fi

cp "$root/target/release/nasaq" "$root/README.md" "$root/LICENSE" "$out/"
mkdir -p "$out/hiraf"
for d in "$root"/hiraf/*/; do
  n="$(basename "$d")"
  [ "$n" = tests ] && continue
  cp -R "$d" "$out/hiraf/$n"
done
find "$out/hiraf" -name __pycache__ -type d -prune -exec rm -rf {} +

tar -C "$root/dist" -czf "$out.tar.gz" "$name"
echo
echo "Packaged $out.tar.gz"
echo "Unpack it anywhere, then run ./nasaq_desktop (or ./nasaq in a terminal)."
