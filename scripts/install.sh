#!/usr/bin/env bash
# Build and install the `nasaq` command from this repository (Linux). Counterpart of install.ps1.
# Puts nasaq in ~/.cargo/bin. Afterwards, run `nasaq` in any project folder.
# Linux keychain: needs a Secret Service (GNOME Keyring or KWallet) running in your session.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"

command -v cargo >/dev/null || { echo "Rust is not installed. Install it from https://rustup.rs and run this again." >&2; exit 1; }

cargo install --path "$root/apps/cli" --locked --force

# Skills (Hiraf): copy the repository's hiraf/ folder into the library NASAQ reads them from.
if [ -d "$root/hiraf" ]; then
  library="${NASAQ_DATA:-${XDG_DATA_HOME:-$HOME/.local/share}/nasaq}/warsha/hiraf"
  mkdir -p "$library"
  for d in "$root"/hiraf/*/; do
    name="$(basename "$d")"
    rm -rf "${library:?}/$name"
    cp -R "$d" "$library/$name"
  done
  echo "Skills copied to $library"
fi

case ":$PATH:" in
  *":$HOME/.cargo/bin:"*) ;;
  *) echo "warning: ~/.cargo/bin is not on PATH; add it to your shell profile." >&2 ;;
esac
echo
echo "Installed. Next:"
echo "  nasaq provider add          # paste an API key once"
echo "  cd <your project> && nasaq  # start a session there"
echo "  nasaq --help                # all options"
