"""Regenerate the local RWR-X artwork pack. The Windows client never runs this."""
import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import re
import sys
from urllib.parse import urlsplit
from urllib.request import HTTPRedirectHandler, Request, build_opener
from zipfile import ZipFile, ZipInfo

from PIL import Image

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(ROOT))
from ship_art import MAX_BYTES, PACK, ship_key

API = 'https://api.fleetyards.net/v1/models'
LIMIT = 96 * 1024 * 1024


def trusted(url):
    parts = urlsplit(url)
    if parts.scheme != 'https' or parts.netloc not in ('api.fleetyards.net', 'storage.fltyrd.net'):
        raise ValueError('Unexpected FleetYards host')
    return url


class Redirects(HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return super().redirect_request(req, fp, code, msg, headers, trusted(newurl))


def download(url, limit=8 * 1024 * 1024):
    request = Request(trusted(url), headers={'User-Agent': 'RWR-X-art-builder/2.4'})
    with build_opener(Redirects()).open(request, timeout=90) as result:
        data = result.read(limit + 1)
    if len(data) > limit:
        raise ValueError('Download exceeds limit')
    return data


def catalog(cache, offline):
    page = 1
    rows = {}
    while True:
        file = cache / f'p{page}'
        data = file.read_bytes() if offline else download(f'{API}?perPage=100&page={page}')
        result = json.loads(data)
        meta = result['meta']['pagination']
        if page != meta['currentPage'] or page > 100:
            raise ValueError('Invalid pagination')
        if not offline:
            file.write_bytes(data)
        for item in result['items']:
            key = ship_key(item['scIdentifier'])
            if not key or key in rows or not re.fullmatch('[a-z0-9-]+', item['slug']):
                raise ValueError(f'Invalid or duplicate model {key}')
            rows[key] = item
        if page >= meta['totalPages']:
            break
        page += 1
    if not rows or len(rows) != meta['totalCount']:
        raise ValueError('Incomplete catalog')
    return {key: item for key, item in rows.items() if item['inGame']}


def validate(data):
    if not 12 < len(data) <= MAX_BYTES:
        raise ValueError('Invalid artwork size')
    with Image.open(io.BytesIO(data)) as img:
        if img.format != 'WEBP' or img.width > 1024 or img.height > 1024 or img.is_animated:
            raise ValueError('Expected a still WebP')
        if 'A' not in img.getbands() or not img.getbbox() or img.getextrema()[-1] != (0, 255):
            raise ValueError('Expected a visible ship on transparent background')
    return data


def model_file(key, item, cache, offline):
    path = cache / 'models' / (key + '.glb')
    if offline or path.exists():
        return path
    detail = json.loads(download(f"{API}/{item['slug']}"))
    if ship_key(detail['scIdentifier']) != key:
        raise ValueError('Mismatched FleetYards identifier')
    media = detail['media']
    model = media.get('holoTexturedLite') or media.get('holoTextured')
    if not model:
        raise ValueError('No textured model')
    data = download(model['url'], LIMIT)
    if not data.startswith(b'glTF') or len(data) != model['size']:
        raise ValueError('Incomplete GLB')
    path.write_bytes(data)
    return path


def pack(images, items, output):
    output.mkdir(parents=True, exist_ok=True)
    groups = {}
    for key, data in images.items():
        groups.setdefault(key.partition('_')[0], {})[key] = data
    for prefix, group in groups.items():
        write_archive(group, items, output / (prefix + '.zip'))
    for old in output.glob('*.zip'):
        if old.stem not in groups:
            old.unlink()


def write_archive(images, items, output):
    temp = output.with_suffix('.tmp')
    with ZipFile(temp, 'w') as archive:
        for key, data in sorted(images.items()):
            entry = ZipInfo(key + '.webp')
            entry.comment = items[key]['name'].encode('utf-8')
            archive.writestr(entry, validate(data))
    os.replace(temp, output)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--cache', type=Path, default=HERE / '.cache')
    parser.add_argument('--offline', action='store_true', help='Use a cached catalog and models only')
    parser.add_argument('--pack-only', action='store_true', help='Skip rendering and verify local stills')
    parser.add_argument('--allow-fallback', action='store_true', help='Use FleetYards stills for failed models')
    parser.add_argument('--chromium', help='Optional path to Chromium')
    parser.add_argument('--force', action='store_true', help='Redownload and render all models')
    args = parser.parse_args()
    if args.force and (args.offline or args.pack_only):
        parser.error('--force needs a network render')
    cache = args.cache
    renders = ROOT / 'assets/ships'
    for path in (renders, cache / 'models', cache / 'stills'):
        path.mkdir(parents=True, exist_ok=True)
    items = catalog(cache, args.offline)
    renderer = None
    images, report = {}, {}
    try:
        for key, item in sorted(items.items()):
            path = renders / (key + '.webp')
            try:
                if args.force:
                    (cache / 'models' / (key + '.glb')).unlink(missing_ok=True)
                if not args.pack_only and (args.force or not path.exists()):
                    model = model_file(key, item, cache, args.offline)
                    if renderer is None:
                        from render import Renderer
                        renderer = Renderer(args.chromium)
                    path.write_bytes(validate(renderer.draw(model)))
                images[key] = validate(path.read_bytes())
                source = '3D'
            except Exception as error:
                print(key, type(error).__name__, str(error)[:120], flush=True)
                source = 'missing'
                if args.allow_fallback:
                    still = cache / 'stills' / path.name
                    if not still.exists() and not args.offline:
                        still.write_bytes(validate(download(item['media']['angledViewColored']['smallUrl'], MAX_BYTES)))
                    if still.exists():
                        images[key] = validate(still.read_bytes())
                        source = 'FleetYards still'
            report[key] = {'name': item['name'], 'source': source,
                           'sha256': hashlib.sha256(images[key]).hexdigest() if key in images else None}
    finally:
        if renderer:
            renderer.close()
    if len(images) != len(items):
        raise SystemExit(f'{len(items)-len(images)} missing. Existing pack unchanged.')
    pack(images, items, ROOT / PACK)
    (HERE / 'coverage.json').write_text(json.dumps(report, indent=2) + '\n', encoding='utf-8')
    print(f'{len(images)} images, {sum(v["source"] != "3D" for v in report.values())} fallbacks')


if __name__ == '__main__':
    main()
