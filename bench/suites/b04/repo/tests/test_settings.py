import unittest

from config.settings import load


class SettingsTest(unittest.TestCase):
    def test_defaults(self):
        s = load({})
        self.assertEqual(s.payments_url, "https://payments.example.invalid/v1")
        self.assertEqual(s.payments_api_key, "")
        self.assertEqual(s.log_level, "INFO")

    def test_from_env(self):
        s = load({"PAYMENTS_URL": "https://pay.test/v2", "PAYMENTS_API_KEY": "k", "LOG_LEVEL": "debug"})
        self.assertEqual((s.payments_url, s.payments_api_key, s.log_level), ("https://pay.test/v2", "k", "DEBUG"))

    def test_bad_log_level(self):
        with self.assertRaises(ValueError):
            load({"LOG_LEVEL": "LOUD"})


if __name__ == "__main__":
    unittest.main()
