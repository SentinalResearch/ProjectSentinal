import unittest
class Parser(unittest.TestCase):
    def test_empty(self): self.assertEqual("".split(), [])
    def test_words(self): self.assertEqual("a b".split(), ["a", "b"])
    def test_broken(self): self.assertEqual(len("abc"), 4)
unittest.main(verbosity=1)
