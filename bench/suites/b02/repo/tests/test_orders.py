import unittest

from orders.customers import add_customer, get_customer
from orders.listing import create_order, get_order, list_orders
from orders.reports import orders_with_customers, revenue_by_customer
from orders.store import Store


class OrdersTest(unittest.TestCase):
    def setUp(self):
        self.store = Store()
        self.ada = add_customer(self.store, "Ada", "ada@example.com")
        self.bob = add_customer(self.store, "Bob", "bob@example.com")

    def test_create_and_get(self):
        order_id = create_order(self.store, self.ada, 1250)
        self.assertEqual(
            get_order(self.store, order_id),
            {"id": order_id, "customer_id": self.ada, "total_cents": 1250, "status": "new"},
        )
        self.assertIsNone(get_order(self.store, 999))

    def test_negative_total(self):
        with self.assertRaises(ValueError):
            create_order(self.store, self.ada, -1)

    def test_first_page(self):
        ids = [create_order(self.store, self.ada, 100 * i) for i in range(1, 4)]
        page = list_orders(self.store, page=1, per_page=10)
        self.assertEqual([o["id"] for o in page["items"]], ids)
        self.assertFalse(page["has_more"])

    def test_orders_with_customers(self):
        create_order(self.store, self.ada, 500)
        create_order(self.store, self.bob, 700)
        self.assertEqual(
            [(r["customer_name"], r["total_cents"]) for r in orders_with_customers(self.store)],
            [("Ada", 500), ("Bob", 700)],
        )

    def test_revenue(self):
        create_order(self.store, self.ada, 500)
        create_order(self.store, self.bob, 700)
        create_order(self.store, self.ada, 300)
        self.assertEqual(revenue_by_customer(self.store), [("Ada", 800), ("Bob", 700)])

    def test_customer(self):
        self.assertEqual(get_customer(self.store, self.ada)["name"], "Ada")
        with self.assertRaises(ValueError):
            add_customer(self.store, " ", "x@example.com")


if __name__ == "__main__":
    unittest.main()
