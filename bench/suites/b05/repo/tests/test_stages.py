import unittest

from pipeline import stages


class StagesTest(unittest.TestCase):
    def test_clean_drops_bad_rows(self):
        rows = [
            {"id": 1, "region": "north", "amount_cents": 100},
            {"id": 2, "region": "", "amount_cents": 100},
            {"id": 3, "region": "east", "amount_cents": 0},
        ]
        self.assertEqual([r["id"] for r in stages.clean(rows)], [1])

    def test_summarize(self):
        rows = [
            {"id": 1, "region": "north", "amount_cents": 100},
            {"id": 2, "region": "east", "amount_cents": 250},
            {"id": 3, "region": "north", "amount_cents": 50},
        ]
        self.assertEqual(
            stages.summarize(rows),
            {"regions": {"east": {"orders": 1, "revenue_cents": 250}, "north": {"orders": 2, "revenue_cents": 150}}},
        )

    def test_extract_is_stable(self):
        self.assertEqual(stages.extract(), stages.extract())
        self.assertEqual(len(stages.extract()), 30)


if __name__ == "__main__":
    unittest.main()
