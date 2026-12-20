#!/usr/bin/env python3
"""Build a Word (.docx) file from a JSON spec or from Markdown.

Local only: no network access. Needs python-docx (and Pillow for images).
Right-to-left (Arabic, Hebrew, Persian, Urdu) paragraphs are detected per
paragraph and written with real bidi properties.

Examples:
  python make_docx.py --spec report.json --out report.docx
  python make_docx.py --md notes.md --out notes.docx --title "Notes"
  python make_docx.py --md ar.md --out ar.docx --lang ar-SA --force
  python make_docx.py --example --out spec.json
"""

from __future__ import annotations

import argparse
import copy
import json
import os
import re
import shutil
import subprocess
import sys
import unicodedata
from typing import Any

SPEC_VERSION = 1
RTL_LANGS = ("ar", "he", "fa", "ur", "ps", "sd", "yi", "dv", "ckb", "ug")
PAGE_SIZES_CM = {"A4": (21.0, 29.7), "A5": (14.8, 21.0), "A3": (29.7, 42.0), "LETTER": (21.59, 27.94), "LEGAL": (21.59, 35.56)}
ARABIC_FONTS = ["IBM Plex Sans Arabic", "Arial"]
MONO_FONTS = ["IBM Plex Mono", "Consolas", "DejaVu Sans Mono", "Courier New"]

EXAMPLE_SPEC: dict[str, Any] = {
    "version": 1,
    "language": "en-US",
    "page": {"size": "A4", "orientation": "portrait", "margins_cm": 2.5},
    "header": "Project Falcon",
    "footer": "Confidential",
    "page_numbers": True,
    "title": "Quarterly report",
    "blocks": [
        {"type": "heading", "text": "Summary", "level": 1},
        {"type": "paragraph", "text": "Revenue grew **12%**; costs were *flat*. See `report.csv`."},
        {"type": "paragraph", "runs": [{"text": "Exact runs: "}, {"text": "bold", "bold": True}, {"text": " and "}, {"text": "italic", "italic": True}]},
        {"type": "bullets", "items": ["First point", {"text": "Second point", "items": ["A nested point"]}]},
        {"type": "numbered", "items": ["Step one", "Step two"]},
        {"type": "table", "header": ["Region", "Sales"], "rows": [["North", "120"], ["South", "95"]]},
        {"type": "page_break"},
        {"type": "heading", "text": "ملخص", "level": 1},
        {"type": "paragraph", "text": "هذه فقرة عربية تُكتب من اليمين إلى اليسار، وفيها كلمة **مهمة** ورقم 2026."},
        {"type": "bullets", "items": ["البند الأول", "البند الثاني"]},
        {"type": "table", "header": ["المنطقة", "المبيعات"], "rows": [["الشمال", "120"]]},
    ],
}


class SpecError(ValueError):
    """The spec or Markdown input is not valid."""


# ---------------------------------------------------------------- helpers


def is_rtl_lang(lang: str | None) -> bool:
    return bool(lang) and lang.lower().split("-")[0] in RTL_LANGS


def first_strong_direction(text: str) -> str | None:
    """Unicode rule P2: the first strong character decides the paragraph direction."""
    for ch in text:
        bidi = unicodedata.bidirectional(ch)
        if bidi == "L":
            return "ltr"
        if bidi in ("R", "AL"):
            return "rtl"
    return None


def has_rtl_chars(text: str) -> bool:
    return any(unicodedata.bidirectional(ch) in ("R", "AL") for ch in text)


def installed_font_names() -> set[str]:
    """Normalised names of fonts installed on this machine (best effort, no network)."""
    names: set[str] = set()
    if shutil.which("fc-list"):
        try:
            out = subprocess.run(["fc-list", ":", "family"], capture_output=True, text=True, timeout=20).stdout
            for line in out.splitlines():
                for fam in line.split(","):
                    names.add(re.sub(r"[^a-z0-9]", "", fam.lower()))
        except (OSError, subprocess.SubprocessError):
            pass
    dirs = [os.path.join(os.environ.get("WINDIR", r"C:\Windows"), "Fonts")]
    if os.environ.get("LOCALAPPDATA"):
        dirs.append(os.path.join(os.environ["LOCALAPPDATA"], "Microsoft", "Windows", "Fonts"))
    dirs += [os.path.expanduser("~/.local/share/fonts"), os.path.expanduser("~/.fonts"), "/usr/share/fonts", "/Library/Fonts"]
    for base in dirs:
        if not os.path.isdir(base):
            continue
        for _root, _dirs, files in os.walk(base):
            for name in files:
                stem = os.path.splitext(name)[0].lower()
                names.add(re.sub(r"[^a-z0-9]", "", stem.split("-")[0]))
    return names


def pick_font(candidates: list[str], installed: set[str]) -> str:
    """The first candidate installed here; otherwise the last one (Word substitutes if missing)."""
    for font in candidates:
        if re.sub(r"[^a-z0-9]", "", font.lower()) in installed:
            return font
    return candidates[-1]


INLINE = re.compile(r"(\*\*\*(.+?)\*\*\*|\*\*(.+?)\*\*|__(.+?)__|\*(.+?)\*|(?<!\w)_(.+?)_(?!\w)|`([^`]+)`)")


def parse_inline(text: str) -> list[dict[str, Any]]:
    """Turn **bold**, *italic*, ***both***, `code` into run dicts. Backslash escapes a marker."""
    runs: list[dict[str, Any]] = []
    placeholder = "\x00"
    escaped = re.sub(r"\\([*_`\\])", lambda m: placeholder + str(ord(m.group(1))) + placeholder, text)

    def unescape(s: str) -> str:
        return re.sub(placeholder + r"(\d+)" + placeholder, lambda m: chr(int(m.group(1))), s)

    pos = 0
    for m in INLINE.finditer(escaped):
        if m.start() > pos:
            runs.append({"text": unescape(escaped[pos : m.start()])})
        if m.group(2) is not None:
            runs.append({"text": unescape(m.group(2)), "bold": True, "italic": True})
        elif m.group(3) is not None or m.group(4) is not None:
            runs.append({"text": unescape(m.group(3) or m.group(4)), "bold": True})
        elif m.group(5) is not None or m.group(6) is not None:
            runs.append({"text": unescape(m.group(5) or m.group(6)), "italic": True})
        else:
            runs.append({"text": unescape(m.group(7)), "code": True})
        pos = m.end()
    if pos < len(escaped):
        runs.append({"text": unescape(escaped[pos:])})
    return [r for r in runs if r["text"]]


# ---------------------------------------------------------------- builder


class Builder:
    """Writes blocks into a python-docx Document with correct LTR/RTL properties."""

    def __init__(self, spec: dict[str, Any], base_dir: str):
        import docx  # type: ignore
        from docx.oxml import OxmlElement  # type: ignore
        from docx.oxml.ns import qn  # type: ignore
        from docx.shared import Cm, Pt  # type: ignore

        self.docx, self.OxmlElement, self.qn, self.Cm, self.Pt = docx, OxmlElement, qn, Cm, Pt
        self.spec = spec
        self.base_dir = base_dir
        self.doc = docx.Document()
        self.lang = spec.get("language", "en-US")
        self.default_dir = spec.get("direction") or ("rtl" if is_rtl_lang(self.lang) else "ltr")
        if self.default_dir not in ("ltr", "rtl"):
            raise SpecError("direction must be 'ltr' or 'rtl'")
        self.markup = spec.get("inline_markup", True)
        installed = installed_font_names()
        self.latin_font = spec.get("font")
        self.rtl_font = spec.get("rtl_font") or pick_font(ARABIC_FONTS, installed)
        self.mono_font = spec.get("code_font") or pick_font(MONO_FONTS, installed)
        self.bidi_lang = self.lang if is_rtl_lang(self.lang) else spec.get("rtl_language", "ar-SA")
        self._bullet_abs = self._number_abs = None
        self._setup_document()

    # -- low-level XML

    def _el(self, tag: str, **attrs: str):
        el = self.OxmlElement(tag)
        for key, value in attrs.items():
            el.set(self.qn(key.replace("_", ":", 1)), value)
        return el

    def _set_child(self, parent, tag: str, **attrs: str):
        for old in parent.findall(self.qn(tag)):
            parent.remove(old)
        el = self._el(tag, **attrs)
        parent.append(el)
        return el

    def _fonts(self, rpr, latin: str | None, cs: str) -> None:
        rfonts = rpr.find(self.qn("w:rFonts"))
        if rfonts is None:
            rfonts = self._el("w:rFonts")
            rpr.insert(0, rfonts)
        if latin:
            for key in ("w:ascii", "w:hAnsi", "w:eastAsia"):
                rfonts.set(self.qn(key), latin)
        rfonts.set(self.qn("w:cs"), cs)

    def _setup_document(self) -> None:
        styles = self.doc.styles
        # Defaults for every style: complex-script font and bidi language.
        rpr_default = self.doc.styles.element.find(self.qn("w:docDefaults")).find(self.qn("w:rPrDefault")).find(self.qn("w:rPr"))
        self._fonts(rpr_default, self.latin_font, self.rtl_font)
        lang_el = rpr_default.find(self.qn("w:lang"))
        if lang_el is None:
            lang_el = self._el("w:lang")
            rpr_default.append(lang_el)
        lang_el.set(self.qn("w:val"), self.lang if not is_rtl_lang(self.lang) else "en-US")
        lang_el.set(self.qn("w:bidi"), self.bidi_lang)
        for name in ("Normal", "Title", "Heading 1", "Heading 2", "Heading 3", "Heading 4", "Heading 5", "Heading 6", "Caption", "Quote"):
            try:
                style = styles[name]
            except KeyError:
                continue
            rpr = style.element.get_or_add_rPr()
            self._fonts(rpr, self.latin_font if name == "Normal" else None, self.rtl_font)
        self.doc.core_properties.language = self.lang
        if self.spec.get("title"):
            self.doc.core_properties.title = str(self.spec["title"])
        # python-docx's template says "python-docx"; leave the author empty unless the spec names one.
        self.doc.core_properties.author = str(self.spec.get("author", ""))
        self._setup_page()

    def _setup_page(self) -> None:
        from docx.enum.section import WD_ORIENT  # type: ignore

        page = self.spec.get("page", {})
        section = self.doc.sections[0]
        size = str(page.get("size", "A4")).upper()
        if size not in PAGE_SIZES_CM:
            raise SpecError(f"page.size must be one of {', '.join(PAGE_SIZES_CM)}")
        width, height = PAGE_SIZES_CM[size]
        orientation = page.get("orientation", "portrait")
        if orientation not in ("portrait", "landscape"):
            raise SpecError("page.orientation must be 'portrait' or 'landscape'")
        if orientation == "landscape":
            width, height = height, width
            section.orientation = WD_ORIENT.LANDSCAPE
        section.page_width, section.page_height = self.Cm(width), self.Cm(height)
        margins = page.get("margins_cm", 2.5)
        if isinstance(margins, (int, float)):
            margins = {"top": margins, "bottom": margins, "start": margins, "end": margins}
        if not isinstance(margins, dict):
            raise SpecError("page.margins_cm must be a number or {top, bottom, start, end}")
        # Word mirrors left/right margins itself for RTL sections, so start = left here.
        section.top_margin = self.Cm(float(margins.get("top", 2.5)))
        section.bottom_margin = self.Cm(float(margins.get("bottom", 2.5)))
        section.left_margin = self.Cm(float(margins.get("start", margins.get("left", 2.5))))
        section.right_margin = self.Cm(float(margins.get("end", margins.get("right", 2.5))))
        if self.default_dir == "rtl":
            self._set_child(section._sectPr, "w:bidi")
        if self.spec.get("header"):
            par = section.header.paragraphs[0]
            self._fill(par, self._runs_of(self.spec["header"]), self._direction_for(str(self.spec["header"])))
        footer_text = self.spec.get("footer")
        if footer_text or self.spec.get("page_numbers"):
            par = section.footer.paragraphs[0]
            text = str(footer_text or "")
            direction = self._direction_for(text) if text else self.default_dir
            if text:
                self._fill(par, self._runs_of(text), direction)
            else:
                self._paragraph_dir(par, direction)
            if self.spec.get("page_numbers"):
                if text:
                    self._add_run(par, {"text": "    "}, direction)
                self._page_field(par)

    def _page_field(self, par) -> None:
        run = par.add_run()
        run._r.append(self._el("w:fldChar", w_fldCharType="begin"))
        instr = self._el("w:instrText")
        instr.set("{http://www.w3.org/XML/1998/namespace}space", "preserve")
        instr.text = " PAGE "
        run._r.append(instr)
        run._r.append(self._el("w:fldChar", w_fldCharType="separate"))
        num = self._el("w:t")
        num.text = "1"
        run._r.append(num)
        run._r.append(self._el("w:fldChar", w_fldCharType="end"))

    # -- paragraphs and runs

    def _direction_for(self, text: str, explicit: str | None = None) -> str:
        if explicit in ("ltr", "rtl"):
            return explicit
        if explicit not in (None, "auto"):
            raise SpecError("direction must be 'ltr', 'rtl' or 'auto'")
        return first_strong_direction(text) or self.default_dir

    def _runs_of(self, block_or_text) -> list[dict[str, Any]]:
        if isinstance(block_or_text, str):
            return parse_inline(block_or_text) if self.markup else [{"text": block_or_text}]
        if "runs" in block_or_text:
            runs = block_or_text["runs"]
            if not isinstance(runs, list) or not all(isinstance(r, dict) and "text" in r for r in runs):
                raise SpecError("runs must be a list of {text, bold?, italic?, underline?, code?}")
            return runs
        if "text" not in block_or_text:
            raise SpecError(f"block needs 'text' or 'runs': {json.dumps(block_or_text, ensure_ascii=False)[:120]}")
        return self._runs_of(str(block_or_text["text"]))

    def _paragraph_dir(self, par, direction: str, align: str | None = None) -> None:
        ppr = par._p.get_or_add_pPr()
        if direction == "rtl":
            # w:bidi must come early in pPr; python-docx keeps order for known children, so insert after pStyle/numPr.
            bidi = self._el("w:bidi")
            anchor = None
            for tag in ("w:pStyle", "w:keepNext", "w:keepLines", "w:pageBreakBefore", "w:framePr", "w:widowControl", "w:numPr", "w:suppressLineNumbers", "w:pBdr", "w:shd", "w:tabs", "w:suppressAutoHyphens", "w:kinsoku", "w:wordWrap", "w:overflowPunct", "w:topLinePunct", "w:autoSpaceDE", "w:autoSpaceDN"):
                found = ppr.find(self.qn(tag))
                if found is not None:
                    anchor = found
            if ppr.find(self.qn("w:bidi")) is None:
                if anchor is None:
                    ppr.insert(0, bidi)
                else:
                    anchor.addnext(bidi)
        if align:
            # Logical alignment. In a bidi paragraph Word reads jc=left as "start" (the right edge).
            values = {"start": "left", "center": "center", "end": "right", "justify": "both"}
            if align not in values:
                raise SpecError("align must be start, center, end or justify")
            if align != "start":
                ppr_jc = ppr.find(self.qn("w:jc"))
                if ppr_jc is not None:
                    ppr.remove(ppr_jc)
                jc = self._el("w:jc", w_val=values[align])
                # jc comes after spacing/ind/contextualSpacing etc.; appending before rPr/sectPr keeps it valid.
                rpr = ppr.find(self.qn("w:rPr"))
                if rpr is not None:
                    rpr.addprevious(jc)
                else:
                    ppr.append(jc)

    def _add_run(self, par, spec_run: dict[str, Any], direction: str):
        text = str(spec_run.get("text", ""))
        run = par.add_run(text)
        bold, italic = bool(spec_run.get("bold")), bool(spec_run.get("italic"))
        run.bold = bold or None
        run.italic = italic or None
        if spec_run.get("underline"):
            run.underline = True
        rpr = run._r.get_or_add_rPr()
        if spec_run.get("code"):
            self._fonts(rpr, self.mono_font, self.mono_font)
        if spec_run.get("size_pt"):
            run.font.size = self.Pt(float(spec_run["size_pt"]))
        if spec_run.get("color"):
            color = str(spec_run["color"]).lstrip("#")
            if not re.fullmatch(r"[0-9A-Fa-f]{6}", color):
                raise SpecError("run color must be a hex colour like '1A2B3C'")
            run.font.color.rgb = self.docx.shared.RGBColor.from_string(color.upper())
        if has_rtl_chars(text):
            # Complex-script run: bold/italic/size must be set on the cs variants too.
            if bold:
                rpr.append(self._el("w:bCs"))
            if italic:
                rpr.append(self._el("w:iCs"))
            if spec_run.get("size_pt"):
                rpr.append(self._el("w:szCs", w_val=str(int(float(spec_run["size_pt"]) * 2))))
            rpr.append(self._el("w:rtl"))
            rpr.append(self._el("w:lang", w_bidi=self.bidi_lang))
        self._order_rpr(rpr)
        return run

    RPR_ORDER = ["rStyle", "rFonts", "b", "bCs", "i", "iCs", "caps", "smallCaps", "strike", "dstrike", "outline", "shadow", "emboss", "imprint", "noProof", "snapToGrid", "vanish", "webHidden", "color", "spacing", "w", "kern", "position", "sz", "szCs", "highlight", "u", "effect", "bdr", "shd", "fitText", "vertAlign", "rtl", "cs", "em", "lang", "eastAsianLayout", "specVanish", "oMath"]

    def _order_rpr(self, rpr) -> None:
        """Keep rPr children in schema order so Word opens the file without repair."""
        rank = {self.qn("w:" + n): i for i, n in enumerate(self.RPR_ORDER)}
        children = list(rpr)
        children.sort(key=lambda el: rank.get(el.tag, len(rank)))
        for child in children:
            rpr.remove(child)
            rpr.append(child)

    def _fill(self, par, runs: list[dict[str, Any]], direction: str, align: str | None = None) -> None:
        self._paragraph_dir(par, direction, align)
        for r in runs:
            self._add_run(par, r, direction)

    def _plain(self, runs: list[dict[str, Any]]) -> str:
        return "".join(str(r.get("text", "")) for r in runs)

    # -- blocks

    def title(self, text: str) -> None:
        runs = self._runs_of(text)
        par = self.doc.add_paragraph(style="Title")
        self._fill(par, runs, self._direction_for(self._plain(runs)))

    def heading(self, block: dict[str, Any]) -> None:
        level = int(block.get("level", 1))
        if not 1 <= level <= 6:
            raise SpecError("heading level must be 1 to 6")
        runs = self._runs_of(block)
        par = self.doc.add_paragraph(style=f"Heading {level}")
        self._fill(par, runs, self._direction_for(self._plain(runs), block.get("direction")), block.get("align"))

    def paragraph(self, block: dict[str, Any], style: str | None = None) -> None:
        runs = self._runs_of(block)
        par = self.doc.add_paragraph(style=block.get("style") or style)
        self._fill(par, runs, self._direction_for(self._plain(runs), block.get("direction")), block.get("align"))

    def code(self, block: dict[str, Any]) -> None:
        for line in str(block.get("text", "")).split("\n"):
            par = self.doc.add_paragraph()
            par.paragraph_format.space_after = self.Pt(0)
            self._paragraph_dir(par, "ltr")  # code stays LTR, also inside Arabic documents
            self._add_run(par, {"text": line, "code": True}, "ltr")

    def _abstract(self, kind: str) -> int:
        """Create (once) a multi-level abstract numbering for bullets or decimals and return its id."""
        cached = self._bullet_abs if kind == "bullet" else self._number_abs
        if cached is not None:
            return cached
        numbering = self.doc.part.numbering_part.element
        used = [int(a.get(self.qn("w:abstractNumId"))) for a in numbering.findall(self.qn("w:abstractNum"))]
        abs_id = max(used + [0]) + 1
        abstract = self._el("w:abstractNum", w_abstractNumId=str(abs_id))
        abstract.append(self._el("w:multiLevelType", w_val="hybridMultilevel"))
        bullets = ["\u2022", "\u25e6", "\u25aa"]
        formats = [("decimal", "%1."), ("lowerLetter", "%2."), ("lowerRoman", "%3.")]
        for lvl in range(9):
            el = self._el("w:lvl", w_ilvl=str(lvl))
            el.append(self._el("w:start", w_val="1"))
            if kind == "bullet":
                el.append(self._el("w:numFmt", w_val="bullet"))
                el.append(self._el("w:lvlText", w_val=bullets[lvl % 3]))
            else:
                fmt, text = formats[lvl % 3]
                el.append(self._el("w:numFmt", w_val=fmt))
                el.append(self._el("w:lvlText", w_val=text.replace(text[1], str(lvl + 1))))
            el.append(self._el("w:lvlJc", w_val="left"))
            ppr = self._el("w:pPr")
            ppr.append(self._el("w:ind", w_left=str(720 * (lvl + 1)), w_hanging="360"))
            el.append(ppr)
            abstract.append(el)
        # abstractNum elements must come before num elements.
        first_num = numbering.find(self.qn("w:num"))
        if first_num is not None:
            first_num.addprevious(abstract)
        else:
            numbering.append(abstract)
        if kind == "bullet":
            self._bullet_abs = abs_id
        else:
            self._number_abs = abs_id
        return abs_id

    def _new_num(self, kind: str) -> int:
        numbering = self.doc.part.numbering_part.element
        abs_id = self._abstract(kind)
        used = [int(n.get(self.qn("w:numId"))) for n in numbering.findall(self.qn("w:num"))]
        num_id = max(used + [0]) + 1
        num = self._el("w:num", w_numId=str(num_id))
        num.append(self._el("w:abstractNumId", w_val=str(abs_id)))
        override = self._el("w:lvlOverride", w_ilvl="0")
        override.append(self._el("w:startOverride", w_val="1"))
        num.append(override)
        numbering.append(num)
        return num_id

    def list_block(self, block: dict[str, Any], kind: str) -> None:
        items = block.get("items")
        if not isinstance(items, list) or not items:
            raise SpecError(f"{block.get('type')} needs a non-empty 'items' list")
        num_id = self._new_num(kind)
        direction = block.get("direction")
        if direction in (None, "auto"):
            # One direction for the whole list, taken from its first item, so bullets stay on one side.
            first = items[0] if isinstance(items[0], str) else self._plain(self._runs_of(items[0]))
            direction = self._direction_for(first if isinstance(first, str) else "")
        self._list_items(items, num_id, 0, direction)

    def _list_items(self, items: list[Any], num_id: int, level: int, direction: str | None) -> None:
        if level > 8:
            raise SpecError("lists nest at most 9 levels")
        for item in items:
            if isinstance(item, str):
                item = {"text": item}
            if not isinstance(item, dict):
                raise SpecError("list items are strings or {text|runs, items?}")
            runs = self._runs_of(item)
            par = self.doc.add_paragraph(style="List Paragraph")
            ppr = par._p.get_or_add_pPr()
            numpr = self._el("w:numPr")
            numpr.append(self._el("w:ilvl", w_val=str(level)))
            numpr.append(self._el("w:numId", w_val=str(num_id)))
            style = ppr.find(self.qn("w:pStyle"))
            style.addnext(numpr)
            self._fill(par, runs, self._direction_for(self._plain(runs), item.get("direction") or direction))
            if item.get("items"):
                self._list_items(item["items"], num_id, level + 1, direction)

    def table(self, block: dict[str, Any]) -> None:
        header = block.get("header") or []
        rows = block.get("rows") or []
        if not isinstance(rows, list) or not all(isinstance(r, list) for r in rows):
            raise SpecError("table rows must be a list of lists")
        width = max([len(header)] + [len(r) for r in rows])
        if width == 0:
            raise SpecError("table needs a header or rows")
        all_rows = ([header] if header else []) + rows
        table = self.doc.add_table(rows=len(all_rows), cols=width)
        table.style = block.get("style", "Table Grid")
        texts = [str(c) for r in all_rows for c in r]
        direction = block.get("direction") or self._direction_for(" ".join(texts))
        if direction == "rtl":
            tblpr = table._tbl.tblPr
            bidi = self._el("w:bidiVisual")
            # bidiVisual goes right after tblStyle / tblpPr / tblOverlap.
            anchor = None
            for tag in ("w:tblStyle", "w:tblpPr", "w:tblOverlap"):
                found = tblpr.find(self.qn(tag))
                if found is not None:
                    anchor = found
            if anchor is None:
                tblpr.insert(0, bidi)
            else:
                anchor.addnext(bidi)
        for r_idx, row in enumerate(all_rows):
            is_header = bool(header) and r_idx == 0
            for c_idx in range(width):
                value = row[c_idx] if c_idx < len(row) else ""
                cell = table.cell(r_idx, c_idx)
                par = cell.paragraphs[0]
                runs = self._runs_of(str(value))
                if is_header:
                    runs = [dict(r, bold=True) for r in runs]
                # Every cell follows the table's direction, so numbers and Latin words line up with their column.
                self._fill(par, runs, direction)
        if header:
            tr_pr = table.rows[0]._tr.get_or_add_trPr()
            tr_pr.append(self._el("w:tblHeader"))
        widths = block.get("widths_cm")
        if widths:
            if len(widths) != width:
                raise SpecError("widths_cm needs one number per column")
            for row in table.rows:
                for idx, cell in enumerate(row.cells):
                    cell.width = self.Cm(float(widths[idx]))
        self.doc.add_paragraph()

    def image(self, block: dict[str, Any]) -> None:
        path = block.get("path")
        if not path:
            raise SpecError("image needs 'path'")
        full = path if os.path.isabs(path) else os.path.join(self.base_dir, path)
        if not os.path.isfile(full):
            raise SpecError(f"image not found: {full}")
        width = block.get("width_cm")
        par = self.doc.add_paragraph()
        self._paragraph_dir(par, self.default_dir, block.get("align", "center"))
        par.add_run().add_picture(full, width=self.Cm(float(width)) if width else None)
        if block.get("caption"):
            cap = self.doc.add_paragraph(style="Caption")
            runs = self._runs_of(str(block["caption"]))
            self._fill(cap, runs, self._direction_for(self._plain(runs)), block.get("align", "center"))

    def page_break(self) -> None:
        from docx.enum.text import WD_BREAK  # type: ignore

        par = self.doc.add_paragraph()
        par.add_run().add_break(WD_BREAK.PAGE)

    def build(self) -> None:
        if self.spec.get("title"):
            self.title(str(self.spec["title"]))
        blocks = self.spec.get("blocks", [])
        if not isinstance(blocks, list):
            raise SpecError("blocks must be a list")
        for index, block in enumerate(blocks):
            if not isinstance(block, dict) or "type" not in block:
                raise SpecError(f"block {index} must be an object with a 'type'")
            kind = block["type"]
            try:
                if kind == "heading":
                    self.heading(block)
                elif kind == "paragraph":
                    self.paragraph(block)
                elif kind == "quote":
                    self.paragraph(block, style="Quote")
                elif kind == "code":
                    self.code(block)
                elif kind == "bullets":
                    self.list_block(block, "bullet")
                elif kind == "numbered":
                    self.list_block(block, "number")
                elif kind == "table":
                    self.table(block)
                elif kind == "image":
                    self.image(block)
                elif kind == "page_break":
                    self.page_break()
                else:
                    raise SpecError(f"unknown block type '{kind}'")
            except SpecError as exc:
                raise SpecError(f"block {index} ({kind}): {exc}") from None

    def save(self, out: str) -> None:
        tmp = out + ".tmp"
        self.doc.save(tmp)
        os.replace(tmp, out)


# ---------------------------------------------------------------- Markdown


def markdown_to_blocks(text: str) -> list[dict[str, Any]]:
    """A small Markdown reader: headings, paragraphs, lists, tables, quotes, code, images, page breaks."""
    lines = text.replace("\r\n", "\n").replace("\r", "\n").split("\n")
    blocks: list[dict[str, Any]] = []
    para: list[str] = []
    i = 0

    def flush() -> None:
        if para:
            blocks.append({"type": "paragraph", "text": " ".join(s.strip() for s in para)})
            para.clear()

    list_re = re.compile(r"^(\s*)([-*+]|\d+[.)])\s+(.*)$")
    while i < len(lines):
        line = lines[i]
        stripped = line.strip()
        if not stripped:
            flush()
            i += 1
            continue
        if re.fullmatch(r"<!--\s*pagebreak\s*-->|\\pagebreak|\\newpage", stripped, re.IGNORECASE):
            flush()
            blocks.append({"type": "page_break"})
            i += 1
            continue
        if stripped.startswith("```") or stripped.startswith("~~~"):
            flush()
            fence = stripped[:3]
            code: list[str] = []
            i += 1
            while i < len(lines) and not lines[i].strip().startswith(fence):
                code.append(lines[i])
                i += 1
            blocks.append({"type": "code", "text": "\n".join(code)})
            i += 1
            continue
        heading = re.match(r"^(#{1,6})\s+(.*?)\s*#*\s*$", stripped)
        if heading:
            flush()
            blocks.append({"type": "heading", "level": len(heading.group(1)), "text": heading.group(2)})
            i += 1
            continue
        if re.fullmatch(r"(-{3,}|\*{3,}|_{3,})", stripped):
            flush()
            i += 1
            continue
        image = re.fullmatch(r"!\[([^\]]*)\]\(([^)\s]+)(?:\s+\"[^\"]*\")?\)", stripped)
        if image:
            flush()
            blocks.append({"type": "image", "path": image.group(2), "caption": image.group(1) or None, "width_cm": 14})
            i += 1
            continue
        if stripped.startswith("|") and i + 1 < len(lines) and re.fullmatch(r"\|?\s*:?-{2,}:?\s*(\|\s*:?-{2,}:?\s*)*\|?", lines[i + 1].strip()):
            flush()

            def cells(row: str) -> list[str]:
                row = row.strip()
                row = row[1:] if row.startswith("|") else row
                row = row[:-1] if row.endswith("|") else row
                return [c.strip().replace("\\|", "|") for c in re.split(r"(?<!\\)\|", row)]

            header = cells(stripped)
            rows = []
            i += 2
            while i < len(lines) and lines[i].strip().startswith("|"):
                rows.append(cells(lines[i]))
                i += 1
            blocks.append({"type": "table", "header": header, "rows": rows})
            continue
        if stripped.startswith(">"):
            flush()
            quote: list[str] = []
            while i < len(lines) and lines[i].strip().startswith(">"):
                quote.append(lines[i].strip()[1:].strip())
                i += 1
            blocks.append({"type": "quote", "text": " ".join(quote)})
            continue
        if list_re.match(line):
            flush()
            first = list_re.match(line)
            kind = "numbered" if first.group(2)[0].isdigit() else "bullets"
            root: list[Any] = []
            stack: list[tuple[int, list[Any]]] = [(len(first.group(1).expandtabs(4)), root)]
            while i < len(lines):
                m = list_re.match(lines[i])
                if not m:
                    # A continuation line of the previous item.
                    if lines[i].strip() and lines[i].startswith((" ", "\t")) and stack[-1][1]:
                        last = stack[-1][1][-1]
                        last["text"] += " " + lines[i].strip()
                        i += 1
                        continue
                    break
                indent = len(m.group(1).expandtabs(4))
                item = {"text": m.group(3)}
                if indent > stack[-1][0] and stack[-1][1]:
                    parent = stack[-1][1][-1]
                    parent.setdefault("items", [])
                    stack.append((indent, parent["items"]))
                else:
                    while len(stack) > 1 and indent < stack[-1][0]:
                        stack.pop()
                stack[-1][1].append(item)
                i += 1
            blocks.append({"type": kind, "items": root})
            continue
        para.append(line)
        i += 1
    flush()
    return blocks


# ---------------------------------------------------------------- main


def main() -> int:
    sys.stdout.reconfigure(encoding="utf-8")
    sys.stderr.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser(description="Build a .docx from a JSON spec or Markdown (LTR and RTL).")
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--spec", help="JSON spec file (see SKILL.md)")
    source.add_argument("--md", help="Markdown file")
    source.add_argument("--example", action="store_true", help="print an example JSON spec (or write it to --out) and exit")
    parser.add_argument("--out", help="output .docx path")
    parser.add_argument("--force", action="store_true", help="replace --out if it exists")
    parser.add_argument("--title", help="Markdown only: document title (otherwise none)")
    parser.add_argument("--lang", help="document language, e.g. en-US or ar-SA (ar-* makes RTL the default)")
    parser.add_argument("--rtl", action="store_true", help="make right-to-left the default direction")
    args = parser.parse_args()

    if args.example:
        text = json.dumps(EXAMPLE_SPEC, ensure_ascii=False, indent=2) + "\n"
        if not args.out:
            print(text, end="")
            return 0
        if os.path.exists(args.out) and not args.force:
            print(f"error: {args.out} already exists; pass --force to replace it", file=sys.stderr)
            return 2
        os.makedirs(os.path.dirname(os.path.abspath(args.out)), exist_ok=True)
        with open(args.out, "w", encoding="utf-8", newline="\n") as handle:
            handle.write(text)
        print(f"wrote example spec to {os.path.abspath(args.out)}")
        return 0
    if not args.out:
        print("error: --out is required", file=sys.stderr)
        return 2
    if not args.out.lower().endswith(".docx"):
        print("error: --out must end in .docx", file=sys.stderr)
        return 2
    if os.path.exists(args.out) and not args.force:
        print(f"error: {args.out} already exists; pass --force to replace it", file=sys.stderr)
        return 2
    try:
        import docx  # noqa: F401  # type: ignore
    except ImportError:
        print("error: python-docx is not installed: python -m pip install python-docx", file=sys.stderr)
        return 1

    src = args.spec or args.md
    if not os.path.isfile(src):
        print(f"error: file not found: {src}", file=sys.stderr)
        return 2
    try:
        with open(src, "rb") as handle:
            data = handle.read()
        # Windows PowerShell 5.1 redirection writes UTF-16; accept it as well as UTF-8.
        if data.startswith((b"\xff\xfe", b"\xfe\xff")):
            raw = data.decode("utf-16")
        else:
            raw = data.decode("utf-8-sig")
        if args.spec:
            spec = json.loads(raw)
            if not isinstance(spec, dict):
                raise SpecError("the spec must be a JSON object")
            version = spec.get("version", SPEC_VERSION)
            if version != SPEC_VERSION:
                raise SpecError(f"spec version {version} is not supported (this script reads version {SPEC_VERSION})")
        else:
            spec = {"version": SPEC_VERSION, "blocks": markdown_to_blocks(raw)}
            if args.title:
                spec["title"] = args.title
        spec = copy.deepcopy(spec)
        if args.lang:
            spec["language"] = args.lang
        if args.rtl:
            spec["direction"] = "rtl"
        out_dir = os.path.dirname(os.path.abspath(args.out))
        os.makedirs(out_dir, exist_ok=True)
        builder = Builder(spec, os.path.dirname(os.path.abspath(src)))
        builder.build()
        builder.save(args.out)
    except json.JSONDecodeError as exc:
        print(f"error: {src} is not valid JSON: line {exc.lineno} column {exc.colno}: {exc.msg}", file=sys.stderr)
        return 1
    except SpecError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1
    except UnicodeDecodeError:
        print(f"error: {src} is not UTF-8 text", file=sys.stderr)
        return 1
    except (OSError, KeyError, TypeError) as exc:
        print(f"error: {type(exc).__name__}: {exc}", file=sys.stderr)
        return 1
    blocks = spec.get("blocks", [])
    print(f"wrote {os.path.abspath(args.out)} ({len(blocks)} blocks, default direction {builder.default_dir}, Arabic font {builder.rtl_font})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
