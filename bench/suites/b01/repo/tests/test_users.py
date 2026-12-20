import unittest
from datetime import date

from billing import api
from billing.errors import ConflictError, NotFoundError, ValidationError
from tests.helpers import Clock, new_store


class UsersTest(unittest.TestCase):
    def setUp(self):
        self.store = new_store()
        self.clock = Clock(date(2025, 2, 1))

    def test_create_and_get(self):
        user = api.create_user(self.store, " Ada@Example.com ", self.clock)
        self.assertEqual(user["email"], "ada@example.com")
        self.assertEqual(user["created_on"], date(2025, 2, 1))
        self.assertEqual(api.get_user(self.store, user["id"]), user)

    def test_duplicate_email(self):
        api.create_user(self.store, "ada@example.com", self.clock)
        with self.assertRaises(ConflictError):
            api.create_user(self.store, "ADA@example.com", self.clock)

    def test_invalid_email(self):
        with self.assertRaises(ValidationError):
            api.create_user(self.store, "not-an-email", self.clock)

    def test_missing_user(self):
        with self.assertRaises(NotFoundError):
            api.get_user(self.store, 42)


if __name__ == "__main__":
    unittest.main()
