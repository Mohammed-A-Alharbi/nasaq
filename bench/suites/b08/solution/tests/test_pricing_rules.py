import unittest

from shop import pricing


class DiscountTest(unittest.TestCase):
    def test_discount_bounds(self):
        self.assertEqual(pricing.apply_discount(1000, 0), 1000)
        self.assertEqual(pricing.apply_discount(1000, 100), 0)
        for bad in (-1, 101):
            with self.assertRaises(ValueError):
                pricing.apply_discount(1000, bad)

    def test_bulk_tiers(self):
        self.assertEqual([pricing.bulk_percent(q) for q in (1, 9, 10, 49, 50, 99, 100)], [0, 0, 5, 5, 10, 10, 15])
        with self.assertRaises(ValueError):
            pricing.bulk_percent(0)
        self.assertEqual(pricing.line_total(199, 100), 16915)


class TaxTest(unittest.TestCase):
    def test_tax_rounds_half_up(self):
        self.assertEqual(pricing.tax(1000, 7.25), 73)
        self.assertEqual(pricing.tax(200, 0.25), 1)
        self.assertEqual(pricing.with_tax(1000, 10), 1100)
        with self.assertRaises(ValueError):
            pricing.tax(100, -1)


class ParseTest(unittest.TestCase):
    def test_accepted(self):
        cases = {"12": 1200, " $12.5 ": 1250, "1,234.50": 123450, "-$3.07": -307, "1,000,000": 100000000, "0.05": 5}
        for text, cents in cases.items():
            self.assertEqual(pricing.parse_price(text), cents, text)

    def test_rejected(self):
        for bad in ("", "abc", "1,23.00", "12,34", "1.234", "$", "--1", "1,2345"):
            with self.assertRaises(ValueError, msg=bad):
                pricing.parse_price(bad)


class LabelTest(unittest.TestCase):
    def test_split_evenly(self):
        self.assertEqual(pricing.split_evenly(1000, 3), [334, 333, 333])
        self.assertEqual(pricing.split_evenly(5, 1), [5])
        with self.assertRaises(ValueError):
            pricing.split_evenly(5, 0)

    def test_unit_price_label(self):
        self.assertEqual(pricing.unit_price_label(500, 2, "kg"), "$2.50 / kg")
        self.assertEqual(pricing.unit_price_label(100, 3, "item"), "$0.33 / item")
        with self.assertRaises(ValueError):
            pricing.unit_price_label(100, 0, "kg")

    def test_savings_label(self):
        self.assertEqual(pricing.savings_label(2500, 2000), "Save $5.00 (20%)")
        self.assertEqual(pricing.savings_label(100000, 99999), "Save $0.01")
        self.assertEqual(pricing.savings_label(2000, 2000), "")
        self.assertEqual(pricing.savings_label(0, -5), "")


if __name__ == "__main__":
    unittest.main()
