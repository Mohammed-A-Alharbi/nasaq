import unittest
from datetime import date

from billing import api
from billing.errors import ConflictError, NotFoundError, ValidationError
from tests.helpers import Clock, new_store


class SubscriptionsTest(unittest.TestCase):
    def setUp(self):
        self.store = new_store()
        self.clock = Clock(date(2025, 1, 31))
        self.user = api.create_user(self.store, "ada@example.com", self.clock)["id"]

    def test_subscribe_charges_first_month(self):
        sub = api.subscribe(self.store, self.user, "pro", self.clock)
        self.assertEqual(sub["status"], "active")
        self.assertEqual(sub["renews_on"], date(2025, 2, 28))
        history = api.billing_history(self.store, self.user)
        self.assertEqual([c["amount_cents"] for c in history], [2900])

    def test_one_active_subscription(self):
        api.subscribe(self.store, self.user, "pro", self.clock)
        with self.assertRaises(ConflictError):
            api.subscribe(self.store, self.user, "basic", self.clock)

    def test_change_plan_applies_at_renewal(self):
        sub = api.subscribe(self.store, self.user, "basic", self.clock)
        api.change_plan(self.store, sub["id"], "team")
        self.assertEqual(len(api.billing_history(self.store, self.user)), 1)
        self.clock.advance(27)
        due = api.renewals_due(self.store, self.clock)
        self.assertEqual([d["amount_cents"] for d in due], [9900])
        with self.assertRaises(ValidationError):
            api.change_plan(self.store, sub["id"], "team")

    def test_cancel_keeps_history_and_stops_renewals(self):
        sub = api.subscribe(self.store, self.user, "pro", self.clock)
        self.clock.advance(5)
        done = api.cancel(self.store, sub["id"], self.clock)
        self.assertEqual(done["cancelled_on"], date(2025, 2, 5))
        self.assertIsNone(done["renews_on"])
        self.assertEqual(len(api.billing_history(self.store, self.user)), 1)
        self.clock.advance(21)
        self.assertEqual(api.renewals_due(self.store, self.clock), [])
        with self.assertRaises(ConflictError):
            api.cancel(self.store, sub["id"], self.clock)

    def test_renewals_due_window(self):
        api.subscribe(self.store, self.user, "pro", self.clock)
        self.clock.advance(24)  # 24 Feb: renewal on 28 Feb is 4 days away
        self.assertEqual(api.renewals_due(self.store, self.clock), [])
        self.clock.advance(1)
        self.assertEqual(len(api.renewals_due(self.store, self.clock)), 1)
        with self.assertRaises(ValidationError):
            api.renewals_due(self.store, self.clock, -1)

    def test_unknown_records(self):
        with self.assertRaises(NotFoundError):
            api.subscribe(self.store, 99, "pro", self.clock)
        with self.assertRaises(NotFoundError):
            api.cancel(self.store, 99, self.clock)
        with self.assertRaises(NotFoundError):
            api.billing_history(self.store, 99)


if __name__ == "__main__":
    unittest.main()
