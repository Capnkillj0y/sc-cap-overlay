import unittest
from countermeasures import Inventory
from telemetry import decode, Frame


class Counts(unittest.TestCase):
    def test_pods(self):
        f = Frame()
        self.assertEqual(decode(b"")[3:5], (None, None))
        for k, n in [(1, 2), (1, 3), (2, 0), (0, 10)]:
            f.weapons.countermeasures.add(type=k, amount=n)
        self.assertEqual(decode(f.SerializeToString())[3:5], (5, 0))

    def test_restock(self):
        inventory = Inventory()

        def run(flare, noise, ship="ship"):
            return inventory.update(ship, (flare, noise), (5, 1))

        self.assertEqual(run(6, 2), [])
        self.assertEqual(run(5, 1), ["FLARE LOW", "NOISE LOW"])
        self.assertEqual(run(None, None), [])
        self.assertEqual(run(3, 1), [])
        self.assertEqual(run(0, 0), ["FLARE OUT", "NOISE OUT"])
        self.assertEqual(run(0, 0), [])
        self.assertEqual(run(1, 1), [])
        self.assertEqual(run(0, 1), ["FLARE OUT"])
        self.assertEqual(run(20, 3), [])
        self.assertEqual(run(5, 0), ["NOISE OUT", "FLARE LOW"])
        self.assertEqual(run(0, 0, ""), [])
        self.assertEqual(run(0, None, "new"), ["FLARE OUT"])

    def test_out_only(self):
        inv = Inventory()
        self.assertEqual(inv.update("X", (2, 1), (0, 0)), [])
        self.assertEqual(inv.update("X", (0, 0), (0, 0)), ["FLARE OUT", "NOISE OUT"])
