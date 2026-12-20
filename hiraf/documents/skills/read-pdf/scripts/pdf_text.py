#!/usr/bin/env python3
"""Extract text, metadata and outline from a PDF, and render pages to PNG.

Local only: no network access. Uses PyMuPDF (pymupdf / fitz) when installed,
otherwise pypdf. Rendering and table detection need PyMuPDF.

Examples:
  python pdf_text.py spec.pdf
  python pdf_text.py spec.pdf --pages 1-5 --json
  python pdf_text.py spec.pdf --info
  python pdf_text.py spec.pdf --tables --pages 3
  python pdf_text.py spec.pdf --render 4 --out .nasaq/local/renders/spec
  python pdf_text.py scan.pdf --ocr --pages 2
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import sys
from typing import Any

# Pages with fewer non-space characters than this are flagged as having no text layer.
MIN_TEXT_CHARS = 20


def load_pymupdf():
    """Return the PyMuPDF module, or None when it is not installed."""
    try:
        import pymupdf  # type: ignore

        return pymupdf
    except ImportError:
        pass
    try:
        import warnings

        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            import fitz  # type: ignore
        return fitz
    except ImportError:
        return None


def load_pypdf():
    """Return the pypdf module, or None when it is not installed."""
    try:
        import pypdf  # type: ignore

        return pypdf
    except ImportError:
        return None


def parse_pages(spec: str | None, count: int) -> list[int]:
    """Turn '1-3,7,10-' into a sorted list of 1-based page numbers within the document."""
    if not spec:
        return list(range(1, count + 1))
    pages: set[int] = set()
    for part in spec.split(","):
        part = part.strip()
        if not part:
            continue
        if "-" in part:
            start_s, end_s = part.split("-", 1)
            start = int(start_s) if start_s.strip() else 1
            end = int(end_s) if end_s.strip() else count
        else:
            start = end = int(part)
        if start < 1 or end < start:
            raise ValueError(f"bad page range '{part}'")
        pages.update(range(start, min(end, count) + 1))
    if not pages:
        raise ValueError(f"no pages of {count} match '{spec}'")
    return sorted(pages)


class Doc:
    """A small wrapper over PyMuPDF or pypdf so the rest of the script does not care which."""

    def __init__(self, path: str, password: str | None):
        self.fitz = load_pymupdf()
        self.pypdf = None if self.fitz else load_pypdf()
        if not self.fitz and not self.pypdf:
            raise RuntimeError(
                "neither PyMuPDF nor pypdf is installed; install one with: "
                "python -m pip install pymupdf   (or: python -m pip install pypdf)"
            )
        self.engine = "pymupdf" if self.fitz else "pypdf"
        if self.fitz:
            self.doc = self.fitz.open(path)
            if self.doc.needs_pass:
                if not password or not self.doc.authenticate(password):
                    raise RuntimeError("the PDF is encrypted; pass the password with --password")
            self.count = self.doc.page_count
        else:
            self.doc = self.pypdf.PdfReader(path)
            if self.doc.is_encrypted:
                if not password or not self.doc.decrypt(password):
                    raise RuntimeError("the PDF is encrypted; pass the password with --password")
            self.count = len(self.doc.pages)

    def metadata(self) -> dict[str, str]:
        raw: dict[str, Any] = {}
        if self.fitz:
            raw = dict(self.doc.metadata or {})
        else:
            for key, value in (self.doc.metadata or {}).items():
                raw[str(key).lstrip("/").lower()] = value
        return {k: str(v) for k, v in raw.items() if v not in (None, "")}

    def outline(self) -> list[dict[str, Any]]:
        if self.fitz:
            return [{"level": lvl, "title": title, "page": page} for lvl, title, page, *_ in self.doc.get_toc()]
        items: list[dict[str, Any]] = []

        def walk(nodes, level):
            for node in nodes:
                if isinstance(node, list):
                    walk(node, level + 1)
                    continue
                try:
                    page = self.doc.get_destination_page_number(node) + 1
                except Exception:
                    page = None
                items.append({"level": level, "title": str(node.title), "page": page})

        try:
            walk(self.doc.outline, 1)
        except Exception:
            pass
        return items

    def text(self, number: int) -> str:
        if self.fitz:
            return self.doc[number - 1].get_text("text", sort=True)
        return self.doc.pages[number - 1].extract_text() or ""

    def image_count(self, number: int) -> int | None:
        if self.fitz:
            return len(self.doc[number - 1].get_images(full=False))
        try:
            return len(self.doc.pages[number - 1].images)
        except Exception:
            return None

    def tables(self, number: int) -> list[list[list[str]]]:
        if not self.fitz:
            raise RuntimeError("table detection needs PyMuPDF: python -m pip install pymupdf")
        page = self.doc[number - 1]
        if not hasattr(page, "find_tables"):
            raise RuntimeError("this PyMuPDF is too old for find_tables(); upgrade to 1.23 or later")
        found = page.find_tables()
        return [[[("" if c is None else str(c)) for c in row] for row in t.extract()] for t in found.tables]

    def render(self, number: int, out_dir: str, dpi: int) -> str:
        if not self.fitz:
            raise RuntimeError("rendering needs PyMuPDF: python -m pip install pymupdf")
        os.makedirs(out_dir, exist_ok=True)
        target = os.path.join(out_dir, f"page-{number:03d}.png")
        pix = self.doc[number - 1].get_pixmap(dpi=dpi)
        pix.save(target)
        return target


def ocr_page(doc: Doc, number: int, lang: str) -> str:
    """OCR one page with Tesseract through pytesseract. Needs PyMuPDF to rasterise."""
    if shutil.which("tesseract") is None:
        raise RuntimeError("tesseract is not on PATH; render the page and use image_view instead")
    try:
        import pytesseract  # type: ignore
        from PIL import Image  # type: ignore
    except ImportError as exc:
        raise RuntimeError("OCR needs pytesseract and pillow: python -m pip install pytesseract pillow") from exc
    if not doc.fitz:
        raise RuntimeError("OCR needs PyMuPDF to rasterise pages: python -m pip install pymupdf")
    pix = doc.doc[number - 1].get_pixmap(dpi=300)
    mode = "RGBA" if pix.alpha else "RGB"
    image = Image.frombytes(mode, (pix.width, pix.height), pix.samples)
    return pytesseract.image_to_string(image, lang=lang)


def main() -> int:
    sys.stdout.reconfigure(encoding="utf-8")
    sys.stderr.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser(description="Read a PDF locally: text per page, metadata, outline, renders.")
    parser.add_argument("pdf", help="path to the PDF file")
    parser.add_argument("--pages", help="pages to read, e.g. '1-5', '2,4,9-', default all")
    parser.add_argument("--json", action="store_true", help="print one JSON object instead of text")
    parser.add_argument("--info", action="store_true", help="only page count, metadata, outline and empty-page flags")
    parser.add_argument("--tables", action="store_true", help="also detect tables (PyMuPDF find_tables)")
    parser.add_argument("--ocr", action="store_true", help="OCR pages with no text layer (needs tesseract)")
    parser.add_argument("--ocr-lang", default="eng", help="Tesseract language(s), e.g. 'eng+ara' (default eng)")
    parser.add_argument("--render", metavar="PAGES", help="render these pages to PNG, e.g. '4' or '1-3'")
    parser.add_argument("--out", help="folder for rendered PNGs (use .nasaq/local/renders/<name>)")
    parser.add_argument("--dpi", type=int, default=110, help="render resolution (default 110, about 935x1210 px for A4)")
    parser.add_argument("--password", help="password for an encrypted PDF")
    args = parser.parse_args()

    if not os.path.isfile(args.pdf):
        print(f"error: file not found: {args.pdf}", file=sys.stderr)
        return 2
    if args.render and not args.out:
        print("error: --render needs --out <folder>, e.g. --out .nasaq/local/renders/spec", file=sys.stderr)
        return 2
    if not 36 <= args.dpi <= 300:
        print("error: --dpi must be between 36 and 300", file=sys.stderr)
        return 2

    try:
        doc = Doc(args.pdf, args.password)
        result: dict[str, Any] = {
            "file": os.path.abspath(args.pdf),
            "engine": doc.engine,
            "page_count": doc.count,
            "metadata": doc.metadata(),
            "outline": doc.outline(),
        }

        if args.render:
            rendered = [doc.render(n, args.out, args.dpi) for n in parse_pages(args.render, doc.count)]
            result["rendered"] = [os.path.abspath(p) for p in rendered]
            if not args.json:
                for path in result["rendered"]:
                    print(f"rendered: {path} ({os.path.getsize(path) // 1024} KB)")
                return 0

        pages_out = []
        no_text: list[int] = []
        for n in parse_pages(args.pages, doc.count):
            text = doc.text(n)
            chars = len("".join(text.split()))
            entry: dict[str, Any] = {"page": n, "chars": chars, "images": doc.image_count(n), "method": "builtin"}
            if chars < MIN_TEXT_CHARS:
                no_text.append(n)
                entry["no_text_layer"] = True
                if args.ocr and not args.info:
                    text = ocr_page(doc, n, args.ocr_lang)
                    entry["method"] = "ocr:tesseract"
            if not args.info:
                entry["text"] = text
                if args.tables:
                    entry["tables"] = doc.tables(n)
            pages_out.append(entry)
        result["pages_without_text"] = no_text
        result["pages"] = pages_out
    except (RuntimeError, ValueError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1
    except Exception as exc:  # a damaged or unsupported PDF
        print(f"error: could not read {args.pdf}: {type(exc).__name__}: {exc}", file=sys.stderr)
        return 1

    if args.json:
        print(json.dumps(result, ensure_ascii=False, indent=2))
        return 0

    print(f"file: {result['file']}")
    print(f"pages: {result['page_count']}  (engine: {doc.engine})")
    for key, value in result["metadata"].items():
        print(f"meta.{key}: {value}")
    if result["outline"]:
        print("outline:")
        for item in result["outline"]:
            print(f"  {'  ' * (item['level'] - 1)}{item['title']}  (p. {item['page']})")
    if no_text:
        print(f"pages with no text layer (scanned or image-only): {', '.join(map(str, no_text))}")
    if args.info:
        return 0
    for entry in pages_out:
        flag = "  [no text layer]" if entry.get("no_text_layer") else ""
        print(f"\n===== page {entry['page']} ({entry['method']}){flag} =====")
        print(entry["text"].rstrip())
        for i, table in enumerate(entry.get("tables", []), 1):
            print(f"\n--- table {i} on page {entry['page']} ---")
            for row in table:
                print(" | ".join(cell.replace("\n", " ") for cell in row))
    return 0


if __name__ == "__main__":
    sys.exit(main())
