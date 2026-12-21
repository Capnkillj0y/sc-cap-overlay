import tempfile
import unittest
from unittest.mock import Mock, patch
from queue import SimpleQueue
import time
from rwr import RWR
from telemetry import action, Frame, decode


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
                "Major flashing",
                "Major steady",
                "Flare low",
                "Noise low",
                "Shield critical",
            ]
        }
        for control, val in zip(
            r.values.values(), ["Inbound", "Lock", "5", "1", "25"]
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

    def test_minor_is_silent(self):
        for state in ("minor_on", "minor_flashing"):
            self.send(state)
            self.ui.audio.play.assert_not_called()
            self.ui.overlay.set_visible.assert_called_with(False)

    def test_shield_audio_independent_of_missile_and_hud(self):
        r = self.ui
        r.hud_enabled = False
        r.audio.voice.get_busy.return_value = False
        r.audio.clips = {("aegis", "SHIELD DOWN"): "down"}
        for shield in (1, 0, 0):
            frame = ("AEGS_Gladius", "Aegis", "major_flashing", 4, 1, True, shield)
            r.stream.events.put((time.monotonic(), time.time(), frame))
            r.update()
        r.audio.voice.play.assert_called_once_with("down")
        r.audio.play.assert_called_once_with("Inbound", 0.35)
        self.assertFalse(r.alerts)

    def radar(self, state, missile="nominal", power=True, flush=True):
        frame = ("AEGS_Gladius", "Aegis", missile, 10, 2, power, 1, state)
        self.ui.stream.events.put((time.monotonic(), time.time(), frame))
        if flush:
            self.ui.update()

    def test_radar_one_shot(self):
        for code in ("nominal", "minor_on", "major_on", "major_on", "unknown", "minor_on"):
            self.radar(code)
        self.ui.audio.play_radar.assert_called_once_with(.35)
        self.radar("off")
        self.radar("major_on")
        self.radar("nominal")
        self.radar("minor_on", flush=False)
        self.radar("major_on")
        self.assertEqual(self.ui.audio.play_radar.call_count, 3)
        self.ui.audio.play.assert_not_called()

    def test_missile_priority(self):
        self.radar("minor_on")
        self.ui.audio.radar.stop.reset_mock()
        self.radar("major_on", "major_flashing")
        self.ui.audio.radar.stop.assert_called_once()
        self.ui.audio.play.assert_called_once_with("Inbound", .35)
        self.radar("major_on")
        self.radar("nominal")
        self.radar("minor_on", "major_on")
        self.radar("major_on")
        self.ui.audio.play_radar.assert_called_once()

    def test_radar_power_and_switch(self):
        self.radar("minor_on", power=False)
        self.ui.set_radar(False)
        self.radar("major_on")
        self.ui.set_radar(True)
        self.radar("major_on")
        self.ui.audio.play_radar.assert_not_called()
        self.radar("nominal")
        self.radar("minor_on")
        self.ui.audio.play_radar.assert_called_once()

    def test_radar_wire(self):
        f = Frame()
        f.vehicle.state.annunciators.radr = 4
        f.vehicle.state.annunciators.misl = 1
        result = decode(f.SerializeToString())
        self.assertEqual((result[2], result[7]), ("nominal", "minor_on"))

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

    def test_power_cycle(self):
        r = self.ui
        frame = Frame()
        state = frame.vehicle.state
        state.class_name = "Gladius"
        state.annunciators.misl = 1
        flare = frame.weapons.countermeasures.add(type=1, amount=5)
        noise = frame.weapons.countermeasures.add(type=2, amount=1)

        def tick():
            r.current = decode(frame.SerializeToString())
            r.update()

        tick()
        self.assertFalse(r.alerts)
        state.annunciators.pwr = 1
        tick()
        self.assertEqual(set(r.alerts), {"FLARE", "NOISE"})
        state.power.powerplants = False
        tick()
        self.assertFalse(r.alerts)
        flare.amount = noise.amount = 0
        tick()
        self.assertFalse(r.alerts)
        r.app.cm_readout.config.assert_called_with(text="FLARE   0       NOISE   0")
        state.power.powerplants = True
        tick()
        self.assertEqual(set(r.alerts), {"FLARE", "NOISE"})
        self.assertEqual(r.inventory.previous, {"FLARE": "OUT", "NOISE": "OUT"})
        r.audio.play.assert_not_called()
        state.ClearField("power")
        state.annunciators.pwr = 2
        tick()
        self.assertFalse(r.alerts)

    def test_hud_switch_keeps_missile_alerts(self):
        r = self.ui
        r.current = ("Gladius", "Aegis", "major_flashing", 0, 0, True)
        r.update()
        self.assertEqual(set(r.alerts), {"FLARE", "NOISE"})
        with patch.object(r, "save"):
            r.toggle_hud()
            r.update()
            self.assertFalse(r.alerts)
            r.overlay.set_visible.assert_called_with(True)
            r.audio.play.assert_called_once_with("Inbound", 0.35)
            r.toggle_hud()
            r.update()
            self.assertEqual(set(r.alerts), {"FLARE", "NOISE"})

    def test_defaults(self):
        self.assertEqual(action(("X", "", "major_flashing")), "Inbound")
        self.assertEqual(action(("X", "", "major_on")), "Lock")
        self.assertEqual(action(("X", "", "nominal")), "Silent")
