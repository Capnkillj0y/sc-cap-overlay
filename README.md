# SC Capacitor Overlay 1.3.12

## Windows quick start

1. Run the Windows EXE. Open **Telemetry**, enable local telemetry in Star Citizen and connect with your current passphrase. [Telemetry and audio guide](TELEMETRY.md).
2. The telemetry dashboard shows missile state, ship, flares and noise. RWR works without Tesseract or any screen capture. The previous missile scanner and model have been retired. Your previous training files are left untouched.
3. Optional laser capacitor monitoring uses Tesseract OCR. Open **Capacitor** and run Calibrate with a full capacitor, select just the numeric readouts, confirm the threshold and place the alert. Existing calibration carries forward. START CAP OCR and STOP CAP OCR affect only capacitor monitoring.
4. Ctrl+Alt+M toggles capacitor monitoring. Ctrl+Alt+T tests FLARE. Edit bindings on the Capacitor page after calibration.

## Orbit Glass

The Windows x64 app displays its bundled dashboard using Microsoft Edge WebView2. No remote site or local HTTP server is required. If WebView2 fails to start, the classic dashboard opens with the same telemetry and settings. Set `SC_OVERLAY_CLASSIC=1` before launch to select it manually. The central warning is a labeled preview. Actual missile and countermeasure alerts remain separate HUD windows.

## Development

Use Python 3.12 on Windows. Install requirements with `python -m pip install -r requirements.txt`, then run `python sc_capacitor_ocr.py`. Run tests with `python -m unittest discover -s tests`. See [Windows releases](GITHUB_WALKTHROUGH.md) for installer builds and updates.

## Switching ships

The alert threshold is remembered as a fraction of a ship's **full**
capacitor, and the app learns each ship's full value from the HUD itself: a
recharged capacitor stops moving, so a reading that holds still for about 5
seconds *is* that ship's full. Set the alert to 25 on a ship whose full is 75
and it becomes about 8 on a ship whose full is 25 — it no longer flashes LOW
at full charge just because the numbers are smaller.

- **Calibrate with a full capacitor** (the calibration screen reminds you) —
  that records the full value of the ship you set the threshold on.
- When the capacitor numbers disappear for about 8 seconds (leaving or
  entering a ship), it forgets the old ship and re-learns. For the first few
  seconds it uses the highest reading seen so far as a stand-in for "full".
- The **ALERT BELOW** card and the ring gauge show the limit and full value
  actually in force for the ship you're in.
- One ship, or several ships with the same capacitor size: nothing changes —
  the limit is exactly the threshold you set.
- Older config with no saved full value? It learns it from the first steady
  reading and saves it. If that first ship wasn't your usual one, just
  recalibrate.
- Don't want this? Set `"capacitor_autoscale": false` in `config.json` and it
  goes back to a plain fixed threshold. (Recalibrating keeps your choice.)

---

## If something's not reading right

Open the app and click CALIBRATE again — the box-and-threshold step shows
you exactly what number(s) it's picking up before you save, so you'll know
right away if the box needs adjusting.

Two files may appear in the central settings folder for troubleshooting:
- **`app_log.txt`** — general activity log
- **`error_log.txt`** — only appears if something actually crashed

You won't see a black command-prompt window — this app runs quietly in the
background with just its own window.

---


## Previous version notes

## v1.2.4 — Window dragging improvements

- Moves the Windows window directly using signed desktop coordinates, avoiding repeated Tk geometry changes and malformed negative offsets.
- Reuses the existing dashboard artwork and rounded region during position-only changes; resize still updates the layout.
- Retains single-instance protection, normal minimize/restore, and Tactical Clean alerts.

Local checks cover movement flags, cached artwork during moves, and redraw on resize. The Windows CI test also moves the actual window across positive and negative desktop coordinates before checking minimize/restore. Before publishing, test continuous dragging and monitor transitions on Windows; local Linux checks cannot confirm Windows compositor behavior.

## v1.2.3 — Prevent duplicate launches

Only one copy of the updated app can run per Windows login session, even when launched from different folders. A second launch displays an already-running message and exits before loading settings or starting OCR. The updater helper remains exempt. Windows releases the guard when the owning process ends, including after a crash.

Close older builds before installing this release: versions before v1.2.3 do not participate in this guard. Includes the v1.2.2 Tactical Clean alerts and v1.2.1 taskbar changes.

Windows verification: open the app, launch it again (also while minimized), confirm only the original remains. Close it and reopen. Test the regular update flow from this version on the next release.

## v1.2.2 — Tactical Clean alerts

- Bundled Orbitron alert font with crisp dark edging and subtle highlights.
- CAPACITOR LOW is yellow, CAPACITOR EMPTY is orange, and FLARE is red.
- Previous default alert colors upgrade automatically; custom colors, calibration, hotkeys, and positions are preserved.
- Live values, flashing, opacity, and preview controls remain available. Wide text windows expand to prevent clipping.
- Includes the v1.2.1 taskbar fix and existing installer/update support.

Before publishing the draft, check the three alerts over the game, calibration preview, and Windows minimize/restore. The Linux overlay checks passed; Windows behavior must be verified with the built EXE.

# Glass Cockpit · v1.2.2

## Taskbar lifecycle fix in 1.2.1

The main window now stays Windows-managed throughout startup, minimize and
restore. Its custom Glass Cockpit frame is drawn without switching Tk between
normal and override-redirect modes. Removed the repeated native hide/show calls
from Map events. Rounded corners, the Orbit Glass icon, settings and the installer
remain in place.

Validation: 23 local automated tests passed. A Windows-only regression test is
included in the existing GitHub test step; it checks native window styles,
three minimize/restore cycles, stable window identity and calibration hide/show.
The actual Explorer taskbar button still needs manual review on Windows:

1. Start v1.2.1 from the desktop shortcut; confirm its taskbar icon appears immediately.
2. Minimize using the app's minus button; confirm the taskbar icon remains.
3. Click the taskbar icon to restore, then repeat three times.
4. Minimize/restore with the taskbar and check calibration then cancel.
5. Confirm the Orbit Glass icon and rounded Glass Cockpit frame are preserved.
