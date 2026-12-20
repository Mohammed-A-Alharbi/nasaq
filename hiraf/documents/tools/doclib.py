"""Shared pieces of the documents tools: the write-docx script's parsers, and blocks to HTML.

The block format is the one `skills/write-docx/scripts/make_docx.py` reads (heading, paragraph,
bullets, numbered, table, image, quote, code, page_break); its Markdown reader and inline markup
parser are reused here rather than copied.
"""

from __future__ import annotations

import html
import importlib.util
import os
import pathlib
import re
import sys
from typing import Any

HIRFA_DIR = pathlib.Path(__file__).resolve().parent.parent
MAKE_DOCX = HIRFA_DIR / "skills" / "write-docx" / "scripts" / "make_docx.py"


def make_docx():
    """The write-docx script as a module (it imports python-docx only when building)."""
    cached = sys.modules.get("nasaq_make_docx")
    if cached is not None:
        return cached
    spec = importlib.util.spec_from_file_location("nasaq_make_docx", MAKE_DOCX)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"cannot load {MAKE_DOCX}")
    module = importlib.util.module_from_spec(spec)
    sys.modules["nasaq_make_docx"] = module
    spec.loader.exec_module(module)
    return module


RTL_LANGS = ("ar", "he", "fa", "ur", "ps", "sd", "yi", "dv", "ckb", "ug")
FONT_STACK = '"IBM Plex Sans Arabic", "Segoe UI", "Noto Naskh Arabic", "Noto Sans", Tahoma, Arial, sans-serif'
MONO_STACK = '"IBM Plex Mono", Consolas, "DejaVu Sans Mono", monospace'


def is_rtl_lang(lang: str | None) -> bool:
    return bool(lang) and lang.lower().split("-")[0] in RTL_LANGS


def has_rtl(text: str) -> bool:
    return make_docx().has_rtl_chars(text)


def inline_html(text: str) -> str:
    """**bold**, *italic*, `code` to escaped HTML."""
    parts = []
    for run in make_docx().parse_inline(text):
        chunk = html.escape(run["text"])
        if run.get("code"):
            chunk = f"<code>{chunk}</code>"
        if run.get("bold"):
            chunk = f"<strong>{chunk}</strong>"
        if run.get("italic"):
            chunk = f"<em>{chunk}</em>"
        parts.append(chunk)
    return "".join(parts)


def _dir_attr(text: str) -> str:
    direction = make_docx().first_strong_direction(text)
    return f' dir="{direction}"' if direction else ""


def _list_html(items: list[Any], tag: str) -> str:
    out = [f"<{tag}>"]
    for item in items:
        if isinstance(item, str):
            item = {"text": item}
        text = str(item.get("text", ""))
        inner = inline_html(text)
        if item.get("items"):
            inner += _list_html(item["items"], tag)
        out.append(f"<li{_dir_attr(text)}>{inner}</li>")
    out.append(f"</{tag}>")
    return "".join(out)


def blocks_to_html(blocks: list[dict[str, Any]], image_src) -> str:
    """Body HTML for blocks. `image_src(path)` returns the `src` for an image block's path."""
    out: list[str] = []
    for block in blocks:
        kind = block.get("type")
        text = str(block.get("text", ""))
        if kind == "heading":
            level = min(max(int(block.get("level", 1)), 1), 6)
            out.append(f"<h{level}{_dir_attr(text)}>{inline_html(text)}</h{level}>")
        elif kind == "paragraph":
            out.append(f"<p{_dir_attr(text)}>{inline_html(text)}</p>")
        elif kind == "quote":
            out.append(f"<blockquote{_dir_attr(text)}>{inline_html(text)}</blockquote>")
        elif kind == "code":
            out.append(f'<pre dir="ltr"><code>{html.escape(text)}</code></pre>')
        elif kind in ("bullets", "numbered"):
            out.append(_list_html(block.get("items") or [], "ul" if kind == "bullets" else "ol"))
        elif kind == "table":
            rows = ["<table>"]
            if block.get("header"):
                rows.append("<thead><tr>" + "".join(f"<th>{inline_html(str(c))}</th>" for c in block["header"]) + "</tr></thead>")
            rows.append("<tbody>")
            for row in block.get("rows") or []:
                rows.append("<tr>" + "".join(f"<td>{inline_html(str(c))}</td>" for c in row) + "</tr>")
            rows.append("</tbody></table>")
            out.append("".join(rows))
        elif kind == "image":
            caption = str(block.get("caption") or "")
            img = f'<img src="{html.escape(image_src(str(block.get("path", ""))))}" alt="{html.escape(caption)}">'
            if caption:
                img = f"<figure>{img}<figcaption>{inline_html(caption)}</figcaption></figure>"
            out.append(img)
        elif kind == "page_break":
            out.append('<div class="page-break"></div>')
    return "\n".join(out)


def markdown_to_html(markdown: str, image_src) -> str:
    """Markdown to body HTML with the write-docx reader (headings, lists, tables, code, images)."""
    return blocks_to_html(make_docx().markdown_to_blocks(markdown), image_src)


PRINT_CSS = f"""
@page {{ size: A4; margin: 20mm 18mm; }}
html {{ font-family: {FONT_STACK}; font-size: 11pt; line-height: 1.6; color: #1a1a1a; }}
body {{ margin: 0; }}
h1, h2, h3, h4, h5, h6 {{ line-height: 1.3; margin-block: 1.2em 0.4em; }}
h1 {{ font-size: 1.8em; }} h2 {{ font-size: 1.4em; }} h3 {{ font-size: 1.2em; }}
p, ul, ol, blockquote, table, pre, figure {{ margin-block: 0 0.8em; }}
ul, ol {{ padding-inline-start: 1.5em; }}
blockquote {{ margin-inline: 0; padding-inline-start: 1em; border-inline-start: 3px solid #999; color: #444; }}
code, pre {{ font-family: {MONO_STACK}; font-size: 0.92em; }}
pre {{ background: #f4f4f4; padding: 0.6em 0.8em; border-radius: 4px; white-space: pre-wrap; direction: ltr; text-align: left; }}
table {{ border-collapse: collapse; width: 100%; }}
th, td {{ border: 1px solid #999; padding: 0.3em 0.5em; text-align: start; vertical-align: top; }}
th {{ background: #eee; }}
img {{ max-width: 100%; }}
figure {{ margin-inline: 0; text-align: center; }}
figcaption {{ font-size: 0.9em; color: #555; }}
.page-break {{ break-after: page; }}
"""

# Pages printed by the local browser may load local files and inline data, never the network.
PRINT_CSP = "default-src 'none'; img-src file: data:; style-src 'unsafe-inline' file: data:; font-src file: data:"


def page_html(body: str, title: str | None, lang: str, rtl: bool) -> str:
    """A complete printable HTML document around `body`."""
    direction = "rtl" if rtl else "ltr"
    head_title = f"<title>{html.escape(title)}</title>" if title else ""
    heading = f"<h1>{html.escape(title)}</h1>\n" if title else ""
    return (
        f'<!DOCTYPE html>\n<html lang="{html.escape(lang)}" dir="{direction}">\n<head>\n<meta charset="utf-8">\n'
        f'<meta http-equiv="Content-Security-Policy" content="{PRINT_CSP}">\n{head_title}\n'
        f"<style>{PRINT_CSS}</style>\n</head>\n<body>\n{heading}{body}\n</body>\n</html>\n"
    )


def lock_down_html(document: str) -> str:
    """Add the no-network policy to a full HTML document the model wrote."""
    meta = f'<meta http-equiv="Content-Security-Policy" content="{PRINT_CSP}">'
    match = re.search(r"<head\b[^>]*>", document, re.IGNORECASE)
    if match:
        return document[: match.end()] + meta + document[match.end():]
    match = re.search(r"<html\b[^>]*>", document, re.IGNORECASE)
    if match:
        return document[: match.end()] + f"<head>{meta}</head>" + document[match.end():]
    return f"<head>{meta}</head>" + document


def file_uri(path: str) -> str:
    return pathlib.Path(os.path.abspath(path)).as_uri()
