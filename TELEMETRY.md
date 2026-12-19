# SC Capacitor Overlay 1.3.1 • Telemetry test build

Based on the October v1.2.4 source snapshot. Compare with your current branch first. If v1.3.1 is already used, change __version__ before building.

## GitHub build

Use a feature branch. Apply the patch from the repository root with git apply --check followed by git apply using the same patch path. Alternatively, if your branch matches v1.2.4, copy the contents of the GitHub update ZIP into the repository root. Review the diff, commit and push. Keep the voice ZIP outside the repository.

Select Actions → Build Windows release → Run workflow and choose the feature branch. This existing workflow builds the EXE and installer and creates a **draft** release. Test the EXE before publishing. For a source run on Windows with Python 3.12, install requirements.txt using python -m pip install -r requirements.txt, then run run.bat.

## Recorded audio

Open TELEMETRY → Import tones and select the private RWR-Tones.zip directly. Confirm Recorded, then use Test Lock and Test Inbound. This copies the verified pack to local app data. No voice files are changed. Without a valid pack, Synth remains available. To revert, remove RWR-Tones.zip from the data folder and restart.

## Use

1. Enable Game Telemetry in Star Citizen. Use Local Only and leave Game Telemetry Actions off. The viewer can be closed. No separate SDK installation is needed.
2. Open TELEMETRY in the overlay before starting capacitor monitoring. Enter the game's current passphrase and connect. It is sent only to the local gRPC stream on 127.0.0.1 port 2942. The app does not save the passphrase. Reconnect manually after authentication failure.
3. The RWR runs independently. Closing its panel keeps it running. RWR LIVE indicates frames, even on foot. Check the ship and state in the panel. RWR WAIT indicates no current stream. Disconnect or exit to stop. Reconnect on each app launch.
4. For optional voice playback select Open data folder and extract the voice pack there so voices/Anvil.wav and voices/Aegis.wav are directly under the data folder. Click Reload voices. Choose Both or Voice. Auto uses ANVL and AEGS or the manufacturer name. Unknown manufacturers use voices/Default.wav if supplied, otherwise tones. Test Inbound plays audio for 4.1 seconds. Select a specific voice to test outside a ship. The live voice plays once per inbound transition, cut short if the warning clears. Voice mode still uses tones for lock and advisory.
5. Start Monitoring is optional and retains the old capacitor OCR requirements. While connected, starting capacitor monitoring suppresses the old missile scan for that session. To return to screen detection stop monitoring, disconnect RWR and restart monitoring.

## Verify before relying on alerts

The SDK specifies warning severity only. Both Minor and Major default to Advisory (rapid tone only). For a controlled test, compare normal targeting, sustained lock without firing, launch, and clearance with the timestamped rwr.log in the data folder. Both steady and flashing variants of a severity use the same mapping. Assign Lock (slow tone) or Inbound (rapid tone and/or voice plus FLARE) only after verifying those states. If only one warning exists, use Inbound only for a verified launch and leave other levels Silent or Advisory. No missile type or torpedo inference. No automated game input.

Absent vehicle, nominal, off, unknown, disconnect, or one second without telemetry stops live alerts. The stream retries transport failures and cancels stalled calls after five seconds. Settings save separately in rwr.json. Logs rotate at 1 MB. No telemetry is uploaded.
