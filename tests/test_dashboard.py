import tkinter as tk
import tempfile
import unittest
from unittest.mock import Mock

from glass_skin import Dashboard, nav_icon, CYAN
from rwr import RWR


class DashboardTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        app = Mock()
        app.root = tk.Tcl()
        self.r = RWR(app, Mock(), tmp.name)
        self.view = Dashboard.__new__(Dashboard)
        self.view.r = self.r

    def test_saved_preferences_and_limits(self):
        r = self.r
        r.settings.write_text('{"Major":"Silent","Volume":20,"Spoken":true,"Minimum descent":"500"}')
        r.load_controls()
        self.assertEqual(r.values["Major steady"].get(), "Silent")
        self.assertEqual(r.values["Major flashing"].get(), "Silent")
        self.assertEqual(r.vol.get(), 20)
        self.assertEqual(r.values["Shield critical"].get(), "25")
        self.assertEqual(r.values["Altitude"].get(), "0")
        self.assertEqual(r.values["Pull Up"].get(), "0")
        self.assertNotIn("Minimum descent", r.values)
        self.assertEqual(r.values["Boost low"].get(), "25")
        self.view.step(r.values["Boost low"], 20, 50, 25)
        self.view.step(r.values["Pull Up"], 5, 10)
        self.view.step(r.values["Altitude"], 5025, 5000)
        self.view.step(r.values["Shield critical"], 15, 99)
        self.view.step(r.values["Flare low"], -6)
        self.view.step(r.values["Noise low"], 101)
        r.toggle_hud()
        r.load_controls()
        self.assertEqual(r.values["Shield critical"].get(), "40")
        self.assertEqual(r.values["Boost low"].get(), "45")
        self.assertEqual(r.values["Altitude"].get(), "5000")
        self.assertEqual(r.values["Pull Up"].get(), "5")
        self.assertNotIn("Minimum descent", r.settings.read_text())
        self.assertFalse(r.hud_enabled)
        self.assertEqual(r.values["Flare low"].get(), "0")
        self.assertEqual(r.values["Noise low"].get(), "100")

    def test_sidebar_artwork(self):
        for name in (
            "Overview",
            "RWR setup",
            "Capacitor",
            "HUD layout",
            "Hotkeys",
            "Telemetry",
            "Settings",
        ):
            icon = nav_icon(name, CYAN)
            self.assertEqual(icon.cget("size"), (19, 19))
            self.assertIsNotNone(icon.cget("light_image").getbbox())

    def test_navigation_preserves_stream(self):
        view = self.view
        view.pages = {name: Mock() for name in ("RWR setup", "Telemetry")}
        view.links = {name: Mock() for name in view.pages}
        view.icons = {name: (Mock(), Mock()) for name in view.pages}
        view.nav = {"bg": "black"}
        self.r.stream = stream = Mock()
        for name in view.pages:
            view.show(name)
            self.assertEqual(view.active, name)
            view.pages[name].pack.assert_called_once()
        stream.close.assert_not_called()
        self.assertIs(self.r.stream, stream)
