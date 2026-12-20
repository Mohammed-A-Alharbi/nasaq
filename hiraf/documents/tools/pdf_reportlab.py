"""document.write.pdf, method `reportlab` (fallback): simple PDFs without a browser.

Headings, paragraphs, lists, tables, code, quotes, images and page breaks from Markdown, or from
simple HTML (other tags are read as plain text). Local, no network. Needs reportlab.

Arabic limits: reportlab neither joins Arabic letters nor reorders right-to-left text. With the
optional packages arabic-reshaper and python-bidi, RTL paragraphs are shaped and right-aligned
(inline bold/italic is dropped in them); without them, RTL input is refused with `retry: "next"`.
A font with the needed glyphs is looked for on the machine (Arial, DejaVu Sans, Noto).
"""

from __future__ import annotations

import glob
import html
import os
import re
from html.parser import HTMLParser
from typing import Any

import doclib
import hirfa_io
from hirfa_io import Fail

FONT_CANDIDATES = [
    # (regular, bold) file names, searched in the system font folders
    ("arial.ttf", "arialbd.ttf"),
    ("NotoNaskhArabic-Regular.ttf", "NotoNaskhArabic-Bold.ttf"),
    ("NotoSansArabic-Regular.ttf", "NotoSansArabic-Bold.ttf"),
    ("DejaVuSans.ttf", "DejaVuSans-Bold.ttf"),
    ("segoeui.ttf", "segoeuib.ttf"),
    ("tahoma.ttf", "tahomabd.ttf"),
    ("LiberationSans-Regular.ttf", "LiberationSans-Bold.ttf"),
]


def font_dirs() -> list[str]:
    dirs = [os.path.join(os.environ.get("WINDIR", r"C:\Windows"), "Fonts")]
    if os.environ.get("LOCALAPPDATA"):
        dirs.append(os.path.join(os.environ["LOCALAPPDATA"], "Microsoft", "Windows", "Fonts"))
    dirs += ["/usr/share/fonts", "/usr/local/share/fonts", os.path.expanduser("~/.local/share/fonts"),
             os.path.expanduser("~/.fonts")]
    return [d for d in dirs if os.path.isdir(d)]


def find_font_file(name: str) -> str | None:
    for base in font_dirs():
        direct = os.path.join(base, name)
        if os.path.isfile(direct):
            return direct
        hits = glob.glob(os.path.join(base, "**", name), recursive=True)
        if hits:
            return hits[0]
        lower = [h for h in glob.glob(os.path.join(base, "**", "*.ttf"), recursive=True)
                 if os.path.basename(h).lower() == name.lower()]
        if lower:
            return lower[0]
    return None


def register_fonts() -> tuple[str, str]:
    """Register a Unicode TrueType font with reportlab; fall back to Helvetica (Latin-1 only)."""
    from reportlab.pdfbase import pdfmetrics  # type: ignore
    from reportlab.pdfbase.ttfonts import TTFont  # type: ignore

    for regular, bold in FONT_CANDIDATES:
        reg_path = find_font_file(regular)
        if not reg_path:
            continue
        bold_path = find_font_file(bold) or reg_path
        try:
            pdfmetrics.registerFont(TTFont("NasaqSans", reg_path))
            pdfmetrics.registerFont(TTFont("NasaqSans-Bold", bold_path))
            pdfmetrics.registerFontFamily("NasaqSans", normal="NasaqSans", bold="NasaqSans-Bold",
                                          italic="NasaqSans", boldItalic="NasaqSans-Bold")
            return "NasaqSans", "NasaqSans-Bold"
        except Exception as exc:  # a font reportlab can't read: try the next one
            hirfa_io.log(f"reportlab: skipped {reg_path}: {exc}")
    return "Helvetica", "Helvetica-Bold"


class HtmlBlocks(HTMLParser):
    """Simple HTML to write-docx blocks. Inline b/strong, i/em, code become Markdown markers."""

    BLOCK_TAGS = {"p", "h1", "h2", "h3", "h4", "h5", "h6", "li", "pre", "blockquote", "div", "section",
                  "article", "header", "footer", "main", "figcaption", "td", "th", "tr", "table", "ul", "ol"}
    SKIP_TAGS = {"script", "style", "head", "title", "noscript", "template", "svg"}

    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.blocks: list[dict[str, Any]] = []
        self.buffer: list[str] = []
        self.kind = "paragraph"
        self.level = 1
        self.skip = 0
        self.lists: list[dict[str, Any]] = []
        self.table: dict[str, Any] | None = None
        self.row: list[str] | None = None
        self.header_row = False

    def flush(self) -> None:
        text = "".join(self.buffer)
        self.buffer = []
        if self.kind != "code":
            text = re.sub(r"\s+", " ", text).strip()
        if not text.strip():
            return
        if self.row is not None:
            self.row.append(text)
        elif self.lists:
            self.lists[-1]["items"].append(text)
        elif self.kind == "heading":
            self.blocks.append({"type": "heading", "level": self.level, "text": text})
        else:
            self.blocks.append({"type": self.kind, "text": text})

    def handle_starttag(self, tag, attrs):
        if tag in self.SKIP_TAGS:
            self.skip += 1
            return
        if self.skip:
            return
        attrs_d = dict(attrs)
        if tag in self.BLOCK_TAGS:
            self.flush()
        if re.fullmatch(r"h[1-6]", tag):
            self.kind, self.level = "heading", int(tag[1])
        elif tag == "pre":
            self.kind = "code"
        elif tag == "blockquote":
            self.kind = "quote"
        elif tag in ("ul", "ol"):
            self.lists.append({"type": "bullets" if tag == "ul" else "numbered", "items": []})
        elif tag == "table":
            self.table = {"type": "table", "header": [], "rows": []}
        elif tag == "tr":
            self.row, self.header_row = [], False
        elif tag == "th":
            self.header_row = True
        elif tag == "img" and attrs_d.get("src"):
            self.blocks.append({"type": "image", "path": attrs_d["src"], "caption": attrs_d.get("alt")})
        elif tag == "br":
            self.buffer.append("\n" if self.kind == "code" else " ")
        elif tag in ("b", "strong"):
            self.buffer.append("**")
        elif tag in ("i", "em"):
            self.buffer.append("*")
        elif tag == "code" and self.kind != "code":
            self.buffer.append("`")

    def handle_endtag(self, tag):
        if tag in self.SKIP_TAGS:
            self.skip = max(0, self.skip - 1)
            return
        if self.skip:
            return
        if tag in ("b", "strong"):
            self.buffer.append("**")
        elif tag in ("i", "em"):
            self.buffer.append("*")
        elif tag == "code" and self.kind != "code":
            self.buffer.append("`")
        if tag in self.BLOCK_TAGS:
            self.flush()
        if tag in ("ul", "ol") and self.lists:
            block = self.lists.pop()
            if block["items"]:
                if self.lists:
                    self.lists[-1]["items"].extend(block["items"])
                else:
                    self.blocks.append(block)
        elif tag == "tr" and self.row is not None and self.table is not None:
            if self.header_row and not self.table["header"] and not self.table["rows"]:
                self.table["header"] = self.row
            else:
                self.table["rows"].append(self.row)
            self.row = None
        elif tag == "table" and self.table is not None:
            if self.table["header"] or self.table["rows"]:
                self.blocks.append(self.table)
            self.table = None
        if tag in ("h1", "h2", "h3", "h4", "h5", "h6", "pre", "blockquote"):
            self.kind = "paragraph"

    def handle_data(self, data):
        if not self.skip:
            self.buffer.append(data)

    def close(self):
        super().close()
        self.flush()


def handle(ctx: hirfa_io.Context) -> dict[str, Any]:
    target = ctx.output(ctx.input.get("path"), "document.pdf", (".pdf",))
    source, markdown = ctx.input.get("html"), ctx.input.get("markdown")
    if bool(source) == bool(markdown):
        raise Fail("give exactly one of html or markdown")
    make_docx = doclib.make_docx()
    if markdown:
        blocks = make_docx.markdown_to_blocks(markdown)
    else:
        parser = HtmlBlocks()
        parser.feed(source)
        parser.close()
        blocks = parser.blocks
    title = ctx.input.get("title")
    all_text = " ".join([str(title or "")] + [str(b.get("text", "")) for b in blocks] +
                        [str(i) for b in blocks for i in (b.get("items") or []) + (b.get("header") or [])] +
                        [str(c) for b in blocks for r in (b.get("rows") or []) for c in r])
    needs_rtl = bool(ctx.input.get("rtl")) or doclib.has_rtl(all_text)
    shape = None
    if needs_rtl:
        try:
            import arabic_reshaper  # type: ignore
            from bidi.algorithm import get_display  # type: ignore
        except ImportError:
            raise Fail("reportlab can't shape Arabic or lay out right-to-left text; it needs a browser "
                       "(the browser method) or arabic-reshaper and python-bidi", "next") from None

        def shape_rtl(text: str) -> str:
            return get_display(arabic_reshaper.reshape(text))

        shape = shape_rtl

    from reportlab.lib import colors  # type: ignore
    from reportlab.lib.enums import TA_LEFT, TA_RIGHT  # type: ignore
    from reportlab.lib.pagesizes import A4  # type: ignore
    from reportlab.lib.styles import ParagraphStyle, getSampleStyleSheet  # type: ignore
    from reportlab.lib.units import mm  # type: ignore
    from reportlab.platypus import (  # type: ignore
        Image, PageBreak, Paragraph, Preformatted, SimpleDocTemplate, Spacer, Table, TableStyle,
    )

    font, bold_font = register_fonts()
    if font == "Helvetica":
        try:
            all_text.encode("latin-1")
        except UnicodeEncodeError:
            raise Fail("no Unicode TrueType font found for reportlab (looked for Arial, Noto, DejaVu)", "next") from None
    styles = getSampleStyleSheet()
    base = ParagraphStyle("NasaqBody", parent=styles["BodyText"], fontName=font, fontSize=10.5, leading=15)
    heading_sizes = {1: 20, 2: 16, 3: 13.5, 4: 12, 5: 11, 6: 10.5}

    def style_for(kind: str, level: int, rtl: bool) -> ParagraphStyle:
        align = TA_RIGHT if rtl else TA_LEFT
        if kind == "heading":
            size = heading_sizes.get(level, 12)
            return ParagraphStyle(f"H{level}{rtl}", parent=base, fontName=bold_font, fontSize=size,
                                  leading=size * 1.3, spaceBefore=size * 0.6, spaceAfter=size * 0.3, alignment=align)
        if kind == "quote":
            return ParagraphStyle(f"Q{rtl}", parent=base, leftIndent=12, rightIndent=12, textColor=colors.HexColor("#444444"), alignment=align)
        return ParagraphStyle(f"P{rtl}", parent=base, alignment=align, spaceAfter=6)

    def markup(text: str) -> tuple[str, bool]:
        """Paragraph markup for text, and whether it is right-to-left."""
        rtl = make_docx.first_strong_direction(text) == "rtl" or (bool(ctx.input.get("rtl")) and not make_docx.first_strong_direction(text))
        if shape and doclib.has_rtl(text):
            plain = "".join(r["text"] for r in make_docx.parse_inline(text))
            return html.escape(shape(plain)), rtl
        out = []
        for run in make_docx.parse_inline(text):
            chunk = html.escape(run["text"])
            if run.get("code"):
                chunk = f'<font face="Courier">{chunk}</font>'
            if run.get("bold"):
                chunk = f"<b>{chunk}</b>"
            if run.get("italic"):
                chunk = f"<i>{chunk}</i>"
            out.append(chunk)
        return "".join(out), rtl

    story: list[Any] = []
    width = A4[0] - 36 * mm
    if title:
        text, rtl = markup(str(title))
        story.append(Paragraph(text, style_for("heading", 1, rtl)))

    def add_list(items: list[Any], numbered: bool, depth: int) -> None:
        for n, item in enumerate(items, 1):
            if isinstance(item, dict):
                text, children = str(item.get("text", "")), item.get("items") or []
            else:
                text, children = str(item), []
            body, rtl = markup(text)
            marker = f"{n}." if numbered else "\u2022"
            style = ParagraphStyle(f"L{depth}{rtl}", parent=style_for("paragraph", 1, rtl), spaceAfter=2,
                                   leftIndent=0 if rtl else 14 * (depth + 1), rightIndent=14 * (depth + 1) if rtl else 0)
            story.append(Paragraph(f"{body} {marker}" if rtl else f"{marker} {body}", style))
            if children:
                add_list(children, numbered, depth + 1)

    for block in blocks:
        kind = block.get("type")
        if kind in ("heading", "paragraph", "quote"):
            text, rtl = markup(str(block.get("text", "")))
            story.append(Paragraph(text, style_for(kind, int(block.get("level", 1)), rtl)))
        elif kind == "code":
            story.append(Preformatted(str(block.get("text", "")), ParagraphStyle("Code", parent=base, fontName="Courier", fontSize=9, leading=12, backColor=colors.HexColor("#f4f4f4"))))
            story.append(Spacer(1, 6))
        elif kind in ("bullets", "numbered"):
            add_list(block.get("items") or [], kind == "numbered", 0)
            story.append(Spacer(1, 4))
        elif kind == "table":
            rows = ([block["header"]] if block.get("header") else []) + list(block.get("rows") or [])
            if not rows:
                continue
            cols = max(len(r) for r in rows)
            cells = []
            for r_idx, row in enumerate(rows):
                line = []
                for c in list(row) + [""] * (cols - len(row)):
                    body, rtl = markup(str(c))
                    if r_idx == 0 and block.get("header"):
                        body = f"<b>{body}</b>"
                    line.append(Paragraph(body, style_for("paragraph", 1, rtl)))
                cells.append(line[::-1] if needs_rtl and doclib.has_rtl(" ".join(map(str, row))) else line)
            table = Table(cells, colWidths=[width / cols] * cols, repeatRows=1 if block.get("header") else 0)
            table.setStyle(TableStyle([("GRID", (0, 0), (-1, -1), 0.5, colors.grey), ("VALIGN", (0, 0), (-1, -1), "TOP")]
                                      + ([("BACKGROUND", (0, 0), (-1, 0), colors.HexColor("#eeeeee"))] if block.get("header") else [])))
            story.append(table)
            story.append(Spacer(1, 8))
        elif kind == "image":
            path = ctx.resolve(str(block.get("path", "")), must_exist=True, what="image path")
            img = Image(path)
            scale = min(1.0, width / float(img.imageWidth or width))
            img.drawWidth, img.drawHeight = img.imageWidth * scale, img.imageHeight * scale
            story.append(img)
            if block.get("caption"):
                text, rtl = markup(str(block["caption"]))
                story.append(Paragraph(f"<i>{text}</i>", style_for("paragraph", 1, rtl)))
        elif kind == "page_break":
            story.append(PageBreak())
    if not story:
        raise Fail("nothing to write: the html or markdown has no text")

    with hirfa_io.atomic_path(target) as tmp:
        doc = SimpleDocTemplate(tmp, pagesize=A4, leftMargin=18 * mm, rightMargin=18 * mm, topMargin=20 * mm,
                                bottomMargin=20 * mm, title=str(title or ""), author="")
        doc.build(story)
    rel = ctx.rel(target)
    note = " Arabic was shaped with arabic-reshaper and python-bidi." if shape else ""
    return ctx.success(f"Wrote {rel} with reportlab (font {font}).{note}", files=[target],
                       data={"path": rel, "bytes": os.path.getsize(target), "font": font}, done=True)


if __name__ == "__main__":
    hirfa_io.main(handle)
