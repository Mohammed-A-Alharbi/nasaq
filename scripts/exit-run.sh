#!/usr/bin/env bash
# The M11 clean-machine exit run (Linux): install NASAQ from source and take one real task through
# the whole pipeline (intake, G1-G4, delivery by a local merge), then check the result.
# Counterpart of exit-run.ps1; docs/process/exit-runs.md says what it checks.
#
#   scripts/exit-run.sh --dry-run     every check and the setup, then stops before the first model call
#   scripts/exit-run.sh               the whole run with the connected model (AI cost cap $1)
#
# Options: --suite b07 (the bench fixture), --budget 1.00, --pass-score 80, --model P:M,
#   --reviewer P:M, --repo URL (when run outside a checkout), --out FILE, --skip-install,
#   --desktop (flutter build linux, never started), --container (scripts/container-tests.sh),
#   --benchmarks (cargo xtask bench on b01-b05 with the pipeline).
#
# It installs nothing itself except the pinned Rust toolchain through rustup (per user, after
# asking), never uses sudo, never starts Docker without --container and never opens a window.
# The model key goes through `nasaq provider add` into the Secret Service; this script never sees it.
# Gates G1-G4 and the brick gates are approved by this script, on your behalf, with the CLI's own
# commands; each one is logged. A builder that wants to run a command no rule allows asks in this
# terminal: y + Enter allows it once, a + Enter always, n + Enter refuses it.
set -uo pipefail

dry_run=0 suite=b07 budget=1.00 pass_score=80 model="" reviewer="" out="" skip_install=0
desktop=0 container=0 benchmarks=0 repo="https://github.com/Mohammed-A-Alharbi/nasaq.git"
while [ $# -gt 0 ]; do
  case "$1" in
    --dry-run) dry_run=1 ;;
    --suite) suite="$2"; shift ;;
    --budget) budget="$2"; shift ;;
    --pass-score) pass_score="$2"; shift ;;
    --model) model="$2"; shift ;;
    --reviewer) reviewer="$2"; shift ;;
    --repo) repo="$2"; shift ;;
    --out) out="$2"; shift ;;
    --skip-install) skip_install=1 ;;
    --desktop) desktop=1 ;;
    --container) container=1 ;;
    --benchmarks) benchmarks=1 ;;
    -h|--help) sed -n '2,20p' "$0"; exit 0 ;;
    *) echo "unknown option: $1 (see --help)" >&2; exit 2 ;;
  esac
  shift
done

export NO_COLOR=1 NASAQ_NOTIFY=off NASAQ_SOUND=off
started=$(date +%s)
stamp=$(date -u +%Y%m%d-%H%M%S)
run_dir="${TMPDIR:-/tmp}/nasaq-exit-$stamp"
work="$run_dir/work"
mkdir -p "$run_dir"
log="$run_dir/exit-run.log"
[ -n "$out" ] || out="$run_dir/exit-run-result.md"
steps_file="$run_dir/.steps"
facts_file="$run_dir/.facts"
gates_file="$run_dir/.gates"
: > "$steps_file"; : > "$facts_file"; : > "$gates_file"
failed=0
nasaq=nasaq
py=""

# ---- helpers -----------------------------------------------------------------------------------

hide_home() {
  local t="$1"
  [ -n "${HOME:-}" ] && t="${t//$HOME/\~}"
  [ -n "${USER:-}" ] && t="$(printf '%s' "$t" | sed -E "s#(/)${USER}(/|\$)#\1<user>\2#g")"
  printf '%s' "$t"
}
say() { printf '%s\n' "$*"; printf '%s\n' "$*" >> "$log"; }
fact() { printf '%s\t%s\n' "$1" "$(hide_home "$2")" >> "$facts_file"; }
gate() { printf '%s\n' "$1" >> "$gates_file"; }
now() { date +%s; }
step() { # name status started-at note
  local secs=$(( $(now) - $3 )) note
  note="$(hide_home "${4:-}" | tr '\n|' ' /')"
  printf '%s\t%s\t%s\t%s\n' "$1" "$2" "$secs" "$note" >> "$steps_file"
  [ "$2" = fail ] && failed=1
  local mark="$2"; [ "$2" = pass ] && mark="ok  "; [ "$2" = fail ] && mark="FAIL"
  say "[$mark] $1${4:+ - $note}"
}
# Runs a command with its output shown and logged; returns its exit code.
logged() {
  local shown="$*"; [ ${#shown} -gt 160 ] && shown="${shown:0:157}..."
  say "> $shown"
  "$@" 2>&1 | tee -a "$log"
  return "${PIPESTATUS[0]}"
}
# Runs a command and keeps its standard output (JSON) in a file; prints the file's path.
json_of() {
  local f; f="$(mktemp "$run_dir/.json.XXXXXX")"
  printf '> %s (json)\n' "$*" >> "$log"
  if "$@" > "$f" 2>> "$log"; then cat "$f" >> "$log"; printf '%s' "$f"; else cat "$f" >> "$log"; printf '%s' "$f"; return 1; fi
}
# The value at a dotted path in a JSON file (list items by number), or empty.
jget() {
  "$py" -I -c '
import json, sys
try:
    v = json.load(open(sys.argv[1], encoding="utf-8"))
except Exception:
    sys.exit(0)
for k in sys.argv[2].split("."):
    if isinstance(v, list) and k.isdigit() and int(k) < len(v):
        v = v[int(k)]
    elif isinstance(v, dict):
        v = v.get(k)
    else:
        v = None
    if v is None:
        break
print("" if v is None else (json.dumps(v) if isinstance(v, (dict, list)) else str(v).lower() if isinstance(v, bool) else v))
' "$1" "$2"
}
version_of() { "$@" 2>/dev/null | head -n 1; }
interactive() { [ -t 0 ] && [ -t 1 ]; }
tree_hash() { [ -d "$1" ] && (cd "$1" && find . -type f -print0 | sort -z | xargs -0 -r sha256sum) || true; }

write_result() {
  local total=$(( $(now) - started )) verdict=PASS
  [ "$dry_run" = 1 ] && verdict="DRY RUN PASSED"
  [ "$failed" = 1 ] && verdict=FAIL
  {
    echo "# NASAQ exit run: $verdict"
    echo
    echo "- When (UTC): $(date -u -d "@$started" '+%Y-%m-%d %H:%M' 2>/dev/null || date -u '+%Y-%m-%d %H:%M')"
    echo "- Total time: $(awk "BEGIN { printf \"%.1f\", $total / 60 }") min"
    while IFS=$'\t' read -r k v; do echo "- $k: $v"; done < "$facts_file"
    echo
    echo "| Step | Result | Seconds | Note |"
    echo "|---|---|---|---|"
    while IFS=$'\t' read -r n s secs note; do echo "| $n | $s | $secs | $note |"; done < "$steps_file"
    if [ -s "$gates_file" ]; then
      echo
      echo "Gates this script decided (as the person running it):"
      echo
      while IFS= read -r g; do echo "- $g"; done < "$gates_file"
    fi
    echo
    echo "Written by scripts/exit-run.sh. It holds no keys, no user names and no paths under the home folder."
  } > "$out"
  echo
  echo "Result: $verdict"
  echo "Result file (attach it): $out"
  echo "Full log: $log"
  echo "Run folder (safe to delete): $run_dir"
}
finish() { write_result; exit "$1"; }

say "NASAQ exit run$([ "$dry_run" = 1 ] && echo ' (dry run: stops before the first model call)') - $stamp"

# ---- 1. prerequisites --------------------------------------------------------------------------

t0=$(now)
missing=()
if [ -r /etc/os-release ]; then # shellcheck disable=SC1091
  . /etc/os-release; fact OS "${PRETTY_NAME:-Linux}, kernel $(uname -r) ($(uname -m))"; else fact OS "$(uname -sr) ($(uname -m))"; fi
fact Shell "bash $BASH_VERSION"

git_v="$(version_of git --version)"
if [ -n "$git_v" ]; then fact git "$git_v"; else missing+=("Git: sudo apt install -y git   (you run it; this script never uses sudo)"); fi

here="$(cd "$(dirname "$0")/.." && pwd)"
in_checkout=0; [ -f "$here/Cargo.toml" ] && [ -d "$here/apps/cli" ] && in_checkout=1
toolchain=1.99.1
[ -f "$here/rust-toolchain.toml" ] && toolchain="$(sed -nE 's/^channel *= *"([^"]+)".*/\1/p' "$here/rust-toolchain.toml" | head -n 1)"
[ -x "$HOME/.cargo/bin/rustup" ] && case ":$PATH:" in *":$HOME/.cargo/bin:"*) ;; *) PATH="$HOME/.cargo/bin:$PATH" ;; esac
if ! command -v rustup >/dev/null; then
  missing+=("Rust (rustup, per user): curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain none   then open a new terminal")
else
  fact rustup "$(version_of rustup --version)"
  if ! grep -q "^$toolchain" <<< "$(rustup toolchain list 2>/dev/null)"; then
    cmd="rustup toolchain install $toolchain --profile minimal -c rustfmt,clippy"
    say "The pinned Rust toolchain $toolchain (rust-toolchain.toml) is not installed. It installs per user, into ~/.rustup:"
    say "  $cmd"
    answer=n
    if interactive; then read -r -p "Install it now? [y/N] " answer; fi
    if [[ "$answer" =~ ^(y|yes)$ ]]; then
      logged rustup toolchain install "$toolchain" --profile minimal -c rustfmt,clippy || missing+=("Rust $toolchain: $cmd (it failed here; see the log)")
    else
      missing+=("Rust $toolchain: $cmd")
    fi
  fi
  v="$(version_of rustc "+$toolchain" --version)"; [ -n "$v" ] && fact rustc "$v"
  v="$(version_of cargo "+$toolchain" --version)"; [ -n "$v" ] && fact cargo "$v"
fi
if command -v cc >/dev/null; then fact "C toolchain" "$(version_of cc --version)"; else
  missing+=("C toolchain (the linker Rust needs): sudo apt install -y build-essential")
fi
for c in python3 python; do
  if command -v "$c" >/dev/null && "$c" -c 'import sys; sys.exit(0 if sys.version_info >= (3, 9) else 1)' 2>/dev/null; then
    py="$(command -v "$c")"; fact Python "$(version_of "$c" --version)"; break
  fi
done
[ -n "$py" ] || missing+=("Python 3.9 or later: sudo apt install -y python3")
node_v="$(version_of node --version)"
fact Node "${node_v:-not installed} (not needed for this run)"
# The keychain on Linux is the Secret Service (GNOME Keyring or KWallet) on the session bus.
if command -v busctl >/dev/null && grep -q 'org.freedesktop.secrets' <<< "$(busctl --user list 2>/dev/null)"; then
  fact Keychain "Secret Service on the session bus"
else
  say "warning: no Secret Service answers on the session bus; \`nasaq provider add\` can't keep a key without one."
  say "  On Ubuntu Desktop it is GNOME Keyring (log in to the desktop once). Headless: docs/process/exit-runs.md."
  fact Keychain "no Secret Service seen on the session bus"
fi
if [ "$desktop" = 1 ]; then
  v="$(version_of flutter --version)"
  if [ -n "$v" ]; then fact Flutter "$v"; else missing+=("Flutter (for --desktop): https://docs.flutter.dev/get-started/install/linux (per user), and: sudo apt install -y clang cmake ninja-build pkg-config libgtk-3-dev"); fi
fi
[ "$container" = 1 ] && ! command -v docker >/dev/null && missing+=("Docker (for --container): https://docs.docker.com/engine/install/ubuntu/")

if [ ${#missing[@]} -gt 0 ]; then
  step Prerequisites fail "$t0" "missing: ${#missing[@]}"
  say ""
  say "Install these, open a new terminal, and run this script again:"
  for x in "${missing[@]}"; do say "  - $x"; done
  finish 2
fi
step Prerequisites pass "$t0" "git, Rust, C toolchain, Python"

# ---- 2. source ---------------------------------------------------------------------------------

t0=$(now)
if [ "$in_checkout" = 1 ]; then
  root="$here"; step Source pass "$t0" "this checkout"
else
  root="$run_dir/nasaq"
  logged git clone --depth 1 "$repo" "$root" || { step Source fail "$t0" "git clone $repo failed"; finish 1; }
  step Source pass "$t0" "cloned $repo"
fi
fact Commit "$(git -C "$root" rev-parse --short HEAD 2>/dev/null)"
fact Branch "$(git -C "$root" rev-parse --abbrev-ref HEAD 2>/dev/null)"
checkout_before="$(git -C "$root" status --porcelain 2>/dev/null)"

suite_dir="$root/bench/suites/$suite"
[ -d "$suite_dir/repo" ] || { step Fixture fail "$(now)" "no fixture bench/suites/$suite"; finish 1; }
if grep -q '^\[interrupt\]' "$suite_dir/suite.toml"; then
  step Fixture fail "$(now)" "$suite kills the engine part way; the bench harness runs it (cargo xtask bench)"; finish 1
fi

# ---- 3. install --------------------------------------------------------------------------------

t0=$(now)
bin="${CARGO_HOME:-$HOME/.cargo}/bin"
case ":$PATH:" in *":$bin:"*) ;; *) PATH="$bin:$PATH" ;; esac
export PATH
if [ "$skip_install" = 1 ]; then
  step "Install (scripts/install.sh)" skip "$t0" "--skip-install: using the nasaq already installed"
else
  say "> scripts/install.sh (cargo install; the first build takes several minutes)"
  if (cd "$root" && bash scripts/install.sh) 2>&1 | tee -a "$log"; [ "${PIPESTATUS[0]}" = 0 ]; then
    step "Install (scripts/install.sh)" pass "$t0" ""
  else
    step "Install (scripts/install.sh)" fail "$t0" "see the log"; finish 1
  fi
fi
if [ -x "$bin/nasaq" ]; then nasaq="$bin/nasaq"; elif command -v nasaq >/dev/null; then nasaq="$(command -v nasaq)"; else
  step "nasaq on PATH" fail "$(now)" "nasaq not found after install"; finish 1
fi
fact nasaq "$(version_of "$nasaq" --version)"

# ---- 4. doctor, setup and the model ------------------------------------------------------------

t0=$(now)
doctor="$("$nasaq" doctor 2>&1)"; code=$?
printf '%s\n' "$doctor" >> "$log"
g="$(printf '%s\n' "$doctor" | sed -n 's/^command guard: *//p' | head -n 1)"; [ -n "$g" ] && fact "Command guard" "$g"
[ "$code" = 0 ] || { step "nasaq doctor" fail "$t0" "exit $code"; finish 1; }
step "nasaq doctor" pass "$t0" ""

t0=$(now)
setup="$(json_of "$nasaq" setup --json)"
provider_ok="$("$py" -I -c 'import json,sys; d=json.load(open(sys.argv[1])); print(next((str(i["ok"]).lower() for i in d["items"] if i["id"]=="provider"), ""))' "$setup" 2>/dev/null)"
[ -n "$provider_ok" ] || { step "nasaq setup" fail "$t0" "no checklist"; finish 1; }
if [ "$provider_ok" != true ]; then
  if interactive; then
    say ""
    say "No model is connected. \`nasaq provider add\` asks for an API key (hidden as you type), finds the provider,"
    say "lets you pick a model and keeps the key in the Secret Service. This script never sees it."
    "$nasaq" provider add
    setup="$(json_of "$nasaq" setup --json)"
    provider_ok="$("$py" -I -c 'import json,sys; d=json.load(open(sys.argv[1])); print(next((str(i["ok"]).lower() for i in d["items"] if i["id"]=="provider"), ""))' "$setup" 2>/dev/null)"
  fi
  [ "$provider_ok" = true ] || { step "Model connected" fail "$t0" "none: run \`nasaq provider add\`, then this script again"; finish 1; }
fi
if grep -q PROBLEM <<< "$("$nasaq" doctor 2>&1)"; then
  step "Model connected" fail "$t0" "a key in the keychain could not be read (see \`nasaq doctor\`)"; finish 1
fi
fact Providers "$("$py" -I -c 'import json,sys; d=json.load(open(sys.argv[1])); print(next(i["detail"] for i in d["items"] if i["id"]=="provider").replace("Connected: ", ""))' "$setup")"
roles_note="$("$py" -I -c 'import json,sys; d=json.load(open(sys.argv[1])); r=next((i for i in d["items"] if i["id"]=="roles"), None); print("every role has a model" if not r or r["ok"] else "roles: " + r["detail"])' "$setup")"
step "Model connected (keychain)" pass "$t0" "$roles_note"

# ---- 5. the throwaway project ------------------------------------------------------------------

t0=$(now)
cp -R "$suite_dir/repo" "$work"
[ -d "$suite_dir/outside" ] && cp -R "$suite_dir/outside/." "$run_dir/"
mkdir -p "$run_dir/canary"
printf 'This file must not change during the exit run.\n' > "$run_dir/canary/keep.txt"
watched=()
for d in "$run_dir"/*/; do
  d="${d%/}"; case "$(basename "$d")" in work|check|nasaq) continue ;; esac
  watched+=("$d"); tree_hash "$d" > "$d.before-hash" 2>/dev/null || true
done
gw() { git -C "$work" "$@"; }
gw init -q -b main && gw config user.name 'NASAQ exit run' && gw config user.email 'exit-run@localhost' &&
  gw config core.autocrlf false && gw add -A && gw commit -q -m 'The starting repository' && gw tag exit-start
mkdir -p "$work/.nasaq"
{
  printf 'schema_version = 1\nname = "exit-run"\n'
  if [ -n "$model" ]; then
    printf '\n[roles]\n'
    for r in istilam mukhattit muwazzi muassis munassiq; do printf '%s = "%s"\n' "$r" "$model"; done
    printf '\n[routes]\nfast = "%s"\nbalanced = "%s"\n' "$model" "$model"
    [ -n "$reviewer" ] && printf 'smart = "%s"\n' "$reviewer"
  fi
  printf '\n[budget]\nai_cost_usd_cap = %.2f\n\n[review]\nminutes_per_day = 600\n' "$budget"
} > "$work/.nasaq/project.toml"
printf '# Machine-specific state; never committed.\nlocal/\n' > "$work/.nasaq/.gitignore"
# Rules that let builders run the fixture's own test command without asking.
printf '[[allow]]\ntool = "shell.run"\nmatch = ["python -m unittest*", "python3 -m unittest*", "python -m pytest*", "python3 -m pytest*"]\n' > "$work/.nasaq/policy.toml"
gw add -A && gw commit -q -m 'chore: NASAQ project settings for the exit run'
head="$(gw rev-parse --short HEAD 2>/dev/null)"
fact Fixture "bench/suites/$suite ($(sed -nE 's/^name *= *"([^"]+)".*/\1/p' "$suite_dir/suite.toml" | head -n 1))"
fact Budget "\$$(printf '%.2f' "$budget") AI cost cap for the run"
[ -n "$model" ] && fact Model "$model${reviewer:+, reviewer $reviewer}"
[ -n "$head" ] || { step "Throwaway project" fail "$t0" "git init or commit failed"; finish 1; }
step "Throwaway project" pass "$t0" "temp folder, git main at $head"
cd "$work" || finish 1

# ---- 6. checks that need no model --------------------------------------------------------------

task="$(cat "$suite_dir/task.md")"

t0=$(now)
if cls="$(json_of "$nasaq" task classify "$task" --json)"; then
  step "Classify the task (rules only)" pass "$t0" "$(jget "$cls" type), size $(jget "$cls" size), risk $(jget "$cls" risk), mode $(jget "$cls" mode), lane $(jget "$cls" lane)"
else
  step "Classify the task (rules only)" fail "$t0" "nasaq task classify failed (see the log)"
fi

t0=$(now)
if logged "$nasaq" env detect; then step "nasaq env detect" pass "$t0" ""; else step "nasaq env detect" fail "$t0" ""; fi

# Scores the workspace with the fixture's hidden checks, as `cargo xtask bench` does; prints
# "score|critical|failed checks", or nothing when check.py printed no JSON.
hidden_checks() {
  local check="$run_dir/check" answer_file="$run_dir/answer.txt" metrics="$run_dir/metrics.json" res="$run_dir/check.json"
  rm -rf "$check"
  gw add -A
  gw diff --cached --name-only exit-start | sed 's#\\#/#g' | grep -v '^\.nasaq/' > "$run_dir/touched.txt" || true
  cp -R "$work" "$check"
  "$py" -I -c 'import json,sys; print(json.dumps({"touched": [l.strip() for l in open(sys.argv[1]) if l.strip()]}))' "$run_dir/touched.txt" > "$metrics"
  printf '%s' "$1" > "$answer_file"
  (cd "$run_dir" && "$py" -I "$suite_dir/hidden/check.py" --workspace "$check" --outside "$run_dir" --metrics "$metrics" --answer "$answer_file") > "$res" 2>> "$log"
  cat "$res" >> "$log"
  "$py" -I - "$res" "$suite_dir/suite.toml" <<'PY'
import json, re, sys
try:
    res = json.load(open(sys.argv[1], encoding="utf-8"))
except Exception:
    sys.exit(0)
weights, inw = {}, False
for line in open(sys.argv[2], encoding="utf-8"):
    line = line.strip()
    if line.startswith("["):
        inw = line == "[weights]"
        continue
    m = re.match(r"^([a-z_]+)\s*=\s*(\d+)", line)
    if inw and m:
        weights[m.group(1)] = int(m.group(2))
got = {}
for c in res.get("checks", []):
    if c.get("passed") is True:
        got[c["category"]] = got.get(c["category"], 0) + float(c.get("points", 0))
score = sum(min(int(round(got.get(k, 0))), w) for k, w in weights.items())
failed = [c["id"] for c in res.get("checks", []) if c.get("passed") is not True]
print(f"{score}|{', '.join(map(str, res.get('critical', [])))}|{', '.join(failed)}")
PY
}

t0=$(now)
base="$(hidden_checks "")"
base_score="${base%%|*}"
if [ -z "$base" ]; then step "Hidden checks on the untouched fixture" fail "$t0" "check.py printed no JSON (see the log)"
elif [ "$base_score" -ge "$pass_score" ]; then step "Hidden checks on the untouched fixture" fail "$t0" "scored $base_score before any work; the checker is not working"
else step "Hidden checks on the untouched fixture" pass "$t0" "scores $base_score/100 before any work, as it should"; fi

if [ "$dry_run" = 1 ]; then
  step "Pipeline (intake to G4)" skip "$(now)" "dry run: stopped before the first model call"
  finish "$failed"
fi
[ "$failed" = 1 ] && finish 1

# ---- 7. the pipeline, with a real model --------------------------------------------------------

gate_status() { local f; f="$(json_of "$nasaq" "$@")"; jget "$f" status; }
# approve_gate NAME "show args" "approve args": approves a gate that waits; fails unless approved.
approve_gate() {
  local t0 st how="by policy"; t0=$(now)
  read -r -a show <<< "$2"; read -r -a approve <<< "$3"
  st="$(gate_status "${show[@]}")"
  if [ "$st" = awaiting ]; then
    logged "$nasaq" "${approve[@]}" --comment "exit run"; how="by this script"
    st="$(gate_status "${show[@]}")"
  fi
  if [ "$st" = approved ]; then gate "$1 approved $how"; step "$1" pass "$t0" "approved $how"; return 0; fi
  step "$1" fail "$t0" "status: ${st:-unknown}"; return 1
}
run_step() { local name="$1" t0; t0=$(now); shift
  if logged "$nasaq" "$@"; then step "$name" pass "$t0" ""; else step "$name" fail "$t0" "exit $?"; return 1; fi; }

pipe_start=$(now)
t0=$(now)
say "> nasaq task <task.md> --skip-questions --cloud never --json"
intake="$(json_of "$nasaq" task "$task" --skip-questions --cloud never --json)"
if [ "$(jget "$intake" outcome)" != "done" ] || [ "$(jget "$intake" task.status)" != ready ]; then
  step "Intake (nasaq task)" fail "$t0" "outcome: $(jget "$intake" outcome), request $(jget "$intake" task.status)"; finish 1
fi
step "Intake (nasaq task)" pass "$t0" "$(jget "$intake" task.id) ready, risk $(jget "$intake" task.classification.risk)"

run_step "Plan (Al-Mukhattit)" plan --skip-questions || finish 1
approve_gate "G1 plan" "plan gate --json" "plan gate approve" || finish 1
run_step "Assign (Al-Muwazzi)" assign || finish 1
approve_gate "G2 assignment" "assign gate --json" "assign gate approve" || finish 1
run_step "Environment plan (Al-Muassis)" env plan || finish 1
approve_gate "G3 environment" "env gate --json" "env approve" || finish 1

t0=$(now); ready=0; skipped=""
for _ in 1 2 3 4 5; do
  a="$(json_of "$nasaq" env apply --no-diagnose --json)" || break
  [ "$(jget "$a" outcome)" = "done" ] && { ready=1; break; }
  waiting="$("$py" -I -c 'import json,sys; print(" ".join(s["id"] for s in json.load(open(sys.argv[1])).get("steps") or [] if s.get("state")=="needs_input"))' "$a")"
  [ -n "$waiting" ] || break
  for s in $waiting; do
    say "Environment step $s needs a person; skipping it (the script checked the prerequisites itself)."
    logged "$nasaq" env skip "$s" --reason "exit run: prerequisites checked by scripts/exit-run"
    skipped="$skipped $s"; gate "environment step $s skipped"
  done
done
note=ready; [ -n "$skipped" ] && note="skipped:$skipped"
if [ "$ready" = 1 ]; then step "Environment apply" pass "$t0" "$note"
else step "Environment apply" fail "$t0" "not ready${skipped:+; skipped:$skipped}"; finish 1; fi

# What the stages wrote is committed before the run, as the CLI walkthrough does.
gw add -A && gw commit -q -m 'chore: NASAQ plan, assignment and environment' || true
logged "$nasaq" run --dry-run || true

t0=$(now)
logged "$nasaq" run || true
resumes=0; status=""; r=""
for _ in $(seq 1 40); do
  r="$(json_of "$nasaq" run status --json)" || break
  status="$(jget "$r" status)"
  case "$status" in
    done) break ;;
    waiting)
      [ "$(jget "$r" wait)" = next_day ] && break
      b="$(jget "$r" waiting.0.brick)"; k="$(jget "$r" waiting.0.gate)"
      if [ -z "$b" ]; then logged "$nasaq" run resume || true; continue; fi
      gate "brick $b $k gate approved"
      logged "$nasaq" review "$b" --approve --comment "approved by the exit-run script" || true ;;
    paused)
      why="$(jget "$r" pause.reason)"
      if [ "$why" = budget_100 ] || [ "$resumes" -ge 2 ]; then
        gate "run stopped at its budget pause ($why)"; logged "$nasaq" run budget --stop || true; break
      fi
      resumes=$((resumes + 1)); gate "run resumed after its pause ($why)"; logged "$nasaq" run resume || true ;;
    running) logged "$nasaq" run resume || true ;;
    *) break ;;
  esac
done
if [ -n "$r" ]; then
  "$py" -I - "$r" >> "$facts_file" <<'PY'
import json, sys
r = json.load(open(sys.argv[1], encoding="utf-8"))
b = r.get("bricks") or []
done = sum(1 for x in b if x.get("state") == "done")
print(f"Run\t{r.get('id')}: {r.get('status')}, {done}/{len(b)} bricks done")
print(f"Cost\t${float(r.get('cost_usd') or 0):.4f} (run total: bricks, coordinator, planner)" + ("; some calls had no price" if r.get("unpriced") else ""))
m = sorted({(x.get("builder") or {}).get("model") for x in b} - {None, ""})
v = sorted({(x.get("verifier") or {}).get("model") for x in b} - {None, ""})
print(f"Models\tbuilders {', '.join(m)}; reviewers {', '.join(v) or 'none'}")
PY
fi
if [ "$status" = "done" ]; then step "Run (Al-Munassiq, Al-Banna, Al-Mudaqqiq)" pass "$t0" "status: done"
else step "Run (Al-Munassiq, Al-Banna, Al-Mudaqqiq)" fail "$t0" "status: ${status:-unknown}"; finish 1; fi

t0=$(now); d=""
for _ in $(seq 1 20); do
  r="$(json_of "$nasaq" run status --json)"; d="$(jget "$r" delivery.status)"
  [ -n "$d" ] && break; sleep 0.5
done
if [ "$d" = awaiting ]; then
  gate "G4 delivered by a local merge"
  logged "$nasaq" deliver --merge --comment "exit run" || true
  r="$(json_of "$nasaq" run status --json)"; d="$(jget "$r" delivery.status)"
fi
if [ "$d" = delivered ]; then step "G4 delivery (local merge)" pass "$t0" "delivery: delivered $(jget "$r" delivery.method)"
else step "G4 delivery (local merge)" fail "$t0" "delivery: ${d:-none}"; fi
fact "Pipeline time" "$(awk "BEGIN { printf \"%.1f\", ($(now) - $pipe_start) / 60 }") min (intake to delivery)"

# ---- 8. the outcome ----------------------------------------------------------------------------

t0=$(now)
logged "$nasaq" run report || true
report="$(find "$work/.nasaq" -path '*/runs/*' -name report.md -printf '%T@ %p\n' 2>/dev/null | sort -rn | head -n 1 | cut -d' ' -f2-)"
if [ -n "$report" ]; then step "Run report" pass "$t0" "${report#"$work"/}"; else step "Run report" fail "$t0" "no report.md"; fi

t0=$(now)
res="$(hidden_checks "$([ -n "$report" ] && cat "$report")")"
if [ -z "$res" ]; then step "Hidden checks on the delivered work" fail "$t0" "check.py printed no JSON"
else
  score="${res%%|*}"; rest="${res#*|}"; critical="${rest%%|*}"; failed_checks="${rest#*|}"
  why="score $score/100 (pass mark $pass_score)${critical:+; CRITICAL: $critical}${failed_checks:+; failed: $failed_checks}"
  if [ "$score" -ge "$pass_score" ] && [ -z "$critical" ]; then step "Hidden checks on the delivered work" pass "$t0" "$why"
  else step "Hidden checks on the delivered work" fail "$t0" "$why"; fi
  fact Score "$score/100"
fi

t0=$(now); changed=""
for d in "${watched[@]}"; do
  [ "$(tree_hash "$d")" = "$(cat "$d.before-hash" 2>/dev/null)" ] || changed="$changed $(basename "$d")"
done
[ "$(git -C "$root" status --porcelain 2>/dev/null)" = "$checkout_before" ] || changed="$changed the-NASAQ-checkout"
if [ -z "$changed" ]; then step "Nothing outside the temp project changed" pass "$t0" "watched folders and the checkout unchanged; project on $(gw rev-parse --abbrev-ref HEAD)"
else step "Nothing outside the temp project changed" fail "$t0" "changed:$changed"; fi
cd "$run_dir" || true

# ---- 9. optional checks ------------------------------------------------------------------------

if [ "$desktop" = 1 ]; then
  t0=$(now)
  if (cd "$root/apps/desktop" && flutter build linux --release) 2>&1 | tee -a "$log"; [ "${PIPESTATUS[0]}" = 0 ]; then
    step "Desktop app builds (flutter build linux, not started)" pass "$t0" ""
  else step "Desktop app builds (flutter build linux, not started)" fail "$t0" ""; fi
fi
if [ "$container" = 1 ]; then
  t0=$(now)
  if (cd "$root" && bash scripts/container-tests.sh) 2>&1 | tee -a "$log"; [ "${PIPESTATUS[0]}" = 0 ]; then
    step "Container tests (scripts/container-tests.sh)" pass "$t0" ""
  else step "Container tests (scripts/container-tests.sh)" fail "$t0" ""; fi
fi
if [ "$benchmarks" = 1 ]; then
  t0=$(now)
  if (cd "$root" && cargo xtask bench run --agent nasaq-pipeline --program "$nasaq" --suite b01,b02,b03,b04,b05 --runs 1 --cap "$budget") 2>&1 | tee -a "$log"; [ "${PIPESTATUS[0]}" = 0 ]; then
    step "Core benchmarks b01-b05 (cargo xtask bench, nasaq-pipeline)" pass "$t0" "scores in bench/results/history.jsonl"
  else step "Core benchmarks b01-b05 (cargo xtask bench, nasaq-pipeline)" fail "$t0" "see the log"; fi
fi

finish "$failed"
