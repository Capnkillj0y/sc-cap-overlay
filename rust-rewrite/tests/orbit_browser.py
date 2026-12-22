"""Verify the original Orbit Glass HTML with Rust-produced snapshot messages."""
import argparse
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
import shutil
from playwright.sync_api import sync_playwright

ROOT=Path(__file__).resolve().parents[2]

def run(chromium):
    raw=subprocess.check_output([os.environ.get("CARGO","cargo"),"run","--quiet","--locked","--example","orbit_probe"],cwd=ROOT/"rust-rewrite")
    live,offline=json.loads(raw)
    with TemporaryDirectory() as temp, sync_playwright() as pw:
        folder=Path(temp)
        shutil.copy(ROOT/"orbit.html",folder/"orbit.html")
        shutil.copy(ROOT/"assets/orbit-planet.png",folder/"planet.png")
        browser=pw.chromium.launch(executable_path=chromium,args=["--disable-gpu"])
        try:
            tab=browser.new_page(viewport={"width":1160,"height":750})
            errors=[]
            tab.on("pageerror",lambda e:errors.append(str(e)))
            tab.add_init_script("""
                window.sent = [];
                window.chrome = window.chrome || {};
                window.chrome.webview = {
                  postMessage: msg => sent.push(msg),
                  addEventListener: (_, apply) => window.update = apply
                };
            """)
            tab.goto((folder/"orbit.html").as_uri())
            tab.evaluate("data => update({data})",live)
            assert tab.evaluate("sent.some(e=>e.action==='painted')")
            assert tab.locator("#altLimit").input_value()=="5000 m"
            for name, limit in [("FLARE","10"),("NOISE","2"),("Boost Low","40%")]:
                row=tab.locator(".cm").filter(has=tab.get_by_role("heading",name=name,exact=True))
                assert row.locator("b").inner_text()==limit
                assert row.locator("strong").count()==0
            tab.evaluate("go(0)")
            assert tab.locator("#ship").inner_text()=="Gladius"
            assert tab.locator("#flare").inner_text()=="48"
            assert tab.locator("#noise").inner_text()=="1"
            assert tab.locator("#missile").inner_text()=="MAJOR FLASHING"
            tab.set_viewport_size({"width":1050,"height":900})
            tab.evaluate("data => update({data})",offline)
            assert tab.locator("#flare").inner_text()=="—"
            assert tab.locator("#ship").inner_text()=="No ship"
            for i in range(1,6): tab.evaluate("i=>go(i)",i)
            assert not errors,errors
            assert not tab.evaluate("sent.some(e=>e.action==='scriptError')")
            print("Existing Orbit HTML renders Rust live/offline data, thresholds and all tabs.")
        finally:
            browser.close()

if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("--chromium")
    run(parser.parse_args().chromium)
