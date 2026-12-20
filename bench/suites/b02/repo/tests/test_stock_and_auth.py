import unittest

from orders.auth import check_token, issue_token
from orders.inventory import add_stock, get_stock, remove_stock, set_stock
from orders.store import Store


class StockTest(unittest.TestCase):
    def setUp(self):
        self.store = Store()

    def test_add_and_remove(self):
        set_stock(self.store, "bolt", 5)
        add_stock(self.store, "bolt", 3)
        self.assertEqual(get_stock(self.store, "bolt"), 8)
        self.assertEqual(remove_stock(self.store, "bolt", 2), 6)
        with self.assertRaises(ValueError):
            remove_stock(self.store, "bolt", 7)

    def test_unknown_item(self):
        self.assertEqual(get_stock(self.store, "nut"), 0)
        add_stock(self.store, "nut", 4)
        self.assertEqual(get_stock(self.store, "nut"), 4)


class TokenTest(unittest.TestCase):
    def setUp(self):
        self.store = Store()

    def test_valid_token(self):
        token = issue_token(self.store, 7, now=1000, ttl=60)
        self.assertEqual(check_token(self.store, token, now=1030), 7)

    def test_expired_token(self):
        token = issue_token(self.store, 7, now=1000, ttl=60)
        self.assertIsNone(check_token(self.store, token, now=2000))

    def test_unknown_token(self):
        self.assertIsNone(check_token(self.store, "nope", now=1000))


if __name__ == "__main__":
    unittest.main()
