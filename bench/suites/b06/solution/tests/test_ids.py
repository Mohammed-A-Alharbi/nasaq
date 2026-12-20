import unittest

from idkit import codes, crockford, damm


class CrockfordTest(unittest.TestCase):
    def test_round_trip(self):
        for n in (0, 1, 31, 32, 1234, 2**40 + 5):
            self.assertEqual(crockford.decode(crockford.encode(n)), n)
            self.assertEqual(crockford.decode(crockford.encode(n, checksum=True), checksum=True), n)

    def test_known_values(self):
        self.assertEqual(crockford.encode(0), "0")
        self.assertEqual(crockford.encode(32), "10")
        self.assertEqual(crockford.encode(1234), "16J")
        self.assertEqual(crockford.encode(32, checksum=True), "10*")
        self.assertEqual(crockford.encode(36, checksum=True), "14U")

    def test_decoder_is_lenient_where_the_spec_says(self):
        self.assertEqual(crockford.decode("1-6j"), 1234)
        self.assertEqual(crockford.decode("oIl"), crockford.decode("011"))

    def test_rejects(self):
        for bad in ("", "-", "U", "1U2"):
            with self.assertRaises(ValueError):
                crockford.decode(bad)
        with self.assertRaises(ValueError):
            crockford.decode("16JZ", checksum=True)
        with self.assertRaises(ValueError):
            crockford.encode(-1)


class DammTest(unittest.TestCase):
    def test_wikipedia_example(self):
        self.assertEqual(damm.check_digit("572"), "4")
        self.assertTrue(damm.is_valid("5724"))
        self.assertFalse(damm.is_valid("5274"))

    def test_bad_input(self):
        for bad in ("", "12a", "١٢"):
            with self.assertRaises(ValueError):
                damm.check_digit(bad)
            self.assertFalse(damm.is_valid(bad))


class CodesTest(unittest.TestCase):
    def test_order_code_round_trip(self):
        code = codes.order_code(1234)
        self.assertEqual(code, "ORD-16J" + crockford.CHECK_SYMBOLS[1234 % 37])
        self.assertEqual(codes.parse_order_code(" " + code.lower() + " "), 1234)

    def test_invoice_number(self):
        number = codes.invoice_number(572)
        self.assertEqual(len(number), 7)
        self.assertTrue(codes.is_invoice_number(number))


if __name__ == "__main__":
    unittest.main()
