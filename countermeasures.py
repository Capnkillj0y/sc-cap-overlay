"""Coalesce pod readings into one warning per inventory band."""


def level(count, limit):
    if count is None:
        return None
    if count == 0:
        return "OUT"
    return "LOW" if count <= limit else "OK"


class Inventory:
    def __init__(self):
        self.ship = None
        self.previous = {}

    def update(self, ship, counts, limits):
        if ship != self.ship or not ship:
            self.ship = ship
            self.previous.clear()
        if not ship:
            return []
        calls = []
        for key, amount, limit in zip(("FLARE", "NOISE"), counts, limits):
            band = level(amount, limit)
            if band is None:
                continue
            old = self.previous.get(key)
            if band != old and band != "OK" and not (old == "OUT" and band == "LOW"):
                calls.append(key + " " + band)
            self.previous[key] = band
        return sorted(calls, key=lambda label: not label.endswith("OUT"))
