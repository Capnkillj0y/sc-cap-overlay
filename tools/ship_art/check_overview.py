"""Optional browser smoke test with synthetic telemetry. No live game or internet required."""
import argparse
import json
from pathlib import Path
import shutil
import sys
from tempfile import TemporaryDirectory

from playwright.sync_api import sync_playwright

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(ROOT))
from ship_art import PACK, ShipArt


def exercise(tab, folder, captures):
    shutil.copyfile(ROOT / 'orbit.html', folder / 'orbit.html')
    shutil.copyfile(ROOT / 'assets/orbit-planet.png', folder / 'planet.png')
    art = ShipArt(ROOT / PACK, folder)
    errors, requests = [], []
    tab.on('pageerror', lambda exc: errors.append(str(exc)))
    tab.on('request', lambda req: requests.append(req.url))
    tab.add_init_script("""
        window.chrome = window.chrome || {};
        window.sent = [];
        window.chrome.webview = {
          postMessage: msg => sent.push(msg),
          addEventListener: (_, apply) => window.update = apply
        };
    """)
    tab.goto((folder / 'orbit.html').as_uri())
    tab.evaluate("""() => {
      window.sample = {
        ship:'No ship', maker:'Vehicle', misl:'NOMINAL', radar:'NOMINAL',
        connected:true, running:true, counts:[24,3], low:[5,1,25,5000,10,25],
        volume:35, enabled:true, tones:[0,1], source:'Recorded', note:'',
        keyStatus:'Key saved', feed:'', log:'', status:'READY', position:'Center Low',
        reading:22, threshold:12, hotkeys:'', version:'2.4.0', updates:'', calibrated:true
      };
      update({data:sample});
      go(0);
    }""")
    tab.evaluate("go(1)")
    rows = tab.locator(".cm h3").all_text_contents()
    flare, noise = (tab.locator(".cm").filter(has=tab.get_by_role("heading", name=name, exact=True))
                    for name in ("FLARE", "NOISE"))
    for counts in (["—", "—"], [22, 3], [0, 0]):
        tab.evaluate("counts => update({data:{counts}})", counts)
        for row, name, limit in ((flare, "FLARE", "5"), (noise, "NOISE", "1")):
            assert row.locator("h3").inner_text() == name
            assert row.locator("small").inner_text().lower() == "low at"
            assert row.locator("b").inner_text() == limit
            assert row.evaluate("el => Array.from(el.children, n => n.tagName)") == ["H3", "SMALL", "DIV"]
    flare.locator("button").last.click()
    assert flare.locator("b").inner_text() == "6"
    assert tab.evaluate("sent.at(-1).value") == [0, 6]
    flare.locator("button").first.click()
    assert flare.locator("b").inner_text() == "5"
    noise.locator("button").last.click()
    assert noise.locator("b").inner_text() == "2"
    assert tab.evaluate("sent.at(-1).value") == [1, 2]
    noise.locator("button").first.click()
    assert noise.locator("b").inner_text() == "1"
    tab.evaluate("go(0)")
    assert tab.locator("#flare").inner_text() == "0"
    assert tab.locator("#noise").inner_text() == "0"
    tab.evaluate("go(1)")
    assert rows[rows.index("Altitude") - 1] == "Boost Low"
    boost = tab.locator(".cm").filter(has_text="Boost Low")
    assert boost.locator("b").inner_text() == "25%"
    boost.locator("button").last.click()
    assert boost.locator("b").inner_text() == "26%"
    assert tab.evaluate("sent.at(-1).value") == [5, 26]
    tab.evaluate("step(5, 30)")
    assert boost.locator("b").inner_text() == "50%"
    tab.evaluate("step(5, -30)")
    assert boost.locator("b").inner_text() == "25%"
    assert tab.locator("#altLimit").input_value() == "5000 m"
    tab.evaluate("go(0)")
    image = tab.locator('#shipArt')
    title = tab.locator('#ship')

    def select(key, maker='Vehicle', wait=True):
        url = art.select(key)
        fields = dict(shipArt=url, shipLabel=art.display_name,
                      ship=key.partition('_')[2] or 'No ship', maker=maker + '  /  Power on')
        tab.evaluate('fields => update({data:{...sample,...fields}})', fields)
        if not url:
            assert image.is_hidden() and not image.get_attribute('src')
        elif wait:
            image.wait_for(state='visible', timeout=5000)
            assert title.inner_text() == art.display_name
            assert image.get_attribute('src') == url
            assert image.evaluate('el => el.naturalWidth > 0')
        return url

    ships = {'AEGS_Gladius':'Aegis Dynamics', 'ANVL_Arrow':'Anvil Aerospace',
             'KRIG_L21_Wolf':'Kruger Intergalactic', 'DRAK_Cutlass_Black':'Drake Interplanetary',
             'ANVL_Lightning_F8C':'Anvil Aerospace', 'ANVL_Hornet_F7CM_Heartseeker':'Anvil Aerospace'}
    for key, maker in ships.items():
        assert select(key, maker)
        if captures:
            captures.mkdir(parents=True, exist_ok=True)
            tab.screenshot(path=captures / (key + '.png'))
        for width, height in [(990,620),(1600,900),(1720,720),(1050,1050),(1160,750)]:
            tab.set_viewport_size(dict(width=width, height=height))
            tab.wait_for_function('Math.abs(document.querySelector("main").getBoundingClientRect().height-innerHeight)<2')
            rect = image.bounding_box()
            heading = title.bounding_box()
            assert rect['y'] + rect['height'] < .55 * height
            assert rect['y'] >= heading['y'] + heading['height'] - 1
            assert title.evaluate('el => el.scrollWidth <= el.clientWidth')

    select('ANVL_Arrow', wait=False)
    select('AEGS_Gladius', wait=False)
    select('')
    select('FAKE_TestShip')
    assert title.inner_text() == 'TestShip'
    select('AEGS_Gladius')
    tab.evaluate("update({data:{counts:[9,1], log:'First event'}})")
    assert tab.locator('#flare').inner_text() == '9'
    assert title.inner_text() == art.display_name
    assert image.is_visible()
    tab.evaluate("go(4); update({data:{reading:'12'}})")
    assert tab.locator('#log').inner_text() == 'First event'
    tab.evaluate("update({data:{log:'New event'}})")
    assert tab.locator('#log').inner_text() == 'New event'
    tab.evaluate("go(0)")
    image.wait_for(state='visible', timeout=5000)
    count = len(requests)
    for _ in range(35):
        select('AEGS_Gladius')
    assert count == len(requests)
    def backdrop():
        return tab.locator('main').evaluate('el => getComputedStyle(el).background')
    overview = backdrop()
    assert 'planet.png' in overview
    for page in [1,2,3,4,5,0]:
        tab.evaluate('n => go(n)', page)
        assert backdrop() == overview
        assert not tab.locator('main .planet, main i[style]').count()
        if captures:
            tab.screenshot(path=captures / f'tab-{page}.png')
    image.wait_for(state='visible', timeout=5000)
    report = json.loads((HERE / 'coverage.json').read_text(encoding='utf-8'))
    for key in report:
        assert select(key), key
    assert not any(url.startswith('http') for url in requests)
    assert not errors, errors
    assert not tab.evaluate('sent.some(x=>x.action==="scriptError")')
    print(f'{len(report)} models, 5 viewport sizes, switching, clear and tab tests passed offline')


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--chromium')
    parser.add_argument('--captures', type=Path)
    args = parser.parse_args()
    with TemporaryDirectory() as temp, sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=args.chromium, args=['--disable-gpu'])
        try:
            exercise(browser.new_page(viewport={'width':1160,'height':750}), Path(temp), args.captures)
        finally:
            browser.close()
