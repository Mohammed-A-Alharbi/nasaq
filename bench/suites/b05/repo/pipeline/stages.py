"""The pipeline's stages. Each takes and returns plain data; tools/step.py does the file I/O."""

REGIONS = ["north", "south", "east", "west"]


def extract():
    """The day's raw orders (a fixed sample standing in for the upstream export)."""
    rows = []
    for i in range(1, 31):
        region = REGIONS[i % 4] if i % 11 else ""
        amount = (i * 1373) % 9000 + 500 if i % 7 else -100
        rows.append({"id": i, "region": region, "amount_cents": amount})
    return rows


def clean(rows):
    """Drop rows without a region or with a non-positive amount."""
    return [r for r in rows if r["region"] and r["amount_cents"] > 0]


def summarize(rows):
    """Orders and revenue per region: {"regions": {name: {"orders": n, "revenue_cents": n}}}."""
    regions = {}
    for r in rows:
        entry = regions.setdefault(r["region"], {"orders": 0, "revenue_cents": 0})
        entry["orders"] += 1
        entry["revenue_cents"] += r["amount_cents"]
    return {"regions": dict(sorted(regions.items()))}
