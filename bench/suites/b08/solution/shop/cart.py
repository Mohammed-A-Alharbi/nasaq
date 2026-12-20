"""A shopping cart: lines of (sku, unit price, quantity)."""

from shop import pricing


class Cart:
    """Lines by sku, in the order they were first added."""

    def __init__(self):
        self._lines = {}

    def add(self, sku, unit_cents, quantity=1):
        if quantity < 1:
            raise ValueError("quantity must be at least 1")
        if sku in self._lines:
            self._lines[sku][1] += quantity
        else:
            self._lines[sku] = [unit_cents, quantity]

    def remove(self, sku, quantity=1):
        """Take units out; a line with none left is gone. More than the line holds: ValueError."""
        if sku not in self._lines:
            raise KeyError(sku)
        line = self._lines[sku]
        if quantity > line[1]:
            raise ValueError(f"only {line[1]} of {sku} in the cart")
        line[1] -= quantity
        if line[1] <= 0:
            del self._lines[sku]

    def quantity(self, sku):
        return self._lines[sku][1] if sku in self._lines else 0

    def skus(self):
        return list(self._lines)

    def __len__(self):
        return len(self._lines)

    def total(self):
        """The cart's total in cents, each line with its bulk discount."""
        return sum(pricing.line_total(unit, qty) for unit, qty in self._lines.values())
