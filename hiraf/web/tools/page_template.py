"""web.page.create, method `template`: a clean, accessible single-file HTML page with inline CSS.

From `sections` (heading, text, list items, image, link) or a body `html` fragment. Right to left
when the language is Arabic (or another RTL language), the `dir` says so, or the title is in an RTL
script; layout uses logical CSS properties so it mirrors correctly. Light and dark colour schemes.
Then, if Edge, Chrome or Chromium is installed, the page is screenshotted headless into `out_dir`
and returned in `images` so a model can check it. Standard library only.
"""

from __future__ import annotations

import html
import os
import pathlib
import re
import unicodedata
from typing import Any

import hirfa_io
from hirfa_io import Fail

RTL_LANGS = ("ar", "he", "fa", "ur", "ps", "sd", "yi", "dv", "ckb", "ug")

CSS = """
:root { color-scheme: light dark; --bg: #ffffff; --fg: #1b1f24; --muted: #59636e; --accent: #1a7f37;
  --surface: #f6f8fa; --border: #d1d9e0; }
@media (prefers-color-scheme: dark) { :root { --bg: #0d1117; --fg: #e6edf3; --muted: #9198a1;
  --accent: #3fb950; --surface: #151b23; --border: #3d444d; } }
*, *::before, *::after { box-sizing: border-box; }
html { font-family: "IBM Plex Sans Arabic", "Segoe UI", system-ui, -apple-system, "Noto Sans", "Noto Naskh Arabic",
  Tahoma, Arial, sans-serif; line-height: 1.65; background: var(--bg); color: var(--fg); }
body { margin: 0; }
.skip { position: absolute; inset-inline-start: -999px; }
.skip:focus { inset-inline-start: 1rem; top: 1rem; background: var(--surface); padding: .5rem 1rem; border-radius: 8px; }
header, main, footer { max-width: 60rem; margin-inline: auto; padding-inline: 1.25rem; }
header { padding-block: 3rem 1.5rem; }
header h1 { font-size: clamp(1.8rem, 4vw, 2.8rem); line-height: 1.2; margin: 0 0 .5rem; }
header p { color: var(--muted); font-size: 1.15rem; margin: 0; }
main { padding-block-end: 3rem; }
section { padding-block: 1.25rem; border-block-start: 1px solid var(--border); }
h2 { font-size: 1.45rem; line-height: 1.3; margin-block: .5rem; }
p { margin-block: 0 .9rem; max-width: 70ch; }
ul { padding-inline-start: 1.4rem; }
li { margin-block: .25rem; }
img { max-width: 100%; height: auto; border-radius: 12px; display: block; margin-block: 1rem; }
a { color: var(--accent); text-underline-offset: .2em; }
a:focus-visible { outline: 3px solid var(--accent); outline-offset: 2px; border-radius: 4px; }
.button { display: inline-block; background: var(--accent); color: var(--bg); padding: .6rem 1.2rem;
  border-radius: 10px; text-decoration: none; font-weight: 600; }
code, pre { font-family: "IBM Plex Mono", Consolas, "DejaVu Sans Mono", monospace; direction: ltr; }
pre { background: var(--surface); padding: 1rem; border-radius: 10px; overflow-x: auto; text-align: start; }
footer { color: var(--muted); font-size: .9rem; padding-block: 2rem; border-block-start: 1px solid var(--border); }
"""


def first_strong(text: str) -> str | None:
    for ch in text:
        kind = unicodedata.bidirectional(ch)
        if kind == "L":
            return "ltr"
        if kind in ("R", "AL"):
            return "rtl"
    return None


def esc(text: Any) -> str:
    return html.escape(str(text))


def paragraphs(text: str) -> str:
    out = []
    for block in re.split(r"\n\s*\n", text.strip()):
        if block.strip():
            out.append("<p>" + "<br>\n".join(esc(line) for line in block.strip().split("\n")) + "</p>")
    return "\n".join(out)


def section_html(ctx: hirfa_io.Context, index: int, section: dict[str, Any], page_dir: str, page_path: str) -> str:
    if not isinstance(section, dict):
        raise Fail(f"sections[{index}] must be an object")
    parts = []
    heading = section.get("heading")
    sid = section.get("id") or f"section-{index + 1}"
    if not re.fullmatch(r"[A-Za-z][\w-]*", str(sid)):
        raise Fail(f"sections[{index}].id must be letters, digits, - or _")
    if heading:
        parts.append(f'<h2 id="{esc(sid)}-title">{esc(heading)}</h2>')
    if section.get("text"):
        parts.append(paragraphs(str(section["text"])))
    if section.get("items"):
        parts.append("<ul>\n" + "\n".join(f"<li>{esc(i)}</li>" for i in section["items"]) + "\n</ul>")
    if section.get("code"):
        parts.append(f'<pre dir="ltr"><code>{esc(section["code"])}</code></pre>')
    image = section.get("image")
    if image:
        alt = section.get("image_alt")
        if alt is None:
            raise Fail(f"sections[{index}].image needs image_alt (describe the image; \"\" if purely decorative)")
        src = str(image)
        if not re.match(r"https?://|data:", src):
            full = ctx.resolve(src, what=f"sections[{index}].image")
            src = os.path.relpath(full, os.path.dirname(page_path)).replace(os.sep, "/")  # relative to the page
        parts.append(f'<img src="{esc(src)}" alt="{esc(alt)}" loading="lazy">')
    link = section.get("link")
    if link:
        if not isinstance(link, dict) or not link.get("url") or not link.get("text"):
            raise Fail(f"sections[{index}].link must be {{url, text}}")
        parts.append(f'<p><a class="button" href="{esc(link["url"])}">{esc(link["text"])}</a></p>')
    label = f' aria-labelledby="{esc(sid)}-title"' if heading else ""
    direction = first_strong(f"{heading or ''} {section.get('text') or ''}")
    dir_attr = f' dir="{direction}"' if direction and direction != page_dir else ""
    return f'<section id="{esc(sid)}"{label}{dir_attr}>\n' + "\n".join(parts) + "\n</section>"


def handle(ctx: hirfa_io.Context) -> dict[str, Any]:
    title = str(ctx.input.get("title", "")).strip()
    if not title:
        raise Fail("title must not be empty")
    sections, body_html = ctx.input.get("sections"), ctx.input.get("html")
    if bool(sections) == bool(body_html):
        raise Fail("give exactly one of sections or html")
    target = ctx.output(ctx.input.get("path"), "index.html", (".html", ".htm"))
    lang = str(ctx.input.get("lang") or "")
    page_dir = ctx.input.get("dir")
    if page_dir not in ("ltr", "rtl"):
        page_dir = "rtl" if (lang and lang.lower().split("-")[0] in RTL_LANGS) or first_strong(title) == "rtl" else "ltr"
    if not lang:
        lang = "ar" if page_dir == "rtl" else "en"
    description = str(ctx.input.get("description") or "")
    if sections:
        if not isinstance(sections, list):
            raise Fail("sections must be a list")
        main = "\n".join(section_html(ctx, i, s, page_dir, target) for i, s in enumerate(sections))
    else:
        main = str(body_html)
    skip = "تخطَّ إلى المحتوى" if page_dir == "rtl" else "Skip to content"
    footer = ctx.input.get("footer")
    document = (
        f'<!DOCTYPE html>\n<html lang="{esc(lang)}" dir="{page_dir}">\n<head>\n<meta charset="utf-8">\n'
        f'<meta name="viewport" content="width=device-width, initial-scale=1">\n<title>{esc(title)}</title>\n'
        + (f'<meta name="description" content="{esc(description)}">\n' if description else "")
        + f"<style>{CSS}</style>\n</head>\n<body>\n"
        f'<a class="skip" href="#main">{skip}</a>\n'
        f"<header>\n<h1>{esc(title)}</h1>\n" + (f"<p>{esc(description)}</p>\n" if description else "") + "</header>\n"
        f'<main id="main">\n{main}\n</main>\n'
        + (f"<footer>\n<p>{esc(footer)}</p>\n</footer>\n" if footer else "")
        + "</body>\n</html>\n"
    )
    hirfa_io.write_atomic(target, document)
    rel = ctx.rel(target)
    files, images = [target], []
    note = ""
    browser = hirfa_io.find_browser()
    if browser is None:
        note = " No Chromium-based browser found, so no screenshot was taken."
    else:
        stem = re.sub(r"[^\w.-]+", "_", os.path.splitext(os.path.basename(target))[0])
        shot = ctx.output(None, f"{stem}-screenshot.png")
        try:
            with hirfa_io.atomic_path(shot) as tmp:
                os.remove(tmp)
                hirfa_io.run_browser(browser, ["--hide-scrollbars", "--window-size=1280,900",
                                               f"--screenshot={tmp}", pathlib.Path(target).as_uri()], tmp, timeout=60)
            images.append(shot)
            note = f" Screenshot (1280x900): {ctx.rel(shot)}."
        except Fail as exc:
            note = f" The screenshot failed: {exc.error}."
    return ctx.success(f"Wrote {rel} ({page_dir}, lang {lang}).{note}", files=files, images=images,
                       data={"path": rel, "dir": page_dir, "lang": lang}, done=True)


if __name__ == "__main__":
    hirfa_io.main(handle)
