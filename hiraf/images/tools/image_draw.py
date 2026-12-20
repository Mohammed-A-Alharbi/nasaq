"""image.create, method `draw`: draw shapes and text locally with Pillow, or save SVG.

Input `spec` is a small drawing: a canvas (width, height, background) and shapes (circle, ellipse,
rect, line, polygon, text) in pixels from the top-left corner. Writes PNG, JPEG, WebP, GIF or BMP
with Pillow, or SVG (from `spec`, or the `svg` text as given). With only a `prompt`, a few plain
patterns are understood ("a white circle on a green background", "دائرة بيضاء على خلفية خضراء");
anything else answers `retry: "next"` so the model fills `spec` or an image model draws it.
Local, no network. Needs Pillow.
"""

from __future__ import annotations

import html
import math
import os
import re
from typing import Any

import hirfa_io
from hirfa_io import Fail

RASTER = {".png": "PNG", ".jpg": "JPEG", ".jpeg": "JPEG", ".webp": "WEBP", ".gif": "GIF", ".bmp": "BMP"}
MAX_SIDE = 8192
SUPERSAMPLE_LIMIT = 2048  # draw at 4x and shrink below this size, for smooth edges
FONT_FILES = ["DejaVuSans.ttf", "arial.ttf", "segoeui.ttf", "NotoSans-Regular.ttf", "LiberationSans-Regular.ttf"]
BOLD_FONT_FILES = ["DejaVuSans-Bold.ttf", "arialbd.ttf", "segoeuib.ttf", "NotoSans-Bold.ttf", "LiberationSans-Bold.ttf"]

# ---------------------------------------------------------------- simple prompts

EN_SHAPES = {"circle": "circle", "dot": "circle", "disc": "circle", "square": "square", "rectangle": "rect",
             "triangle": "triangle", "star": "star"}
AR_SHAPES = {"دائرة": "circle", "مربع": "square", "مستطيل": "rect", "مثلث": "triangle", "نجمة": "star"}
AR_COLOURS = {
    "أبيض": "white", "بيضاء": "white", "ابيض": "white", "أسود": "black", "سوداء": "black", "اسود": "black",
    "أحمر": "red", "حمراء": "red", "احمر": "red", "أخضر": "green", "خضراء": "green", "اخضر": "green",
    "أزرق": "blue", "زرقاء": "blue", "ازرق": "blue", "أصفر": "yellow", "صفراء": "yellow", "اصفر": "yellow",
    "برتقالي": "orange", "برتقالية": "orange", "بنفسجي": "purple", "بنفسجية": "purple",
    "رمادي": "gray", "رمادية": "gray", "وردي": "pink", "وردية": "pink", "بني": "brown", "بنية": "brown",
}


def colour_ok(name: str) -> bool:
    from PIL import ImageColor  # type: ignore

    try:
        ImageColor.getrgb(name)
        return True
    except ValueError:
        return False


def spec_from_prompt(prompt: str) -> dict[str, Any] | None:
    """A spec for '<colour> <shape> on a <colour> background' (English or Arabic), else None."""
    text = re.sub(r"\s+", " ", prompt.strip().lower()).rstrip(".!")
    text = re.sub(r"^(please )?(draw|make|create|generate)( me)? ", "", text)
    shape = fg = bg = None
    match = re.fullmatch(r"(?:an? |one )?([a-z]+) (circle|dot|disc|square|rectangle|triangle|star) on (?:an? )?([a-z]+) background", text)
    if match and colour_ok(match.group(1)) and colour_ok(match.group(3)):
        fg, shape, bg = match.group(1), EN_SHAPES[match.group(2)], match.group(3)
    else:
        text = re.sub(r"^(ارسم|اصنع|أنشئ|انشئ)( لي)? ", "", text)
        match = re.fullmatch(r"(\S+) (\S+) على (?:خلفية|الخلفية) (\S+)", text)
        if match and match.group(1) in AR_SHAPES and match.group(2) in AR_COLOURS and match.group(3) in AR_COLOURS:
            shape, fg, bg = AR_SHAPES[match.group(1)], AR_COLOURS[match.group(2)], AR_COLOURS[match.group(3)]
    if not shape:
        return None
    size = 512
    c, r = size / 2, size * 0.3
    shapes: dict[str, dict[str, Any]] = {
        "circle": {"type": "circle", "x": c, "y": c, "r": r, "fill": fg},
        "square": {"type": "rect", "x": c - r, "y": c - r, "w": 2 * r, "h": 2 * r, "fill": fg},
        "rect": {"type": "rect", "x": size * 0.15, "y": size * 0.3, "w": size * 0.7, "h": size * 0.4, "fill": fg},
        "triangle": {"type": "polygon", "points": [[c, c - r], [c + r * 0.866, c + r / 2], [c - r * 0.866, c + r / 2]], "fill": fg},
        "star": {"type": "polygon", "fill": fg, "points": star_points(c, c, r, r * 0.4)},
    }
    return {"width": size, "height": size, "background": bg, "shapes": [shapes[shape]]}


def star_points(cx: float, cy: float, outer: float, inner: float) -> list[list[float]]:
    import math

    points = []
    for i in range(10):
        radius = outer if i % 2 == 0 else inner
        angle = math.pi / 2 + i * math.pi / 5
        points.append([round(cx + radius * math.cos(angle), 2), round(cy - radius * math.sin(angle), 2)])
    return points


# ---------------------------------------------------------------- checks


def num(shape: dict[str, Any], key: str, index: int, default: float | None = None) -> float:
    value = shape.get(key, default)
    if not isinstance(value, (int, float)) or isinstance(value, bool):
        raise Fail(f"shapes[{index}] ({shape.get('type')}): '{key}' must be a number")
    return float(value)


def points_of(shape: dict[str, Any], index: int, minimum: int) -> list[tuple[float, float]]:
    points = shape.get("points")
    if points is None and shape.get("type") == "line" and all(k in shape for k in ("x1", "y1", "x2", "y2")):
        points = [[shape["x1"], shape["y1"]], [shape["x2"], shape["y2"]]]
    if not isinstance(points, list) or len(points) < minimum or not all(
            isinstance(p, (list, tuple)) and len(p) == 2 and all(isinstance(v, (int, float)) for v in p) for p in points):
        raise Fail(f"shapes[{index}] ({shape.get('type')}): 'points' must be at least {minimum} [x, y] pairs")
    return [(float(x), float(y)) for x, y in points]


def rgba(value: Any, index: int | None, key: str) -> tuple[int, int, int, int] | None:
    from PIL import ImageColor  # type: ignore

    if value in (None, "", "none", "transparent"):
        return None
    try:
        colour = ImageColor.getcolor(str(value), "RGBA")
    except ValueError:
        where = f"shapes[{index}]." if index is not None else ""
        raise Fail(f"{where}{key}: '{value}' is not a colour (use a name like 'green' or hex like '#1a7f37')") from None
    return colour  # type: ignore[return-value]


# Series colours in a fixed order (distinct for common colour-vision differences), then text and grid.
CHART_COLOURS = ["#2b6cb0", "#dd6b20", "#2f855a", "#805ad5", "#b7791f", "#c53030"]
CHART_INK, CHART_MUTED, CHART_GRID = "#1a202c", "#4a5568", "#e2e8f0"


def nice_step(top: float) -> float:
    """A round grid step that gives four or five lines up to `top`."""
    if top <= 0:
        return 1.0
    raw = top / 5
    power = 10 ** math.floor(math.log10(raw))
    for m in (1, 2, 2.5, 5, 10):
        if raw <= m * power:
            return m * power
    return 10 * power


def label_number(v: float) -> str:
    """Short axis and bar labels: 64318.95 -> 64.3k, 1250000 -> 1.25M, 1540 -> 1,540, 2.5 -> 2.5."""
    def trim(x: str) -> str:
        return x.rstrip("0").rstrip(".") if "." in x else x
    if abs(v) >= 1_000_000:
        return trim(f"{v / 1_000_000:.2f}") + "M"
    if abs(v) >= 10_000:
        return trim(f"{v / 1000:.1f}") + "k"
    if v == int(v):
        return f"{int(v):,}"
    return trim(f"{v:.2f}")


def chart_spec(chart: Any) -> dict[str, Any]:
    """A bar or line chart as a drawing spec (rects, lines and text), so every output format works."""
    if not isinstance(chart, dict):
        raise Fail("chart must be an object: {type, labels, series or values, title}")
    kind = chart.get("type", "bar")
    if kind not in ("bar", "line"):
        raise Fail("chart.type must be bar or line")
    labels = [str(x) for x in chart.get("labels") or []]
    series = chart.get("series")
    if series is None and "values" in chart:
        series = [{"name": chart.get("name") or "", "values": chart["values"]}]
    if not labels or not isinstance(series, list) or not series:
        raise Fail("chart needs labels and values (or series: [{name, values}])")
    if len(series) > len(CHART_COLOURS):
        raise Fail(f"a chart can show at most {len(CHART_COLOURS)} series")
    for i, s in enumerate(series):
        vals = s.get("values") if isinstance(s, dict) else None
        if not isinstance(vals, list) or len(vals) != len(labels) or not all(isinstance(v, (int, float)) for v in vals):
            raise Fail(f"series[{i}].values must be {len(labels)} numbers, one per label")
    width, height = int(chart.get("width", 960)), int(chart.get("height", 540))
    shapes: list[dict[str, Any]] = []
    title = str(chart.get("title") or "")
    top = 70 if title else 30
    left, right, bottom = 90, 30, 80 + (30 if len(series) > 1 else 0)
    plot_w, plot_h = width - left - right, height - top - bottom
    if plot_w < 100 or plot_h < 80:
        raise Fail("chart is too small; make width and height larger")
    if title:
        shapes.append({"type": "text", "x": width / 2, "y": 34, "text": title, "size": 26, "color": CHART_INK, "align": "center", "bold": True})
    peak = max(max(s["values"]) for s in series)
    step = nice_step(max(peak, 0))
    ymax = step * math.ceil(max(peak, step) / step)
    y = lambda v: top + plot_h - (v / ymax) * plot_h  # noqa: E731
    lines = int(round(ymax / step))
    for k in range(lines + 1):
        v = k * step
        shapes.append({"type": "line", "points": [[left, y(v)], [left + plot_w, y(v)]], "color": CHART_GRID if k else CHART_MUTED, "width": 1 if k else 2})
        shapes.append({"type": "text", "x": left - 10, "y": y(v), "text": label_number(v), "size": 15, "color": CHART_MUTED, "align": "end"})
    slot = plot_w / len(labels)
    for i, lab in enumerate(labels):
        shapes.append({"type": "text", "x": left + slot * (i + 0.5), "y": top + plot_h + 20, "text": lab, "size": 16, "color": CHART_INK, "align": "center"})
    if kind == "bar":
        group = slot * 0.7
        bar = group / len(series)
        for si, s in enumerate(series):
            for i, v in enumerate(s["values"]):
                x0 = left + slot * i + (slot - group) / 2 + si * bar
                shapes.append({"type": "rect", "x": x0 + 1, "y": y(max(v, 0)), "w": max(bar - 2, 1), "h": max(abs(y(0) - y(v)), 1),
                               "fill": CHART_COLOURS[si], "radius": 3})
                if len(series) == 1 and chart.get("value_labels", True):
                    shapes.append({"type": "text", "x": x0 + bar / 2, "y": y(max(v, 0)) - 14, "text": label_number(v), "size": 15, "color": CHART_INK, "align": "center"})
    else:
        for si, s in enumerate(series):
            pts = [[left + slot * (i + 0.5), y(v)] for i, v in enumerate(s["values"])]
            if len(pts) > 1:
                shapes.append({"type": "line", "points": pts, "color": CHART_COLOURS[si], "width": 3})
            for px, py in pts:
                shapes.append({"type": "circle", "x": px, "y": py, "r": 5, "fill": CHART_COLOURS[si]})
    if len(series) > 1:
        x = left
        for si, s in enumerate(series):
            name = str(s.get("name") or f"Series {si + 1}")
            shapes.append({"type": "rect", "x": x, "y": height - 32, "w": 16, "h": 16, "fill": CHART_COLOURS[si], "radius": 3})
            shapes.append({"type": "text", "x": x + 24, "y": height - 24, "text": name, "size": 16, "color": CHART_INK, "align": "start"})
            x += 40 + 10 * len(name)
    for key in ("x_label", "y_label"):
        if chart.get(key) and key == "x_label":
            shapes.append({"type": "text", "x": left + plot_w / 2, "y": top + plot_h + 50, "text": str(chart[key]), "size": 15, "color": CHART_MUTED, "align": "center"})
    return {"width": width, "height": height, "background": chart.get("background", "white"), "shapes": shapes}


def check_spec(spec: Any) -> tuple[int, int]:
    if not isinstance(spec, dict):
        raise Fail("spec must be an object: {width, height, background, shapes}")
    width, height = spec.get("width", 512), spec.get("height", 512)
    if not all(isinstance(v, int) and 1 <= v <= MAX_SIDE for v in (width, height)):
        raise Fail(f"spec.width and spec.height must be whole numbers from 1 to {MAX_SIDE}")
    shapes = spec.get("shapes", [])
    if not isinstance(shapes, list):
        raise Fail("spec.shapes must be a list")
    for index, shape in enumerate(shapes):
        if not isinstance(shape, dict) or shape.get("type") not in ("circle", "ellipse", "rect", "line", "polygon", "text"):
            raise Fail(f"shapes[{index}]: type must be circle, ellipse, rect, line, polygon or text")
    return width, height


# ---------------------------------------------------------------- Pillow


def load_font(size: float, bold: bool):
    from PIL import ImageFont  # type: ignore

    for name in (BOLD_FONT_FILES if bold else []) + FONT_FILES:
        try:
            return ImageFont.truetype(name, max(1, int(size)))
        except OSError:
            continue
    try:
        return ImageFont.load_default(size=max(1, int(size)))
    except TypeError:  # Pillow older than 10.1
        return ImageFont.load_default()


def shape_rtl(text: str, warnings: list[str]) -> str:
    """Arabic needs libraqm in Pillow; without it, try arabic-reshaper + python-bidi."""
    from PIL import features  # type: ignore

    if not re.search(r"[\u0590-\u08ff\ufb1d-\ufefc]", text) or features.check("raqm"):
        return text
    try:
        import arabic_reshaper  # type: ignore
        from bidi.algorithm import get_display  # type: ignore

        return get_display(arabic_reshaper.reshape(text))
    except ImportError:
        warnings.append("Arabic text may look disconnected: Pillow has no libraqm here and arabic-reshaper/python-bidi aren't installed")
        return text


def draw_raster(spec: dict[str, Any], fmt: str) -> tuple[Any, list[str]]:
    from PIL import Image, ImageDraw  # type: ignore

    width, height = check_spec(spec)
    scale = 4 if max(width, height) <= SUPERSAMPLE_LIMIT else 1
    background = rgba(spec.get("background", "white"), None, "background") or (0, 0, 0, 0)
    canvas = Image.new("RGBA", (width * scale, height * scale), background)
    draw = ImageDraw.Draw(canvas)
    warnings: list[str] = []

    def s(v: float) -> float:
        return v * scale

    for i, shape in enumerate(spec.get("shapes", [])):
        kind = shape["type"]
        fill = rgba(shape.get("fill"), i, "fill")
        outline = rgba(shape.get("outline") or shape.get("stroke"), i, "outline")
        stroke = max(0, int(round(s(num(shape, "stroke_width", i, 2 if outline else 0)))))
        if kind in ("circle", "ellipse"):
            x, y = num(shape, "x", i), num(shape, "y", i)
            rx = num(shape, "r", i) if kind == "circle" else num(shape, "rx", i)
            ry = num(shape, "r", i) if kind == "circle" else num(shape, "ry", i)
            draw.ellipse([s(x - rx), s(y - ry), s(x + rx), s(y + ry)], fill=fill, outline=outline, width=stroke)
        elif kind == "rect":
            box = [s(num(shape, "x", i)), s(num(shape, "y", i))]
            box += [box[0] + s(num(shape, "w", i)), box[1] + s(num(shape, "h", i))]
            radius = s(num(shape, "radius", i, 0))
            if radius > 0:
                draw.rounded_rectangle(box, radius=radius, fill=fill, outline=outline, width=stroke)
            else:
                draw.rectangle(box, fill=fill, outline=outline, width=stroke)
        elif kind == "line":
            colour = rgba(shape.get("color") or shape.get("colour") or "black", i, "color")
            pts = [(s(x), s(y)) for x, y in points_of(shape, i, 2)]
            draw.line(pts, fill=colour, width=max(1, int(round(s(num(shape, "width", i, 2))))), joint="curve")
        elif kind == "polygon":
            pts = [(s(x), s(y)) for x, y in points_of(shape, i, 3)]
            draw.polygon(pts, fill=fill, outline=outline, width=stroke)
        elif kind == "text":
            text = str(shape.get("text", ""))
            colour = rgba(shape.get("color") or shape.get("colour") or "black", i, "color")
            font = load_font(s(num(shape, "size", i, 32)), bool(shape.get("bold")))
            anchor = {"start": "lm", "center": "mm", "end": "rm"}.get(shape.get("align", "center"), "mm")
            draw.text((s(num(shape, "x", i)), s(num(shape, "y", i))), shape_rtl(text, warnings), fill=colour,
                      font=font, anchor=anchor)
    if scale > 1:
        canvas = canvas.resize((width, height), Image.Resampling.LANCZOS)
    if fmt in ("JPEG", "BMP"):
        flat = Image.new("RGB", canvas.size, background[:3] if background[3] else (255, 255, 255))
        flat.paste(canvas, mask=canvas.split()[3])
        canvas = flat
    return canvas, warnings


# ---------------------------------------------------------------- SVG


def svg_paint(attr: str, value: Any, index: int | None) -> str:
    """`fill="#rrggbb"` (plus `fill-opacity` for see-through colours), or `fill="none"`."""
    colour = rgba(value, index, attr)
    if colour is None:
        return f'{attr}="none"'
    r, g, b, a = colour
    opacity = f' {attr}-opacity="{a / 255:.3f}"' if a < 255 else ""
    return f'{attr}="#{r:02x}{g:02x}{b:02x}"{opacity}'


def spec_to_svg(spec: dict[str, Any]) -> str:
    width, height = check_spec(spec)
    out = [f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}">']
    if rgba(spec.get("background", "white"), None, "background"):
        out.append(f'<rect width="100%" height="100%" {svg_paint("fill", spec.get("background", "white"), None)}/>')
    for i, shape in enumerate(spec.get("shapes", [])):
        kind = shape["type"]
        stroke_value = shape.get("outline") or shape.get("stroke")
        paint = svg_paint("fill", shape.get("fill"), i)
        if stroke_value:
            paint += f' {svg_paint("stroke", stroke_value, i)} stroke-width="{num(shape, "stroke_width", i, 2):g}"'
        if kind == "circle":
            out.append(f'<circle cx="{num(shape, "x", i):g}" cy="{num(shape, "y", i):g}" r="{num(shape, "r", i):g}" {paint}/>')
        elif kind == "ellipse":
            out.append(f'<ellipse cx="{num(shape, "x", i):g}" cy="{num(shape, "y", i):g}" rx="{num(shape, "rx", i):g}" ry="{num(shape, "ry", i):g}" {paint}/>')
        elif kind == "rect":
            radius = num(shape, "radius", i, 0)
            out.append(f'<rect x="{num(shape, "x", i):g}" y="{num(shape, "y", i):g}" width="{num(shape, "w", i):g}" height="{num(shape, "h", i):g}"'
                       + (f' rx="{radius:g}"' if radius else "") + f" {paint}/>")
        elif kind == "line":
            pts = " ".join(f"{x:g},{y:g}" for x, y in points_of(shape, i, 2))
            colour = svg_paint("stroke", shape.get("color") or shape.get("colour") or "black", i)
            out.append(f'<polyline points="{pts}" fill="none" {colour} stroke-width="{num(shape, "width", i, 2):g}" stroke-linecap="round" stroke-linejoin="round"/>')
        elif kind == "polygon":
            pts = " ".join(f"{x:g},{y:g}" for x, y in points_of(shape, i, 3))
            out.append(f'<polygon points="{pts}" {paint}/>')
        elif kind == "text":
            anchor = {"start": "start", "center": "middle", "end": "end"}.get(shape.get("align", "center"), "middle")
            colour = svg_paint("fill", shape.get("color") or shape.get("colour") or "black", i)
            weight = ' font-weight="bold"' if shape.get("bold") else ""
            out.append(f'<text x="{num(shape, "x", i):g}" y="{num(shape, "y", i):g}" font-size="{num(shape, "size", i, 32):g}"'
                       f' font-family="IBM Plex Sans Arabic, Segoe UI, DejaVu Sans, Arial, sans-serif" text-anchor="{anchor}"'
                       f' dominant-baseline="central" {colour}{weight}>{html.escape(str(shape.get("text", "")))}</text>')
    out.append("</svg>")
    return "\n".join(out) + "\n"


def check_svg_text(svg: str) -> str:
    stripped = svg.lstrip("\ufeff \t\r\n")
    if not re.match(r"(<\?xml[^>]*>\s*)?(<!--.*?-->\s*)*<svg\b", stripped, re.DOTALL | re.IGNORECASE):
        raise Fail("svg must be SVG markup starting with <svg")
    if re.search(r"<script\b|\son[a-z]+\s*=|javascript:", stripped, re.IGNORECASE):
        raise Fail("svg must not contain scripts or event handlers")
    return stripped if stripped.endswith("\n") else stripped + "\n"


# ---------------------------------------------------------------- main


def handle(ctx: hirfa_io.Context) -> dict[str, Any]:
    spec, svg, prompt = ctx.input.get("spec"), ctx.input.get("svg"), ctx.input.get("prompt")
    chart = ctx.input.get("chart")
    if chart is not None:
        if spec is not None or svg:
            raise Fail("give chart, spec or svg, not more than one")
        spec = chart_spec(chart)
    if spec is not None and svg:
        raise Fail("give spec or svg, not both")
    from_prompt = False
    if spec is None and not svg:
        if not prompt:
            raise Fail("give spec (shapes to draw), svg, or prompt")
        spec = spec_from_prompt(str(prompt))
        if spec is None:
            raise Fail("draw needs `spec` (canvas and shapes) for this prompt; it only reads prompts like "
                       "'a white circle on a green background'", "next")
        from_prompt = True
    path = ctx.input.get("path")
    ext = os.path.splitext(path)[1].lower() if path else (".svg" if svg else ".png")
    if ext not in RASTER and ext != ".svg":
        raise Fail(f"path must end in {', '.join(sorted(RASTER))} or .svg")
    target = ctx.output(path, "image" + ext, tuple(RASTER) + (".svg",))
    warnings: list[str] = []
    if ext == ".svg":
        hirfa_io.write_atomic(target, check_svg_text(svg) if svg else spec_to_svg(spec))
        how = "SVG"
    elif svg:
        try:
            import cairosvg  # type: ignore
        except ImportError:
            raise Fail("turning SVG into a bitmap needs cairosvg; save it as .svg, or give `spec` instead", "next") from None
        with hirfa_io.atomic_path(target) as tmp:
            cairosvg.svg2png(bytestring=check_svg_text(svg).encode("utf-8"), write_to=tmp)
        how = "cairosvg"
    else:
        image, warnings = draw_raster(spec, RASTER[ext])
        fmt = RASTER[ext]
        with hirfa_io.atomic_path(target) as tmp:
            image.save(tmp, format=fmt, **({"quality": 92} if fmt in ("JPEG", "WEBP") else {}))
        how = "Pillow"
    rel = ctx.rel(target)
    text = f"Drew {rel} with {how}"
    if spec is not None:
        text += f" ({spec.get('width', 512)}x{spec.get('height', 512)}, {len(spec.get('shapes', []))} shapes)"
    text += "."
    if from_prompt:
        text += " The prompt was read as a simple shape; give `spec` for anything more."
    if warnings:
        text += " Warning: " + "; ".join(sorted(set(warnings))) + "."
    data: dict[str, Any] = {"path": rel, "method": how}
    if from_prompt:
        data["spec"] = spec
    return ctx.success(text, files=[target], images=[target] if ext != ".svg" else [], data=data, done=True)


if __name__ == "__main__":
    hirfa_io.main(handle)
