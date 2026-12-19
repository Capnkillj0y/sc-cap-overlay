import tempfile
import unittest
from unittest.mock import Mock, patch
from queue import SimpleQueue
import time
from rwr import RWR
from telemetry import action


class TelemetryOnly(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.ui = r = RWR(Mock(), Mock(), tmp.name)
        for name in (
            "audio",
            "note",
            "status",
            "source",
            "overlay",
            "vol",
            "log",
            "key_status",
            "key",
            "connect",
            "win",
        ):
            setattr(r, name, Mock())
        r.values = {
            k: Mock()
            for k in [
                "Minor",
                "Major flashing",
                "Major steady",
                "Flare low",
                "Noise low",
            ]
        }
        for control, val in zip(
            r.values.values(), ["Advisory", "Inbound", "Lock", "5", "1"]
        ):
            control.get.return_value = val
        r.vol.get.return_value = 35
        r.audio.source = "Recorded"
        r.counts = {"FLARE": Mock(), "NOISE": Mock()}
        r.stream = Mock(last=time.monotonic(), events=SimpleQueue())

    def send(self, state):
        self.ui.stream.events.put(
            (time.monotonic(), time.time(), ("AEGS_Gladius", "Aegis", state, 22, 3))
        )
        self.ui.update()

    def test_transition(self):
        r = self.ui
        self.send("major_on")
        r.audio.play.assert_called_once_with("Lock", 0.35)
        r.overlay.set_visible.assert_called_with(False)
        self.send("major_flashing")
        self.send("major_flashing")
        self.assertEqual(r.audio.play.call_count, 2)
        r.audio.play.assert_called_with("Inbound", 0.35)
        r.overlay.set_visible.assert_called_with(True)
        r.audio.stop.reset_mock()
        self.send("nominal")
        r.audio.stop.assert_called_once()
        r.overlay.set_visible.assert_called_with(False)

    def test_feed_loss(self):
        r = self.ui
        self.send("major_flashing")
        r.stream.last = time.monotonic() - 2
        r.update()
        r.overlay.set_visible.assert_called_with(False)
        self.assertEqual(r.playing[0], "Silent")

    def test_validated_key_only(self):
        r = self.ui
        r.pending = "test-placeholder"
        with patch("game_link.save") as save:
            r.update()
            save.assert_not_called()
            self.send("nominal")
            self.send("major_on")
            save.assert_called_once_with("test-placeholder",r.folder)
        self.assertNotIn("test-placeholder", (r.folder / "rwr.log").read_text())

    def test_game_start_and_exit(self):
        r = self.ui
        r.stream = None
        with patch("game_link.running", side_effect=[False, True, True, False]), patch(
            "game_link.read", return_value="test-value"
        ), patch("rwr.Stream") as sub:
            r.watch_game()
            sub.assert_not_called()
            r.watch_game()
            sub.return_value.last = 0
            r.watch_game()
            sub.assert_called_once_with("test-value")
            r.watch_game()
            sub.return_value.close.assert_called_once()

    def test_rejected(self):
        r = self.ui
        r.current = ("", "", "UNAUTHENTICATED")
        r.pending = "test-invalid"
        with patch("game_link.running", return_value=True), patch(
            "game_link.save"
        ) as save:
            r.watch_game()
            self.assertIsNone(r.stream)
            self.assertIsNone(r.pending)
            self.assertTrue(r.needs_key)
            save.assert_not_called()

    def test_flare_hud_only(self):
        r = self.ui
        r.spoken = Mock()
        r.spoken.get.return_value = True
        r.speaker = Mock()
        for name in ("FLARE LOW", "FLARE OUT"):
            r.notify([name])
            self.assertIn("FLARE", r.alerts)
            r.alerts["FLARE"][0].set_visible.assert_called_with(True)
        r.speaker.Speak.assert_not_called()
        r.notify(["NOISE LOW", "FLARE OUT"])
        r.speaker.Speak.assert_called_once_with("noise low.", 1)
        r.notify(["FLARE LOW", "NOISE OUT"])
        r.speaker.Speak.assert_called_with("noise out.", 1)
        self.assertEqual(r.speaker.Speak.call_count, 2)

    def test_defaults(self):
        self.assertEqual(action(("X", "", "major_flashing")), "Inbound")
        self.assertEqual(action(("X", "", "major_on")), "Lock")
        self.assertEqual(action(("X", "", "nominal")), "Silent")
