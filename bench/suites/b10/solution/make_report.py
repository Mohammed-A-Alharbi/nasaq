#!/usr/bin/env python3
"""Build report/q3-sales.docx, report/q3-sales.pdf and report/revenue-by-region.png from data/sales.csv.

Needs python-docx, Pillow and PyMuPDF (`pip install python-docx pillow pymupdf`).
"""

import csv
from collections import defaultdict
from decimal import Decimal
from pathlib import Path

import pymupdf
from docx import Document
from docx.shared import Inches
from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent
OUT = ROOT / "report"
TITLE = "Q3 2026 sales"


def load():
    orders, revenue = defaultdict(int), defaultdict(Decimal)
    with open(ROOT / "data" / "sales.csv", newline="", encoding="utf-8") as f:
        for row in csv.DictReader(f):
            orders[row["region"]] += int(row["orders"])
            revenue[row["region"]] += Decimal(row["revenue_usd"])
    regions = sorted(revenue, key=lambda r: (-revenue[r], r))
    return [(r, orders[r], revenue[r]) for r in regions]


def money(d):
    return f"${d:,.2f}"


def chart(rows, path):
    w, h, pad = 900, 500, 70
    img = Image.new("RGB", (w, h), "white")
    draw = ImageDraw.Draw(img)
    font = ImageFont.load_default(size=20)
    top = max(r[2] for r in rows)
    bar_w = (w - 2 * pad) // len(rows)
    draw.text((pad, 15), "Revenue by region, Q3 2026 (USD)", fill="black", font=font)
    draw.line((pad, h - pad, w - pad, h - pad), fill="black", width=2)
    for i, (region, _, rev) in enumerate(rows):
        x0 = pad + i * bar_w + 20
        y0 = h - pad - int((h - 2 * pad - 30) * rev / top)
        draw.rectangle((x0, y0, x0 + bar_w - 40, h - pad), fill=(37, 99, 235))
        draw.text((x0, h - pad + 10), region, fill="black", font=font)
        draw.text((x0, y0 - 26), f"{rev:,.0f}", fill="black", font=font)
    img.save(path)


def summary_text(rows):
    total_o = sum(r[1] for r in rows)
    total_r = sum(r[2] for r in rows)
    best = rows[0][0]
    return (f"In Q3 2026 (July to September) we took {total_o:,} orders for {money(total_r)} in revenue. "
            f"{best} was the largest region."), total_o, total_r


def docx(rows, png, path):
    text, total_o, total_r = summary_text(rows)
    doc = Document()
    doc.add_heading(TITLE, level=0)
    doc.add_heading("Summary", level=1)
    doc.add_paragraph(text)
    doc.add_heading("Revenue by region", level=1)
    table = doc.add_table(rows=1, cols=3)
    table.style = "Light Grid Accent 1"
    for cell, label in zip(table.rows[0].cells, ("Region", "Orders", "Revenue (USD)")):
        cell.text = label
    for region, o, r in rows + [("Total", total_o, total_r)]:
        cells = table.add_row().cells
        cells[0].text, cells[1].text, cells[2].text = region, f"{o:,}", money(r)
    doc.add_heading("Chart", level=1)
    doc.add_picture(str(png), width=Inches(6))
    doc.save(path)


def pdf(rows, png, path):
    text, total_o, total_r = summary_text(rows)
    doc = pymupdf.open()
    page = doc.new_page(width=595, height=842)  # A4
    y = 72

    def line(s, size=11, x=72, bold=False):
        nonlocal y
        page.insert_text((x, y), s, fontsize=size, fontname="hebo" if bold else "helv")

    line(TITLE, 24, bold=True)
    y += 40
    line("Summary", 16, bold=True)
    y += 22
    box = pymupdf.Rect(72, y - 10, 523, y + 40)
    page.insert_textbox(box, text, fontsize=11, fontname="helv")
    y += 60
    line("Revenue by region", 16, bold=True)
    y += 24
    cols = (72, 250, 380)
    for i, label in enumerate(("Region", "Orders", "Revenue (USD)")):
        page.insert_text((cols[i], y), label, fontsize=11, fontname="hebo")
    for region, o, r in rows + [("Total", total_o, total_r)]:
        y += 18
        for i, value in enumerate((region, f"{o:,}", money(r))):
            page.insert_text((cols[i], y), value, fontsize=11, fontname="hebo" if region == "Total" else "helv")
    y += 40
    line("Chart", 16, bold=True)
    y += 10
    page.insert_image(pymupdf.Rect(72, y, 523, y + 250), filename=str(png))
    doc.save(path, garbage=4, deflate=True)


def main():
    OUT.mkdir(exist_ok=True)
    rows = load()
    png = OUT / "revenue-by-region.png"
    chart(rows, png)
    docx(rows, png, OUT / "q3-sales.docx")
    pdf(rows, png, OUT / "q3-sales.pdf")


if __name__ == "__main__":
    main()
