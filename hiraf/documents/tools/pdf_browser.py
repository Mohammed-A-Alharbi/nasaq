"""document.write.pdf, method `browser`: HTML or Markdown to PDF with a local headless browser.

Edge or Chrome on Windows, chromium / google-chrome on Linux (`--headless --print-to-pdf`). The
browser shapes Arabic and lays out right-to-left text, so this is the method for Arabic. The page
is printed with a policy that blocks the network: only local files and inline data load.
Markdown is converted with the write-docx skill's reader. Local; nothing to install but a browser.
"""

from __future__ import annotations

import os
import tempfile
from typing import Any

import doclib
import hirfa_io
from hirfa_io import Fail


def build_html(ctx: hirfa_io.Context) -> str:
    title = ctx.input.get("title")
    source = ctx.input.get("html")
    markdown = ctx.input.get("markdown")
    if bool(source) == bool(markdown):
        raise Fail("give exactly one of html or markdown")

    def image_src(path: str) -> str:
        if path.startswith("data:"):
            return path
        return doclib.file_uri(ctx.resolve(path, must_exist=True, what="image path"))

    text = str(source or markdown)
    lang = str(ctx.input.get("lang") or ("ar" if ctx.input.get("rtl") else "en"))
    rtl = ctx.input.get("rtl")
    if rtl is None:
        rtl = doclib.is_rtl_lang(lang) or doclib.make_docx().first_strong_direction(f"{title or ''} {text}") == "rtl"
    if source and "<html" in source[:2000].lower():
        return doclib.lock_down_html(source)
    body = source if source else doclib.markdown_to_html(markdown, image_src)
    if rtl and not ctx.input.get("lang"):
        lang = "ar"
    return doclib.page_html(body, title, lang, bool(rtl))


def handle(ctx: hirfa_io.Context) -> dict[str, Any]:
    target = ctx.output(ctx.input.get("path"), "document.pdf", (".pdf",))
    document = build_html(ctx)
    browser = hirfa_io.find_browser()
    if browser is None:
        raise Fail("no Chromium-based browser found (Edge, Chrome or Chromium)", "next")
    work = tempfile.mkdtemp(prefix="nasaq-pdf-")
    try:
        page = os.path.join(work, "page.html")
        hirfa_io.write_atomic(page, document)
        with hirfa_io.atomic_path(target) as tmp:
            os.remove(tmp)  # the browser creates the file; an empty one would look like success
            hirfa_io.run_browser(
                browser,
                ["--no-pdf-header-footer", "--print-to-pdf-no-header", f"--print-to-pdf={tmp}",
                 doclib.file_uri(page)],
                tmp,
                timeout=100,  # under the method's 120 s, so a hung browser is reported, not killed
            )
    finally:
        for name in os.listdir(work):
            os.remove(os.path.join(work, name))
        os.rmdir(work)
    rel = ctx.rel(target)
    size = os.path.getsize(target)
    return ctx.success(f"Wrote {rel} ({size // 1024} KB) with {os.path.basename(browser)}.", files=[target],
                       data={"path": rel, "bytes": size, "browser": os.path.basename(browser)}, done=True)


if __name__ == "__main__":
    hirfa_io.main(handle)
