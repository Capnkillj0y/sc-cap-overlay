# RWR-X — Advanced Combat Warning System

**Star Citizen · Windows x64 · v2.1.1**

RWR-X gives fighter pilots audible radar, missile and shield warnings, plus live flare and noise counts. It reads Star Citizen’s local telemetry and keeps monitoring while you switch tabs. Previously called SC Overlay.

[Download the Windows installer](https://github.com/Capnkillj0y/sc-cap-overlay/releases/latest/download/RWR-X-Setup.exe) · [Release notes](https://github.com/Capnkillj0y/sc-cap-overlay/blob/v2.1.1/releases/v2.1.1.md) · [Telemetry and audio guide](https://github.com/Capnkillj0y/sc-cap-overlay/blob/v2.1.1/TELEMETRY.md)

## Get started

1. Run **RWR-X-Setup.exe** from [Releases](https://github.com/Capnkillj0y/sc-cap-overlay/releases/latest). Already installed? Open **Settings → Updates**.
2. In Star Citizen, enable **Game Telemetry** with local access. You can leave **Game Telemetry Actions** off.
3. In RWR-X, open **Telemetry**, paste your game passphrase and select **Connect**. After the first successful connection, RWR-X saves the key for your Windows account.
4. Open **RWR Setup** to preview sounds, adjust volume and set alert thresholds. Use **HUD layout** to test the warnings on your screen.

No screen calibration or OCR is needed for combat warnings.

## What you’ll hear and see

The **F/A-18 Super Hornet** audio is used for the radar chirp and the missile warning tones in the RWR sound pack. Without the pack, RWR-X generates the missile tones. Use the play buttons in **RWR Setup** to preview them before flying.

**Radar Lock** is a standard feature in v2.1.1. With ship power on, you’ll hear one chirp when the radar indicator first enters Minor On or Major On. Going from Minor to Major stays quiet. The next chirp is armed when the indicator returns to Nominal or Off. Missile tones take priority.

| Alert | Default behavior |
| --- | --- |
| Missile Lock | Slow tone when MISL reports `major_on` |
| Missile Inbound | Fast tone and a red **FLARE** prompt when MISL reports `major_flashing` |
| Flare ammo | **LOW** at 5 remaining and **OUT** at zero |
| Noise ammo | **LOW** at 1 remaining and **OUT** at zero |
| Shield health critical | Voice callout when overall shield health drops to 25% or below |
| Shield down | Voice callout at zero shields. A direct drop to zero skips the critical callout. |

RWR-X interprets the game’s radar and missile indicators. A radar chirp alone cannot identify who targeted you, tell friend from foe or rule out radar damage.

### Ship voices and thresholds

Shield, flare and noise callouts use separate **ship-specific voices**. RWR-X automatically selects the **Aegis, Anvil or Kruger** voice pack based on your ship. Other manufacturers keep the standard tones and HUD warnings without borrowing another ship’s voice.

- The first reading sets a baseline. Voice alerts play on subsequent drops. Switching ships clears pending speech.
- Under **RWR Setup → Alert thresholds**, set either ammo limit to zero for depleted warnings only. Powering down clears countermeasure warnings while keeping counts visible.
- Set **Shield critical** from 1% to 99%. Selecting **Off** keeps the Shield Down callout active. Shield alerts are audio only and stay silent in NAV mode.

## Capacitor OCR — Experimental

Optional capacitor monitoring uses Tesseract to read the HUD. Accuracy depends on your ship, lighting, resolution and HUD layout.

1. Fully recharge your weapons capacitor, then open **Capacitor → Calibrate**.
2. Check the detected number before saving. Set **Alert Below** and start monitoring.
3. After switching ships, let the new capacitor fully recharge and hold steady for about five seconds. RWR-X learns the new maximum and scales the warning threshold proportionally.

For example, a threshold of 25 on a ship with 75 capacity becomes about 8 on a ship with 25 capacity. To keep a fixed threshold, set `"capacitor_autoscale": false` in `config.json`.

## Troubleshooting

- **No telemetry** — Check that Star Citizen is running and local telemetry is enabled. RWR-X connects to `127.0.0.1:2942`. If the passphrase changed, disconnect and enter the new one. **Forget key** removes the saved credential.
- **No voice callouts** — Check the manufacturer, ship power and RWR volume. A low reading can appear on the HUD immediately, while speech requires a drop after the first reading.
- **Incorrect capacitor readings** — Recalibrate at full charge and check the preview. Settings and logs are in `%LOCALAPPDATA%\SC Capacitor Overlay`.
- **Dashboard issues** — Orbit Glass uses Microsoft Edge WebView2. If it fails to start, RWR-X opens the classic dashboard. Set `SC_OVERLAY_CLASSIC=1` before launch to use it manually.

## Development

Use the [v2.1.1 source](https://github.com/Capnkillj0y/sc-cap-overlay/tree/v2.1.1) for this version. On Windows with Python 3.12, run these commands from the project folder.

```powershell
python -m pip install -r requirements.txt
python -m unittest discover -s tests
python sc_capacitor_ocr.py
```

See the [Windows release guide](https://github.com/Capnkillj0y/sc-cap-overlay/blob/v2.1.1/GITHUB_WALKTHROUGH.md) for installer builds and updater compatibility.
