import tempfile
import unittest
from unittest.mock import patch, Mock
import game_link as link


class StorageTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = folder.name
        self.file = link._file(self.folder)
        api = Mock()
        api.CryptProtectData.side_effect = lambda data, *args: data[::-1]
        api.CryptUnprotectData.side_effect = lambda data, *args: ("", data[::-1])
        self.api = api
        self.enterContext(patch.dict("sys.modules", win32crypt=api))
        self.write = self.enterContext(patch.object(link, "_save"))
        self.read = self.enterContext(patch.object(link, "_read", return_value=""))

    def test_failure_then_recovery(self):
        self.write.side_effect = OSError()
        self.assertEqual(link.save("dummy-key", self.folder), "Windows DPAPI")
        self.assertNotIn(b"dummy-key", self.file.read_bytes())
        self.assertEqual(link.read(self.folder), "dummy-key")
        self.write.side_effect = None
        self.read.return_value = "updated"
        self.assertEqual(link.save("updated", self.folder), "Credential Manager")
        self.assertFalse(self.file.exists())

    def test_mismatch_then_forget(self):
        link.save("dummy", self.folder)
        self.assertTrue(self.file.exists())
        with patch.object(link, "_forget") as wipe:
            link.forget(self.folder)
            wipe.assert_called_once()
        self.assertFalse(self.file.exists())

    def test_double_failure_redacts(self):
        self.write.side_effect = ValueError("test-secret")
        self.api.CryptUnprotectData.side_effect = ValueError("test-secret")
        with self.assertRaises(link.StorageError) as result:
            link.save("test-secret", self.folder)
        self.assertNotIn("test-secret", str(result.exception))
        self.assertFalse(list(self.file.parent.iterdir()))
