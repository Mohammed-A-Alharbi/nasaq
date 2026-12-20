import unittest

from pipeline.report import format_report


class ReportTest(unittest.TestCase):
    def test_example(self):
        summary = {"regions": {"east": {"orders": 1, "revenue_cents": 500},
                               "north": {"orders": 3, "revenue_cents": 123456}}}
        self.assertEqual(
            format_report(summary),
            "north: 3 orders, $1,234.56\neast: 1 order, $5.00\ntotal: 4 orders, $1,239.56",
        )

    def test_empty(self):
        self.assertEqual(format_report({"regions": {}}), "total: 0 orders, $0.00")


if __name__ == "__main__":
    unittest.main()
