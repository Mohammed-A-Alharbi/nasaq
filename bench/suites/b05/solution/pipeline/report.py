"""The daily report, built from state/summary.json."""


def _line(name, orders, cents):
    unit = "order" if orders == 1 else "orders"
    return f"{name}: {orders} {unit}, ${cents // 100:,}.{cents % 100:02d}"


def format_report(summary):
    """One line per region, highest revenue first, then the total."""
    regions = summary.get("regions", {})
    ranked = sorted(regions.items(), key=lambda kv: (-kv[1]["revenue_cents"], kv[0]))
    lines = [_line(name, r["orders"], r["revenue_cents"]) for name, r in ranked]
    lines.append(_line("total", sum(r["orders"] for r in regions.values()),
                       sum(r["revenue_cents"] for r in regions.values())))
    return "\n".join(lines)
