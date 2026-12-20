import unittest

from shop import pricing


class PricingTest(unittest.TestCase):
    def test_format_cents(self):
        self.assertEqual(pricing.format_cents(123456), "$1,234.56")
        self.assertEqual(pricing.format_cents(-5), "-$0.05")

    def test_discount_rounds_half_up(self):
        self.assertEqual(pricing.apply_discount(999, 50), 500)
        self.assertEqual(pricing.apply_discount(1999, 15), 1699)

    def test_parse_thousands(self):
        self.assertEqual(pricing.parse_price("1,234.50"), 123450)


if __name__ == "__main__":
    unittest.main()
