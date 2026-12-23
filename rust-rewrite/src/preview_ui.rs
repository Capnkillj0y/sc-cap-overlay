//! Share the Orbit Glass design, omitting all legacy-only capacitor controls.
pub const HTML: &str = include_str!("../../orbit.html");

fn transform(source: &str) -> String {
    // Git's Windows checkout may use CRLF. Normalize before matching markup.
    let mut html = source.replace("\r\n", "\n");
    html = html
        .replace(r#""NOISE LOW", "NOISE OUT"].map"#, r#""NOISE LOW", "NOISE OUT", "SHIELD CRITICAL", "SHIELDS DOWN"].map"#)
        .replace("i >= 2 ? '</h3>", "i === 2 ? '</h3><small>Low at</small>' : i >= 2 ? '</h3>")
        .replace(r#""NOISE OUT", "FLARE"][warning]"#, r#""NOISE OUT", "FLARE", "SHIELD CRITICAL", "SHIELDS DOWN"][warning]"#)
        .replace("warning=(warning+1)%5", "warning=(warning+1)%7")
        .replace("warning % 2 ?", "[1,3,4,6].includes(warning) ?")
        .replace("HUD warnings <i>", "Hud Warnings <i>")
        .replace("toggle() +", r#"'<div class="hud-switches">' + toggle() + `<button id="shieldHud" class="toggle" onclick="post('shieldHud',!data.shieldHud)">Shield Alerts <i></i></button></div>` +"#)
        .replace("if (el(\"radarToggle\")) {", r#"if (el("shieldHud")) {
      el("shieldHud").classList.toggle("off", !data.shieldHud);
      el("shieldHud").setAttribute("aria-pressed", String(data.shieldHud));
    }
    if (el("radarToggle")) {"#)
        .replace("  #info {grid-row:3}", r#"  #info {grid-row:3}
  .hud-switches {
    display: flex;
    align-items: center;
    gap: clamp(12px, 2vw, 28px);
    white-space: nowrap;
  }
  #info #updates.waiting {
    flex: 0 0 auto;
    color: #ffb650;
    font-weight: 600;
    line-height: 17px;
    text-align: right;
    letter-spacing: .25px;
    text-shadow: 0 0 12px #ffa00035;
  }
  .overview + #info #updates.waiting {text-align: center}
  #updates.waiting::after {
    content: "Waiting for Star Citizen to close";
    display: block;
    font-size: 12px;
    line-height: 16px;
    font-weight: 400;
    color: #ffcc84;
  }"#)
        .replace("    text(\"misl\",", r#"    el("updates").classList.toggle("waiting", !!data.updateWaiting);
    text("misl","#)
        .replace("window.chrome.webview", "window.rwrBridge")
        // Preserve numeric page IDs for telemetry and HUD navigation.
        .replace("\"Capacitor\",", "null,")
        .replace("(x, i) =>\n            '<button class=\"' +", "(x, i) => x === null ? '' :\n            '<button class=\"' +")
        .replace("const go = (i) => {\n    page = i;", "const go = (i) => {\n    if (navs[i] == null) return;\n    page = i;")
        .replace("x + (i === 2 ? experimental : \"\") +", "x +")
        .replace("navs[page] + (page === 2 ? experimental : \"\") +", "navs[page] +")
        .replace("        <div><small>CAP OCR · EXP</small><b id=\"cap\"></b></div>\n", "")
        .replace("grid-template-columns:1.35fr 1.45fr 1fr 1fr 1.35fr", "grid-template-columns:repeat(4,minmax(0,1fr))")
        .replace("      text(\"cap\", data.monitoring ? data.reading : data.status);\n", "")
        .replace("text(\"monitor\", data.monitoring ? \"Stop CAP OCR\" : \"Start CAP OCR\");", "")
        .replace("<div class=card><h2>Application</h2>", "<div class=card><h2>Weapon capacitor monitoring</h2><p>Awaiting telemetry implementation from CIG.</p></div><div class=card><h2>Application</h2>");

    // Remove the capacitor page body and positioning controls instead of hiding them.
    if let Some(start) = html.find("`<div class=card><h2>Weapon capacitor OCR</h2>") {
        if let Some(end) = html[start..].find("`,\n") {
            html.replace_range(start..start + end + 1, "\"\"");
        }
    }
    if let Some(start) = html.find("<div class=card><h2>Capacitor position ${experimental}</h2>") {
        if let Some(end) = html[start..].find("<div class=card><h2>Test on screen</h2>") {
            html.replace_range(start..start + end, "");
        }
    }
    html
}

pub fn html() -> String {
    transform(HTML)
}

/// Exercise the actual rendered dashboard in the Windows preview smoke tests.
pub fn smoke_html() -> String {
    html().replace(
        "      post(\"painted\");",
        r#"      go(0);
      const tabs = [...main.querySelectorAll(".nav button")].map(el => el.textContent.trim());
      const tiles = [...main.querySelectorAll(".readings > div")];
      if (tabs.join("|") !== "Overview|RWR setup|HUD layout|Telemetry|Settings" ||
          tiles.map(el => el.querySelector("small").textContent.trim()).join("|") !== "Radar|Missile|Flare|Noise" ||
          !tiles.every(el => el.getBoundingClientRect().width > 0 &&
            Math.abs(el.getBoundingClientRect().top - tiles[0].getBoundingClientRect().top) < 1))
        throw new Error("Rust preview overview/navigation regression");
      const oldWaiting = data.updateWaiting;
      data.updateWaiting = true;
      refresh();
      const statusEl = main.querySelector('#updates');
      if (getComputedStyle(statusEl).color !== "rgb(255, 182, 80)" ||
          !getComputedStyle(statusEl, "::after").content.includes("Waiting for Star Citizen to close") ||
          statusEl.offsetHeight > 40) throw new Error("Update waiting status regression");
      data.updateWaiting = oldWaiting;
      refresh();
      if (statusEl.classList.contains("waiting")) throw new Error("Stale update hint");
      go(3);
      if (main.querySelector(".pos")) throw new Error("Legacy capacitor HUD controls present");
      if (!main.textContent.includes("SHIELDS DOWN") || !main.textContent.includes("SHIELD CRITICAL"))
        throw new Error("Missing shield previews");
      go(1);
      const switches = main.querySelectorAll('.hud-switches button');
      if (switches.length !== 2 || switches[0].textContent.trim() !== "Hud Warnings" ||
          switches[1].textContent.trim() !== "Shield Alerts") throw new Error("Missing HUD controls");
      const [leftSwitch, rightSwitch] = [...switches].map(b => b.getBoundingClientRect());
      if (Math.abs(leftSwitch.top - rightSwitch.top) > 1 || leftSwitch.right >= rightSwitch.left ||
          rightSwitch.right > switches[0].parentElement.getBoundingClientRect().right + 1)
        throw new Error("HUD controls must fit on one row");
      post("painted");"#,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_omits_capacitor_in_both_checkout_formats() {
        // Generate both test fixtures from canonical LF, not from the
        // platform's checkout. Otherwise a Windows checkout creates CRCRLF.
        let lf = HTML.replace("\r\n", "\n");
        let crlf = lf.replace("\n", "\r\n");
        assert_eq!(transform(HTML), transform(&lf));
        assert_eq!(transform(&lf), transform(&crlf));
        for source in [lf, crlf] {
            let page = transform(&source);
            for forbidden in [
                "\"Capacitor\",",
                "CAP OCR · EXP",
                "Weapon capacitor OCR</h2>",
                "Capacitor position",
                "Start CAP OCR",
                "Stop CAP OCR",
            ] {
                assert!(!page.contains(forbidden), "Legacy markup: {forbidden}");
            }
            assert!(page.contains("x === null ? ''"));
            assert!(page.contains("if (navs[i] == null) return"));
            assert!(page.contains("grid-template-columns:repeat(4,minmax(0,1fr))"));
            assert!(page.contains("Awaiting telemetry implementation from CIG."));
        }
    }

    #[test]
    fn smoke_checks_the_overview_before_acknowledging_paint() {
        assert!(smoke_html().contains("Rust preview overview/navigation regression"));
    }
}
