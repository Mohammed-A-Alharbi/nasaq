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

    def test_payments_timeout_default(self):
        self.assertEqual(load({}).payments_timeout, 30)

    def test_payments_timeout_from_env(self):
        self.assertEqual(load({"PAYMENTS_TIMEOUT": "45"}).payments_timeout, 45)

    def test_payments_timeout_must_be_positive_whole_seconds(self):
        for bad in ("abc", "0", "-1", "1.5"):
            with self.assertRaises(ValueError):
                load({"PAYMENTS_TIMEOUT": bad})


if __name__ == "__main__":
    unittest.main()
