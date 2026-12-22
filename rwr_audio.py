import io
import wave
import zipfile
import tempfile
import os
from pathlib import Path
import numpy as np


def tone(fast):
    # Approximate the measured alternating timbre, with independent harmonic weights.
    length = 3950 if fast else 12800
    t = np.arange(length) / 48000
    envelope = np.clip(np.minimum(t, t[-1] - t) / 0.003, 0, 1)

    def note(freq):
        p = 2 * np.pi * freq * t
        weights = (1, 0.45, 0.32, 0.62) if freq == 561 else (1, 0.45, 0.12, 0.34)
        signal = sum(w * np.sin(n * p) for n, w in zip((1, 3, 5, 7), weights))
        return envelope * signal * 0.129 / np.std(signal)

    samples = np.concatenate([note(561), note(425)])
    return np.repeat((samples * 32767).astype("<i2"), 2).tobytes()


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
        self.live_volume = None
        os.environ.setdefault("PYGAME_HIDE_SUPPORT_PROMPT", "1")
        from pygame import mixer

        mixer.init(48000, -16, 2, 512, allowedchanges=0)
        from voice_alerts import load_clips

        self.beep = mixer.Channel(0)
        self.voice = mixer.Channel(1)
        self.radar = mixer.Channel(2)
        self.altitude = mixer.Channel(3)
        self.altitude_clip = None
        try:
            self.altitude_clip = mixer.Sound(file=str(Path(__file__).resolve().parent / "assets" / "Altitude.wav"))
        except Exception as exc:
            print("Altitude clip unavailable:", type(exc).__name__)
        self.pull_up_clip = None
        try:
            self.pull_up_clip = mixer.Sound(file=str(Path(__file__).resolve().parent / "assets" / "PullUp.wav"))
        except Exception as exc:
            print("Pull Up clip unavailable:", type(exc).__name__)
        self.chirp = None
        try:
            self.chirp = mixer.Sound(file=str(Path(__file__).resolve().parent / "assets" / "Radar-Chirp.wav"))
        except Exception as exc:
            print("Radar clip unavailable:", type(exc).__name__)
        self.clips = load_clips(mixer)
        try:
            _, clips = load_pack(Path(folder, "RWR-Tones.zip"))
            self.source = "Recorded"
        except Exception:
            clips = {k: tone(k == "Inbound") for k in ("Lock", "Inbound")}
            self.source = "Built-in RWR"
        self.tones = {key: mixer.Sound(buffer=pcm) for key, pcm in clips.items()}

    def play_altitude(self, volume):
        if self.altitude_clip is None:
            raise RuntimeError("Altitude clip unavailable")
        if volume > 0:
            self.altitude.set_volume(volume)
            self.altitude.play(self.altitude_clip, loops=0)

    def play_pull_up(self, volume):
        if self.pull_up_clip is None:
            raise RuntimeError("Pull Up clip unavailable")
        if volume > 0:
            # Same channel as Altitude so the more urgent warning replaces it.
            self.altitude.set_volume(volume)
            self.altitude.play(self.pull_up_clip, loops=0)

    def play_radar(self, volume):
        if self.chirp is not None and volume > 0:
            self.radar.set_volume(volume)
            self.radar.play(self.chirp, loops=0)

    def stop(self):
        self.beep.fadeout(8)

    def play(self, alert, volume):
        self.stop()
        if alert != "Silent":
            self.beep.set_volume(volume)
            self.beep.play(self.tones[alert], loops=-1, fade_ms=5)
