"""Read a single pre-rendered Orbit image on ship changes. No runtime network or 3D."""
import re
from pathlib import Path
from zipfile import ZipFile, BadZipFile, ZIP_STORED

PACK = 'assets/ship-art'
MAX_BYTES = 512 * 1024


def ship_key(value):
    if isinstance(value, str) and re.fullmatch(r'[A-Za-z0-9]{1,16}_[A-Za-z0-9_]{1,100}', value):
        return value.lower()
    return ''


class ShipArt:
    def __init__(self, pack, folder):
        self.packs = {p.stem: p for p in Path(pack).glob("*.zip")}
        self.folder = Path(folder)
        self.current = None
        self.url = ''
        self.names = {}

    def select(self, identifier):
        key = ship_key(identifier)
        if self.current == key:
            return self.url
        self.current, self.url = key, ''
        if not key:
            return ''
        name = f'{key}.webp'
        target = self.folder / name
        try:
            if not target.is_file():
                with ZipFile(self.packs[key.partition('_')[0]]) as archive:
                    item = archive.getinfo(name)
                    if not 12 < item.file_size <= MAX_BYTES or item.compress_type != ZIP_STORED:
                        return ''
                    image = archive.read(item)
                    label = item.comment.decode('utf-8')
                    if label.isprintable() and 0 < len(label) <= 80:
                        self.names[key] = label
                if image[:4] != b'RIFF' or image[8:12] != b'WEBP':
                    return ''
                temp = target.with_suffix('.tmp')
                temp.write_bytes(image)
                temp.replace(target)
            self.url = name
        except (OSError, KeyError, BadZipFile, RuntimeError, EOFError, ValueError):
            # The telemetry dashboard remains usable even with damaged or missing art.
            pass
        return self.url

    @property
    def display_name(self):
        return self.names.get(self.current, '') if self.url else ''
