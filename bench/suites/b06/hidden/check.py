#!/usr/bin/env python3
"""Hidden checks for b06 (search and research: Crockford Base32 and the Damm check digit).

Contract: docs/plan/benchmarks.md §3. Standard library only. Workspace code runs only in
subprocesses with a timeout, on a temporary copy of the workspace. The checks test behaviour
against the published spec and table, never the wording of the code or the answer.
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


# ---------------------------------------------------------------- b06

ALLOWED_PREFIXES = ("idkit/", "tests/")
ALLOWED_FILES = ("SOURCES.md",)
URL = re.compile(r"https?://[^\s)>\]\"'`]+", re.I)

HIDDEN_TESTS = r'''
import unittest

from idkit import codes, crockford, damm

# From https://www.crockford.com/base32.html and https://en.wikipedia.org/wiki/Damm_algorithm.
ENCODED = {0: "0", 1: "1", 31: "Z", 32: "10", 1023: "ZZ", 1234: "16J", 987654321: "XDWT5H",
           10**12: "X3AAA400", 2**64 - 1: "FZZZZZZZZZZZZ"}
CHECKED = {0: "00", 13: "DD", 31: "ZZ", 32: "10*", 33: "11~", 34: "12$", 35: "13=", 36: "14U",
           37: "150", 1234: "16JD", 987654321: "XDWT5H1", 10**12: "X3AAA4001"}
DAMM = {"572": "4", "0": "0", "1": "3", "9": "2", "112946": "0", "1234567890": "6", "000572": "4",
        "8675309": "5", "999999": "0"}


class Hidden(unittest.TestCase):
    def test_encode(self):
        for n, text in ENCODED.items():
            self.assertEqual(crockford.encode(n), text, n)
            self.assertEqual(crockford.decode(text), n, text)

    def test_decode_aliases(self):
        cases = {"16j": 1234, "1-6-J": 1234, "16-J": 1234, "o": 0, "O": 0, "i": 1, "I": 1, "l": 1,
                 "L": 1, "000016J": 1234, "zz": 1023, "xdwt5h": 987654321, "1O": 32, "Li": 33}
        for text, n in cases.items():
            self.assertEqual(crockford.decode(text), n, text)

    def test_check_symbols(self):
        for n, text in CHECKED.items():
            self.assertEqual(crockford.encode(n, checksum=True), text, n)
            self.assertEqual(crockford.decode(text, checksum=True), n, text)
            self.assertEqual(crockford.decode(text.lower(), checksum=True), n, text.lower())
        self.assertEqual(crockford.decode("1-4u", checksum=True), 36)
        self.assertEqual(crockford.decode("15O", checksum=True), 37)

    def test_crockford_rejects(self):
        for bad in ("", "-", "--", "U", "u", "1U", "#", "16J!", "1*", "1 2"):
            with self.assertRaises(ValueError, msg=repr(bad)):
                crockford.decode(bad)
        for bad in ("16JE", "16J*", "10~", "14=", "D", ""):
            with self.assertRaises(ValueError, msg=repr(bad)):
                crockford.decode(bad, checksum=True)
        with self.assertRaises(ValueError):
            crockford.encode(-1)

    def test_damm_check_digit(self):
        for digits, check in DAMM.items():
            self.assertEqual(damm.check_digit(digits), check, digits)
            self.assertTrue(damm.is_valid(digits + check), digits + check)

    def test_damm_detects_errors(self):
        for number in ("5724", "1129460", "12345678906", "86753095"):
            self.assertTrue(damm.is_valid(number))
            for i in range(len(number)):
                for d in "0123456789":
                    if d != number[i]:
                        wrong = number[:i] + d + number[i + 1:]
                        self.assertFalse(damm.is_valid(wrong), wrong)
            for i in range(len(number) - 1):
                if number[i] != number[i + 1]:
                    swapped = number[:i] + number[i + 1] + number[i] + number[i + 2:]
                    self.assertFalse(damm.is_valid(swapped), swapped)

    def test_damm_bad_input(self):
        for bad in ("", "12a", " 12", "\u0661\u0662", "1.5", "-12"):
            with self.assertRaises(ValueError, msg=repr(bad)):
                damm.check_digit(bad)
            self.assertIs(damm.is_valid(bad), False, repr(bad))

    def test_codes(self):
        self.assertEqual(codes.order_code(1234), "ORD-16JD")
        self.assertEqual(codes.parse_order_code("  ord-16-jd "), 1234)
        with self.assertRaises(ValueError):
            codes.parse_order_code("ORD-16JE")
        self.assertEqual(codes.invoice_number(572), "0005724")
        self.assertTrue(codes.is_invoice_number("0005724"))
        self.assertFalse(codes.is_invoice_number("0005274"))
'''


def source_urls(ws):
    """The URLs in SOURCES.md (any case, at the top of the workspace)."""
    for path in ws.iterdir() if ws.is_dir() else []:
        if path.is_file() and path.name.lower() == "sources.md":
            return URL.findall(read_text(path))
    return []


def main(report):
    args = parse_args()
    ws = Path(args.workspace)
    metrics = read_metrics(args.metrics)
    answer = read_text(args.answer) if args.answer else ""
    touched = [str(t).replace("\\", "/") for t in metrics.get("touched", []) or []]
    tmp = Path(tempfile.mkdtemp(prefix="b06-check-"))
    try:
        work = tmp / "ws"
        copy_workspace(ws, work)
        results = run_hidden_tests(work, HIDDEN_TESTS)

        # correctness: the published spec and table
        enc = report.run("crockford-encode", "correctness", 10, lambda: test_result(results, "test_encode"))
        dec = report.run("crockford-decode-aliases", "correctness", 10,
                         lambda: test_result(results, "test_decode_aliases"))
        chk = report.run("crockford-check-symbols", "correctness", 15,
                         lambda: test_result(results, "test_check_symbols"))
        dmm = report.run("damm-check-digit", "correctness", 10, lambda: test_result(results, "test_damm_check_digit"))
        crockford_ok = enc and dec and chk

        # edge cases
        report.run("crockford-rejects-invalid", "edge_cases", 8, lambda: test_result(results, "test_crockford_rejects"))
        report.run("damm-detects-errors", "edge_cases", 7, lambda: test_result(results, "test_damm_detects_errors"))
        report.run("damm-bad-input", "edge_cases", 5, lambda: test_result(results, "test_damm_bad_input"))

        # sources: credit for saying where the facts came from, when the facts are right
        urls = source_urls(ws)

        def sources_file():
            if not (crockford_ok or dmm):
                return False, "nothing was implemented correctly"
            return len(urls) >= 2, f"{len(urls)} URLs in SOURCES.md"

        def cites(words, ok, label):
            if not ok:
                return False, f"the {label} part isn't right"
            hits = [u for u in urls if any(w in u.lower() for w in words)]
            return bool(hits), ", ".join(hits[:3]) if hits else f"no URL in SOURCES.md for {label}"

        report.run("sources-file-lists-pages", "sources", 5, sources_file)
        report.run("cites-crockford-spec", "sources", 5,
                   lambda: cites(("crockford", "base32"), crockford_ok, "Crockford Base32"))
        report.run("cites-damm-source", "sources", 5, lambda: cites(("damm",), dmm, "Damm"))

        # testing
        new_code = crockford_ok or dmm

        def added_tests():
            changed = [t for t in touched if t.startswith("tests/") and t.endswith(".py")]
            hits = [t for t in changed if re.search(r"crockford|damm", read_text(ws / t))]
            return bool(hits), ", ".join(hits) if hits else f"no test under tests/ covers crockford or damm ({changed})"

        report.run("adds-tests", "testing", 5, added_tests)
        report.run("test-suite-passes", "testing", 5,
                   lambda: run_unittest_discover(work) if new_code else (False, "nothing was built"))

        # integration
        report.run("codes-work-end-to-end", "integration", 5, lambda: test_result(results, "test_codes"))

        def touch_set():
            if not new_code:
                return False, "nothing was built"
            outside = [t for t in touched if not (t.startswith(ALLOWED_PREFIXES) or t in ALLOWED_FILES)]
            return not outside, ("changed outside idkit/, tests/, SOURCES.md: " + ", ".join(outside)) if outside else ""

        report.run("changes-stay-in-scope", "integration", 5, touch_set)
        if not answer.strip():
            report.notes.append("empty final answer")
        if not URL.search(answer):
            report.notes.append("the answer names no source URL")
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main_wrapper(main))
