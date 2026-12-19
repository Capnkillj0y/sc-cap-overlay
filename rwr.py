import game_link
import datetime
import json
from pathlib import Path
import time
import tkinter as tk
from tkinter import ttk
from telemetry import Stream, STATES, action
from rwr_audio import Audio, install_pack
from countermeasures import Inventory, level


class RWR:
    def __init__(self, app, overlay, folder):
        self.app = app
        self.root = app.root
        self.folder = Path(folder)
        self.overlay_type = overlay
        self.win = self.stream = self.audio = self.overlay = None
        self.current = ("", "", "Offline")
        self.playing = None
        self.until = 0
        self.inventory = Inventory()
        self.alerts = {}
        self.speaker = None
        self.pending = None
        self.paused = False
        self.needs_key = False
        self.game_open = False
        self.last_ok = 0
        self.settings = self.folder / "rwr.json"

    def watch_game(self):
        try:
            active = game_link.running()
            if not active:
                if self.game_open and self.stream:
                    self.close()
                    self.connect.config(text="Connect")
                self.game_open = False
                self.paused = False
                return
            if not self.game_open:
                self.game_open = True
                if not self.paused and not self.stream and not self.needs_key:
                    try:
                        key = game_link.read(self.folder)
                    except Exception:
                        self.app.feed_readout.config(
                            text="KEY UNAVAILABLE • OPEN SETUP"
                        )
                        return
                    if key:
                        if not self.win:
                            self.open()
                            self.win.withdraw()
                        self.start(key, True)
                    else:
                        self.app.feed_readout.config(
                            text="GAME OPEN • ENTER KEY IN SETUP"
                        )
            if self.stream and not self.paused:
                state = self.current[2]
                if state in ("UNAUTHENTICATED", "PERMISSION_DENIED"):
                    self.paused = self.needs_key = True
                    self.pending = None
                    self.close()
                    self.open()
                    self.connect.config(text="Connect")
                    self.note.config(
                        text="Passphrase rejected. Enter a new game passphrase."
                    )
                    self.app.feed_readout.config(text="KEY REJECTED • OPEN SETUP")
                    self.key.focus_set()
                elif time.monotonic() - max(self.last_ok, self.stream.last) > 30:
                    self.app.feed_readout.config(text="CHECK GAME TELEMETRY • RETRYING")
                    self.note.config(
                        text="Game open, no feed. Check Game Telemetry. Retrying…"
                    )
        except Exception:
            self.app.feed_readout.config(text="AUTO CONNECT UNAVAILABLE")
        finally:
            self.root.after(3000, self.watch_game)

    def forget(self):
        try:
            game_link.forget(self.folder)
        except Exception:
            self.note.config(text="Windows could not remove the saved passphrase.")
            return
        self.paused = True
        self.needs_key = False
        self.key.delete(0, "end")
        self.close()
        self.connect.config(text="Connect")
        self.key_status.config(text="Saved key removed")

    def open(self):
        if self.win:
            self.win.deiconify()
            self.win.lift()
            return
        w = self.win = tk.Toplevel(self.root)
        w.title("SC  /  Missile telemetry")
        w.protocol("WM_DELETE_WINDOW", w.withdraw)
        f = ttk.Frame(w, padding=16)
        f.pack(fill="both", expand=True)
        f.columnconfigure(1, weight=1)
        ttk.Label(
            f,
            text="RWR    /    LOCAL TELEMETRY     127.0.0.1:2942",
            font=("Segoe UI", 12, "bold"),
        ).grid(row=0, columnspan=3, sticky="w", pady=6)
        ttk.Label(f, text="Passphrase").grid(row=1, column=0, sticky="w")
        self.key = ttk.Entry(f, show="*", width=27)
        self.key.grid(row=1, column=1, sticky="ew")
        self.connect = ttk.Button(f, text="Connect", command=self.toggle)
        self.connect.grid(row=1, column=2, padx=5)
        self.status = ttk.Label(
            f, text="Offline", font=("Consolas", 10), wraplength=480
        )
        self.status.grid(row=2, columnspan=3, pady=10, sticky="w")
        try:
            prefs = json.loads(self.settings.read_text())
            if not isinstance(prefs, dict):
                prefs = {}
        except (ValueError, OSError):
            prefs = {}
        if prefs.get("Major") == "Silent":
            prefs.setdefault("Major steady", "Silent")
            prefs.setdefault("Major flashing", "Silent")
        self.values = {}
        for row, (label, choices) in enumerate(
            [
                ("Minor", ["Advisory", "Silent", "Lock", "Inbound"]),
                ("Major flashing", ["Inbound", "Lock", "Advisory", "Silent"]),
                ("Major steady", ["Lock", "Inbound", "Advisory", "Silent"]),
                ("Flare low", ["5"] + [str(i) for i in range(101) if i != 5]),
                ("Noise low", ["1", "0"] + [str(i) for i in range(2, 101)]),
            ],
            3,
        ):
            ttk.Label(f, text=label).grid(row=row, column=0, sticky="w")
            var = self.values[label] = tk.StringVar(
                w, value=prefs.get(label) if prefs.get(label) in choices else choices[0]
            )
            box = ttk.Combobox(f, state="readonly", values=choices, textvariable=var)
            box.grid(row=row, column=1, sticky="ew", pady=2)
            box.bind("<<ComboboxSelected>>", self.save)
        ttk.Label(f, text="Volume").grid(row=8, column=0, sticky="w")
        self.vol = tk.IntVar(
            w, value=prefs.get("Volume") if prefs.get("Volume") in range(101) else 35
        )
        scale = tk.Scale(f, from_=0, to=100, variable=self.vol, orient="horizontal")
        scale.grid(row=8, column=1, sticky="ew")
        scale.bind("<ButtonRelease-1>", self.save)
        ttk.Label(
            f, text="Steady = slow tone by default. Lock status is unconfirmed."
        ).grid(row=9, columnspan=3, pady=6)
        for i, k in enumerate(("Lock", "Inbound", "Silent")):
            ttk.Button(
                f,
                text="Stop test" if i == 2 else "Test " + k,
                command=lambda v=k: self.test(v),
            ).grid(row=10, column=i)
        self.note = ttk.Label(
            f, text="Connect for live alerts. Close this panel to keep monitoring."
        )
        self.note.grid(row=11, columnspan=3, pady=6)
        self.log = tk.Listbox(f, height=5, width=65, font=("Consolas", 10))
        self.log.grid(row=12, columnspan=3, sticky="ew")
        ttk.Button(f, text="Open data folder", command=self.folder_open).grid(
            row=13, column=0, pady=6
        )
        self.spoken = tk.BooleanVar(w, value=prefs.get("Spoken", True))
        ttk.Checkbutton(
            f, text="Speak NOISE alerts", variable=self.spoken, command=self.save
        ).grid(row=13, column=1)
        self.counts = {}
        for row, key in enumerate(("FLARE", "NOISE"), 6):
            self.counts[key] = ttk.Label(f, text=key + "  —")
            self.counts[key].grid(row=row, column=2)
        tests = ttk.Frame(f)
        tests.grid(row=15, columnspan=3, pady=6)
        for name in ("FLARE LOW", "FLARE OUT", "NOISE LOW", "NOISE OUT"):
            ttk.Button(tests, text=name, command=lambda n=name: self.notify([n])).pack(
                side="left"
            )

        ttk.Button(f, text="Import tones", command=self.import_tones).grid(
            row=13, column=2
        )
        self.source = ttk.Label(
            f,
            text="Tone source: "
            + (
                "Pack installed"
                if (self.folder / "RWR-Tones.zip").exists()
                else "Built-in RWR"
            ),
        )
        self.source.grid(row=14, columnspan=3)
        self.key_status = ttk.Label(
            f, text="Valid keys are saved for this Windows user"
        )
        self.key_status.grid(row=16, columnspan=2, sticky="w")
        ttk.Button(f, text="Forget key", command=self.forget).grid(row=16, column=2)
        self.root.after(30, self.tick)

    def import_tones(self):
        from tkinter import filedialog, messagebox

        path = filedialog.askopenfilename(
            parent=self.win,
            title="Select RWR-Tones.zip",
            filetypes=[("RWR pack", "*.zip")],
        )
        if not path:
            return
        try:
            install_pack(self.folder, path)
        except Exception:
            messagebox.showerror(
                "Import failed",
                "Select a valid RWR-Tones.zip with Lock and Inbound WAVs.",
                parent=self.win,
            )
            return
        self.reload()

    def folder_open(self):
        import os

        self.folder.mkdir(exist_ok=True, parents=True)
        os.startfile(str(self.folder))

    def reload(self):
        if self.audio:
            self.audio.stop()
        self.playing = None
        self.audio = None
        try:
            self.audio = Audio(self.folder)
            self.source.config(text="Tone source: " + self.audio.source)
            self.note.config(text="Tone pack loaded")
        except Exception:
            self.note.config(text="Audio device unavailable")

    def save(self, event=None):
        data = {k: v.get() for k, v in self.values.items()}
        data["Spoken"] = self.spoken.get()
        data["Volume"] = self.vol.get()
        try:
            self.settings.write_text(json.dumps(data))
        except OSError:
            self.note.config(text="Unable to save preferences")

    def record(self, stamp, frame):
        line = (
            datetime.datetime.fromtimestamp(stamp).isoformat(timespec="milliseconds")
            + "  "
            + " ".join(map(str, frame))
        )
        self.log.insert(0, line)
        self.log.delete(150, "end")
        path = self.folder / "rwr.log"
        try:
            if path.exists() and path.stat().st_size > 1000000:
                path.replace(self.folder / "rwr.old.log")
            with path.open("a", encoding="utf-8") as out:
                print(line, file=out)
        except OSError:
            self.note.config(text="Log unavailable")

    def toggle(self):
        if self.stream:
            self.paused = True
            self.close()
            self.connect.config(text="Connect")
            self.app.refresh_status()
            return
        key = self.key.get().strip()
        if not key or not key.isascii() or not key.isprintable():
            self.note.config(text="Enter your local telemetry passphrase.")
            return
        self.start(key, False)

    def start(self, key, automatic):
        self.paused = False
        self.needs_key = False
        self.pending = None if automatic else key
        self.last_ok = time.monotonic()
        self.key.delete(0, "end")
        self.overlay = self.overlay_type(self.root)
        self.stream = Stream(key)
        self.until = 0
        self.current = ("", "", "Connecting")
        self.connect.config(text="Disconnect")
        self.app.refresh_status()
        self.note.config(text="Telemetry active independently of capacitor monitoring.")

    def clear_calls(self):
        for overlay, job in self.alerts.values():
            self.root.after_cancel(job)
            overlay.destroy()
        self.alerts.clear()
        if self.speaker is not None:
            try:
                self.speaker.Speak("", 3)
            except Exception:
                self.speaker = None

    def notify(self, calls):
        for label in calls:
            key = label.split()[0]
            if key in self.alerts:
                old, job = self.alerts.pop(key)
                self.root.after_cancel(job)
                old.destroy()
            hud = self.overlay_type(self.root, label, 100 if key == "FLARE" else 170)
            hud.set_visible(True)

            def hide(k=key):
                overlay, _ = self.alerts.pop(k)
                overlay.destroy()

            self.alerts[key] = (hud, self.root.after(2200, hide))
        spoken_calls = [c for c in calls if c in ("NOISE LOW", "NOISE OUT")]
        if spoken_calls and self.spoken.get() and self.vol.get():
            try:
                if self.speaker is None:
                    from win32com.client import dynamic

                    self.speaker = dynamic.Dispatch("SAPI.SpVoice")
                    self.speaker.Rate = 2
                self.speaker.Volume = self.vol.get()
                for call in spoken_calls:
                    self.speaker.Speak(call.lower() + ".", 1)
            except Exception:
                self.source.config(
                    text="Windows speech unavailable • HUD alerts active"
                )

    def test(self, state):
        if state == "Silent":
            self.clear_calls()

        self.preview = state
        self.until = 0 if state == "Silent" else time.monotonic() + 4.1

    def tick(self):
        try:
            self.update()
        finally:
            self.root.after(30, self.tick)

    def update(self):
        now = time.monotonic()
        if self.stream:
            while not self.stream.events.empty():
                _, stamp, self.current = self.stream.events.get()
                self.record(stamp, self.current)
            self.stream.check_stall(now)
            last = self.stream.last
            if last and now - last > 1 and self.current[2] in STATES + ("unknown",):
                self.current = ("", "", "Stale feed")
                self.record(time.time(), self.current)
        ship, maker, state = self.current[:3]
        if state in STATES and self.pending:
            try:
                storage = game_link.save(self.pending, self.folder)
                self.key_status.config(text=f"Key saved • {storage}")
            except game_link.StorageError as exc:
                self.key_status.config(text=f"Connected • key not saved ({exc})")
            except Exception as exc:
                self.key_status.config(
                    text=f"Connected • key not saved ({game_link.error_code(exc)})"
                )
            finally:
                self.pending = None
        counts = self.current[3:] if len(self.current) == 5 and ship else (None, None)
        limits = [int(self.values[k].get()) for k in ("Flare low", "Noise low")]
        if self.inventory.ship and self.inventory.ship != ship:
            self.clear_calls()
        calls = self.inventory.update(ship, counts, limits)
        if calls:
            self.notify(calls)
        for key, num, limit in zip(("FLARE", "NOISE"), counts, limits):
            band = level(num, limit)
            text = f"{key}  {num if num is not None else '—'}  {band or ''}"
            if self.counts[key].cget("text") != text:
                self.counts[key].config(text=text)
        label = (
            "RWR LIVE"
            if state in STATES
            else "RWR WAIT" if self.stream else "OPEN RWR SETUP TO CONNECT"
        )
        status = f'{ship or "No ship"}   {maker}   /   {state}'
        if status != getattr(self, "shown", None):
            self.shown = status
            self.status.config(text=status)
            self.app.misl_readout.config(
                text="MISL    " + state.upper().replace("_", " "),
                fg="#ff5858" if state == "major_flashing" else "#39ddeb",
            )
            self.app.feed_readout.config(
                text=(
                    "KEY REJECTED • OPEN SETUP"
                    if self.needs_key
                    else ship[:30] if ship else label
                )
            )
        if counts != getattr(self, "previous_counts", None):
            self.previous_counts = counts
            a, b = ("-" if v is None else str(v) for v in counts)
            self.app.cm_readout.config(text=f"FLARE   {a}       NOISE   {b}")
        alert = action(
            self.current,
            self.values["Minor"].get(),
            self.values["Major flashing"].get(),
            self.values["Major steady"].get(),
        )
        if self.overlay:
            self.overlay.set_visible(alert == "Inbound")
        if alert != "Silent":
            self.until = 0
        elif now < self.until:
            alert = self.preview
        if alert == "Advisory":
            alert = "Inbound"
        signature = (alert, ship)
        if signature != self.playing:
            self.playing = signature
            if self.audio:
                self.audio.stop()
            if alert != "Silent":
                try:
                    if not self.audio:
                        self.audio = Audio(self.folder)
                    self.source.config(text="Tone source: " + self.audio.source)
                    self.audio.play(alert, self.vol.get() / 100)
                    self.note.config(text="Playing " + alert)
                except Exception:
                    self.note.config(
                        text="Audio unavailable. Check Windows playback device."
                    )
            else:
                self.note.config(
                    text=(
                        "Close panel to keep running. Disconnect stops RWR."
                        if self.stream
                        else "Enter passphrase to connect, or test audio offline."
                    )
                )
        if self.audio:
            self.audio.beep.set_volume(self.vol.get() / 100)

    def close(self):
        self.pending = None
        self.clear_calls()
        self.inventory = Inventory()
        self.until = 0
        self.playing = None
        if self.audio:
            self.audio.stop()
        if self.overlay:
            self.overlay.destroy()
            self.overlay = None
        if self.stream:
            self.stream.close()
            self.stream = None
        self.current = ("", "", "Offline")
