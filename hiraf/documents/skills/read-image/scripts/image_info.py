#!/usr/bin/env python3
"""Describe an image locally and prepare it for a vision model.

Local only: no network access. Needs Pillow; OCR also needs pytesseract and
the tesseract program.

Examples:
  python image_info.py photo.jpg
  python image_info.py photo.jpg --json
  python image_info.py screenshot.png --resize-max 1568 --out .nasaq/local/renders/screenshot.png
  python image_info.py scan.png --ocr --ocr-lang eng+ara
  python image_info.py logo.svg
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import sys
from typing import Any

# NASAQ's image_view refuses files larger than this.
IMAGE_VIEW_MAX_BYTES = int(3.5 * 1024 * 1024)
IMAGE_VIEW_FORMATS = {"PNG", "JPEG", "GIF", "WEBP"}
SAVE_FORMATS = {".png": "PNG", ".jpg": "JPEG", ".jpeg": "JPEG", ".webp": "WEBP", ".gif": "GIF"}


def svg_info(path: str) -> dict[str, Any]:
    """Read an SVG as text and pull out its declared size; SVG is never rasterised here."""
    with open(path, "r", encoding="utf-8", errors="replace") as handle:
        text = handle.read()
    root = re.search(r"<svg\b[^>]*>", text, re.IGNORECASE | re.DOTALL)
    attrs: dict[str, str] = {}
    if root:
        for name in ("width", "height", "viewBox"):
            match = re.search(rf'\b{name}\s*=\s*["\']([^"\']*)["\']', root.group(0))
            if match:
                attrs[name] = match.group(1)
    titles = re.findall(r"<title[^>]*>(.*?)</title>", text, re.IGNORECASE | re.DOTALL)
    texts = [t.strip() for t in re.findall(r"<text[^>]*>(.*?)</text>", text, re.IGNORECASE | re.DOTALL) if t.strip()]
    return {
        "file": os.path.abspath(path),
        "format": "SVG",
        "bytes": os.path.getsize(path),
        "svg": attrs,
        "titles": [t.strip() for t in titles],
        "text_elements": [re.sub(r"<[^>]+>", "", t) for t in texts][:50],
        "has_script": bool(re.search(r"<script\b", text, re.IGNORECASE)),
        "note": "SVG is text: read the file itself for full detail. Do not run its scripts.",
    }


def exif_dict(image, include_gps: bool) -> tuple[dict[str, str], bool]:
    """Return readable EXIF tags and whether GPS data was present (and removed unless asked)."""
    from PIL import ExifTags  # type: ignore

    exif = image.getexif()
    out: dict[str, str] = {}
    has_gps = False
    for tag_id, value in exif.items():
        name = ExifTags.TAGS.get(tag_id, f"tag_{tag_id}")
        if name == "GPSInfo":
            has_gps = True
            continue
        if name in ("MakerNote", "UserComment", "PrintImageMatching") or isinstance(value, bytes):
            continue
        out[name] = str(value)[:200]
    try:
        sub = exif.get_ifd(ExifTags.IFD.Exif)
        for tag_id, value in sub.items():
            name = ExifTags.TAGS.get(tag_id, f"tag_{tag_id}")
            if name in ("MakerNote", "UserComment") or isinstance(value, bytes):
                continue
            out[name] = str(value)[:200]
    except (AttributeError, KeyError):
        pass
    if has_gps and include_gps:
        try:
            gps = exif.get_ifd(ExifTags.IFD.GPSInfo)
            for tag_id, value in gps.items():
                out[ExifTags.GPSTAGS.get(tag_id, f"GPS_{tag_id}")] = str(value)[:200]
        except (AttributeError, KeyError):
            pass
    return out, has_gps


def resize_for_model(image, max_side: int, out: str, force: bool) -> dict[str, Any]:
    """Save a copy whose longest side is at most max_side, without metadata, small enough for image_view."""
    from PIL import Image, ImageOps  # type: ignore

    ext = os.path.splitext(out)[1].lower()
    fmt = SAVE_FORMATS.get(ext)
    if not fmt:
        raise ValueError(f"--out must end in one of {', '.join(sorted(SAVE_FORMATS))}")
    if os.path.exists(out) and not force:
        raise ValueError(f"{out} already exists; pass --force to replace it")
    img = ImageOps.exif_transpose(image)  # apply camera rotation before EXIF is dropped
    if getattr(img, "n_frames", 1) > 1:
        img.seek(0)
    img.thumbnail((max_side, max_side), Image.Resampling.LANCZOS)
    if fmt == "JPEG" and img.mode not in ("RGB", "L"):
        img = img.convert("RGB")
    elif img.mode not in ("RGB", "RGBA", "L", "LA", "P"):
        img = img.convert("RGBA")
    os.makedirs(os.path.dirname(os.path.abspath(out)), exist_ok=True)
    tmp = out + ".tmp"
    quality = 90
    while True:
        params: dict[str, Any] = {"optimize": True} if fmt in ("PNG", "JPEG") else {}
        if fmt in ("JPEG", "WEBP"):
            params["quality"] = quality
        img.save(tmp, format=fmt, **params)
        size = os.path.getsize(tmp)
        if size <= IMAGE_VIEW_MAX_BYTES or fmt not in ("JPEG", "WEBP") or quality <= 40:
            break
        quality -= 15
    os.replace(tmp, out)
    result = {"out": os.path.abspath(out), "width": img.width, "height": img.height, "bytes": size, "format": fmt}
    if size > IMAGE_VIEW_MAX_BYTES:
        result["warning"] = "still over 3.5 MB: use a smaller --resize-max or a .jpg/.webp --out"
    return result


def ocr(image, lang: str) -> str:
    if shutil.which("tesseract") is None:
        raise RuntimeError("tesseract is not on PATH; use image_view on the image instead")
    try:
        import pytesseract  # type: ignore
    except ImportError as exc:
        raise RuntimeError("OCR needs pytesseract: python -m pip install pytesseract") from exc
    from PIL import ImageOps  # type: ignore

    return pytesseract.image_to_string(ImageOps.exif_transpose(image).convert("RGB"), lang=lang)


def main() -> int:
    sys.stdout.reconfigure(encoding="utf-8")
    sys.stderr.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser(description="Describe an image locally; resize it for a vision model; OCR.")
    parser.add_argument("image", help="path to the image (PNG, JPEG, WebP, GIF, BMP, TIFF, AVIF, SVG ...)")
    parser.add_argument("--json", action="store_true", help="print one JSON object")
    parser.add_argument("--include-gps", action="store_true", help="include GPS location tags (left out by default)")
    parser.add_argument("--resize-max", type=int, metavar="PX", help="longest side for the copy, e.g. 1568")
    parser.add_argument("--out", help="where to save the copy (use .nasaq/local/renders/<name>.png)")
    parser.add_argument("--force", action="store_true", help="replace --out if it exists")
    parser.add_argument("--ocr", action="store_true", help="extract text with tesseract, if installed")
    parser.add_argument("--ocr-lang", default="eng", help="Tesseract language(s), e.g. 'eng+ara' (default eng)")
    args = parser.parse_args()

    if not os.path.isfile(args.image):
        print(f"error: file not found: {args.image}", file=sys.stderr)
        return 2
    if bool(args.resize_max) != bool(args.out):
        print("error: --resize-max and --out go together", file=sys.stderr)
        return 2
    if args.resize_max is not None and not 64 <= args.resize_max <= 8000:
        print("error: --resize-max must be between 64 and 8000", file=sys.stderr)
        return 2

    with open(args.image, "rb") as handle:
        head = handle.read(512)
    if args.image.lower().endswith((".svg", ".svgz")) or b"<svg" in head.lower():
        try:
            result = svg_info(args.image)
        except OSError as exc:
            print(f"error: could not read {args.image}: {exc}", file=sys.stderr)
            return 1
        print(json.dumps(result, ensure_ascii=False, indent=2) if args.json else "\n".join(f"{k}: {v}" for k, v in result.items()))
        return 0

    try:
        from PIL import Image, UnidentifiedImageError  # type: ignore
    except ImportError:
        print("error: Pillow is not installed: python -m pip install pillow", file=sys.stderr)
        return 1

    try:
        with Image.open(args.image) as image:
            image.load()
            exif, has_gps = exif_dict(image, args.include_gps)
            size = os.path.getsize(args.image)
            result: dict[str, Any] = {
                "file": os.path.abspath(args.image),
                "format": image.format,
                "mode": image.mode,
                "width": image.width,
                "height": image.height,
                "frames": getattr(image, "n_frames", 1),
                "bytes": size,
                "exif": exif,
                "image_view_ready": image.format in IMAGE_VIEW_FORMATS
                and size <= IMAGE_VIEW_MAX_BYTES
                and max(image.size) <= 1568,
            }
            if has_gps and not args.include_gps:
                result["gps"] = "present, not shown (pass --include-gps if the user asks for the location)"
            if args.resize_max:
                result["resized"] = resize_for_model(image, args.resize_max, args.out, args.force)
            if args.ocr:
                result["ocr_text"] = ocr(image, args.ocr_lang)
                result["ocr_method"] = "ocr:tesseract"
    except UnidentifiedImageError:
        print(f"error: {args.image} is not an image Pillow can read", file=sys.stderr)
        return 1
    except (RuntimeError, ValueError, OSError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1

    if args.json:
        print(json.dumps(result, ensure_ascii=False, indent=2))
        return 0
    for key in ("file", "format", "mode", "width", "height", "frames", "bytes", "image_view_ready", "gps"):
        if key in result:
            print(f"{key}: {result[key]}")
    for key, value in result["exif"].items():
        print(f"exif.{key}: {value}")
    if "resized" in result:
        r = result["resized"]
        print(f"resized: {r['out']} ({r['width']}x{r['height']}, {r['bytes'] // 1024} KB, {r['format']})")
        if "warning" in r:
            print(f"warning: {r['warning']}")
    if "ocr_text" in result:
        print("\n===== OCR text (ocr:tesseract) =====")
        print(result["ocr_text"].rstrip())
    return 0


if __name__ == "__main__":
    sys.exit(main())
