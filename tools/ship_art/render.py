"""Build-time renderer. Serve only local inputs to a disposable Chromium page."""
import base64
import io
from pathlib import Path
from PIL import Image
from playwright.sync_api import sync_playwright


class Renderer:
    def __init__(self, chromium=None):
        self.bundle = Path(__file__).with_name('scene.bundle.js').read_bytes()
        self.engine = sync_playwright().start()
        self.browser = self.engine.chromium.launch(executable_path=chromium,
            args=['--enable-unsafe-swiftshader', '--use-angle=swiftshader'])
        self.page = None
        self.count = 0

    def route(self, route):
        url = route.request.url
        if url == 'https://render.invalid/':
            route.fulfill(content_type='text/html', body='<script src="/scene.js"></script>')
        elif url == 'https://render.invalid/scene.js':
            route.fulfill(content_type='text/javascript', body=self.bundle)
        elif url in ('https://render.invalid/draco_decoder.wasm', 'https://render.invalid/draco_wasm_wrapper.js'):
            root = Path(__file__).parent / 'node_modules/three/examples/jsm/libs/draco/gltf'
            route.fulfill(path=root / url.rsplit('/', 1)[1])
        elif url == 'https://render.invalid/ship.glb':
            route.fulfill(content_type='model/gltf-binary', body=self.model,
                          headers={'Cache-Control': 'no-store'})
        else:
            route.abort()

    def draw(self, path):
        # Big hulls can fill the renderer process on software-only build machines.
        for attempt in range(2):
            try:
                return self._render(path)
            except Exception:
                if attempt:
                    raise

    def _render(self, path):
        self.model = path.read_bytes()
        large = len(self.model) >= 24 * 1024 * 1024
        try:
            if self.page is None or large or self.count % 12 == 0:
                if self.page:
                    self.page.close()
                self.page = self.browser.new_page()
                self.page.route('**/*', self.route)
                self.page.goto('https://render.invalid/')
            self.count += 1
            encoded = self.page.evaluate("""() => Promise.race([window.drawShip(),
                new Promise((_,reject) => setTimeout(() => reject(Error('Render timeout')),90000))])""")
            raw = base64.b64decode(encoded)
            with Image.open(io.BytesIO(raw)) as image:
                if image.format != 'WEBP' or not image.getbbox() or image.size != (640,460):
                    raise ValueError('Invalid render')
            return raw
        except Exception:
            if self.page:
                self.page.close()
                self.page = None
            raise
        finally:
            self.model = None
            if large and self.page:
                self.page.close()
                self.page = None

    def close(self):
        self.browser.close()
        self.engine.stop()
