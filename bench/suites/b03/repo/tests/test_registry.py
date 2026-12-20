import unittest

from pm import registry


class RegistryTest(unittest.TestCase):
    def test_load_imports_every_entry(self):
        loaded = registry.load()
        self.assertEqual(set(loaded), set(registry.MODULES))
        for name, module in loaded.items():
            self.assertEqual(module.__name__, registry.MODULES[name])


if __name__ == "__main__":
    unittest.main()
