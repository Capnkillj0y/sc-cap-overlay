import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import Mock

from windows_icons import ICON_NAME, migrate_link


class ShortcutTests(unittest.TestCase):
    def setUp(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        base = Path(folder.name)
        self.exe = base / "Overlay.exe"
        self.source = base / "sc_capacitor.ico"
        self.source.write_bytes(b"orbit")
        self.destination = base / ICON_NAME
        self.link = Mock()
        self.link.GetPath.return_value = (str(self.exe), None)
        self.link.GetIconLocation.return_value = (str(self.exe), 0)

    def migrate(self):
        return migrate_link(self.link, self.exe, self.source, self.destination)

    def test_upgrade(self):
        self.assertTrue(self.migrate())
        self.assertEqual(self.destination.read_bytes(), b"orbit")
        self.link.SetIconLocation.assert_called_once_with(str(self.destination), 0)

    def test_custom_icons_and_other_apps(self):
        for location in [("custom.ico", 0), (str(self.exe), 1)]:
            self.link.GetIconLocation.return_value = location
            self.assertFalse(self.migrate())
        self.link.GetIconLocation.return_value = ("", 0)
        self.link.GetPath.return_value = ("another.exe", None)
        self.assertFalse(self.migrate())
        self.link.SetIconLocation.assert_not_called()
        self.assertFalse(self.destination.exists())

    def test_existing_unrelated_file(self):
        self.destination.write_bytes(b"custom")
        self.assertFalse(self.migrate())
        self.assertEqual(self.destination.read_bytes(), b"custom")
        self.link.SetIconLocation.assert_not_called()
