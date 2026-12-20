"""Prices in integer cents: discounts, bulk tiers, tax, formatting and parsing.

Money is never a float on the way out: every result is an int number of cents, and halves round
up (away from zero for positive amounts), so 0.5 cent becomes 1 cent.
"""

import re
from decimal import ROUND_HALF_UP, Decimal

# (minimum quantity, percent off), largest first.
BULK_TIERS = ((100, 15), (50, 10), (10, 5))


def _round_half_up(value):
    """A Decimal number of cents rounded to a whole cent, halves up."""
    return int(value.quantize(Decimal("1"), rounding=ROUND_HALF_UP))


def apply_discount(price_cents, percent):
    """The price after `percent` off (0 to 100), rounded to a whole cent, halves up."""
    if not 0 <= percent <= 100:
        raise ValueError("percent must be between 0 and 100")
    return _round_half_up(Decimal(price_cents) * (100 - Decimal(str(percent))) / 100)


def bulk_percent(quantity):
    """The bulk discount for a quantity: 5% from 10, 10% from 50, 15% from 100."""
    if quantity < 1:
        raise ValueError("quantity must be at least 1")
    for minimum, percent in BULK_TIERS:
        if quantity >= minimum:
            return percent
    return 0


def line_total(unit_cents, quantity):
    """The price of `quantity` units with the bulk discount applied."""
    return apply_discount(unit_cents * quantity, bulk_percent(quantity))


def tax(cents, rate_percent):
    """The tax on an amount at `rate_percent` (may have decimals, like 7.25), halves up."""
    if rate_percent < 0:
        raise ValueError("the tax rate can't be negative")
    return _round_half_up(Decimal(cents) * Decimal(str(rate_percent)) / 100)


def with_tax(cents, rate_percent):
    """The amount plus its tax."""
    return cents + tax(cents, rate_percent)


def format_cents(cents):
    """Cents as dollars for people: 123456 -> "$1,234.56", -5 -> "-$0.05"."""
    sign = "-" if cents < 0 else ""
    cents = abs(cents)
    return f"{sign}${cents // 100:,}.{cents % 100:02d}"


def parse_price(text):
    """A price a person typed, in cents: "12", "$12.5", "1,234.50", "-$3.07".

    Spaces around it are ignored; a leading minus and a dollar sign are optional; commas are
    allowed as thousands separators (groups of three); at most two decimals. Anything else
    raises ValueError.
    """
    s = text.strip()
    negative = s.startswith("-")
    if negative:
        s = s[1:]
    if s.startswith("$"):
        s = s[1:]
    if not re.fullmatch(r"(\d{1,3}(,\d{3})+|\d+)(\.\d{1,2})?", s):
        raise ValueError(f"not a price: {text!r}")
    whole, _, frac = s.replace(",", "").partition(".")
    cents = int(whole) * 100 + int(frac.ljust(2, "0"))
    return -cents if negative else cents


def split_evenly(cents, parts):
    """Split an amount into `parts` shares that differ by at most a cent, larger shares first."""
    if parts < 1:
        raise ValueError("parts must be at least 1")
    base, extra = divmod(cents, parts)
    return [base + 1 if i < extra else base for i in range(parts)]


def unit_price_label(cents, quantity, unit):
    """A shelf label like "$2.50 / kg" for a pack of `quantity` units."""
    if quantity <= 0:
        raise ValueError("quantity must be positive")
    per_unit = _round_half_up(Decimal(cents) / Decimal(str(quantity)))
    return f"{format_cents(per_unit)} / {unit}"


def savings_label(was_cents, now_cents):
    """What a reduced price saves, for the price tag: "Save $5.00 (20%)", or "" if nothing."""
    if now_cents >= was_cents or was_cents <= 0:
        return ""
    saved = was_cents - now_cents
    percent = _round_half_up(Decimal(saved) * 100 / Decimal(was_cents))
    if percent == 0:
        return f"Save {format_cents(saved)}"
    return f"Save {format_cents(saved)} ({percent}%)"
