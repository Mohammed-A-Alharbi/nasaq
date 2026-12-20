import unittest

from tests.client import Client


class BooksTest(unittest.TestCase):
    def setUp(self):
        self.client = Client()

    def test_list_is_seeded_and_ordered(self):
        status, books = self.client.get("/api/books")
        self.assertEqual(status, 200)
        self.assertEqual([b["id"] for b in books], [1, 2, 3])
        self.assertEqual(books[1]["author"], "Tayeb Salih")

    def test_get_one_and_unknown(self):
        self.assertEqual(self.client.get("/api/books/3")[1]["title"], "Invisible Cities")
        status, data = self.client.get("/api/books/99")
        self.assertEqual((status, data["error"]["code"]), (404, "not_found"))

    def test_add(self):
        status, book = self.client.post("/api/books", {"title": " Kindred ", "author": "Octavia E. Butler", "year": 1979})
        self.assertEqual(status, 201)
        self.assertEqual((book["id"], book["title"], book["year"]), (4, "Kindred", 1979))
        self.assertEqual(len(self.client.get("/api/books")[1]), 4)

    def test_add_validation(self):
        cases = [
            ({"author": "A"}, "invalid_title"),
            ({"title": "  ", "author": "A"}, "invalid_title"),
            ({"title": "T"}, "invalid_author"),
            ({"title": "T", "author": "A", "year": "1999"}, "invalid_year"),
            ({"title": "T", "author": "A", "year": True}, "invalid_year"),
        ]
        for data, code in cases:
            status, body = self.client.post("/api/books", data)
            self.assertEqual((status, body["error"]["code"]), (400, code), data)
        status, body = self.client.post("/api/books", raw=b"[1, 2]")
        self.assertEqual((status, body["error"]["code"]), (400, "invalid_json"))

    def test_wrong_method(self):
        status, body = self.client.put("/api/books", {})
        self.assertEqual((status, body["error"]["code"]), (405, "method_not_allowed"))


if __name__ == "__main__":
    unittest.main()
