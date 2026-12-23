"""Exercise the Windows-host bridge and CSP in Chromium, without Windows IPC."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[2]

def run(chromium):
    rust = (ROOT / "rust-rewrite/src/bin/desktop/mod.rs").read_text()
    bridge = re.search(r'const BRIDGE:\s*&str\s*=\s*r#"(.*?)"#;', rust, re.S).group(1)
    csp = re.search(r'const CSP:\s*&str\s*=\s*"(.*?)";', rust).group(1)
    html = subprocess.check_output([os.environ.get("CARGO","cargo"),"run","--quiet","--locked","--example","preview_html"],cwd=ROOT/"rust-rewrite").decode()
    snapshots=json.loads(subprocess.check_output([os.environ.get("CARGO","cargo"),"run","--quiet","--locked","--example","orbit_probe"],cwd=ROOT/"rust-rewrite"))
    for snapshot in snapshots:
        snapshot["hudLayoutAvailable"]=True
        snapshot["position"]="Center Low"
        snapshot["releaseNotes"]="# New\n## Update\n- <script>not HTML</script>"
        snapshot["releaseVersion"]="3.0.0-alpha.1"
        snapshot["showNotes"]=True
    with sync_playwright() as pw:
        browser=pw.chromium.launch(executable_path=chromium,args=["--disable-gpu"])
        try:
            tab=browser.new_page(viewport={"width":1160,"height":750})
            errors=[]
            tab.on("pageerror",lambda e:errors.append(str(e)))
            tab.add_init_script("window.sent=[]; window.chrome=window.chrome||{}; window.chrome.webview={postMessage:raw=>sent.push(JSON.parse(raw))};"+bridge)
            def serve(route):
                url=route.request.url
                if url=="http://rwr.localhost/orbit.html":
                    route.fulfill(body=html,content_type="text/html",headers={"Content-Security-Policy":csp})
                elif url=="http://rwr.localhost/planet.png":
                    route.fulfill(path=ROOT/"assets/orbit-planet.png",content_type="image/png")
                else:
                    route.abort()
            tab.route("**/*",serve)
            tab.goto("http://rwr.localhost/orbit.html")
            assert tab.evaluate("sent.some(m=>m.action==='ready')")
            tab.evaluate("data=>window.__rwrReceive(data)",snapshots[0])
            assert tab.evaluate("sent.some(m=>m.action==='painted')")
            assert tab.locator("#changes").is_visible()
            assert "<script>not HTML</script>" in tab.locator("#changes").inner_text()
            tab.get_by_role("button",name="Continue",exact=True).click()
            assert not tab.get_by_role("button",name="Capacitor",exact=False).count()
            tab.get_by_role("button",name="Preview radar chirp").click()
            assert tab.evaluate("sent.at(-1).action")== "chirp"
            tab.locator(".cm").filter(has=tab.get_by_role("heading",name="FLARE",exact=True)).locator("button").last.click()
            assert tab.evaluate("sent.at(-1)")=={"action":"limit","value":[0,11]}
            tab.evaluate("go(0)")
            assert tab.locator("#flare").inner_text()=="48"
            assert tab.locator(".readings > div > small").all_text_contents()==["Radar","Missile","Flare","Noise"]
            assert tab.evaluate("Array.from(document.querySelectorAll('.readings > div')).every((el, _, tiles) => Math.abs(el.getBoundingClientRect().top - tiles[0].getBoundingClientRect().top) < 1)")
            tab.evaluate("window.__rwrReceive({updates:'Checking for updates'})")
            assert tab.locator("#flare").inner_text()=="48"
            assert tab.locator("#updates").inner_text()=="Checking for updates"
            tab.evaluate("data=>window.__rwrReceive(data)",snapshots[1])
            assert tab.locator("#flare").inner_text()=="—"
            tab.evaluate("go(3)")
            assert not tab.get_by_role("button",name="High",exact=True).is_visible()
            tab.get_by_role("button",name="FLARE LOW",exact=True).click()
            assert tab.evaluate("sent.at(-1)")=={"action":"preview","value":1}
            tab.evaluate("go(5)")
            assert tab.get_by_text("Awaiting telemetry implementation from CIG.",exact=True).is_visible()
            tab.get_by_role("button",name="Updates",exact=True).click()
            assert tab.evaluate("sent.at(-1).action")=="updates"
            assert not errors,errors
            print("Desktop Wry IPC shim, page CSP, threshold action and synthetic live state passed.")
        finally:
            browser.close()

if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("--chromium")
    run(parser.parse_args().chromium)
