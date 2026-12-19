import datetime
import json
from pathlib import Path
import time
import tkinter as tk
from tkinter import ttk
from telemetry import Stream, STATES, action
from rwr_audio import Audio, brand, install_pack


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
        self.settings = self.folder / "rwr.json"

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
        self.values = {}
        for row, (label, choices) in enumerate(
            [
                ("Minor", ["Advisory", "Silent", "Lock", "Inbound"]),
                ("Major", ["Advisory", "Silent", "Lock", "Inbound"]),
                ("Audio", ["Tones", "Both", "Voice"]),
                ("Voice", ["Auto", "Anvil", "Aegis", "Default"]),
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
        ttk.Label(f, text="Volume").grid(row=7, column=0, sticky="w")
        self.vol = tk.IntVar(
            w, value=prefs.get("Volume") if prefs.get("Volume") in range(101) else 35
        )
        scale = tk.Scale(f, from_=0, to=100, variable=self.vol, orient="horizontal")
        scale.grid(row=7, column=1, sticky="ew")
        scale.bind("<ButtonRelease-1>", self.save)
        ttk.Label(
            f, text="Advisory = rapid tone only. Lock and launch states are unverified."
        ).grid(row=8, columnspan=3, pady=6)
        for i, k in enumerate(("Lock", "Inbound", "Silent")):
            ttk.Button(
                f,
                text="Stop test" if i == 2 else "Test " + k,
                command=lambda v=k: self.test(v),
            ).grid(row=9, column=i)
        self.note = ttk.Label(
            f, text="Connect for live alerts. Close this panel to keep monitoring."
        )
        self.note.grid(row=10, columnspan=3, pady=6)
        self.log = tk.Listbox(f, height=8, width=65, font=("Consolas", 10))
        self.log.grid(row=11, columnspan=3, sticky="ew")
        ttk.Button(f, text="Open data folder", command=self.folder_open).grid(
            row=12, column=0, pady=6
        )
        ttk.Button(f, text="Reload voices", command=self.reload).grid(row=12, column=1)
        ttk.Button(f, text="Import tones", command=self.import_tones).grid(
            row=12, column=2
        )
        self.source = ttk.Label(
            f,
            text="Tone source: "
            + (
                "Pack installed"
                if (self.folder / "RWR-Tones.zip").exists()
                else "Synth"
            ),
        )
        self.source.grid(row=13, columnspan=3)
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

        (self.folder / "voices").mkdir(exist_ok=True, parents=True)
        os.startfile(str(self.folder))

    def reload(self):
        if self.audio:
            self.audio.stop()
        self.playing = None
        self.audio = None
        try:
            self.audio = Audio(self.folder)
            self.source.config(text="Tone source: " + self.audio.source)
            self.note.config(
                text="Loaded: " + (", ".join(self.audio.voices) or "tones only")
            )
            self.playing = (
                "Silent",
                (
                    brand(*self.current[:2])
                    if self.values["Voice"].get() == "Auto"
                    else self.values["Voice"].get()
                ),
                self.values["Audio"].get(),
                self.current[0],
            )
        except Exception:
            self.note.config(text="Audio device unavailable")

    def save(self, event=None):
        data = {k: v.get() for k, v in self.values.items()}
        data["Volume"] = self.vol.get()
        try:
            self.settings.write_text(json.dumps(data))
        except OSError:
            self.note.config(text="Unable to save preferences")

    def record(self, stamp, frame):
        line = (
            datetime.datetime.fromtimestamp(stamp).isoformat(timespec="milliseconds")
            + "  "
            + " ".join(frame)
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
            self.close()
            self.connect.config(text="Connect")
            self.app.rwr_btn.set_text("TELEMETRY")
            self.app.refresh_status()
            return
        key = self.key.get().strip()
        if not key or not key.isascii() or not key.isprintable():
            self.note.config(text="Enter your local telemetry passphrase.")
            return
        if self.app.missile_thread is not None:
            self.note.config(
                text="Stop monitoring first, connect here, then restart capacitor monitoring."
            )
            return
        self.key.delete(0, "end")
        self.overlay = self.overlay_type(self.root)
        self.stream = Stream(key)
        self.until = 0
        self.current = ("", "", "Connecting")
        self.connect.config(text="Disconnect")
        self.app.refresh_status()
        self.note.config(text="Telemetry active independently of capacitor monitoring.")

    def test(self, state):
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
        ship, maker, state = self.current
        selected = self.values["Voice"].get()
        voice = brand(ship, maker) if selected == "Auto" else selected
        label = (
            "RWR LIVE"
            if state in STATES
            else "RWR WAIT" if self.stream else "TELEMETRY"
        )
        status = f'{ship or "No ship"}   {maker}   /   {state}   /   {voice}'
        if status != getattr(self, "shown", None):
            self.status.config(text=status)
            self.app.rwr_btn.set_text(label)
            self.shown = status
        alert = action(
            self.current, self.values["Minor"].get(), self.values["Major"].get()
        )
        if self.overlay:
            self.overlay.set_visible(alert == "Inbound")
        if alert != "Silent":
            self.until = 0
        elif now < self.until:
            alert = self.preview
        mode = self.values["Audio"].get()
        if alert == "Advisory":
            alert, mode = "Inbound", "Tones"
        signature = (alert, voice, mode, ship)
        if signature != self.playing:
            self.playing = signature
            if self.audio:
                self.audio.stop()
            if alert != "Silent":
                try:
                    if not self.audio:
                        self.audio = Audio(self.folder)
                    self.source.config(text="Tone source: " + self.audio.source)
                    msg = self.audio.play(alert, voice, mode, self.vol.get() / 100)
                    self.note.config(text=msg or "Playing " + alert + " • " + mode)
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
            for ch in (self.audio.beep, self.audio.speech):
                ch.set_volume(self.vol.get() / 100)

    def close(self):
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
