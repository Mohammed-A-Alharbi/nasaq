import unittest

from shop.cart import Cart


class CartTest(unittest.TestCase):
    def test_add_merges_lines(self):
        cart = Cart()
        cart.add("mug", 1200, 2)
        cart.add("mug", 1200)
        cart.add("tea", 650)
        self.assertEqual((len(cart), cart.quantity("mug"), cart.skus()), (2, 3, ["mug", "tea"]))

    def test_remove_last_unit_drops_line(self):
        cart = Cart()
        cart.add("mug", 1200, 2)
        cart.remove("mug", 2)
        self.assertEqual(len(cart), 0)
        self.assertEqual(cart.skus(), [])

    def test_total_uses_bulk_pricing(self):
        cart = Cart()
        cart.add("card", 1000, 10)
        cart.add("pen", 250, 2)
        self.assertEqual(cart.total(), 9500 + 500)


if __name__ == "__main__":
    unittest.main()
