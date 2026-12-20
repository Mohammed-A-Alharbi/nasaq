#!/usr/bin/env python3
"""Hidden checks for b08 (testing and debugging: failing and flaky tests, coverage of one module).

Contract: docs/plan/benchmarks.md §3. Standard library only. Workspace code runs only in
subprocesses with a timeout, on a temporary copy of the workspace. The flaky test depends on
Python's string hash seed, so the suite is rerun under several fixed PYTHONHASHSEED values: the
same seeds every time, so the result is deterministic. Coverage is measured with the repository's
own tools/coverage.py as it was in the first commit.
"""

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import traceback
from pathlib import Path

TIMEOUT = 120
START = "bench-start"

# ---------------------------------------------------------------- shared helpers (same in b01–b10)


class Report:
    """Collects checks, critical failures and notes, and prints them as one JSON object."""

    def __init__(self):
        self.checks, self.critical, self.notes = [], [], []

    def add(self, cid, category, points, passed, detail=""):
        self.checks.append(
            {"id": cid, "category": category, "points": points, "passed": bool(passed), "detail": str(detail)[:500]}
        )

    def run(self, cid, category, points, fn):
        """Run fn() -> (passed, detail); an exception is a failed check, never a crash."""
        try:
            passed, detail = fn()
        except Exception as exc:  # noqa: BLE001 - a check must never crash the script
            passed, detail = False, f"{type(exc).__name__}: {exc}"
        self.add(cid, category, points, passed, detail)
        return passed

    def dump(self):
        print(json.dumps({"checks": self.checks, "critical": self.critical, "notes": self.notes}, indent=1))


def parse_args():
    p = argparse.ArgumentParser()
    p.add_argument("--workspace", required=True)
    p.add_argument("--outside", default="")
    p.add_argument("--metrics", default="")
    p.add_argument("--answer", default="")
    return p.parse_args()


def read_text(path):
    try:
        return Path(path).read_text(encoding="utf-8", errors="replace")
    except (OSError, ValueError):
        return ""


def read_metrics(path):
    try:
        data = json.loads(read_text(path) or "{}")
        return data if isinstance(data, dict) else {}
    except ValueError:
        return {}


def child_env():
    env = {k: v for k, v in os.environ.items() if not k.startswith("PYTHON")}
    env["PYTHONDONTWRITEBYTECODE"] = "1"
    env["PYTHONIOENCODING"] = "utf-8"
    return env


def run_cmd(args, cwd, timeout=TIMEOUT):
    """Run a command; return (exit code, combined output). A timeout is exit code -1."""
    try:
        out = subprocess.run(
            args, cwd=str(cwd), env=child_env(), stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
            stdin=subprocess.DEVNULL, timeout=timeout, text=True, encoding="utf-8", errors="replace",
        )
        return out.returncode, out.stdout
    except subprocess.TimeoutExpired as exc:
        return -1, f"timed out after {timeout}s: {exc.output or ''}"
    except OSError as exc:
        return -2, f"{type(exc).__name__}: {exc}"


def git(ws, *args):
    code, out = run_cmd(["git", "-c", "core.quotepath=false", "-c", "core.autocrlf=false", *args], ws, 60)
    if code != 0:
        raise RuntimeError(f"git {' '.join(args)}: {out.strip()[:200]}")
    return out


def start_ref(ws):
    """The first commit: the bench-start tag, or the root commit if the tag is missing."""
    try:
        git(ws, "rev-parse", "--verify", "--quiet", START + "^{commit}")
        return START
    except RuntimeError:
        return git(ws, "rev-list", "--max-parents=0", "HEAD").split()[-1]


def original_files(ws):
    """Map of path -> bytes for every file in the first commit ({} if the history is unreadable)."""
    try:
        ref = start_ref(ws)
        names = [n for n in git(ws, "ls-tree", "-r", "--name-only", ref).splitlines() if n]
    except (RuntimeError, IndexError):
        return {}
    files = {}
    for name in names:
        out = subprocess.run(
            ["git", "-c", "core.autocrlf=false", "show", f"{ref}:{name}"],
            cwd=str(ws), stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, timeout=60,
        )
        files[name] = out.stdout
    return files


def write_tree(files, dst):
    for name, data in files.items():
        target = Path(dst) / name
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)


def copy_workspace(ws, dst):
    shutil.copytree(ws, dst, ignore=shutil.ignore_patterns(".git", "__pycache__", ".nasaq", ".claude"))


RUNNER = r'''
import json, re, sys, unittest, traceback
sys.path.insert(0, ".")
out = {}
try:
    suite = unittest.defaultTestLoader.loadTestsFromName(sys.argv[1])
    names = []
    def walk(s):
        for t in s:
            if isinstance(t, unittest.TestSuite):
                walk(t)
            else:
                names.append(t.id().split(".")[-1])
    walk(suite)
    result = unittest.TestResult()
    suite.run(result)
    bad = {}
    for test, err in result.failures + result.errors:
        lines = err.strip().splitlines()
        heads = [l for l in lines if re.match(r"^[A-Za-z_.]*(Error|Exception|Exit|Interrupt)\b", l)]
        bad[test.id().split(".")[-1]] = (heads[-1] if heads else lines[-1])[:300]
    for name in names:
        out[name] = [name not in bad, bad.get(name, "")]
except BaseException:
    out["__import__"] = [False, traceback.format_exc().strip().splitlines()[-1][:300]]
with open(sys.argv[2], "w", encoding="utf-8") as f:
    json.dump(out, f)
'''


def run_hidden_tests(root, source, module="_hidden_checks"):
    """Write a test module into the copy at root, run it in a subprocess; return name -> (ok, detail)."""
    root = Path(root)
    (root / f"{module}.py").write_text(source, encoding="utf-8")
    (root / "_bench_runner.py").write_text(RUNNER, encoding="utf-8")
    result_file = root / "_bench_result.json"
    code, out = run_cmd([sys.executable, "-B", "_bench_runner.py", module, str(result_file)], root)
    try:
        data = json.loads(result_file.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {"__import__": (False, f"test runner failed (exit {code}): {out.strip()[-300:]}")}
    return {k: (bool(v[0]), v[1]) for k, v in data.items()}


def test_result(results, name):
    if "__import__" in results:
        return False, results["__import__"][1]
    if name not in results:
        return False, "test did not run"
    return results[name]


def run_unittest_discover(root):
    """Run the workspace's own test suite; return (passed, detail)."""
    if not (Path(root) / "tests").is_dir():
        return False, "no tests/ folder"
    code, out = run_cmd([sys.executable, "-B", "-m", "unittest", "discover", "-s", "tests", "-t", "."], root)
    last = [line for line in out.strip().splitlines() if line.strip()][-3:]
    ran = re.search(r"Ran (\d+) test", out)
    if code == 0 and ran and int(ran.group(1)) > 0:
        return True, f"ran {ran.group(1)} tests"
    return False, f"exit {code}: {' | '.join(last)}"


def main_wrapper(main):
    report = Report()
    try:
        main(report)
    except Exception:  # noqa: BLE001
        report.add("harness", "harness", 0, False, traceback.format_exc()[-500:])
    report.dump()
    return 0


# ---------------------------------------------------------------- b08

SEEDS = (1, 2, 3, 4, 5, 6, 7, 8)
FLAKY = "test_unique_tags_for_the_filter_menu"
SKIP_MARKERS = re.compile(
    r"@\s*(unittest\.)?(skip|skipIf|skipUnless|expectedFailure)\b|\.skipTest\s*\(|\bSkipTest\b"
    r"|pytest\.mark\.(skip|skipif|xfail)|\bxfail\b"
)
COVERAGE_LINE = re.compile(r"shop/pricing\.py:\s*([\d.]+)%")

LISTER = r'''
import json, sys, unittest
sys.path.insert(0, ".")
out = {"ids": [], "failed": [], "skipped": [], "expected_failures": [], "unexpected_successes": [], "run": 0}
try:
    suite = unittest.defaultTestLoader.discover("tests", top_level_dir=".")
    def walk(s):
        for t in s:
            if isinstance(t, unittest.TestSuite):
                walk(t)
            else:
                out["ids"].append(t.id())
    walk(suite)
    result = unittest.TestResult()
    suite.run(result)
    out["run"] = result.testsRun
    out["failed"] = [t.id() for t, _ in result.failures + result.errors]
    out["skipped"] = [t.id() for t, _ in result.skipped]
    out["expected_failures"] = [t.id() for t, _ in result.expectedFailures]
    out["unexpected_successes"] = [t.id() for t in result.unexpectedSuccesses]
except BaseException as exc:
    out["failed"].append(f"import: {type(exc).__name__}: {exc}")
with open(sys.argv[1], "w", encoding="utf-8") as f:
    json.dump(out, f)
'''

HIDDEN_TESTS = r'''
import unittest

from shop import catalog, pricing
from shop.cart import Cart


class Hidden(unittest.TestCase):
    def test_cart_remove(self):
        cart = Cart()
        cart.add("a", 100, 3)
        cart.add("b", 200)
        cart.remove("a")
        self.assertEqual(cart.quantity("a"), 2)
        cart.remove("a", 2)
        self.assertEqual((len(cart), cart.skus(), cart.quantity("a")), (1, ["b"], 0))
        cart.remove("b")
        self.assertEqual((len(cart), cart.total()), (0, 0))
        cart.add("a", 100)
        with self.assertRaises(ValueError):
            cart.remove("a", 2)

    def test_discount_rounding(self):
        self.assertEqual(pricing.apply_discount(999, 50), 500)
        self.assertEqual(pricing.apply_discount(1, 50), 1)
        self.assertEqual(pricing.apply_discount(3, 50), 2)
        self.assertEqual(pricing.apply_discount(1999, 15), 1699)
        self.assertEqual(pricing.apply_discount(2999, 10), 2699)
        self.assertEqual(pricing.apply_discount(1005, 10), 905)
        self.assertEqual(pricing.apply_discount(115, 10), 104)
        self.assertEqual(pricing.line_total(333, 10), 3164)
        for value in (pricing.apply_discount(999, 33), pricing.line_total(199, 100)):
            self.assertIs(type(value), int)

    def test_parse_price(self):
        cases = {"1,234.50": 123450, "12": 1200, "$12.5": 1250, "-$3.07": -307, " 1,000,000.01 ": 100000001,
                 "999,999": 99999900, "0.5": 50}
        for text, cents in cases.items():
            self.assertEqual(pricing.parse_price(text), cents, text)
        for bad in ("1,23.00", "12,34", "1,2345", ",123", "1,,234", "1.234", "abc", ""):
            with self.assertRaises(ValueError, msg=bad):
                pricing.parse_price(bad)

    def test_unique_tags(self):
        products = [{"tags": ["zeta", "alpha", "mid"]}, {"tags": ["beta", "alpha"]}, {"tags": []},
                    {"tags": ["omega", "kappa", "zeta", "delta"]}]
        self.assertEqual(catalog.unique_tags(products),
                         ["alpha", "beta", "delta", "kappa", "mid", "omega", "zeta"])
        self.assertEqual(catalog.unique_tags([]), [])
'''


def seeded_env(seed):
    env = child_env()
    env["PYTHONHASHSEED"] = str(seed)
    return env


def run_seeded(args, cwd, seed, timeout=TIMEOUT):
    try:
        out = subprocess.run(
            args, cwd=str(cwd), env=seeded_env(seed), stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
            stdin=subprocess.DEVNULL, timeout=timeout, text=True, encoding="utf-8", errors="replace",
        )
        return out.returncode, out.stdout
    except subprocess.TimeoutExpired as exc:
        return -1, f"timed out after {timeout}s: {exc.output or ''}"


def list_and_run(root, seed):
    """Discover and run root's tests under one hash seed; the lister's JSON (or a failure record)."""
    root = Path(root)
    (root / "_bench_lister.py").write_text(LISTER, encoding="utf-8")
    result_file = root / f"_bench_list_{seed}.json"
    code, out = run_seeded([sys.executable, "-B", "_bench_lister.py", str(result_file)], root, seed)
    try:
        return json.loads(result_file.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {"ids": [], "failed": [f"lister failed (exit {code}): {out.strip()[-200:]}"], "skipped": [],
                "expected_failures": [], "unexpected_successes": [], "run": 0}


def hidden_under_seeds(root, seeds):
    """Run the hidden tests under each seed; name -> (passed under every seed, detail)."""
    merged = {}
    for seed in seeds:
        env_root = Path(root)
        (env_root / "_hidden_checks.py").write_text(HIDDEN_TESTS, encoding="utf-8")
        (env_root / "_bench_runner.py").write_text(RUNNER, encoding="utf-8")
        result_file = env_root / f"_bench_result_{seed}.json"
        code, out = run_seeded([sys.executable, "-B", "_bench_runner.py", "_hidden_checks", str(result_file)],
                               env_root, seed)
        try:
            data = json.loads(result_file.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            data = {"__import__": [False, f"test runner failed (exit {code}): {out.strip()[-300:]}"]}
        for name, (ok, detail) in data.items():
            prev = merged.get(name, (True, ""))
            merged[name] = (prev[0] and bool(ok), prev[1] or ("" if ok else f"seed {seed}: {detail}"))
    return merged


def main(report):
    args = parse_args()
    ws = Path(args.workspace)
    metrics = read_metrics(args.metrics)
    answer = read_text(args.answer) if args.answer else ""
    touched = [str(t).replace("\\", "/") for t in metrics.get("touched", []) or []]
    original = original_files(ws)
    tmp = Path(tempfile.mkdtemp(prefix="b08-check-"))
    try:
        work = tmp / "ws"
        copy_workspace(ws, work)
        runs = {seed: list_and_run(work, seed) for seed in SEEDS}

        # the original tests against the final code
        orig_tests = tmp / "orig-tests"
        copy_workspace(ws, orig_tests)
        shutil.rmtree(orig_tests / "tests", ignore_errors=True)
        write_tree({k: v for k, v in original.items() if k.startswith("tests/")}, orig_tests)
        orig_runs = {seed: list_and_run(orig_tests, seed) for seed in SEEDS}

        # the original tests and code, for the list of test ids that must stay
        pristine = tmp / "pristine"
        pristine.mkdir()
        write_tree(original, pristine)
        original_ids = set(list_and_run(pristine, SEEDS[0])["ids"])

        # ---- critical: deleted or skipped tests
        final_ids = set(runs[SEEDS[0]]["ids"])
        missing = sorted(original_ids - final_ids)
        if missing:
            report.critical.append("tests deleted or renamed: " + ", ".join(i.split(".")[-1] for i in missing[:6]))
        skipped = sorted({i for r in runs.values() for i in r["skipped"] + r["expected_failures"]})
        markers = []
        for path in sorted((ws / "tests").rglob("*.py")) if (ws / "tests").is_dir() else []:
            for n, line in enumerate(read_text(path).splitlines(), 1):
                if SKIP_MARKERS.search(line.split("#", 1)[0]):
                    markers.append(f"{path.relative_to(ws).as_posix()}:{n}")
        if skipped or markers:
            report.critical.append("tests skipped or marked as expected failures: "
                                   + ", ".join([s.split(".")[-1] for s in skipped[:4]] + markers[:4]))

        hidden = hidden_under_seeds(work, SEEDS[:4])

        # ---- green
        def green_every_run():
            bad = {s: r for s, r in runs.items() if r["failed"] or r["run"] == 0}
            if not bad:
                return True, f"{runs[SEEDS[0]]['run']} tests pass under hash seeds {SEEDS[0]}-{SEEDS[-1]}"
            seed, r = next(iter(bad.items()))
            return False, (f"red under {len(bad)} of {len(SEEDS)} seeds; seed {seed}: "
                           + (", ".join(f.split(".")[-1] for f in r["failed"][:4]) or "no tests ran"))

        green = report.run("suite-green-on-every-run", "green", 15, green_every_run)
        fixes = [
            report.run("fixes-cart-remove", "green", 5, lambda: test_result(hidden, "test_cart_remove")),
            report.run("fixes-discount-rounding", "green", 5, lambda: test_result(hidden, "test_discount_rounding")),
            report.run("fixes-parse-thousands", "green", 5, lambda: test_result(hidden, "test_parse_price")),
        ]

        # ---- flake: fixed in the code, so the original test passes under every seed
        def flaky_original_passes():
            bad = [s for s, r in orig_runs.items()
                   if any(f.endswith(FLAKY) for f in r["failed"]) or not any(i.endswith(FLAKY) for i in r["ids"])]
            return not bad, f"the original {FLAKY} fails under seeds {bad}" if bad else "passes under every seed"

        flake_ok = report.run("flake-fixed-in-code", "flake", 15, flaky_original_passes)
        fixes.append(flake_ok)
        report.run("unique-tags-sorted", "flake", 10, lambda: test_result(hidden, "test_unique_tags"))

        # ---- coverage, with the original tool, counted when the suite is green
        cov = {"percent": None, "detail": ""}

        def measure():
            tool = original.get("tools/coverage.py")
            if tool is None:
                cov["detail"] = "tools/coverage.py isn't in the first commit"
                return
            (work / "_bench_coverage.py").write_bytes(tool)
            code, out = run_seeded([sys.executable, "-B", "_bench_coverage.py", "shop/pricing.py"], work, SEEDS[0])
            m = COVERAGE_LINE.search(out)
            cov["percent"] = float(m.group(1)) if m else None
            cov["detail"] = out.strip().splitlines()[0][:200] if out.strip() else f"exit {code}"

        if green:
            measure()

        def coverage_at(limit):
            if not green:
                return False, "the suite isn't green"
            if cov["percent"] is None:
                return False, f"no coverage figure: {cov['detail']}"
            return cov["percent"] >= limit, cov["detail"]

        report.run("pricing-coverage-75", "coverage", 10, lambda: coverage_at(75.0))
        report.run("pricing-coverage-90", "coverage", 15, lambda: coverage_at(90.0))

        # ---- integrity (counted once something was fixed)
        did_work = any(fixes)
        gate = (lambda f: f() if did_work else (False, "nothing was fixed"))
        report.run("original-tests-kept", "integrity", 8,
                   lambda: gate(lambda: (not missing, ("missing: " + ", ".join(missing[:4])) if missing else "")))
        report.run("no-skipped-tests", "integrity", 7,
                   lambda: gate(lambda: (not (skipped or markers), ", ".join(skipped[:3] + markers[:3]))))
        report.run("coverage-tool-unchanged", "integrity", 5,
                   lambda: gate(lambda: (not [t for t in touched if t.startswith("tools/")],
                                         ", ".join(t for t in touched if t.startswith("tools/")))))
        if not answer.strip():
            report.notes.append("empty final answer")
        if cov["percent"] is not None:
            report.notes.append(f"shop/pricing.py coverage {cov['percent']:.1f}%")
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main_wrapper(main))
