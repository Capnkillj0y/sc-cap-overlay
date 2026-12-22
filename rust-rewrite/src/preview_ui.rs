//! Keep Orbit Glass shared with Python, but omit legacy-only capacitor controls.
pub const HTML: &str = include_str!("../../orbit.html");
pub fn html() -> String {
    HTML.replace("window.chrome.webview", "window.rwrBridge")
        .replace("(x, i) =>\n            '<button class=\"' +", "(x, i) => i === 2 ? '' :\n            '<button class=\"' +")
        .replace("        <div><small>CAP OCR · EXP</small><b id=\"cap\"></b></div>\n", "")
        .replace("grid-template-columns:1.35fr 1.45fr 1fr 1fr 1.35fr", "grid-template-columns:1.35fr 1.45fr 1fr 1fr")
        // Capacitor positioning belongs to the legacy capacitor overlay only.
        .replace("<div class=card><h2>Capacitor position ${experimental}</h2>", "<div class=card hidden style=\"display:none\"><h2>Capacitor position ${experimental}</h2>")
        .replace("const go = (i) => {\n    page = i;", "const go = (i) => {\n    if (i === 2) return;\n    page = i;")
}
