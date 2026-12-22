"""Local Orbit Glass dashboard. The existing Tk loop owns telemetry, dialogs and HUD."""

import json
from collections import deque
import tempfile
import sys
import time
import tkinter as tk
from pathlib import Path

from telemetry import STATES
from ship_art import PACK, ShipArt

HOST = "orbit.example"
PAGE = f"https://{HOST}/orbit.html"

MAPPINGS = ("Major steady", "Major flashing")
SOUNDS = ("Lock", "Inbound", "Advisory", "Silent")
LIMITS = ("Flare low", "Noise low", "Shield critical", "Altitude", "Pull Up", "Boost low")
POSITIONS = ("center-high", "center-left", "center", "center-right", "center-low")
PREVIEWS = ("FLARE", "FLARE LOW", "FLARE OUT", "NOISE LOW", "NOISE OUT")


def valid(n, maximum):
    return type(n) is int and 0 <= n <= maximum


def dispatch(app, message):
    """Only the packaged page can send commands. Never expose arbitrary Python methods."""
    if not isinstance(message, dict):
        return
    key, value = message.get("action"), message.get("value")
    r = app.rwr
    if key in ("tone", "limit"):
        if not isinstance(value, list) or len(value) != 2:
            return
        i, n = value
        if key == "tone" and valid(i, len(MAPPINGS) - 1) and valid(n, 3):
            r.values[MAPPINGS[i]].set(SOUNDS[n])
        elif (key == "limit" and valid(i, 5) and valid(n, (100, 100, 99, 5000, 10, 50)[i])
              and (i != 5 or n >= 25)
              and (i != 3 or n % 25 == 0)):
            r.values[LIMITS[i]].set(str(n))
        else:
            return
        r.save()
    elif key == "radar" and type(value) is bool:
        r.set_radar(value)
    elif key == "pullUpPreview":
        r.play_altitude(preview=True, pull_up=True)
    elif key == "altitudePreview":
        r.play_altitude(preview=True)
    elif key == "chirp":
        r.chirp()
    elif key == "volume" and valid(value, 100):
        r.vol.set(value)
        r.save()
    elif key == "hud" and type(value) is bool and value != r.hud_enabled:
        r.toggle_hud()
    elif key == "play" and valid(value, 3):
        r.test(SOUNDS[value])
    elif key == "stop":
        r.test("Silent")
    elif key == "preview" and valid(value, 4):
        if value == 0:
            app.test_flare()
        else:
            r.notify([PREVIEWS[value]])
    elif (
        key == "position"
        and valid(value, 4)
        and app.position_buttons[POSITIONS[value]].cget("state") != "disabled"
    ):
        app.set_overlay_position(POSITIONS[value])
    elif (
        key == "connect"
        and not r.stream
        and isinstance(value, str)
        and len(value) <= 512
    ):
        r.key.delete(0, "end")
        r.key.insert(0, value)
        try:
            r.toggle()
        finally:
            r.key.delete(0, "end")
    elif key == "disconnect" and r.stream:
        r.toggle()
    elif key == "monitor" and app.toggle_btn.cget("state") != "disabled":
        app.toggle_monitoring()
    elif key == "calibrate":
        app.do_calibrate()
    elif key == "reset":
        app.reset_to_defaults()
    elif key == "updates":
        app.updater.open_settings()
    elif key == "folder":
        r.folder_open()
    elif key == "import":
        r.import_tones()
    elif key == "forget":
        r.forget()


def snapshot(app, version):
    r = app.rwr
    ship, maker, misl = r.current[:3]
    counts = r.current[3:5] if len(r.current) >= 5 and ship else (None, None)
    power = "Power unknown"
    if ship and len(r.current) >= 6 and r.current[5] is not None:
        power = "Power on" if r.current[5] else "Power off"

    def text(widget):
        return str(widget.cget("text"))

    return dict(
        ship=ship.partition("_")[2].replace("_", " ") or ship or "No ship",
        maker=f"{maker or 'Vehicle'}   /   {power}",
        radar=r.current[7].replace("_", " ").upper() if len(r.current) >= 8 else "—",
        radarEnabled=r.radar_enabled,
        misl=misl.replace("_", " ").upper(),
        connected=bool(r.stream and misl in STATES),
        running=bool(r.stream),
        counts=[v if v is not None else "—" for v in counts],
        tones=[SOUNDS.index(r.values[k].get()) for k in MAPPINGS],
        low=[int(r.values[k].get()) for k in LIMITS],
        volume=r.vol.get(),
        enabled=r.hud_enabled,
        source=text(r.source),
        note=r.note.get(),
        keyStatus=text(r.key_status),
        feed=text(app.feed_readout),
        log=r.recent_log,
        status=text(app.status_label),
        monitoring=app.monitor_thread is not None,
        calibrated=app.toggle_btn.cget("state") != "disabled",
        reading=app.ring.itemcget(app.ring.number, "text"),
        threshold=text(app.threshold_label),
        position=text(app.position_label),
        updates=text(app.update_status_label),
        version="RWR-X · Advanced Combat Warning System   /   v" + version.removesuffix(".0"),
    )


class Orbit:
    """Attach WebView2 to a child HWND, leaving the managed taskbar window intact."""

    def __init__(self, app, module):
        self.app, self.root, self.module = app, app.root, module
        self.controller = self.core = self.previous = None
        self.ready = self.closed = self.busy = self.painted = False
        self.splash = tk.Label(
            self.root,
            text="RWR-X    /    ADVANCED COMBAT WARNING SYSTEM",
            bg="#041326",
            fg="#90dbff",
            font=("Segoe UI", -19, "bold"),
        )
        self.splash.place(x=0, y=0, relwidth=1, relheight=1)
        self.phase = "initializing WebView2"
        self.events = deque()
        self.next_sync = 0.0
        self.assets = None
        self.deadline = time.monotonic() + 25
        self.panel = tk.Frame(self.root, bg="#041326")
        self.panel.place(x=0, y=30, relwidth=1, relheight=1, height=-30)
        self.splash.lift()
        self.panel.bind("<Configure>", self.resize)
        self.root.after(50, self.start)

    def start(self):
        try:
            import ctypes
            import importlib.util
            import clr

            if getattr(sys, "frozen", False):
                lib = Path(sys._MEIPASS) / "orbit_runtime"
                native = lib
            else:
                lib = Path(importlib.util.find_spec("webview").origin).parent / "lib"
                native = lib / "runtimes" / "win-x64" / "native"
            self.loader = ctypes.WinDLL(str(native / "WebView2Loader.dll"))
            clr.AddReference("System.Drawing")
            clr.AddReference("System.Windows.Forms")
            clr.AddReference(str(lib / "Microsoft.Web.WebView2.Core.dll"))
            from System.Threading import SynchronizationContext
            from System.Windows.Forms import WindowsFormsSynchronizationContext
            from Microsoft.Web.WebView2.Core import CoreWebView2Environment

            # Keep managed continuations on the thread pumping the Windows message queue.
            if SynchronizationContext.Current is None:
                SynchronizationContext.SetSynchronizationContext(
                    WindowsFormsSynchronizationContext()
                )
            cache = str(self.app.rwr.folder / "OrbitWebView")
            self.task = CoreWebView2Environment.CreateAsync(None, cache, None)
            self.wait()
        except Exception as exc:
            self.fallback(exc)

    def wait(self):
        if self.closed:
            return
        try:
            if time.monotonic() > self.deadline:
                raise TimeoutError("WebView2 initialization timed out")
            if self.task.IsCompleted:
                if not hasattr(self, "environment"):
                    from System import IntPtr

                    self.environment = self.task.Result
                    self.task = self.environment.CreateCoreWebView2ControllerAsync(
                        IntPtr(self.panel.winfo_id())
                    )
                else:
                    self.attach(self.task.Result)
                    return
            self.root.after(40, self.wait)
        except Exception as exc:
            self.fallback(exc)

    def attach(self, controller):
        self.controller = controller
        self.core = web = controller.CoreWebView2
        web.Settings.AreDevToolsEnabled = False
        web.Settings.AreDefaultContextMenusEnabled = False
        web.Settings.IsZoomControlEnabled = False
        web.Settings.AreBrowserAcceleratorKeysEnabled = False
        web.Settings.IsWebMessageEnabled = True
        from Microsoft.Web.WebView2.Core import CoreWebView2HostResourceAccessKind

        # Expose only the page and selected assets, never the app or user data directories.
        self.assets = tempfile.TemporaryDirectory(
            prefix="orbit-", ignore_cleanup_errors=True
        )
        html = Path(self.module.bundled_resource("orbit.html")).read_bytes()
        (Path(self.assets.name) / "orbit.html").write_bytes(html)
        planet = Path(self.module.bundled_resource("assets/orbit-planet.png"))
        (Path(self.assets.name) / "planet.png").write_bytes(planet.read_bytes())
        self.ship_art = ShipArt(self.module.bundled_resource(PACK), self.assets.name)
        web.SetVirtualHostNameToFolderMapping(
            HOST, self.assets.name, CoreWebView2HostResourceAccessKind.Deny
        )
        web.NavigationStarting += self.navigation
        web.NavigationCompleted += self.loaded
        web.NewWindowRequested += self.block_popup
        web.WebMessageReceived += self.receive
        web.ProcessFailed += self.failed
        self.resize()
        controller.IsVisible = True
        self.phase = "loading the bundled page"
        self.deadline = time.monotonic() + 25
        web.Navigate(PAGE)
        self.poll()

    def navigation(self, sender, event):
        event.Cancel = self.ready or str(event.Uri) != PAGE

    def loaded(self, sender, event):
        if event.IsSuccess:
            if not self.ready:
                self.phase = "waiting for the page's ready message"
        elif not self.ready:
            self.events.append(
                {
                    "action": "failure",
                    "detail": f"Navigation failed ({event.WebErrorStatus})",
                }
            )

    def block_popup(self, sender, event):
        event.Handled = True

    def failed(self, sender, event):
        self.events.append(
            {
                "action": "failure",
                "detail": f"WebView2 process stopped ({event.ProcessFailedKind})",
            }
        )

    def resize(self, event=None):
        if self.controller is not None and not self.closed:
            from System.Drawing import Rectangle

            self.controller.Bounds = Rectangle(
                0, 0, self.panel.winfo_width(), self.panel.winfo_height()
            )

    def receive(self, sender, event):
        if self.closed or str(event.Source) != PAGE:
            return
        try:
            message = json.loads(event.WebMessageAsJson)
            if isinstance(message, dict):
                # Defer Tk work until outside the WebView2 callback.
                self.events.append(message)
        except (ValueError, TypeError):
            return

    def handle(self, message):
        if self.closed or self.busy:
            return
        if message.get("action") == "failure":
            self.fallback(RuntimeError(message["detail"]))
            return
        if message.get("action") == "scriptError":
            self.fallback(
                RuntimeError(
                    f"Orbit script failed at line {message.get('value')} during {self.phase}"
                )
            )
            return
        if message.get("action") == "ready" and not self.ready:
            try:
                self.show()
            except Exception as exc:
                self.fallback(exc)
            return
        if not self.ready:
            return
        if message.get("action") == "received":
            self.phase = "rendering dashboard controls"
            return
        if message.get("action") == "notesDisplayed":
            self.app.updater.notes.displayed()
            return
        if message.get("action") == "painted":
            self.painted = True
            self.splash.place_forget()
            return
        self.busy = True
        try:
            dispatch(self.app, message)
        except Exception:
            self.app.rwr.note.set("Could not complete that action.")
        finally:
            self.busy = False

    def show(self):
        # Thin native title strip preserves Windows dragging, minimize and resize.
        surface = self.app.glass_surface
        self.bar = bar = tk.Frame(self.root, bg="#041326")
        bar.place(x=0, y=0, relwidth=1, height=30)
        title = tk.Label(
            bar,
            text="   RWR-X    /    ADVANCED COMBAT WARNING SYSTEM     " + self.module.__version__.removesuffix(".0"),
            font=("Segoe UI", -11),
            bg="#041326",
            fg="#90afca",
        )
        title.pack(side="left")
        for widget in (bar, title):
            widget.bind("<ButtonPress-1>", surface.press)
            widget.bind("<B1-Motion>", surface.drag_motion)
            widget.bind("<ButtonRelease-1>", surface.release)
            widget.bind("<Double-Button-1>", lambda e: surface.maximize())
        for title, command in (
            ("×", self.app.on_close),
            ("□", surface.maximize),
            ("—", surface.minimize),
        ):
            tk.Button(
                bar,
                text=title,
                command=command,
                bd=0,
                width=5,
                bg="#041326",
                fg="#badeff",
                activebackground="#144364",
                activeforeground="white",
            ).pack(side="right", fill="y")
        self.panel.place(x=0, y=30, relwidth=1, relheight=1, width=0, height=-30)
        self.panel.lift()
        grip = tk.Label(
            self.root, text="◢", fg="#5981aa", bg="#020913", cursor="sizing"
        )
        grip.place(relx=1, rely=1, anchor="se")
        self.grip = grip
        grip.bind("<ButtonPress-1>", surface.begin_resize)
        grip.bind("<B1-Motion>", surface.drag_motion)
        grip.bind("<ButtonRelease-1>", surface.release)
        self.ready = True
        self.phase = "waiting for the first telemetry snapshot acknowledgement"
        self.sync()
        if surface.active == "Telemetry":
            self.telemetry()

    def telemetry(self):
        if self.ready:
            self.core.PostWebMessageAsJson('{"telemetry":true}')

    def sync(self):
        value = snapshot(self.app, self.module.__version__)
        value["shipArt"] = self.ship_art.select(self.app.rwr.current[0])
        value["shipLabel"] = self.ship_art.display_name
        if value != self.previous:
            # Send the changelog only on first render, never on telemetry refresh.
            if self.previous is None:
                notes = self.app.updater.notes
                payload = dict(value, releaseNotes=notes.text, releaseVersion=notes.version,
                               showNotes=notes.automatic)
            else:
                # A changing capacitor reading shouldn't resend the entire telemetry log.
                payload = {k: v for k, v in value.items() if self.previous.get(k) != v}
            self.core.PostWebMessageAsJson(json.dumps(payload))
            self.previous = value

    def poll(self):
        if self.closed:
            return
        try:
            while self.events and not self.closed:
                self.handle(self.events.popleft())
            if self.closed:
                return
            if not self.painted and time.monotonic() > self.deadline:
                raise TimeoutError(f"Orbit timed out while {self.phase}")
            if self.ready and time.monotonic() >= self.next_sync:
                self.next_sync = time.monotonic() + 0.15
                if self.root.state() == "normal":
                    self.sync()
            self.root.after(40, self.poll)
        except Exception as exc:
            self.fallback(exc)

    def fallback(self, exc):
        print("Orbit unavailable:", type(exc).__name__, str(exc)[:240])
        self.close()
        self.app.rwr.note.set(
            "Using classic dashboard. Check Microsoft Edge WebView2 Runtime."
        )

    def close(self):
        if self.closed:
            return
        self.closed = True
        self.ready = False
        try:
            if self.controller is not None:
                self.controller.Close()
        finally:
            self.events.clear()
            if self.assets is not None:
                self.assets.cleanup()
            for name in ("panel", "bar", "grip", "splash"):
                widget = getattr(self, name, None)
                if widget is not None:
                    widget.destroy()
