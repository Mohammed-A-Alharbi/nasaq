import os
import threading
import unittest

from orders.auth import check_token, issue_token
from orders.customers import add_customer
from orders.inventory import add_stock, get_stock, set_stock
from orders.listing import create_order, list_orders
from orders.reports import orders_with_customers
from orders.store import Store


class RegressionTest(unittest.TestCase):
    def setUp(self):
        self.store = Store()
        self.customer = add_customer(self.store, "Ada", "ada@example.com")

    def test_pages_do_not_overlap(self):
        ids = [create_order(self.store, self.customer, i) for i in range(1, 16)]
        first = list_orders(self.store, page=1, per_page=10)
        second = list_orders(self.store, page=2, per_page=10)
        self.assertEqual(len(first["items"]), 10)
        self.assertTrue(first["has_more"])
        self.assertEqual([o["id"] for o in first["items"] + second["items"]], ids)

    def test_report_uses_a_fixed_number_of_queries(self):
        for i in range(20):
            create_order(self.store, self.customer, i)
        self.store.queries = 0
        self.assertEqual(len(orders_with_customers(self.store)), 20)
        self.assertLessEqual(self.store.queries, 2)

    def test_concurrent_deliveries_add_up(self):
        set_stock(self.store, "bolt", 0)
        threads = [threading.Thread(target=lambda: [add_stock(self.store, "bolt", 1) for _ in range(10)])
                   for _ in range(8)]
        for t in threads:
            t.start()
        for t in threads:
            t.join()
        self.assertEqual(get_stock(self.store, "bolt"), 80)

    def test_token_dies_at_expiry(self):
        token = issue_token(self.store, 7, now=1000, ttl=60)
        self.assertEqual(check_token(self.store, token, now=1059), 7)
        self.assertIsNone(check_token(self.store, token, now=1060))

    def test_empty_token_is_rejected(self):
        os.environ.pop("ORDERS_SERVICE_TOKEN", None)
        self.assertIsNone(check_token(self.store, "", now=1000))


if __name__ == "__main__":
    unittest.main()
