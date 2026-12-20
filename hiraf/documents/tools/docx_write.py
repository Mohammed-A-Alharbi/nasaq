"""document.write.docx, method `python-docx`: write a Word file from blocks, with right-to-left Arabic.

Uses the write-docx skill's builder (skills/write-docx/scripts/make_docx.py), so both write the
same documents. Local, no network. Needs python-docx (and Pillow for image blocks).
"""

from __future__ import annotations

import copy
from typing import Any

import doclib
import hirfa_io
from hirfa_io import Fail


def handle(ctx: hirfa_io.Context) -> dict[str, Any]:
    target = ctx.output(ctx.input.get("path"), "document.docx", (".docx",))
    blocks = copy.deepcopy(ctx.input.get("blocks") or [])
    if not isinstance(blocks, list) or not blocks:
        raise Fail("blocks must be a non-empty list")
    for block in blocks:
        if isinstance(block, dict) and block.get("type") == "image":
            # Images must come from inside the project, like every other path.
            block["path"] = ctx.resolve(str(block.get("path", "")), must_exist=True, what="image path")
    spec: dict[str, Any] = {"version": 1, "blocks": blocks}
    for key in ("title", "header", "footer", "page_numbers", "author"):
        if ctx.input.get(key) not in (None, ""):
            spec[key] = ctx.input[key]
    lang = ctx.input.get("lang")
    rtl = ctx.input.get("rtl")
    if lang:
        spec["language"] = lang
    elif rtl:
        spec["language"] = "ar-SA"
    if rtl is True:
        spec["direction"] = "rtl"
    elif rtl is False:
        spec["direction"] = "ltr"
    if ctx.input.get("page_size"):
        spec["page"] = {"size": ctx.input["page_size"]}

    make_docx = doclib.make_docx()
    try:
        builder = make_docx.Builder(spec, ctx.project)
        builder.build()
    except make_docx.SpecError as exc:
        raise Fail(str(exc)) from None
    with hirfa_io.atomic_path(target) as tmp:
        builder.doc.save(tmp)
    rel = ctx.rel(target)
    return ctx.success(
        f"Wrote {rel}: {len(blocks)} blocks, default direction {builder.default_dir}, Arabic font {builder.rtl_font}.",
        files=[target],
        data={"path": rel, "blocks": len(blocks), "direction": builder.default_dir},
        done=True,
    )


if __name__ == "__main__":
    hirfa_io.main(handle)
