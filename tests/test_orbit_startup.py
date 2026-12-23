import unittest
from collections import deque
from unittest.mock import Mock
from orbit import Orbit, PAGE


class OrbitStartupTests(unittest.TestCase):
    def setUp(self):
        self.ui = Orbit.__new__(Orbit)
        self.ui.ready = self.ui.painted = self.ui.closed = self.ui.busy = False
        self.ui.events = deque()
        self.ui.root = Mock()
        self.ui.splash = Mock()
        self.ui.sync = Mock()
        self.ui.deadline = float("inf")
        self.ui.next_sync = 0

    def send(self, name, source=PAGE):
        self.ui.receive(
            None, Mock(Source=source, WebMessageAsJson='{"action":"%s"}' % name)
        )

    def test_navigation_and_bridge_share_one_origin(self):
        for source in (
            "about:blank",
            "https://other.example/orbit.html",
            PAGE + "?extra",
            PAGE,
        ):
            event = Mock(Uri=source)
            self.ui.navigation(None, event)
            self.assertEqual(event.Cancel, source != PAGE)
            self.send("ready", source)
        self.assertEqual(list(self.ui.events), [{"action": "ready"}])
        self.ui.ready = True
        self.ui.navigation(None, event)
        self.assertTrue(event.Cancel)

    def test_render_confirmation_required(self):
        self.ui.ready = True
        self.send("received")
        self.ui.poll()
        self.assertFalse(self.ui.painted)
        self.send("painted")
        self.assertFalse(self.ui.painted)
        self.ui.poll()
        self.assertTrue(self.ui.painted)
        self.ui.splash.place_forget.assert_called_once()

    def test_load_error_is_specific(self):
        self.ui.fallback = Mock()
        self.ui.loaded(None, Mock(IsSuccess=False, WebErrorStatus="FileNotFound"))
        self.ui.poll()
        self.assertIn("FileNotFound", str(self.ui.fallback.call_args.args[0]))
