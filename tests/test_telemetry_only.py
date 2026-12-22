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
                "Altitude", "Pull Up", "Boost low",
            ]
        }
        for control, val in zip(
            r.values.values(), ["Inbound", "Lock", "5", "1", "25", "0", "0", "25"]
        ):
            control.get.return_value = val
        r.vol.get.return_value = 35
        r.audio.source = "Recorded"
        r.stream = Mock(last=time.monotonic(), events=SimpleQueue())

    def test_repeated_ticks_reuse_levels_and_update_on_change(self):
        r = self.ui
        self.send("nominal")
        r.update()
        for channel in (r.audio.altitude, r.audio.beep, r.audio.radar):
            channel.set_volume.assert_called_once_with(0.35)
        r.app.cm_readout.config.assert_called_once_with(text="FLARE   22       NOISE   3")
        r.vol.get.return_value = 0
        r.values["Flare low"].get.return_value = "25"
        r.current = (*r.current[:5], True)
        r.update()
        r.audio.beep.set_volume.assert_called_with(0)
        self.assertEqual(r.inventory.previous["FLARE"], "LOW")
        self.assertIn("FLARE", r.alerts)
        r.app.cm_readout.config.assert_called_once()

    def test_history_read_once_per_batch(self):
        r = self.ui
        r.log.get.return_value = ("first",)
        r.record(time.time(), ("first",))
        self.assertEqual(r.recent_log, "first")
        self.assertEqual(r.recent_log, "first")
        r.log.get.assert_called_once_with(0, 49)
        r.log.get.return_value = ("second", "first")
        r.record(time.time(), ("second",))
        self.assertEqual(r.recent_log, "second\nfirst")

    def send(self, state):
        self.ui.stream.events.put(
            (time.monotonic(), time.time(), ("AEGS_Gladius", "Aegis", state, 22, 3))
        )
        self.ui.update()

    def altitude_frame(self, height, gear=1, landed=False, power=True, ship="AEGS_Gladius", age=0, vsi=0):
        f = Frame()
        state = f.vehicle.state
        state.class_name = ship
        state.power.powerplants = power
        state.annunciators.misl = 1
        state.flight.instruments.vertical_speed_indicator = vsi
        state.flight.state.gear = gear
        state.flight.state.is_landed = landed
        if height is not None:
            state.flight.instruments.radar_altitude = height
        frame = decode(f.SerializeToString())
        self.ui.stream.events.put((time.monotonic() - age, time.time(), frame))

    def test_boost_sdk_wire(self):
        # Vehicle 3 / state 2 / flight 8 / instruments 3 / boost 5 / reserves 3.
        raw = bytes.fromhex("1a0d120b42091a072a051d0000003f")
        self.assertEqual(decode(raw)[11], .5)
        self.assertEqual(decode(bytes.fromhex("1a08120642041a022a00"))[11], 0)
        self.assertIsNone(decode(b"")[11])

    def test_boost_setting_and_stale_feed(self):
        r = self.ui
        r.audio.voice.get_busy.return_value = False
        r.audio.clips = {("aegis", "BOOST LOW"): "boost clip"}
        frame = Frame()
        state = frame.vehicle.state
        state.class_name = "AEGS_Gladius"
        state.power.powerplants = True
        state.annunciators.misl = 1
        def send_boost(percent, age=0):
            state.flight.instruments.boost.reserves = percent / 100
            r.stream.events.put((time.monotonic() - age, time.time(), decode(frame.SerializeToString())))
            r.update()
        send_boost(40)
        r.values["Boost low"].get.return_value = "50"
        r.update()
        send_boost(60)
        send_boost(35, age=2)
        send_boost(30)
        r.audio.voice.play.assert_not_called()
        send_boost(64)
        send_boost(49)
        r.audio.voice.play.assert_not_called()
        send_boost(65)
        r.audio.voice.play.assert_not_called()
        send_boost(50)
        send_boost(30)
        r.audio.voice.play.assert_called_once_with("boost clip")

    def test_altitude_sdk_wire(self):
        # Star Citizen SDK 5.0.4 TelemetryStreamResponse, MSL 3655 m, AGL 152.5 m.
        raw = bytes.fromhex("1a261224120c414547535f476c616469757342100a0210011a0a35007064453d008018434a020801")
        self.assertEqual(decode(raw)[8:10], (152.5, True))

    def terrain(self):
        r = self.ui
        r.values["Altitude"].get.return_value = "500"
        r.values["Pull Up"].get.return_value = "5"
        return r

    def test_pull_up_priority_repeat_recovery(self):
        r = self.terrain()
        start = time.monotonic()
        with patch("rwr.time.monotonic", return_value=start) as clock:
            self.altitude_frame(600, vsi=-100)
            r.update()
            r.audio.play_pull_up.assert_not_called()
            self.altitude_frame(500, vsi=-100)
            r.update()
            r.audio.play_altitude.assert_not_called()
            r.audio.play_pull_up.assert_called_once_with(0.35)
            for elapsed in (1.95, 2.01):
                clock.return_value = r.stream.last = start + elapsed
                r.update()
                self.assertEqual(r.audio.play_pull_up.call_count, 1 if elapsed < 2 else 2)
            self.altitude_frame(300, vsi=2)
            r.update()
            r.audio.altitude.stop.assert_called_once()
            self.assertFalse(r.pull_up_next)
            r.audio.play_altitude.assert_not_called()

    def test_pull_up_escalation(self):
        r = self.terrain()
        self.altitude_frame(600, vsi=-50)
        self.altitude_frame(400, vsi=-50)
        r.update()
        r.audio.play_altitude.assert_called_once()
        r.audio.play_pull_up.assert_not_called()
        self.altitude_frame(390, vsi=-80)
        r.update()
        r.audio.play_pull_up.assert_called_once()
        r.audio.altitude.stop.assert_called_once()  # Pull Up interrupts ALT
        r.audio.altitude.stop.reset_mock()
        self.altitude_frame(250, vsi=-90, gear=2)
        r.update()
        r.audio.altitude.stop.assert_called_once()

    def test_pull_up_gates(self):
        r = self.terrain()
        for kwargs in (dict(gear=0), dict(gear=3), dict(landed=True), dict(power=False),
                       dict(age=2)):
            self.altitude_frame(100, vsi=-100, **kwargs)
            r.update()
        for rate in (-19, 0, 50, float("nan"), -float("inf"), -3.4028234663852886e38):
            self.altitude_frame(25, vsi=rate)
            r.update()
        self.altitude_frame(3.4028234663852886e38, vsi=-500)
        r.update()
        self.assertIsNone(r.current[8])
        self.altitude_frame(50, vsi=-25)
        self.altitude_frame(50, vsi=0)
        r.update()
        r.audio.play_altitude.assert_not_called()
        r.values["Pull Up"].get.return_value = "0"
        self.altitude_frame(25, vsi=-100)
        r.update()
        r.audio.play_pull_up.assert_not_called()

    def test_pull_up_independent_of_altitude(self):
        r = self.terrain()
        r.values["Pull Up"].get.return_value = "10"
        self.altitude_frame(10001, vsi=-1000)
        r.update()
        r.audio.play_pull_up.assert_not_called()
        self.altitude_frame(10000, vsi=-1000)
        r.update()
        r.values["Altitude"].get.return_value = "0"
        r.update()
        r.audio.play_pull_up.assert_called_once()
        r.audio.altitude.stop.assert_not_called()
        self.altitude_frame(9800, vsi=-1000, gear=2)
        r.update()
        r.audio.altitude.stop.assert_called_once()
        self.assertFalse(r.pull_up_next)

    def test_both_callouts_require_retracted_gear(self):
        r = self.terrain()
        for gear in (0, 2, 3, 4):
            self.altitude_frame(700)
            r.update()
            self.altitude_frame(200, vsi=-100, gear=gear)
            r.update()
            self.altitude_frame(100, gear=1)
            r.update()
        r.audio.play_altitude.assert_not_called()
        r.audio.play_pull_up.assert_not_called()

    def test_pull_up_config_and_stale(self):
        r = self.terrain()
        r.values["Pull Up"].get.return_value = "3"
        r.values["Altitude"].get.return_value = "0"
        for height, vsi in [(61, -20), (30, -19)]:
            self.altitude_frame(height, vsi=vsi)
            r.update()
        r.audio.play_pull_up.assert_not_called()
        self.altitude_frame(60, vsi=-20)
        r.update()
        r.audio.play_pull_up.assert_called_once()
        r.stream.last = time.monotonic() - 2
        r.update()
        r.audio.altitude.stop.assert_called_once()
        self.assertFalse(r.pull_up_next)

    def test_altitude_crossings(self):
        r = self.ui
        r.hud_enabled = False
        r.record = Mock()
        r.values["Altitude"].get.return_value = "100"
        for h in (55, 200, 101, 100, 95, 104, 99):
            self.altitude_frame(h)
            r.update()
        r.audio.play_altitude.assert_called_once_with(0.35)
        r.record.assert_called_once()
        self.altitude_frame(115)
        self.altitude_frame(80)
        r.update()
        self.assertEqual(r.audio.play_altitude.call_count, 2)
        self.altitude_frame(75, gear=2)
        r.update()
        r.audio.altitude.stop.assert_called_once()

    def test_altitude_maximum_and_rearm(self):
        r = self.ui
        r.values["Altitude"].get.return_value = "5000"
        for height in (5200, 5000, 4800, 5499, 4999, 4900):
            self.altitude_frame(height)
            r.update()
        r.audio.play_altitude.assert_called_once_with(0.35)
        self.altitude_frame(5500)
        self.altitude_frame(4999)
        r.update()
        self.assertEqual(r.audio.play_altitude.call_count, 2)

    def test_altitude_invalid_and_suppressed(self):
        r = self.ui
        self.altitude_frame(500)
        self.altitude_frame(10)
        r.update()
        r.values["Altitude"].get.return_value = "100"
        for kwargs in (dict(gear=0), dict(gear=2), dict(gear=3), dict(gear=4),
                       dict(landed=True), dict(power=False), dict(ship="ANVL_Arrow"),
                       dict(age=2)):
            self.altitude_frame(200)
            self.altitude_frame(80, **kwargs)
            self.altitude_frame(70)
            r.update()
        for unavailable in (None, 0, -1, 3.4028234663852886e38, float("inf"), float("nan")):
            self.altitude_frame(250)
            self.altitude_frame(unavailable)
            self.altitude_frame(75)
            r.update()
        r.audio.play_altitude.assert_not_called()

    def test_altitude_settings_and_stale_feed(self):
        r = self.ui
        r.values["Altitude"].get.return_value = "100"
        self.altitude_frame(150)
        r.update()
        r.values["Altitude"].get.return_value = "200"
        r.update()
        self.altitude_frame(300)
        self.altitude_frame(150)
        r.stream.last = time.monotonic() - 2
        r.update()
        r.audio.play_altitude.assert_not_called()
        self.assertIsNone(r.altitude.context)
        r.play_altitude(preview=True)
        r.update()
        r.audio.play_altitude.assert_called_once_with(0.35)
        r.audio.altitude.stop.assert_not_called()
        r.test("Silent")
        r.audio.altitude.stop.assert_called_once()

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
