import unittest
import json
from unittest.mock import Mock, patch
from pathlib import Path
from PIL import Image
from orbit import Orbit, dispatch, snapshot, MAPPINGS, LIMITS


class TestOrbit(unittest.TestCase):
    def setUp(self):
        self.app = Mock()
        self.r = self.app.rwr
        self.r.values = {n: Mock() for n in MAPPINGS + LIMITS}
        for control, value in zip(
            self.r.values.values(), ["Lock", "Inbound", "5", "1", "25", "0", "0", "25"]
        ):
            control.get.return_value = value
        self.r.recent_log = ""
        self.r.hud_enabled = True

    def send(self, key, value=None):
        dispatch(self.app, dict(action=key, value=value))

    def test_shield_threshold(self):
        self.send("limit", [2, 40])
        self.r.values["Shield critical"].set.assert_called_once_with("40")
        self.r.save.assert_called_once()

    def test_boost_range(self):
        for invalid in (24, 51, True, 25.5, "30"):
            self.send("limit", [5, invalid])
        self.r.save.assert_not_called()
        for percent in range(25, 51):
            self.send("limit", [5, percent])
            self.r.values["Boost low"].set.assert_called_with(str(percent))
        self.assertEqual(self.r.save.call_count, 26)

    def test_altitude(self):
        for invalid in (True, -25, 17, 5025):
            self.send("limit", [3, invalid])
        self.r.save.assert_not_called()
        self.send("limit", [3, 5000])
        self.r.values["Altitude"].set.assert_called_once_with("5000")
        self.r.save.assert_called_once()
        self.send("altitudePreview")
        self.r.play_altitude.assert_called_once_with(preview=True)

    def test_pull_up(self):
        for pair in ([4, 11], [4, -1], [4, 1.2], [5, 0], [5, 500], [5, True]):
            self.send("limit", pair)
        self.r.save.assert_not_called()
        self.send("limit", [4, 5])
        self.r.values["Pull Up"].set.assert_called_once_with("5")
        self.r.save.assert_called_once()
        self.send("pullUpPreview")
        self.r.play_altitude.assert_called_once_with(preview=True, pull_up=True)

    def test_mapping(self):
        self.send("tone", [1, 1])
        self.r.values["Major flashing"].set.assert_called_once_with("Inbound")
        self.send("play", 0)
        self.r.test.assert_called_with("Lock")
        self.send("limit", [1, 0])
        self.r.values["Noise low"].set.assert_called_once_with("0")
        self.send("volume", 38)
        self.r.vol.set.assert_called_once_with(38)
        self.assertEqual(self.r.save.call_count, 3)
        self.send("hud", False)
        self.r.toggle_hud.assert_called_once()

    def test_reject_invalid_messages(self):
        self.send("tone", [2, 0])
        self.send("tone", [-1, 1])
        self.send("tone", [1, 6])
        self.send("volume", 101)
        self.send("limit", [0, False])
        self.send("limit", [2, 100])
        self.send("play", -1)
        self.send("invalid")
        self.r.save.assert_not_called()
        self.r.test.assert_not_called()

    def test_telemetry(self):
        self.r.current = (
            "AEGS_Gladius",
            "Aegis Dynamics",
            "major_flashing",
            0,
            3,
            True,
        )
        state = snapshot(self.app, "test")
        self.assertEqual(state["low"], [5, 1, 25, 0, 0, 25])
        self.assertEqual(state["ship"], "Gladius")
        self.assertEqual(state["counts"], [0, 3])
        self.assertEqual(state["tones"], [0, 1])
        self.assertIn("Power on", state["maker"])
        self.r.key.get.assert_not_called()
        self.r.current = ("", "", "Offline")
        self.assertEqual(snapshot(self.app, "test")["counts"], ["—", "—"])

    @patch("orbit.snapshot")
    def test_only_changes_cross_the_bridge(self, snapshot):
        orbit = Orbit.__new__(Orbit)
        orbit.app = self.app
        orbit.module = Mock(__version__="test")
        orbit.previous = None
        orbit.core = Mock()
        orbit.ship_art = Mock(display_name="Gladius")
        orbit.ship_art.select.return_value = "ship.webp"
        self.r.current = ("AEGS_Gladius", "Aegis", "nominal")
        self.app.updater.notes = Mock(text="Notes", version="test", automatic=True)
        snapshot.side_effect = [dict(reading=n, log="history") for n in ("8", "8", "7")]
        for _ in range(3):
            orbit.sync()
        first, second = orbit.core.PostWebMessageAsJson.call_args_list
        self.assertEqual(json.loads(first.args[0])["log"], "history")
        self.assertEqual(json.loads(second.args[0]), {"reading": "7"})

    def test_icons(self):
        with Image.open(
            Path(__file__).resolve().parents[1] / "sc_capacitor.ico"
        ) as ico:
            for size in (16, 24, 32, 48, 64, 256):
                self.assertIn((size, size), ico.ico.sizes())
                self.assertIsNotNone(ico.ico.getimage((size, size)).getbbox())
