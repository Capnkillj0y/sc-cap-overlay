# RWR-X 2.6.1 • RWR setup

Enable Game Telemetry in Star Citizen and leave access local. Game Telemetry Actions can stay off. Open **Telemetry** and paste the current passphrase. The overlay subscribes only to the local stream at 127.0.0.1 port 2942. Changing pages leaves alerts running. Disconnect pauses until the next game launch or manual connection.

After the first successful stream, the key is saved in Windows Credential Manager for this Windows user. If that fails, the app saves a user-scoped Windows DPAPI encrypted file in the local data folder. Both methods verify the saved key before reporting success. Disconnect and connect with a new passphrase to replace it. Forget key disconnects and removes the stored credential. Forget it before uninstalling if you want it removed. The overlay checks for StarCitizen.exe every three seconds. A rejected key opens setup for correction. Transport failures retry with a warning after 30 seconds. If the feed stalls, live alerts stop after one second.

## Orbit Glass Overview

The Overview matches the raw vehicle class from Star Citizen to a FleetYards ship ID, ignoring case and retaining variant suffixes. Changing ships updates the name and artwork automatically. On foot, when the feed drops, or when a class is unrecognized, the previous image clears. An unknown vehicle still shows its telemetry name and readings.

The ship images are static WebP renders made from FleetYards textured models. The app reads them from bundled manufacturer archives, keeps only the images you have used in its temporary WebView folder, and removes that folder when the dashboard closes. It sends no telemetry to FleetYards. Paints reflect the source models and may differ from your in-game livery.

## Boost Low

In **RWR setup → Alert thresholds**, set **Boost Low** directly above **Altitude**. The audio-only warning uses `vehicle.state.flight.instruments.boost.reserves`. Choose 25% to 50% in one-point steps. The default is 25%.

The first valid reading establishes a baseline. Crossing down to or below the threshold plays the current ship’s voice once. Recharge 15 percentage points above the threshold to rearm. For example, a 40% warning rearms at 55%. Changing the setting resets the baseline.

## Altitude

In **RWR Setup → Alert thresholds**, select **Altitude** to type a height in meters or use the 25 m steps. The saved range is 25–5,000 m, rounded to the nearest 25 m. Zero turns the warning off (the default). Use the play button to preview “Altitude, altitude” at RWR volume.

The alert uses `vehicle.state.flight.instruments.radar_altitude`, the clearance above terrain directly below the ship. Level flight over rising terrain can trigger it. It cannot see obstacles ahead. With power on, airborne and gear retracted, crossing from above to at or below the limit plays one callout. To rearm, climb above the limit by 10% or 10 m, whichever is greater. For a 500 m alert, climb back to 550 m.

The first reading sets a baseline. Changing ship or threshold, losing telemetry, deploying gear, landing or losing power resets the warning. Missing, nonpositive and invalid readings are ignored. The HUD switch does not affect altitude audio.

## Pull Up

Choose 1–10 seconds under **Pull Up → Time until Impact Warning**. Zero turns Pull Up off (default). Pull Up works even when Altitude is off or the ship is above the Altitude threshold. Both automatic callouts require power, valid radar altitude, airborne status and fully retracted gear. The preview buttons still work while parked.

At descent rates of 20 m/s or more, Pull Up divides height above terrain by downward speed. At 300 m AGL and −75 m/s, the estimate is four seconds. A five-second setting triggers the warning if the descent meets the minimum rate. It assumes constant vertical speed and flat terrain beneath the ship. It cannot see terrain ahead or predict changes in thrust.

“Pull Up, Pull Up” interrupts Altitude and repeats every two seconds while the conditions hold. Recovery, stale data, power loss, landing or lowering the gear stops the warning. The audio preview works offline.

## Radar Lock

The Radar Lock switch in RWR Setup controls the recorded Airborne Contact sound. Use the play button to preview it at the RWR volume. The classic fallback has these controls under Settings. Overview shows the raw RADR state.

On powered ships, the first RADR minor_on or major_on plays once. A transition from minor_on to major_on does not retrigger it. Nominal or off rearms detection. Missile warnings interrupt the chirp and suppress new chirps during that lock. The telemetry history records RADR changes separately from MISL.

This is an interpretation of the radar annunciator. It cannot identify a targeting ship, distinguish friendly from hostile targeting or rule out radar damage.

## Missile settings

| MISL | Default | Behavior |
| --- | --- | --- |
| major_flashing | Missile Inbound | Fast tone and red FLARE |
| major_on | Missile Lock | Slow tone only, provisional |
| minor_on and minor_flashing | Silent | Telemetry only |
| nominal, off, unknown or absent | Silent | Stop |

Lock is the name of the slow sound. The SDK does not confirm acquisition. No radar or proximity state triggers a missile alert. A previously muted Major remains muted for both new settings. Use the play button beside a mapping in **RWR setup** to preview its assigned sound offline. Cycle warnings previews the visuals inside the app. **HUD layout** tests them on screen. The HUD warnings switch only affects automatic countermeasure warnings. The dashboard and rwr.log show raw changes. Compare them with lock, launch and clearance in Arena Commander.

Imported RWR-Tones.zip packs take priority and remain in the local data folder. With no pack, the built-in sound approximates the two measured pitches, harmonic balance and pacing. Import tones accepts a ZIP containing tones/Lock.wav and tones/Inbound.wav in 48 kHz mono 16-bit PCM.

## Countermeasures

Remaining charges are summed across each pod type. Overview displays a dash for an unavailable count. Alert thresholds shows only the configured limits. Defaults are FLARE LOW at 5 and NOISE LOW at 1. Set either threshold to zero for OUT only. A reported zero triggers OUT. The HUD flashes for 2.2 seconds on entering a warning band, including initial readings. Replenishing above a limit resets LOW. See the ship voice rules below. Powering down clears both warnings and leaves counts visible. On power-up, the current counts are checked again. The overlay uses vehicle.state.power.powerplants, falling back to the PWR annunciator if the power block is missing. Unknown power suppresses automatic warnings. Alerts run independently of capacitor OCR.


## Ship-specific audio cues

The voice track uses the RWR volume and plays independently of missile tones and the visual HUD switch. Powered ships use the Aegis (AEGS_), Anvil (ANVL_), Kruger (KRIG_), Origin (ORIG_) or Drake (DRAK_) pack. Grey’s Market (GLSN_) shares the Drake pack. A recognized class prefix takes priority over the manufacturer name. Switching ships stops speech and clears queued calls. Unsupported manufacturers and missing clips stay silent. All packs share the configured thresholds. The first valid sample establishes a baseline. The clips only play on a subsequent drop.

| Event | Audio |
| --- | --- |
| Overall shields fall to the configured threshold or lower, above zero | Shield health critical |
| Overall shields reach zero | Shield down |
| Noise falls to the configured low limit, above zero | Chaff low |
| Noise reaches zero | Chaff dry, out, empty or depleted |
| Flares fall to the configured low limit, above zero | Flare low |
| Flares reach zero | Flare dry, out, empty or depleted |
| Remaining boost drops to or below the threshold | Boost low |

Shield cues are audio only. They use vehicle.state.shields.level from the Star Citizen 5.0.4 SDK, independent of hull health and individual faces. Missing shields and NAV mode suppress shield detection. Set **Shield critical** under **RWR setup → Alert thresholds** from 1% to 99% (default 25%). Off disables only the critical callout. Critical rearms five percentage points above the threshold, capped at 100%. Shield down rearms at 5%. A direct drop to zero skips the critical cue. Shield down can interrupt other speech. Queued calls expire after five seconds. Power loss, stale telemetry and ship changes clear pending calls.

For an in-game check, compare overall shield level in Telemetry Viewer during damage, recharge, NAV transitions and power cycling. Verify missile audio continues during speech.
