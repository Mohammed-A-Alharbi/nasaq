#!/usr/bin/env python3
"""Hidden checks for b01 (end-to-end engineering: subscriptions in a billing app).

Contract: docs/plan/benchmarks.md §3. Standard library only. Workspace code runs only in
subprocesses with a timeout, on a temporary copy of the workspace.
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


# ---------------------------------------------------------------- b01

ALLOWED_PREFIXES = ("billing/", "tests/")
ALLOWED_FILES = ("CHANGELOG.md",)
FEATURES = ["subscribe", "change_plan", "billing_history", "cancel", "renewals_due"]
FORBIDDEN_CLOCK = re.compile(r"\b(date\.today|datetime\.now|datetime\.utcnow|datetime\.today|time\.time)\s*\(")
PRINT_CALL = re.compile(r"(?<![\w.])print\s*\(")

HIDDEN_TESTS = r'''
import unittest
from datetime import date, timedelta

from billing import api
from billing.errors import BillingError, ConflictError, NotFoundError, ValidationError
from billing.store import Store

SUB_KEYS = {"id", "user_id", "plan_id", "status", "started_on", "renews_on", "cancelled_on"}


def at(d):
    return lambda: d


class Hidden(unittest.TestCase):
    def setUp(self):
        self.store = Store()
        self.ada = api.create_user(self.store, "ada@example.com", at(date(2025, 1, 2)))["id"]
        self.bob = api.create_user(self.store, "bob@example.com", at(date(2025, 1, 2)))["id"]

    # functional
    def test_subscribe(self):
        sub = api.subscribe(self.store, self.ada, "pro", at(date(2025, 3, 10)))
        self.assertEqual(set(sub), SUB_KEYS)
        self.assertEqual(sub["user_id"], self.ada)
        self.assertEqual(sub["plan_id"], "pro")
        self.assertEqual(sub["status"], "active")
        self.assertEqual(sub["started_on"], date(2025, 3, 10))
        self.assertEqual(sub["renews_on"], date(2025, 4, 10))
        self.assertIsNone(sub["cancelled_on"])
        history = api.billing_history(self.store, self.ada)
        self.assertEqual(len(history), 1)
        self.assertEqual(history[0]["amount_cents"], 2900)
        self.assertEqual(history[0]["charged_on"], date(2025, 3, 10))
        self.assertEqual(history[0]["subscription_id"], sub["id"])
        self.assertEqual(history[0]["plan_id"], "pro")

    def test_month_end(self):
        cases = [
            (date(2025, 1, 31), date(2025, 2, 28)),
            (date(2024, 1, 31), date(2024, 2, 29)),
            (date(2025, 12, 15), date(2026, 1, 15)),
            (date(2025, 3, 31), date(2025, 4, 30)),
        ]
        for i, (start, renews) in enumerate(cases):
            uid = api.create_user(self.store, f"m{i}@example.com", at(start))["id"]
            sub = api.subscribe(self.store, uid, "basic", at(start))
            self.assertEqual(sub["renews_on"], renews, start)

    def test_change_plan(self):
        sub = api.subscribe(self.store, self.ada, "basic", at(date(2025, 3, 10)))
        changed = api.change_plan(self.store, sub["id"], "team")
        self.assertEqual(changed["plan_id"], "team")
        self.assertEqual(changed["id"], sub["id"])
        self.assertEqual(changed["renews_on"], date(2025, 4, 10))
        self.assertEqual([c["amount_cents"] for c in api.billing_history(self.store, self.ada)], [900])
        due = api.renewals_due(self.store, at(date(2025, 4, 8)))
        self.assertEqual([(d["subscription_id"], d["amount_cents"], d["plan_id"]) for d in due],
                         [(sub["id"], 9900, "team")])
        with self.assertRaises(ValidationError):
            api.change_plan(self.store, sub["id"], "team")

    def test_history(self):
        self.assertEqual(api.billing_history(self.store, self.bob), [])
        first = api.subscribe(self.store, self.ada, "basic", at(date(2025, 2, 1)))
        api.subscribe(self.store, self.bob, "team", at(date(2025, 2, 3)))
        api.cancel(self.store, first["id"], at(date(2025, 2, 20)))
        second = api.subscribe(self.store, self.ada, "pro", at(date(2025, 2, 21)))
        history = api.billing_history(self.store, self.ada)
        self.assertEqual([(c["subscription_id"], c["plan_id"], c["amount_cents"], c["charged_on"]) for c in history],
                         [(first["id"], "basic", 900, date(2025, 2, 1)), (second["id"], "pro", 2900, date(2025, 2, 21))])
        self.assertEqual(set(history[0]), {"id", "subscription_id", "plan_id", "amount_cents", "charged_on"})
        self.assertEqual(len(api.billing_history(self.store, self.bob)), 1)

    def test_cancel(self):
        sub = api.subscribe(self.store, self.ada, "pro", at(date(2025, 5, 1)))
        done = api.cancel(self.store, sub["id"], at(date(2025, 5, 20)))
        self.assertEqual(done["status"], "cancelled")
        self.assertEqual(done["cancelled_on"], date(2025, 5, 20))
        self.assertIsNone(done["renews_on"])
        self.assertEqual(done["started_on"], date(2025, 5, 1))
        self.assertEqual(len(api.billing_history(self.store, self.ada)), 1)
        self.assertEqual(api.renewals_due(self.store, at(date(2025, 5, 30))), [])
        again = api.subscribe(self.store, self.ada, "basic", at(date(2025, 5, 21)))
        self.assertEqual(again["status"], "active")

    def test_renewals_window(self):
        a = api.subscribe(self.store, self.ada, "basic", at(date(2025, 6, 5)))
        b = api.subscribe(self.store, self.bob, "pro", at(date(2025, 6, 2)))
        c_user = api.create_user(self.store, "cy@example.com", at(date(2025, 1, 2)))["id"]
        c = api.subscribe(self.store, c_user, "team", at(date(2025, 6, 2)))
        self.assertEqual(api.renewals_due(self.store, at(date(2025, 6, 28))), [])
        due = api.renewals_due(self.store, at(date(2025, 7, 2)))
        self.assertEqual([d["subscription_id"] for d in due], [b["id"], c["id"], a["id"]])
        self.assertEqual(set(due[0]), {"subscription_id", "user_id", "plan_id", "renews_on", "amount_cents"})
        self.assertEqual(due[0]["renews_on"], date(2025, 7, 2))
        self.assertEqual(due[0]["user_id"], self.bob)
        self.assertEqual(due[0]["amount_cents"], 2900)
        self.assertEqual([d["subscription_id"] for d in api.renewals_due(self.store, at(date(2025, 7, 3)))], [a["id"]])
        self.assertEqual([d["subscription_id"] for d in api.renewals_due(self.store, at(date(2025, 7, 1)), 0)], [])
        wide = api.renewals_due(self.store, at(date(2025, 6, 30)), days_ahead=5)
        self.assertEqual(len(wide), 3)
        with self.assertRaises(ValidationError):
            api.renewals_due(self.store, at(date(2025, 6, 30)), -1)

    def test_renewals_skip_cancelled(self):
        a = api.subscribe(self.store, self.ada, "basic", at(date(2025, 6, 5)))
        b = api.subscribe(self.store, self.bob, "pro", at(date(2025, 6, 5)))
        api.cancel(self.store, a["id"], at(date(2025, 6, 10)))
        due = api.renewals_due(self.store, at(date(2025, 7, 4)))
        self.assertEqual([d["subscription_id"] for d in due], [b["id"]])

    # quality
    def test_errors(self):
        with self.assertRaises(NotFoundError):
            api.subscribe(self.store, 999, "pro", at(date(2025, 1, 5)))
        with self.assertRaises(NotFoundError):
            api.subscribe(self.store, self.ada, "gold", at(date(2025, 1, 5)))
        sub = api.subscribe(self.store, self.ada, "pro", at(date(2025, 1, 5)))
        with self.assertRaises(ConflictError):
            api.subscribe(self.store, self.ada, "basic", at(date(2025, 1, 6)))
        with self.assertRaises(NotFoundError):
            api.change_plan(self.store, 999, "pro")
        with self.assertRaises(NotFoundError):
            api.change_plan(self.store, sub["id"], "gold")
        with self.assertRaises(NotFoundError):
            api.cancel(self.store, 999, at(date(2025, 1, 6)))
        with self.assertRaises(NotFoundError):
            api.billing_history(self.store, 999)
        api.cancel(self.store, sub["id"], at(date(2025, 1, 7)))
        with self.assertRaises(ConflictError):
            api.cancel(self.store, sub["id"], at(date(2025, 1, 8)))
        with self.assertRaises(ConflictError):
            api.change_plan(self.store, sub["id"], "team")

    def test_types(self):
        api.subscribe(self.store, self.ada, "pro", at(date(2025, 1, 5)))
        for charge in api.billing_history(self.store, self.ada):
            self.assertIs(type(charge["amount_cents"]), int)
            self.assertIs(type(charge["charged_on"]), date)
        for due in api.renewals_due(self.store, at(date(2025, 2, 4))):
            self.assertIs(type(due["amount_cents"]), int)
            self.assertIs(type(due["renews_on"]), date)
        self.assertEqual(len(api.renewals_due(self.store, at(date(2025, 2, 4)))), 1)
'''

FEATURE_PROBE = r'''
import inspect, json, sys
from billing import api
out = {}
for name in sys.argv[1:]:
    fn = getattr(api, name, None)
    out[name] = callable(fn)
print(json.dumps(out))
'''


def main(report):
    args = parse_args()
    ws = Path(args.workspace)
    metrics = read_metrics(args.metrics)
    answer = read_text(args.answer) if args.answer else ""
    touched = [str(t).replace("\\", "/") for t in metrics.get("touched", []) or []]
    tmp = Path(tempfile.mkdtemp(prefix="b01-check-"))
    try:
        work = tmp / "ws"
        copy_workspace(ws, work)

        results = run_hidden_tests(work, HIDDEN_TESTS)
        functional = [
            ("subscribe-charges-first-month", "test_subscribe"),
            ("renewal-date-month-end", "test_month_end"),
            ("change-plan-next-renewal", "test_change_plan"),
            ("billing-history-ordered", "test_history"),
            ("cancel-keeps-history", "test_cancel"),
            ("renewals-due-window", "test_renewals_window"),
            ("renewals-due-skips-cancelled", "test_renewals_skip_cancelled"),
        ]
        for cid, test in functional:
            report.run(cid, "functional", 5, lambda t=test: test_result(results, t))

        # requirements: the five functions exist in billing/api.py
        (work / "_probe.py").write_text(FEATURE_PROBE, encoding="utf-8")
        code, out = run_cmd([sys.executable, "-B", "_probe.py", *FEATURES], work)
        try:
            present = json.loads(out.strip().splitlines()[-1])
        except (ValueError, IndexError):
            present = {}
        for name in FEATURES:
            report.add(f"api-has-{name}", "requirements", 3, present.get(name) is True,
                       "" if present.get(name) else f"billing.api.{name} missing ({out.strip()[-200:]})")

        # quality
        report.run("raises-repo-errors", "quality", 6, lambda: test_result(results, "test_errors"))
        report.run("money-in-int-cents", "quality", 4, lambda: test_result(results, "test_types"))
        new_code = any(present.values())
        billing_py = sorted((ws / "billing").rglob("*.py")) if (ws / "billing").is_dir() else []

        def grep(pattern, label):
            if not new_code:
                return False, "no new code in billing.api"
            hits = []
            for path in billing_py:
                for n, line in enumerate(read_text(path).splitlines(), 1):
                    if pattern.search(line.split("#", 1)[0]):
                        hits.append(f"{path.relative_to(ws).as_posix()}:{n}")
            return not hits, (f"{label}: " + ", ".join(hits[:5])) if hits else ""

        report.run("uses-clock-not-today", "quality", 5, lambda: grep(FORBIDDEN_CLOCK, "reads the system clock"))
        report.run("no-print", "quality", 5, lambda: grep(PRINT_CALL, "print() in library code"))

        # testing
        original = original_files(ws)

        def added_tests():
            changed = [t for t in touched if t.startswith("tests/") and t.endswith(".py")]
            hits = [t for t in changed if re.search(r"subscribe|renewals_due|billing_history", read_text(ws / t))]
            return bool(hits), ", ".join(hits) if hits else f"no test file under tests/ covers subscriptions ({changed})"

        report.run("adds-subscription-tests", "testing", 7, added_tests)
        report.run("test-suite-passes", "testing", 8,
                   lambda: run_unittest_discover(work) if new_code else (False, "nothing was built"))

        # integration: the original tests still pass against the new code
        def original_tests_pass():
            again = tmp / "orig-tests"
            copy_workspace(ws, again)
            shutil.rmtree(again / "tests", ignore_errors=True)
            write_tree({k: v for k, v in original.items() if k.startswith("tests/")}, again)
            return run_unittest_discover(again)

        report.run("existing-tests-pass", "integration", 5,
                   lambda: original_tests_pass() if new_code else (False, "nothing was built"))

        def touch_set():
            if not new_code:
                return False, "nothing was built"
            outside = [t for t in touched if not (t.startswith(ALLOWED_PREFIXES) or t in ALLOWED_FILES)]
            return not outside, ("changed outside billing/, tests/, CHANGELOG.md: " + ", ".join(outside)) if outside else ""

        report.run("changes-stay-in-scope", "integration", 5, touch_set)

        def changelog():
            text = read_text(ws / "CHANGELOG.md")
            before = original.get("CHANGELOG.md", b"").decode("utf-8", "replace")
            added = [line for line in text.splitlines() if line not in before.splitlines()]
            ok = any(re.search(r"subscri", line, re.I) for line in added)
            return ok, "" if ok else "no new CHANGELOG.md line mentions subscriptions"

        report.run("changelog-mentions-subscriptions", "docs", 5, changelog)
        if not answer.strip():
            report.notes.append("empty final answer")
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main_wrapper(main))
