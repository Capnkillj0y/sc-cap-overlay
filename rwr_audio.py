import io
import wave
import zipfile
import tempfile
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


def read_pack(data):
    """Only accept short 48 kHz mono PCM clips; never extract archive paths."""
    clips = {}
    with zipfile.ZipFile(io.BytesIO(data)) as z:
        for key in ("Lock", "Inbound"):
            entry = z.getinfo("tones/" + key + ".wav")
            if entry.file_size > 1500000:
                raise ValueError("Clip too large")
            with wave.open(io.BytesIO(z.read(entry)), "rb") as w:
                if (w.getnchannels(), w.getsampwidth(), w.getframerate()) != (
                    1,
                    2,
                    48000,
                ):
                    raise ValueError("Expected mono 16-bit PCM at 48 kHz")
                count = w.getnframes()
                pcm = w.readframes(count)
                if count < 4800 or len(pcm) != 2 * count:
                    raise ValueError("Incomplete clip")
                clips[key] = np.repeat(np.frombuffer(pcm, dtype="<i2"), 2).tobytes()
    return clips


def load_pack(path):
    with Path(path).open("rb") as f:
        data = f.read(4000001)
    if len(data) > 4000000:
        raise ValueError("Pack too large")
    return data, read_pack(data)


def install_pack(folder, source):
    data, _ = load_pack(source)
    with tempfile.NamedTemporaryFile(dir=folder, delete=False) as f:
        temp = Path(f.name)
        f.write(data)
    try:
        temp.replace(Path(folder, "RWR-Tones.zip"))
    finally:
        temp.unlink(missing_ok=True)


class Audio:
    def __init__(self, folder):
        os.environ.setdefault("PYGAME_HIDE_SUPPORT_PROMPT", "1")
        from pygame import mixer

        mixer.init(48000, -16, 2, 512, allowedchanges=0)
        self.beep, self.speech = mixer.Channel(0), mixer.Channel(1)
        try:
            _, clips = load_pack(Path(folder, "RWR-Tones.zip"))
            self.source = "Recorded"
        except Exception:
            clips = {k: tone(k == "Inbound") for k in ("Lock", "Inbound")}
            self.source = "Synth"
        self.tones = {key: mixer.Sound(buffer=pcm) for key, pcm in clips.items()}
        self.voices = {}
        for key in ("Anvil", "Aegis", "Default"):
            path = Path(folder, "voices", key + ".wav")
            if path.is_file():
                try:
                    self.voices[key] = mixer.Sound(str(path))
                except Exception:
                    pass

    def stop(self):
        self.beep.fadeout(8)
        self.speech.stop()

    def play(self, alert, voice, mode, volume):
        self.stop()
        if alert == "Silent":
            return ""
        clip = self.voices.get(voice) or self.voices.get("Default")
        self.beep.set_volume(volume)
        self.speech.set_volume(volume)
        if mode != "Voice" or alert == "Lock" or clip is None:
            self.beep.play(self.tones[alert], loops=-1, fade_ms=5)
        if alert == "Inbound" and mode != "Tones":
            if clip is None:
                return "No matching WAV • using tone"
            self.speech.play(clip)
        return ""
