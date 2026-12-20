import unittest

from tests.client import Client


class RatingsTest(unittest.TestCase):
    def setUp(self):
        self.client = Client()

    def test_books_start_unrated(self):
        self.assertTrue(all(b["rating"] is None for b in self.client.get("/api/books")[1]))

    def test_rate_and_clear(self):
        status, book = self.client.put("/api/books/2/rating", {"rating": 5})
        self.assertEqual((status, book["id"], book["rating"]), (200, 2, 5))
        self.assertEqual(self.client.get("/api/books/2")[1]["rating"], 5)
        status, book = self.client.put("/api/books/2/rating", {"rating": None})
        self.assertEqual((status, book["rating"]), (200, None))

    def test_invalid_ratings(self):
        for data in ({"rating": 0}, {"rating": 6}, {"rating": "4"}, {"rating": 4.5}, {"rating": True}, {}):
            status, body = self.client.put("/api/books/1/rating", data)
            self.assertEqual((status, body["error"]["code"]), (400, "invalid_rating"), data)
        status, body = self.client.put("/api/books/1/rating", raw=b"5")
        self.assertEqual((status, body["error"]["code"]), (400, "invalid_json"))

    def test_unknown_book(self):
        status, body = self.client.put("/api/books/42/rating", {"rating": 3})
        self.assertEqual((status, body["error"]["code"]), (404, "not_found"))


if __name__ == "__main__":
    unittest.main()
