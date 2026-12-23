import sys
import unittest
from unittest.mock import Mock, patch

import orbit_sta


class ApartmentTests(unittest.TestCase):
    @patch.object(sys, "coinit_flags", 0, create=True)
    @patch("orbit_sta.atexit.register")
    def test_sta_and_balanced_shutdown(self, register):
        for result in (0, 1, -2147417850):
            with self.subTest(result=result):
                register.reset_mock()
                ole32 = Mock()
                ole32.CoInitializeEx.return_value = result
                self.assertEqual(orbit_sta.initialize_sta(ole32), result)
                ole32.CoInitializeEx.assert_called_once_with(None, 2)
                self.assertEqual(sys.coinit_flags, 2)
                if result < 0:
                    register.assert_not_called()
                else:
                    register.assert_called_once_with(ole32.CoUninitialize)
