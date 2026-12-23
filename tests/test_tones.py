import io
import tempfile
import unittest
import wave
import zipfile
from pathlib import Path

from rwr_audio import install_pack, load_pack


class TonePackTest(unittest.TestCase):
    def test_valid_install_and_reject_partial_replacement(self):
        with tempfile.TemporaryDirectory() as folder:
            buf = io.BytesIO()
            with wave.open(buf, 'wb') as w:
                w.setparams((1, 2, 48000, 0, 'NONE', ''))
                w.writeframes(b'\x01\x00' * 9600)
            src = Path(folder, 'new.zip')
            with zipfile.ZipFile(src, 'w') as z:
                for name in ('Lock', 'Inbound'):
                    z.writestr('tones/'+name+'.wav', buf.getvalue())
            install_pack(folder, src)
            with zipfile.ZipFile(src,'w') as z:
                z.writestr('tones/Lock.wav', buf.getvalue())
            with self.assertRaises(KeyError):
                install_pack(folder, src)
            _, clips = load_pack(Path(folder, 'RWR-Tones.zip'))
            for key in ('Lock', 'Inbound'):
                self.assertEqual(clips[key], b'\x01\x00'*19200)
