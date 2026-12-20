#!/usr/bin/env bash
# Run the Hiraf capability script tests. Usage: hiraf/tests/run.sh [unittest args, e.g. -k Images]
# Uses $PYTHON if set, else python3, else python. Missing optional packages skip their tests.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
py="${PYTHON:-}"
if [ -z "$py" ]; then
  if python3 -c "" >/dev/null 2>&1; then py=python3; else py=python; fi
fi
exec "$py" -m unittest discover -s "$here" -t "$here" -v "$@"
