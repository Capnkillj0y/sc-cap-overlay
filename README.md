# RWR-X — Advanced Combat Warning System

**Star Citizen · Windows x64 · v3.0.0 · Rust**

RWR-X turns Star Citizen’s local telemetry into combat and flight warnings. Hear missile threats, track countermeasures and get terrain alerts without switching away from the cockpit.

[Download RWR-X-Setup.exe](https://github.com/Capnkillj0y/sc-cap-overlay/releases/download/v3.0.0/RWR-X-Setup.exe) · [Release notes](https://github.com/Capnkillj0y/sc-cap-overlay/releases/tag/v3.0.0)

## Getting started

1. Install **RWR-X-Setup.exe** on Windows 10 or 11 x64 with [Microsoft Edge WebView2](https://developer.microsoft.com/microsoft-edge/webview2/). The installer is unsigned.
2. Enable **Game Telemetry** with local access in Star Citizen. Game Telemetry Actions can remain off.
3. Open **Telemetry** in RWR-X, paste your game passphrase and select **Connect**. RWR-X saves your validated key under your Windows account.
4. Open **RWR Setup** to test sounds and set thresholds. Use **HUD layout** to test overlays in windowed or borderless mode.

**Already running 2.6.1?** Close the game and select **Settings → Updates**. Accept the download and restart prompts. The upgrade reuses your settings, HUD configuration, imported tones, protected telemetry key and shortcuts. No uninstall is required.

## What you’ll hear and see

The **F/A-18 Super Hornet** audio is used for the radar chirp and the missile warning tones in the RWR sound pack. Without the pack, RWR-X generates the missile tones. Use the play buttons in **RWR Setup** to preview them before flying.

With ship power on, you’ll hear one chirp when the radar indicator first enters Minor On or Major On. Going from Minor to Major stays quiet. The next chirp is armed when the indicator returns to Nominal or Off. Missile tones take priority.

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

Shield, boost, flare and noise callouts use separate **ship-specific voices**. RWR-X automatically selects the **Aegis, Anvil, Kruger, Origin or Drake** voice pack based on your ship. Grey’s Market uses the Drake pack. Other manufacturers keep the standard tones and HUD warnings without borrowing another ship’s voice.

- The first reading sets a baseline. Voice alerts play on subsequent drops. Switching ships clears pending speech.
- Under **RWR Setup → Alert thresholds**, set either ammo limit to zero for depleted warnings only. Powering down clears countermeasure warnings while keeping counts visible.
- Set **Shield critical** from 1% to 99%. Selecting **Off** keeps the Shield Down callout active. Shield alerts are audio only and stay silent in NAV mode.


- **Boost Low** can be set from 25% to 50%. Boost must recover 15 percentage points above the threshold before another low callout.
- **Altitude** uses height above ground level up to 5,000 m. **Pull Up** estimates time to impact from height and descent rate at 20 m/s or faster. Both stay silent with landing gear down. The estimate cannot predict terrain ahead.

## Weapon capacitor monitoring

Awaiting telemetry implementation from CIG. Version 3.0 has no capacitor tab, OCR or screen capture. The [legacy Python version](https://github.com/Capnkillj0y/sc-cap-overlay/releases/tag/v2.6.1) retains experimental OCR.

## Troubleshooting

- **No telemetry** — Check that Star Citizen is running and local telemetry is enabled. RWR-X connects to `127.0.0.1:2942`. If the passphrase changed, disconnect and enter the new one. **Forget key** removes the saved credential.
- **No voice callouts** — Check the manufacturer, ship power and RWR volume. A low reading can appear on the HUD immediately, while speech requires a drop after the first reading.
- **Settings** are in `%LOCALAPPDATA%\SC Capacitor Overlay`. Keep the executable named `SC_Capacitor_Overlay.exe` for automatic updates.
- **After an upgrade** the previous executable is kept next to the app with a `.previous` suffix. Close RWR-X before manually restoring it.

## Development

The Windows application lives in [rust-rewrite](rust-rewrite). Run `cargo test --locked` there for core tests. The [Windows workflow](.github/workflows/rust-production.yml) builds the application and tests the v2.6.1 migration. The Python code is retained for legacy support.
