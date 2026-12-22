RWR-X 3.0 development preview — not a production release

For normal installation, extract the preview artifact and run
RWR-X-3-Preview-Setup.exe. Setup is per-user (no administrator access), in
%LOCALAPPDATA%\Programs\RWR-X 3 Preview, with separate Start Menu and optional
desktop shortcuts. It refuses to replace a newer preview EXE.
Alternatively run RWR-X-3-Preview.exe directly from a separate writable folder.
Assets are embedded and cached locally by version. Microsoft Edge WebView2
Evergreen Runtime is required; setup checks for it and directs you to Microsoft
if it is missing. The Windows preview EXE and setup are unsigned.

This build uses an isolated data folder under LocalAppData: RWR-X 3 Preview.
The first run may copy existing RWR settings, HUD layout and the imported RWR tone ZIP,
without modifying the installed 2.x application. Enter your Star Citizen
telemetry passphrase in Telemetry. The preview saves its own validated key in
Windows Credential Manager.

Test Overview, RWR Setup tone previews, live telemetry alerts, and ship artwork.
Turn off or close v2.x while testing the preview to avoid duplicate warnings.

Test HUD Layout manual overlays, plus live missile and
countermeasure HUD warnings in windowed or borderless mode on your primary
monitor. Verify that the HUD does not intercept clicks or steal focus.
Exclusive fullscreen is not verified.

Settings → Updates checks for a newer v3.x.y-alpha.N prerelease in the RWR-X
repository. The app also checks shortly after startup. Download and restart
require confirmation, and prompts/install are deferred while Star Citizen is
running. The EXE name must stay RWR-X-3-Preview.exe and its folder must be
writable. The old EXE is retained as a .previous file and restored if the
updated app fails its first-paint check. GitHub releases must include the EXE
and its matching .sha256 file; workflow artifacts alone are not releases.

Weapon capacitor monitoring is awaiting telemetry implementation from CIG.
Capacitor OCR and screen capture are deliberately left in the Python version.
Uninstall through Windows Installed Apps. This removes the installed executable,
shortcuts and previous EXE backup, leaving preview settings and saved credentials
intact, along with any failed update diagnostic folders. The legacy Python app,
settings and shortcuts are not modified. To remove credentials, use Forget key
in the preview before uninstalling.

This preview does not have all production settings features.
It is a side-by-side test,
not an upgrade. Actual Windows audio playback and live game behavior require
verification. Do not distribute this as a public release.
