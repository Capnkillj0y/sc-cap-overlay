import game_link
from voice_alerts import VoiceAlerts
import datetime
import json
from pathlib import Path
import time
import tkinter as tk
from telemetry import Stream, STATES, action
from rwr_audio import Audio, install_pack
from countermeasures import Inventory, level


MIN_DESCENT_MPS = 20


def terrain_available(frame):
    # The decoder sets frame[9] only when airborne with gear fully retracted.
    return (len(frame) >= 10 and bool(frame[0]) and frame[5]
            and frame[8] is not None and frame[9])


class AltitudeWarning:
    """Announce one descending AGL crossing, including rising terrain in level flight."""

    def __init__(self):
        self.reset()

    def reset(self):
        self.context = None
        self.armed = False
        self.pending = False

    def update(self, frame, limit):
        if not limit or not terrain_available(frame):
            self.reset()
            return
        height = frame[8]
        context = (frame[0], limit)
        if context != self.context:
            self.context = context
            self.armed = height > limit
            self.pending = False
        elif height > limit:
            self.pending = False
            if height >= limit + max(10, limit * 0.1):
                self.armed = True
        elif self.armed:
            self.armed = False
            self.pending = True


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
        self.voice = VoiceAlerts()
        self.altitude = AltitudeWarning()
        self.altitude_playing = None
        self.pull_up_next = 0
        self.radar_enabled = True
        self.radar_ship = None
        self.radar_locked = False
        self.pending = None
        self.paused = False
        self.needs_key = False
        self.game_open = False
        self.last_ok = 0
        self.hud_enabled = True
        self._recent_log = ""
        self._count_text = {}
        self.settings = self.folder / "rwr.json"

    def watch_game(self):
        try:
            active = game_link.running()
            if not active:
                if self.game_open and self.stream:
                    self.close()
                    self.connect.configure(text="Connect")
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
                            text="KEY UNAVAILABLE • OPEN TELEMETRY"
                        )
                        return
                    if key:
                        self.start(key, True)
                    else:
                        self.app.feed_readout.config(
                            text="GAME OPEN • ENTER KEY IN TELEMETRY"
                        )
            if self.stream and not self.paused:
                state = self.current[2]
                if state in ("UNAUTHENTICATED", "PERMISSION_DENIED"):
                    self.paused = self.needs_key = True
                    self.pending = None
                    self.close()
                    self.open()
                    self.connect.configure(text="Connect")
                    self.note.set("Passphrase rejected. Enter a new game passphrase.")
                    self.app.feed_readout.config(text="KEY REJECTED • OPEN TELEMETRY")
                    self.key.focus_set()
                elif time.monotonic() - max(self.last_ok, self.stream.last) > 30:
                    self.app.feed_readout.config(text="CHECK GAME TELEMETRY • RETRYING")
                    self.note.set("Game open, no feed. Check Game Telemetry. Retrying…")
        except Exception:
            self.app.feed_readout.config(text="AUTO CONNECT UNAVAILABLE")
        finally:
            self.root.after(3000, self.watch_game)

    def forget(self):
        try:
            game_link.forget(self.folder)
        except Exception:
            self.note.set("Windows could not remove the saved passphrase.")
            return
        self.paused = True
        self.needs_key = False
        self.key.delete(0, "end")
        self.close()
        self.connect.configure(text="Connect")
        self.key_status.config(text="Saved key removed")

    def open(self):
        self.app.glass_surface.show("Telemetry")
        if getattr(self.app, "orbit", None):
            self.app.orbit.telemetry()
        self.root.deiconify()
        self.root.lift()
        self.key.focus_set()

    def load_controls(self):
        w = self.win = self.root
        try:
            prefs = json.loads(self.settings.read_text())
            if not isinstance(prefs, dict):
                prefs = {}
        except (ValueError, OSError):
            prefs = {}
        if prefs.get("Major") == "Silent":
            prefs.setdefault("Major steady", "Silent")
            prefs.setdefault("Major flashing", "Silent")
        self.radar_enabled = prefs.get("Radar chirp") is not False
        self.hud_enabled = prefs.get("HUD") is not False
        self.values = {}
        for label, choices in [
            ("Major flashing", ["Inbound", "Lock", "Advisory", "Silent"]),
            ("Major steady", ["Lock", "Inbound", "Advisory", "Silent"]),
            ("Pull Up", [str(i) for i in range(11)]),
            ("Altitude", [str(i) for i in range(0, 5001, 25)]),
            ("Boost low", [str(i) for i in range(25, 51)]),
            ("Shield critical", ["25"] + [str(i) for i in range(100) if i != 25]),
            ("Flare low", ["5"] + [str(i) for i in range(101) if i != 5]),
            ("Noise low", ["1", "0"] + [str(i) for i in range(2, 101)]),
        ]:
            self.values[label] = tk.StringVar(
                w, value=prefs.get(label) if prefs.get(label) in choices else choices[0]
            )
        self.vol = tk.IntVar(
            w, value=prefs.get("Volume") if prefs.get("Volume") in range(101) else 35
        )

    def toggle_hud(self):
        self.hud_enabled = not self.hud_enabled
        self.clear_calls()
        self.inventory = Inventory()
        self.save()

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
            self.audio.altitude.stop()
            self.audio.voice.stop()
            self.audio.radar.stop()
        self.playing = None
        self.audio = None
        try:
            self.audio = Audio(self.folder)
            self.source.config(text="Tone source: " + self.audio.source)
            self.note.set("Tone pack loaded")
        except Exception:
            self.note.set("Audio device unavailable")

    def save(self, event=None):
        data = {k: v.get() for k, v in self.values.items()}
        data["Radar chirp"] = self.radar_enabled
        data["HUD"] = self.hud_enabled
        data["Volume"] = self.vol.get()
        try:
            self.settings.write_text(json.dumps(data))
        except OSError:
            self.note.set("Unable to save preferences")

    @property
    def recent_log(self):
        if self._recent_log is None:
            self._recent_log = "\n".join(self.log.get(0, 49))
        return self._recent_log

    def record(self, stamp, frame):
        line = (
            datetime.datetime.fromtimestamp(stamp).isoformat(timespec="milliseconds")
            + "  "
            + " ".join(map(str, frame))
        )
        self.log.insert(0, line)
        self.log.delete(150, "end")
        self._recent_log = None
        path = self.folder / "rwr.log"
        try:
            if path.exists() and path.stat().st_size > 1000000:
                path.replace(self.folder / "rwr.old.log")
            with path.open("a", encoding="utf-8") as out:
                print(line, file=out)
        except OSError:
            self.note.set("Log unavailable")

    def toggle(self):
        if self.stream:
            self.paused = True
            self.close()
            self.connect.configure(text="Connect")
            self.app.refresh_status()
            return
        key = self.key.get().strip()
        if not key or not key.isascii() or not key.isprintable():
            self.note.set("Enter your local telemetry passphrase.")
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
        self.connect.configure(text="Disconnect")
        self.app.refresh_status()
        self.note.set("Telemetry active independently of capacitor monitoring.")

    def clear_calls(self):
        for overlay, job in self.alerts.values():
            self.root.after_cancel(job)
            overlay.destroy()
        self.alerts.clear()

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

    def set_radar(self, enabled):
        self.radar_enabled = enabled
        if self.audio and not enabled:
            self.audio.radar.stop()
        self.save()

    def radar_edge(self, frame):
        # RADR tracks radar state independently of MISL.
        ship = frame[0] if len(frame) >= 8 and frame[5] else None
        if ship != self.radar_ship:
            self.radar_ship = ship
            self.radar_locked = False
            if self.audio:
                self.audio.radar.stop()
        if not ship:
            return False
        if frame[7] in ("nominal", "off"):
            if frame[7] == "off" and self.radar_locked and self.audio:
                self.audio.radar.stop()
            self.radar_locked = False
        elif frame[7] in ("minor_on", "major_on") and not self.radar_locked:
            self.radar_locked = True
            return self.radar_enabled and frame[2] not in ("major_on", "major_flashing")
        return False

    def chirp(self):
        if self.current[2] in ("major_on", "major_flashing") or not self.vol.get():
            return
        try:
            if not self.audio:
                self.audio = Audio(self.folder)
            self.audio.play_radar(self.vol.get() / 100)
        except Exception:
            self.note.set("Radar audio unavailable.")

    def play_altitude(self, preview=False, pull_up=False):
        if preview and self.pull_up_next:
            return
        volume = self.vol.get() / 100
        if not volume:
            return
        try:
            if not self.audio:
                self.audio = Audio(self.folder)
            if pull_up:
                self.audio.play_pull_up(volume)
            else:
                self.audio.play_altitude(volume)
            context = (self.current[0], None) if pull_up else self.altitude.context
            self.altitude_playing = None if preview else context
        except Exception:
            self.note.set("Altitude audio unavailable.")

    def check_terrain(self, limit, now):
        # Use the most recent sample only. A whole burst can arrive in a UI tick.
        frame = self.current
        self.altitude.update(frame, limit)
        seconds = int(self.values["Pull Up"].get())
        vsi = frame[10] if len(frame) > 10 else None
        urgent = (seconds > 0 and terrain_available(frame)
                  and vsi is not None and vsi <= -MIN_DESCENT_MPS
                  and frame[8] / -vsi <= seconds)

        # Changing the ALT setting must not interrupt an active Pull Up.
        context = (frame[0], None) if urgent else self.altitude.context
        if self.altitude_playing and self.altitude_playing != context:
            if self.audio:
                self.audio.altitude.stop()
            self.altitude_playing = None
            self.pull_up_next = 0

        if urgent:
            self.altitude.pending = False
            if now >= self.pull_up_next:
                self.play_altitude(pull_up=True)
                self.pull_up_next = now + 2
        else:
            self.pull_up_next = 0
            if self.altitude.pending:
                self.altitude.pending = False
                self.play_altitude()

    def test(self, state):
        if state == "Silent":
            if self.audio:
                self.audio.radar.stop()
                self.audio.altitude.stop()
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
        pending_radar_ship = None
        altitude_limit = int(self.values["Altitude"].get())
        boost_limit = int(self.values["Boost low"].get()) / 100
        critical = int(self.values["Shield critical"].get()) / 100
        limits = [int(self.values[k].get()) for k in ("Flare low", "Noise low")]
        if self.stream:
            while not self.stream.events.empty():
                received, stamp, frame = self.stream.events.get()
                # Shield recharge and altitude change continuously. Keep disk logs to status changes.
                if frame[:6] != self.current[:6] or frame[7:8] != self.current[7:8]:
                    self.record(stamp, frame[:6] + (("RADR=" + frame[7],) if len(frame) >= 8 else ()))
                self.current = frame
                if now - received <= 1:
                    self.altitude.update(frame, altitude_limit)
                    if self.radar_edge(frame):
                        pending_radar_ship = self.radar_ship
                    if not self.radar_locked or frame[2] in ("major_on", "major_flashing"):
                        pending_radar_ship = None
                    self.voice.update(frame, limits, received, critical, boost_limit)
                else:
                    # Keep stale flight instruments out of the per-tick impact check.
                    self.current = frame[:8]
                    self.altitude.reset()
                    self.voice.reset()
                    pending_radar_ship = None
                    self.radar_edge(("", "", "Offline"))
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
        counts = self.current[3:5] if len(self.current) >= 5 and ship else (None, None)
        powered = len(self.current) >= 6 and self.current[5]
        active_ship = ship if powered and self.hud_enabled else ""
        if self.inventory.ship and self.inventory.ship != active_ship:
            self.clear_calls()
        calls = self.inventory.update(active_ship, counts, limits)
        if calls:
            self.notify(calls)
        for key, num, limit in zip(("FLARE", "NOISE"), counts, limits):
            band = level(num, limit) if powered else None
            text = f"{key}  {num if num is not None else '—'}  {band or ''}"
            if self._count_text.get(key) != text:
                self.counts[key].config(text=text)
                self._count_text[key] = text
        label = (
            "CONNECTED"
            if state in STATES
            else "RWR WAIT" if self.stream else "OPEN TELEMETRY TO CONNECT"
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
                    "KEY REJECTED • OPEN TELEMETRY"
                    if self.needs_key
                    else (
                        f"{ship[:28]}   /   {maker[:21]}    •    CONNECTED"
                        if ship and state in STATES
                        else label
                    )
                )
            )
        if counts != getattr(self, "previous_counts", None):
            self.previous_counts = counts
            a, b = ("-" if v is None else str(v) for v in counts)
            self.app.cm_readout.config(text=f"FLARE   {a}       NOISE   {b}")
        alert = action(
            self.current,
            flashing=self.values["Major flashing"].get(),
            steady=self.values["Major steady"].get(),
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
                    self.note.set("Playing " + alert)
                except Exception:
                    self.note.set("Audio unavailable. Check Windows playback device.")
            else:
                self.note.set(
                    (
                        "Monitoring active across all pages."
                        if self.stream
                        else "Enter passphrase to connect, or test audio offline."
                    )
                )
        self.check_terrain(altitude_limit, now)
        edge = self.radar_edge(self.current)
        if alert != "Silent" or state in ("major_on", "major_flashing"):
            if self.audio and self.audio.radar.get_busy():
                self.audio.radar.stop()
        elif self.radar_locked and (edge or pending_radar_ship == ship):
            self.chirp()
        volume = self.vol.get() / 100
        if self.audio and self.audio.live_volume != volume:
            self.audio.altitude.set_volume(volume)
            self.audio.beep.set_volume(volume)
            self.audio.radar.set_volume(volume)
            self.audio.live_volume = volume
        self.voice.update(self.current, limits, now, critical, boost_limit)
        try:
            if self.voice.pending and volume and not self.audio:
                self.audio = Audio(self.folder)
                self.source.config(text="Tone source: " + self.audio.source)
            self.voice.pump(self.audio, volume, now)
        except Exception as exc:
            self.voice.pending.clear()
            print("Voice playback unavailable:", type(exc).__name__)

    def close(self):
        self.pending = None
        self.voice.reset()
        self.altitude.reset()
        self.altitude_playing = None
        self.pull_up_next = 0
        self.radar_ship = None
        self.radar_locked = False
        self.clear_calls()
        self.inventory = Inventory()
        self.until = 0
        self.playing = None
        if self.audio:
            self.audio.stop()
            self.audio.voice.stop()
            self.audio.altitude.stop()
            self.audio.radar.stop()
        if self.overlay:
            self.overlay.destroy()
            self.overlay = None
        if self.stream:
            self.stream.close()
            self.stream = None
        self.current = ("", "", "Offline")
