import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import Mock, patch
from zipfile import ZipFile

from PIL import Image

from orbit import Orbit
from ship_art import ShipArt, ship_key, PACK, MAX_BYTES

ROOT = Path(__file__).resolve().parents[1]


class TestShipArt(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.art = ShipArt(ROOT / PACK, self.root)

    def test_known_ship_changes_and_on_foot(self):
        for key, label in [('AEGS_Gladius', 'Gladius'), ('ANVL_Arrow', 'Arrow'),
                           ('ANVL_Lightning_F8C', 'F8C Lightning'),
                           ('DRAK_Cutlass_Black', 'Cutlass Black'), ('KRIG_L21_Wolf', 'L-21 Wolf')]:
            self.assertEqual(self.art.select(key), key.lower() + '.webp')
            self.assertEqual(self.art.display_name, label)
        for key in ('', 'AEGS_Gladius_Unknown', 'AEGS_Gladius/../bad', '../orbit', None):
            self.assertFalse(self.art.select(key))
            self.assertEqual(self.art.display_name, '')
        self.assertEqual(len(list(self.root.iterdir())), 5)

    def test_cache_and_exact_variants(self):
        base = self.art.select('AEGS_Gladius')
        variant = self.art.select('AEGS_Gladius_Valiant')
        self.assertNotEqual(variant, base)
        with patch('ship_art.ZipFile', side_effect=AssertionError):
            self.assertEqual(self.art.select('aegs_gladius_valiant'), variant)
            self.assertEqual(self.art.select('AEGS_Gladius'), base)
            self.assertEqual(self.art.display_name, 'Gladius')

    def test_invalid_art_is_nonfatal(self):
        (self.root / 'anvl.zip').write_bytes(b'bad zip')
        with ZipFile(self.root / 'aegs.zip', 'w') as pack:
            pack.writestr('aegs_gladius.webp', b'x' * (MAX_BYTES + 1))
            pack.writestr('aegs_eclipse.webp', b'invalid webp header')
        art = ShipArt(self.root, self.root)
        for key in ('AEGS_Gladius', 'AEGS_Eclipse', 'ANVL_Arrow', 'DRAK_Cutlass_Black'):
            self.assertFalse(art.select(key))
        self.assertFalse(list(self.root.glob('*.webp')))

    def test_pack_matches_coverage(self):
        report = json.loads((ROOT / 'tools/ship_art/coverage.json').read_text(encoding='utf-8'))
        self.assertGreaterEqual(len(report), 229)
        names = []
        for archive in (ROOT / PACK).glob('*.zip'):
            with ZipFile(archive) as pack:
                names.extend(pack.namelist())
        self.assertCountEqual(names, [key + '.webp' for key in report])
        for key, item in report.items():
            with self.subTest(ship=key):
                self.assertEqual(ship_key(key), key)
                url = self.art.select(key)
                self.assertEqual(self.art.display_name, item['name'])
                data = (self.root / url).read_bytes()
                self.assertEqual(hashlib.sha256(data).hexdigest(), item['sha256'])
                with Image.open(self.root / url) as image:
                    self.assertEqual(image.format, 'WEBP')
                    self.assertFalse(image.is_animated)
                    self.assertTrue(image.getbbox())

    def test_no_duplicate_messages_or_stale_ship(self):
        ui = Orbit.__new__(Orbit)
        ui.previous = None
        ui.core = Mock()
        ui.app = Mock()
        ui.module = Mock(__version__='2.4.0')
        ui.app.updater.notes = Mock(text='', version='2.4.0', automatic=False)
        ui.ship_art = self.art
        with patch('orbit.snapshot', side_effect=lambda *_: {}):
            for key in ('AEGS_Gladius', 'AEGS_Gladius', 'ANVL_Arrow', '', ''):
                ui.app.rwr.current = (key, '', 'nominal')
                ui.sync()
        sent = [json.loads(c.args[0]) for c in ui.core.PostWebMessageAsJson.call_args_list]
        self.assertEqual([s['shipArt'] for s in sent], ['aegs_gladius.webp','anvl_arrow.webp',''])
        self.assertEqual([s['shipLabel'] for s in sent], ['Gladius','Arrow',''])
