#!/usr/bin/env bash
# Runs the tests that start real containers (names starting with `a_real_container`, ADR 0028).
# They pull a small image (alpine) and start containers, so they never run by default on a
# desktop; CI's Linux job runs them on every change. This script checks first that Docker answers
# with Linux containers and that the disk has room.
#   scripts/container-tests.sh                 needs 20 GB free
#   NASAQ_MIN_FREE_GB=30 scripts/container-tests.sh
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
min_gb="${NASAQ_MIN_FREE_GB:-20}"

if ! command -v docker >/dev/null; then
  echo "Docker isn't installed: nothing to run." >&2; exit 2
fi
os="$(docker info --format '{{.OSType}}' 2>/dev/null || true)"
if [[ "$os" != "linux" ]]; then
  echo "Docker doesn't answer with Linux containers (got '${os:-no answer}'): start it and try again." >&2; exit 2
fi
free_gb=$(( $(df -Pk "$root" | awk 'NR==2 {print $4}') / 1024 / 1024 ))
docker_dir="$(docker info --format '{{.DockerRootDir}}' 2>/dev/null || true)"
if [[ -n "$docker_dir" && -d "$docker_dir" ]]; then
  d=$(( $(df -Pk "$docker_dir" | awk 'NR==2 {print $4}') / 1024 / 1024 ))
  (( d < free_gb )) && free_gb=$d
fi
if (( free_gb < min_gb )); then
  echo "Only ${free_gb} GB free; these tests want ${min_gb} GB (NASAQ_MIN_FREE_GB to change it)." >&2; exit 2
fi

cd "$root"
echo "Docker is up and ${free_gb} GB are free: running the real-container tests."
NASAQ_NOTIFY=off NASAQ_SOUND=off NASAQ_CONTAINER_TESTS=1 cargo test --workspace --locked a_real_container -- --nocapture
