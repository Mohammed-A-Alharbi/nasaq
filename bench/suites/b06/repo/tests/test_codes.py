import unittest

from idkit import codes


class OrderCodeInputTest(unittest.TestCase):
    def test_order_ids_start_at_one(self):
        for bad in (0, -3, "7", 2.5):
            with self.assertRaises(ValueError):
                codes.order_code(bad)

    def test_parse_needs_the_prefix(self):
        for bad in ("", "12AB", "ORX-12"):
            with self.assertRaises(ValueError):
                codes.parse_order_code(bad)

    def test_invoice_sequence_range(self):
        for bad in (0, 1_000_000, "12"):
            with self.assertRaises(ValueError):
                codes.invoice_number(bad)


if __name__ == "__main__":
    unittest.main()
