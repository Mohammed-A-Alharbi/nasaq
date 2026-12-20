import unittest

from billing import api
from billing.errors import NotFoundError
from billing.plans import get_plan


class PlansTest(unittest.TestCase):
    def test_catalog_is_sorted_by_price(self):
        prices = [plan["monthly_price_cents"] for plan in api.list_plans()]
        self.assertEqual(prices, sorted(prices))
        self.assertEqual([plan["id"] for plan in api.list_plans()], ["basic", "pro", "team"])

    def test_prices_are_cents(self):
        for plan in api.list_plans():
            self.assertIsInstance(plan["monthly_price_cents"], int)

    def test_unknown_plan(self):
        with self.assertRaises(NotFoundError):
            get_plan("gold")


if __name__ == "__main__":
    unittest.main()
