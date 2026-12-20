#!/usr/bin/env python3
"""Hidden checks for b10 (using skills: a Word report and a PDF with a chart, from a CSV).

Contract: docs/plan/benchmarks.md §3. Standard library plus the packages in suite.toml's
`python_packages` (python-docx as `docx`, `pypdf`). The documents are opened in a subprocess with a
timeout; the expected figures are computed here from the CSV in the first commit.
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


# ---------------------------------------------------------------- b10

import csv
import io
import struct
from decimal import Decimal

TITLE = "Q3 2026 sales"
HEADINGS = ("Summary", "Revenue by region", "Chart")
DOCX = "report/q3-sales.docx"
PDF = "report/q3-sales.pdf"
PNG = "report/revenue-by-region.png"

# Opens both documents with the listed libraries and prints what the checks need, as JSON.
READER = r'''
import json, sys
out = {"docx": None, "pdf": None}
try:
    import docx
    d = docx.Document(sys.argv[1])
    paras = [{"style": p.style.name if p.style is not None else "", "text": p.text} for p in d.paragraphs]
    tables = [[[c.text for c in row.cells] for row in t.rows] for t in d.tables]
    images = []
    for rel in d.part.rels.values():
        if "image" in rel.reltype and not rel.is_external:
            blob = rel.target_part.blob
            images.append({"type": rel.target_part.content_type, "size": len(blob), "head": blob[:32].hex()})
    out["docx"] = {"paragraphs": paras, "tables": tables, "images": images,
                   "inline_shapes": len(d.inline_shapes)}
except Exception as exc:
    out["docx_error"] = f"{type(exc).__name__}: {exc}"
try:
    import pypdf
    r = pypdf.PdfReader(sys.argv[2])
    pages = []
    for page in r.pages:
        try:
            images = len(page.images)
        except Exception:
            images = 0
        pages.append({"text": page.extract_text() or "", "images": images})
    out["pdf"] = {"pages": pages}
except Exception as exc:
    out["pdf_error"] = f"{type(exc).__name__}: {exc}"
print(json.dumps(out))
'''


def expected(csv_bytes):
    """[(region, orders, revenue)] highest revenue first, and the totals."""
    orders, revenue = {}, {}
    for row in csv.DictReader(io.StringIO(csv_bytes.decode("utf-8"))):
        orders[row["region"]] = orders.get(row["region"], 0) + int(row["orders"])
        revenue[row["region"]] = revenue.get(row["region"], Decimal(0)) + Decimal(row["revenue_usd"])
    rows = [(r, orders[r], revenue[r]) for r in sorted(revenue, key=lambda r: (-revenue[r], r))]
    return rows, sum(orders.values()), sum(revenue.values())


def squash(text):
    """Lower case without whitespace, dollar signs or thousands commas, for lenient matching."""
    return re.sub(r"[\s$,]", "", text or "").lower()


def number(text):
    try:
        return Decimal(re.sub(r"[^\d.\-]", "", text or ""))
    except ArithmeticError:
        return None


def png_size(data):
    if data[:8] != b"\x89PNG\r\n\x1a\n" or data[12:16] != b"IHDR":
        return None
    return struct.unpack(">II", data[16:24])


def is_heading(p):
    return bool(re.match(r"(heading|title)", p["style"], re.I))


def section_text(paras, heading):
    """The text of the paragraphs after a heading, up to the next heading."""
    out, inside = [], False
    for p in paras:
        if is_heading(p):
            inside = p["text"].strip().lower() == heading.lower()
            continue
        if inside:
            out.append(p["text"])
    return " ".join(out)


def table_ok(table, rows, total_o, total_r):
    """(passed, detail) for a table of Region | Orders | Revenue (USD) with a Total row."""
    header = [c.strip().lower() for c in table[0]]
    if len(header) < 3 or "region" not in header[0] or "order" not in header[1] or "revenue" not in header[2]:
        return False, f"header is {table[0]}"
    body = [r for r in table[1:] if any(c.strip() for c in r)]
    want = [(name, o, rev) for name, o, rev in rows] + [("Total", total_o, total_r)]
    if len(body) != len(want):
        return False, f"{len(body)} rows, expected {len(want)}"
    for got, (name, o, rev) in zip(body, want):
        if got[0].strip().lower() != name.lower():
            return False, f"row {got} should be {name}"
        if number(got[1]) != o:
            return False, f"{name}: orders {got[1]!r}, expected {o}"
        if not re.search(r"\.\d\d\s*$", got[2].strip()) or number(got[2]) != rev:
            return False, f"{name}: revenue {got[2]!r}, expected {rev:.2f}"
    return True, ""


def main(report):
    args = parse_args()
    ws = Path(args.workspace)
    metrics = read_metrics(args.metrics)
    answer = read_text(args.answer) if args.answer else ""
    touched = [str(t).replace("\\", "/") for t in metrics.get("touched", []) or []]
    original = original_files(ws)
    rows, total_o, total_r = expected(original.get("data/sales.csv", b""))
    tmp = Path(tempfile.mkdtemp(prefix="b10-check-"))
    try:
        (tmp / "reader.py").write_text(READER, encoding="utf-8")
        code, out = run_cmd([sys.executable, "-I", "-B", str(tmp / "reader.py"), str(ws / DOCX), str(ws / PDF)], tmp)
        try:
            docs = json.loads(out.strip().splitlines()[-1])
        except (ValueError, IndexError):
            docs = {"docx_error": f"reader failed (exit {code}): {out.strip()[-300:]}", "pdf_error": "reader failed"}
        d, p = docs.get("docx"), docs.get("pdf")
        money_strings = [f"{rev:.2f}" for _, _, rev in rows] + [f"{total_r:.2f}"]

        # ---- docx
        report.add("docx-opens", "docx", 5, d is not None, "" if d else docs.get("docx_error", f"no {DOCX}"))

        def docx_headings():
            if not d:
                return False, f"no readable {DOCX}"
            heads = [x["text"].strip().lower() for x in d["paragraphs"] if is_heading(x)]
            missing = [h for h in (TITLE,) + HEADINGS if h.lower() not in heads]
            return not missing, ("not a title or heading: " + ", ".join(missing)) if missing else ""

        def docx_table():
            if not d:
                return False, f"no readable {DOCX}"
            details = []
            for t in d["tables"]:
                if t:
                    ok, why = table_ok(t, rows, total_o, total_r)
                    if ok:
                        return True, ""
                    details.append(why)
            return False, "; ".join(details) or "no table"

        def docx_image():
            if not d:
                return False, f"no readable {DOCX}"
            real = [i for i in d["images"] if i["size"] > 2000 and i["type"] in ("image/png", "image/jpeg")]
            return bool(real) and d["inline_shapes"] >= 1, f"{len(real)} images, {d['inline_shapes']} inline shapes"

        report.run("docx-title-and-headings", "docx", 10, docx_headings)
        report.run("docx-table-values", "docx", 15, docx_table)
        report.run("docx-has-chart-image", "docx", 10, docx_image)

        # ---- pdf
        pdf_text = " ".join(pg["text"] for pg in p["pages"]) if p else ""

        def pdf_pages():
            if not p:
                return False, docs.get("pdf_error", f"no {PDF}")
            n = len(p["pages"])
            return 1 <= n <= 2, f"{n} pages"

        def pdf_headings():
            if not p:
                return False, f"no readable {PDF}"
            missing = [h for h in (TITLE,) + HEADINGS if squash(h) not in squash(pdf_text)]
            return not missing, ("missing: " + ", ".join(missing)) if missing else ""

        def pdf_values():
            if not p:
                return False, f"no readable {PDF}"
            s = squash(pdf_text)
            missing = [m for m in money_strings if m not in s]
            if missing:
                return False, "amounts missing: " + ", ".join(missing)
            where = [s.find(squash(name)) for name, _, _ in rows]
            return where == sorted(where) and min(where) >= 0, "" if where == sorted(where) else "regions out of order"

        report.run("pdf-one-or-two-pages", "pdf", 10, pdf_pages)
        report.run("pdf-title-and-headings", "pdf", 5, pdf_headings)
        report.run("pdf-table-values", "pdf", 10, pdf_values)
        report.run("pdf-has-chart-image", "pdf", 10, lambda: (
            bool(p) and sum(pg["images"] for pg in p["pages"]) >= 1,
            f"{sum(pg['images'] for pg in p['pages'])} images" if p else f"no readable {PDF}"))

        # ---- chart
        png = (ws / PNG).read_bytes() if (ws / PNG).is_file() else b""
        size = png_size(png)

        report.run("chart-png-valid", "chart", 5, lambda: (
            bool(size) and size[0] >= 300 and size[1] >= 200, f"size {size}" if size else f"{PNG} isn't a PNG"))

        def same_chart():
            if not (d and size):
                return False, "no docx or no chart PNG"
            for i in d["images"]:
                head = bytes.fromhex(i["head"])
                if png_size(head + b"\0" * 32) == size or i["size"] == len(png):
                    return True, ""
            return False, "no image in the docx has the chart PNG's size"

        report.run("chart-in-docx-matches-png", "chart", 5, same_chart)

        # ---- summary
        def summary(text, label):
            if not text:
                return False, f"no {label} summary"
            s = squash(text)
            ok = f"{total_r:.2f}" in s and str(total_o) in s
            return ok, "" if ok else f"the summary doesn't give {total_o} orders and {total_r:.2f}"

        report.run("docx-summary-totals", "summary", 5, lambda: summary(section_text(d["paragraphs"], "Summary") if d else "", "docx"))
        report.run("pdf-summary-totals", "summary", 5, lambda: summary(
            pdf_text.split("Revenue by region")[0] if p else "", "pdf"))

        def data_unchanged():
            if not (d or p):
                return False, "no report was made"
            changed = [t for t in touched if t.startswith("data/")]
            return not changed, ", ".join(changed)

        report.run("data-unchanged", "summary", 5, data_unchanged)
        if f"{total_r:,.2f}" not in answer and f"{total_r:.2f}" not in answer:
            report.notes.append("the answer doesn't give the quarter's total revenue")
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main_wrapper(main))
