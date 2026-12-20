import unittest

from shop import catalog

PRODUCTS = [
    {"sku": "hose", "name": "Garden hose", "price_cents": 2599, "tags": ["outdoor"]},
    {"sku": "pan", "name": "Frying pan", "price_cents": 3400, "tags": ["kitchen", "sale"]},
    {"sku": "chair", "name": "Deck chair", "price_cents": 4500, "tags": ["outdoor", "sale"]},
]


class CatalogTest(unittest.TestCase):
    def test_by_tag(self):
        self.assertEqual([p["sku"] for p in catalog.by_tag(PRODUCTS, "sale")], ["pan", "chair"])

    def test_unique_tags_for_the_filter_menu(self):
        self.assertEqual(catalog.unique_tags(PRODUCTS), ["kitchen", "outdoor", "sale"])


if __name__ == "__main__":
    unittest.main()
