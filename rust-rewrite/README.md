# RWR-X 3.0 development core

**Status: alpha.1, local development only.** The production v2.6.1 Python
application and Windows release workflow remain untouched. This crate is the
native rewrite. A Windows desktop preview host is implemented, but the
Windows artifact and live game tests are pending.

## Implemented

- Prost projection of the same Star Citizen 5.0.4 wire fields consumed by
  v2.6.1; no game memory or game file access.
- Tonic read-only gRPC subscription to the fixed local endpoint
  127.0.0.1:2942, with bearer authorization, connection and stream timeouts.
  The desktop host owns retry/cancellation, separate preview credentials and
  game process-name monitoring.
- Typed, deterministic warning state machine (monotonic milliseconds): missile
  tones/HUD, radar lock chirp, flare/noise HUD warnings, altitude and Pull Up,
  shield critical/down, boost low with 15 percentage-point recovery.
- Manufacturer routing for Aegis, Anvil, Kruger, Origin and Drake, including
  Grey's Market. Uses existing relative asset names; no new audio files.
- Device-independent playback commands and prioritized one-shot voice queue.
  Native Windows playback adapter uses one output stream and independent sinks.
  It has passed Windows-target type checking; physical audio-device playback
  still needs Windows testing.
- Native WAV/MP3 decoding retains original sample rates and gains. A single
  manufacturer pack is cached at once; all 38 existing clips passed decoding
  tests. Imported tone ZIPs are size/format validated and atomically saved.
  The existing synthesized fallback remains available only when the pack
  is absent or invalid.
- Offline preview timers, volume and priority handling are wired to the engine.
- Native Win32 layered HUD windows display missile FLARE and independent flare/noise
  warnings, with transparent backgrounds, click-through and no activation styles.
  Manual HUD tests work offline. Positions use the
  primary monitor like the original app; original Orbitron font and legacy layout
  settings are retained. Live Windows rendering and interaction need verification.
- Legacy rwr.json read/write adapter preserves unknown settings. Existing
  Orbit Glass snapshot fields and validated threshold/preview commands work
  without changing the HTML. Wry/WebView2 (the underlying webview layer used
  by Tauri) and Tao provide a small native host with an origin-restricted bridge.
- Settings defaults and bounds match the Python controls. Tone::Fast represents
  the fast tone without inbound FLARE HUD (legacy Advisory setting).

## Develop and verify

From this folder, with Rust 1.85.1 or newer and Cargo:

```sh
cargo test --locked
# On a Linux development machine with the Windows Rust target installed:
cargo check --locked --target x86_64-pc-windows-gnu
cargo run --locked --example mock_probe # only with the mock server running
```

The cross-language test requires Python grpcio and protobuf. It starts a mock
server using the production Python wire schema and uses a dummy passphrase.
Run from this folder on a development machine **without Star Citizen or any
other telemetry server using port 2942**:

```sh
python tests/mock_transport.py
```

Optional HTML smoke test (requires Python Playwright and Chromium):

```sh
python tests/orbit_browser.py --chromium /path/to/chromium
```

This check uses Rust-produced synthetic snapshots in the unmodified Orbit page.

## Windows preview

The manual `Build RWR-X 3.0 preview` workflow builds a separate artifact and
runs WebView first-paint, native HUD, native updater primitive and installer smoke checks. It never publishes a release or
updates v2.6.1. See PREVIEW.md. The Windows GNU target type-checks locally;
the actual Windows executable and smoke check require a Windows runner.

The desktop host uses a separate LocalAppData directory and Credential
Manager target, starts and stops telemetry when the game opens/closes, and
runs the audio engine on a worker thread independently of WebView2. Only
existing settings, HUD configuration and optional tone ZIP are copied from the older app.
The old key is not migrated yet; DPAPI fallback is pending. Ship artwork
uses a single cached ZIP member served by a local custom protocol. Remote
navigation, downloads and arbitrary file reads are blocked.

## Migration steps

1. Verify the cancellable reconnection driver and Windows credential storage
   on a real game session. Add DPAPI fallback and upgrade key migration.
2. Verify native Windows speaker playback and audio-device recovery. Native
   audio, previews, volume and imported tone compatibility are implemented.
3. Verify standalone Wry/WebView2 startup and native click-through HUD
   positioning on Windows. Single-instance guard, artwork cache, in-memory
   telemetry history and native HUD windows are implemented. Do not change
   the visual design.
4. Verify the Rust-only updater and installer. Capacitor OCR and screen
   capture remain legacy Python features, not part of Rust release parity.
5. Run the isolated Windows 3.0 preview workflow, test on real telemetry,
   compare CPU/RAM/latency against 2.6.1, then prepare release with user approval.

## Rust-only updates

The native updater uses Windows WinHTTP with OS TLS certificate enforcement and
a fixed GitHub repository. It selects only newer, published v3.x.y-alpha.N
prereleases with the exact Rust EXE and checksum assets. It ignores draft,
stable and Python releases. Network operations are on a separate thread;
prompts and replacement are deferred while Star Citizen is running.
SHA-256 is checked with Windows CNG before staging and again before replacement.
This checks integrity, not an independent publisher signature.

The release build embeds the current voice files, artwork and icon in the EXE
and caches them by version in preview LocalAppData. The helper waits for the
app to exit, preserves the original, installs the new EXE, and waits for a
first-paint health marker. On failed startup it attempts to restore and restart
the previous EXE. The successful restart shows bundled Orbit Glass release
notes once. Version increments require updating Cargo.toml/Cargo.lock and
RELEASE_NOTES.md. The workflow produces a portable EXE, a preview setup EXE, and their .sha256 files;
a separately approved published GitHub prerelease is necessary to deliver
updates. No public release or migration from v2.x is published here.
The Windows network, helper restart and rollback path still require end-to-end
testing.


## Windows preview setup

Inno Setup 6 packages the self-contained EXE using the unique preview AppId
and per-user installation folder. No administrator rights, Python runtime or
shared v2.x program files are required. The installer checks for WebView2
Evergreen Runtime, prevents downgrade based on embedded PE version metadata,
and checks the preview app and update mutexes. The EXE embeds the app icon
and version using Windows SDK rc.exe; Windows taskbar identity matches the
separate shortcuts. Building on Windows requires the Visual Studio C++ build
tools and Windows SDK resource compiler (set RWR_RC to the full path to
rc.exe if not already on PATH), and Inno Setup 6 for the setup EXE.

The hosted Windows workflow checks installed startup without starting
telemetry or updates, verifies that the Python source settings are only copied,
tests reinstall and downgrade refusal, then confirms uninstall preserves user
data and leaves the legacy install intact. The installer code and tests have
not yet run on Windows. The preview is unsigned; setup does not silently
download a missing WebView2 runtime. Installed Apps version sync after an
in-app upgrade is best-effort. Failed updater staging directories are retained
for diagnosis.


## Performance

See [PERFORMANCE.md](PERFORMANCE.md) for the local synthetic before/after results
and the Windows process-tree benchmark instructions. The preview dashboard now
publishes only changed visible state, the desktop waits on events whenever
possible, and the worker preserves the 30 ms active warning cadence while using
250 ms idle ticks. Windows audio stays warm during a game session and is
released after five seconds of inactivity offline. Native HUD heartbeat
protection is retained for visible overlays. The Windows build workflow
collects a synthetic probe and includes the manual benchmark script; actual
Windows CPU/RAM, audio latency and game performance still need measurement.
