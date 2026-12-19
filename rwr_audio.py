import os
from pathlib import Path
import numpy as np


def brand(ship, manufacturer):
    for code, name in [("ANVL", "Anvil"), ("AEGS", "Aegis")]:
        if ship.upper().startswith(code + "_") or name.lower() in manufacturer.lower():
            return name
    return "Default"


def tone(fast):
    # Whole cycles with a short envelope to avoid clicks at frequency changes.
    length = 4000 if fast else 12000
    t = np.arange(length) / 48000
    envelope = np.clip(np.minimum(t, t[-1] - t) / 0.003, 0, 1)

    def note(freq):
        p = 2 * np.pi * freq * t
        return envelope * (np.sin(p) + 0.18 * np.sin(3 * p))

    samples = np.concatenate([note(561), note(425)])
    return np.repeat((samples * 10500).astype("<i2"), 2).tobytes()


class Audio:
    def __init__(self, folder):
        os.environ.setdefault("PYGAME_HIDE_SUPPORT_PROMPT", "1")
        from pygame import mixer

        mixer.init(48000, -16, 2, 512, allowedchanges=0)
        self.beep, self.speech = mixer.Channel(0), mixer.Channel(1)
        self.tones = {
            key: mixer.Sound(buffer=tone(key == "Inbound"))
            for key in ("Lock", "Inbound")
        }
        self.voices = {}
        for key in ("Anvil", "Aegis", "Default"):
            path = Path(folder, "voices", key + ".wav")
            if path.is_file():
                try:
                    self.voices[key] = mixer.Sound(str(path))
                except Exception:
                    pass

    def stop(self):
        self.beep.stop()
        self.speech.stop()

    def play(self, alert, voice, mode, volume):
        self.stop()
        if alert == "Silent":
            return ""
        clip = self.voices.get(voice) or self.voices.get("Default")
        self.beep.set_volume(volume)
        self.speech.set_volume(volume)
        if mode != "Voice" or alert == "Lock" or clip is None:
            self.beep.play(self.tones[alert], loops=-1)
        if alert == "Inbound" and mode != "Tones":
            if clip is None:
                return "No matching WAV • using tone"
            self.speech.play(clip)
        return ""
