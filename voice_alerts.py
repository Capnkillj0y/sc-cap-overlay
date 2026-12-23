"""One-shot ship voice cues. The missile loop owns its own mixer channel."""

from pathlib import Path

CRITICAL = 0.25
RECOVERY = 0.05
BOOST_RECOVERY = 0.15
PACKS = {
    "AEGS": "aegis", "ANVL": "anvil", "KRIG": "kruger",
    "ORIG": "origin", "DRAK": "drake", "GLSN": "drake",
}
CLIPS = {
    "SHIELD DOWN": "shield_down.mp3",
    "SHIELD CRITICAL": "shield_critical.mp3",
    "FLARE OUT": "flare_out.wav",
    "NOISE OUT": "noise_out.wav",
    "FLARE LOW": "flare_low.wav",
    "NOISE LOW": "noise_low.wav",
    "BOOST LOW": "boost_low.mp3",
}


def voice_pack(ship, maker):
    # Prefer the ship class during transitions when manufacturer data can lag.
    prefix, separator, _ = ship.upper().partition("_")
    if separator and prefix in PACKS:
        return PACKS[prefix]
    name = maker.strip().casefold().split()
    if "".join(c for c in maker.casefold() if c.isalpha()) in ("greysmarket", "greymarket"):
        return "drake"
    if name and name[0] in PACKS.values():
        return name[0]
    return None


class VoiceAlerts:
    def __init__(self):
        self.reset()

    def reset(self):
        self.ship = ""
        self.pack = None
        self.boost_limit = None
        self.boost_armed = False
        self.threshold = None
        self.shield = None
        self.critical = self.down = False
        self.previous = {}
        self.pending = {}
        self.playing = None

    def update_boost(self, reserves, limit, now):
        if reserves is None:
            self.boost_limit = None
            self.boost_armed = False
            self.pending.pop("BOOST", None)
            if self.playing == "BOOST LOW":
                self.playing = None
            return
        # Baseline on first valid sample or a settings change. Allow float32 error.
        low = reserves <= limit + 1e-7
        if limit != self.boost_limit:
            self.boost_limit = limit
            self.boost_armed = not low
            self.pending.pop("BOOST", None)
        elif low and self.boost_armed:
            self.pending["BOOST"] = ("BOOST LOW", now)
            self.boost_armed = False
        elif not low:
            self.pending.pop("BOOST", None)
            if reserves + 1e-7 >= limit + BOOST_RECOVERY:
                self.boost_armed = True

    def update(self, frame, limits, now, threshold=CRITICAL, boost_limit=0.25):
        ship, maker = frame[:2]
        powered = len(frame) >= 6 and frame[5]
        pack = voice_pack(ship, maker) if ship and powered else None
        active = ship if pack else ""
        if active != self.ship or pack != self.pack:
            self.reset()
            self.ship = active
            self.pack = pack
        if not active:
            return
        self.update_boost(frame[11] if len(frame) > 11 else None, boost_limit, now)
        shield = frame[6] if len(frame) > 6 else None
        if self.threshold != threshold:
            # Editing the setting cannot simulate damage or cancel a down event.
            if self.pending.get("SHIELD", (None,))[0] == "SHIELD CRITICAL":
                del self.pending["SHIELD"]
            self.critical = self.shield is not None and self.shield <= threshold + 1e-7
            self.threshold = threshold
        if shield is None:
            if self.playing and self.playing.startswith("SHIELD"):
                self.playing = None
            self.pending.pop("SHIELD", None)
        elif self.shield is None:
            # First sample after entering a ship or NAV establishes a baseline.
            self.critical = shield <= threshold + 1e-7
            self.down = shield == 0
        else:
            if shield + 1e-7 >= min(1.0, threshold + RECOVERY):
                self.critical = False
            if shield >= RECOVERY:
                self.down = False
            if shield == 0 and not self.down:
                self.pending["SHIELD"] = ("SHIELD DOWN", now)
                self.critical = self.down = True
            elif 0 < shield <= threshold + 1e-7 and threshold and not self.critical:
                self.pending["SHIELD"] = ("SHIELD CRITICAL", now)
                self.critical = True
            elif shield > threshold + 1e-7:
                self.pending.pop("SHIELD", None)
        self.shield = shield

        for key, count, limit in zip(("FLARE", "NOISE"), frame[3:5], limits):
            old = self.previous.get(key)
            self.previous[key] = count
            if count is None or old is None or count > old:
                self.pending.pop(key, None)
            elif count < old:
                if count == 0:
                    self.pending[key] = (key + " OUT", now)
                elif count <= limit < old:
                    self.pending[key] = (key + " LOW", now)

    def pump(self, audio, volume, now):
        if not self.ship or not volume:
            self.pending.clear()
            self.playing = None
        if not audio:
            return
        busy = audio.voice.get_busy()
        if busy and self.playing is None:
            audio.voice.stop()
            busy = False
        if not busy:
            self.playing = None
            if not self.pending:
                return
        audio.voice.set_volume(volume)
        if not self.pending:
            return
        for cue in CLIPS:  # priority order
            key = cue.split()[0]
            pending, stamp = self.pending.get(key, (None, None))
            if pending != cue:
                continue
            if now - stamp > 5:
                del self.pending[key]
                continue
            if busy and cue != "SHIELD DOWN" and not (
                self.playing == key + " LOW" and cue == key + " OUT"
            ):
                return
            del self.pending[key]
            if (self.pack, cue) in audio.clips:
                audio.voice.play(audio.clips[self.pack, cue])
                self.playing = cue
                return


def voice_assets():
    for pack in dict.fromkeys(PACKS.values()):
        for cue, filename in CLIPS.items():
            path = Path("assets", pack, filename)
            if pack in ("origin", "drake"):
                path = path.with_suffix(".wav")
            yield (pack, cue), path


def load_clips(mixer):
    sounds = {}
    for key, relative in voice_assets():
        try:
            path = Path(__file__).resolve().parent / relative
            sounds[key] = mixer.Sound(file=str(path))
        except Exception as exc:
            # Never fall back to a different ship's voice.
            print("Voice unavailable:", relative, type(exc).__name__)
    return sounds
