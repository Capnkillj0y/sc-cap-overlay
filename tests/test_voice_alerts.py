import unittest
from unittest.mock import Mock
from pathlib import Path

from telemetry import Frame, decode
from voice_alerts import CLIPS, VoiceAlerts, CRITICAL, voice_assets


class TestVoice(unittest.TestCase):
    def setUp(self):
        self.v = VoiceAlerts()
        self.audio = Mock()
        self.audio.clips = {("aegis", name): name for name in CLIPS}
        for pack in ("anvil", "kruger", "origin", "drake"):
            self.audio.clips.update({(pack, name): pack.title() + " " + name for name in CLIPS})
        self.audio.voice.get_busy.return_value = False
        self.frame = Frame()
        self.state = self.frame.vehicle.state
        self.state.class_name = "AEGS_Gladius"
        self.state.power.powerplants = True
        self.flare = self.frame.weapons.countermeasures.add(type=1, amount=8)
        self.noise = self.frame.weapons.countermeasures.add(type=2, amount=3)

    def send(self, shield, now=0, volume=0.3, threshold=CRITICAL):
        if shield is None:
            self.state.ClearField("shields")
        else:
            self.state.shields.level = shield
        frame = decode(self.frame.SerializeToString())
        self.v.update(frame, [5, 1], now, threshold)
        self.v.pump(self.audio, volume, now)
        return [c.args[0] for c in self.audio.voice.play.call_args_list]

    def test_boost_crossing_and_recharge(self):
        boost = self.state.flight.instruments.boost
        for n in (.80, .25, .30, .24, .39, .25, .40, 0, .39, .24):
            boost.reserves = n
            self.send(1)
        self.assertEqual(self.send(1), ["BOOST LOW", "BOOST LOW"])

    def test_boost_missing_invalid_power_and_ship_change(self):
        instruments = self.state.flight.instruments
        for n in (None, float("nan"), -1, 1.2):
            instruments.boost.reserves = .8
            self.send(1)
            if n is None:
                instruments.ClearField("boost")
            else:
                instruments.boost.reserves = n
            self.send(1)
            instruments.boost.reserves = .1
            self.assertEqual(self.send(1), [])
        for ship, power, reserve in [
            ("AEGS_Gladius", True, 1), ("AEGS_Gladius", False, 0),
            ("AEGS_Gladius", True, 0), ("AEGS_Gladius", True, 1),
            ("ANVL_Arrow", True, .1), ("MISC_Freelancer", True, .9),
            ("MISC_Freelancer", True, .1),
        ]:
            self.state.class_name = ship
            self.state.power.powerplants = power
            instruments.boost.reserves = reserve
            self.assertEqual(self.send(1), [])

    def test_boost_waits_for_shield_and_cancels_on_recharge(self):
        boost = self.state.flight.instruments.boost
        boost.reserves = .9
        self.send(1)
        boost.reserves = .2
        self.assertEqual(self.send(0), ["SHIELD DOWN"])
        self.assertIn("BOOST", self.v.pending)
        boost.reserves = .5
        self.assertEqual(self.send(0), ["SHIELD DOWN"])
        self.assertNotIn("BOOST", self.v.pending)

    def test_crossing_and_recovery(self):
        for level in (1, CRITICAL, 0.26, 0.24, 0, 0, 0.01, 0, 0.12, 0.8):
            self.send(level)
        self.assertEqual(self.send(0.1), ["SHIELD CRITICAL", "SHIELD DOWN", "SHIELD CRITICAL"])
        self.audio.voice.set_volume.assert_called_with(0.3)

    def test_missing_nav_power_and_ship(self):
        for level in (0, 1, None, 0, 1):
            self.assertEqual(self.send(level), [])
        self.state.master_mode.mode = 1
        self.assertEqual(self.send(0), [])
        self.state.master_mode.mode = 2
        self.send(1)
        self.state.power.powerplants = False
        self.assertEqual(self.send(0), [])
        self.state.power.powerplants = True
        self.assertEqual(self.send(0), [])
        self.send(1)
        self.state.class_name = "AEGS_Sabre"
        self.assertEqual(self.send(0), [])

    def test_down_preempts_critical_and_mute_does_not_replay(self):
        self.send(1)
        self.send(0.1)
        self.audio.voice.get_busy.return_value = True
        self.assertEqual(self.send(0), ["SHIELD CRITICAL", "SHIELD DOWN"])
        self.send(1)
        self.send(0, volume=0)
        self.assertEqual(self.send(0), ["SHIELD CRITICAL", "SHIELD DOWN"])

    def test_ammo_and_priority(self):
        self.send(1)
        self.flare.amount = 6
        self.assertEqual(self.send(1), [])
        self.noise.amount = 1
        self.assertEqual(self.send(1), ["NOISE LOW"])
        self.flare.amount = self.noise.amount = 0
        self.assertEqual(self.send(0), ["NOISE LOW", "SHIELD DOWN"])
        self.send(0)
        self.assertEqual(self.send(0), ["NOISE LOW", "SHIELD DOWN", "FLARE OUT", "NOISE OUT"])

    def test_flare_threshold_and_direct_depletion(self):
        self.send(1)
        self.flare.amount = 5
        self.send(1)
        self.flare.amount = 1
        self.assertEqual(self.send(1), ["FLARE LOW"])
        self.flare.amount = 8
        self.send(1)
        self.flare.amount = 0
        self.assertEqual(self.send(1), ["FLARE LOW", "FLARE OUT"])

    def test_no_stale_calls(self):
        self.send(1)
        self.noise.amount = 1
        self.send(0)
        self.assertEqual(self.send(0, now=7), ["SHIELD DOWN"])

    def test_custom_threshold_and_edit(self):
        self.send(0.35)
        self.assertEqual(self.send(0.35, threshold=.40), [])
        self.send(.50, threshold=.40)
        self.assertEqual(self.send(.40, threshold=.40), ["SHIELD CRITICAL"])
        self.send(.60, threshold=0)
        self.send(.01, threshold=0)
        self.assertEqual(self.send(0, threshold=0), ["SHIELD CRITICAL", "SHIELD DOWN"])

    def test_switch_manufacturer(self):
        self.send(1)
        self.noise.amount = 1
        self.send(0.1)
        self.audio.voice.get_busy.return_value = True
        self.state.class_name = "MISC_Freelancer"
        self.state.manufacturer = "MISC"
        self.send(1)
        self.audio.voice.stop.assert_called_once()
        self.assertFalse(self.v.pending)
        self.noise.amount = 0
        self.assertEqual(self.send(0), ["SHIELD CRITICAL"])
        self.state.class_name = "Gladius"
        self.state.manufacturer = "Aegis Dynamics"
        self.send(1)
        self.assertEqual(self.send(0), ["SHIELD CRITICAL", "SHIELD DOWN"])

    def test_class_and_manufacturer(self):
        for ship, maker, expected in [
            ("ANVL_Lightning_F8C", "", "Anvil"),
            ("Arrow", "Anvil Aerospace", "Anvil"),
            ("KRIG_L21_Wolf", "", "Kruger"),
            ("Wolf", "Kruger Intergalactic", "Kruger"),
            ("ORIG_300i", "Drake Interplanetary", "Origin"),
            ("600i", "Origin Jumpworks", "Origin"),
            ("DRAK_Cutlass_Black", "Origin Jumpworks", "Drake"),
            ("Corsair", "Drake Interplanetary", "Drake"),
            ("GLSN_Shiv", "", "Drake"),
            ("GLSN_Basher", "Anvil Aerospace", "Drake"),
            ("Shiv", "Grey’s Market", "Drake"),
            ("Basher", "Greys Market", "Drake"),
        ]:
            with self.subTest(ship=ship):
                self.audio.voice.reset_mock()
                self.state.class_name = ship
                self.state.manufacturer = maker
                self.flare.amount, self.noise.amount = 8, 3
                self.send(1)
                self.send(.2)
                self.send(0)
                self.flare.amount = 5
                self.send(.8)
                self.flare.amount = 0
                self.send(.8)
                self.noise.amount = 1
                self.send(.8)
                self.state.flight.instruments.boost.reserves = 1
                self.send(.8)
                self.state.flight.instruments.boost.reserves = .25
                self.send(.8)
                self.noise.amount = 0
                self.assertCountEqual(self.send(.8), [expected + " " + name for name in CLIPS])

    def test_direct_pack_switch(self):
        self.send(1)
        self.noise.amount = 1
        self.send(.1)
        self.audio.voice.get_busy.return_value = True
        self.state.class_name = "ANVL_Arrow"
        self.state.manufacturer = "Aegis Dynamics"
        self.send(1)
        self.audio.voice.stop.assert_called_once()
        self.assertFalse(self.v.pending)
        self.audio.voice.get_busy.return_value = False
        self.assertEqual(self.send(0), ["SHIELD CRITICAL", "Anvil SHIELD DOWN"])
        self.state.class_name = "KRIG_L21_Wolf"
        self.send(1)
        self.assertEqual(self.send(0)[-1], "Kruger SHIELD DOWN")
        self.state.class_name = "AEGS_Gladius"
        self.send(1)
        self.assertEqual(self.send(0)[-1], "SHIELD DOWN")

    def test_missing_clip_is_silent(self):
        self.state.class_name = "ANVL_Arrow"
        del self.audio.clips["anvil", "SHIELD DOWN"]
        self.send(1)
        self.assertEqual(self.send(0), [])

    def test_assets(self):
        assets = dict(voice_assets())
        self.assertEqual(len(assets), 35)
        self.assertEqual(len(list(voice_assets())), 35)
        for relative in assets.values():
            path = Path(__file__).resolve().parents[1] / relative
            self.assertGreater(path.stat().st_size, 0)
