# RWR-X 3.0 Rust performance pass

## Measured synthetic hot paths

Linux development host, Rust 1.85.1, release profile, three runs of 500,000
iterations (50,000 for JSON). Median per-iteration wall time. The baseline
probe included six allocations from formatting its own report; those six
were excluded from the baseline allocation counts below. The new probe reads
the counters before report formatting.

| Scenario | Before allocations | After allocations | Before median ns | After median ns |
| --- | ---: | ---: | ---: | ---: |
| Offline tick | 500,000 | 0 | 309 | 307 |
| Stable flight | 3,000,000 | 1,000,000 | 181 | 140 |
| Simulated combat | 3,025,000 | 1,065,000 | 191 | 150 |
| Build + serialize JSON | 3,000,000 | 2,900,000 | 3,353 | 3,130 |
| Unchanged dashboard gate (new; no JSON) | — | 0 | — | ~20 |

The simulated combat warning-event count remained 80,000 before and after.
This is a microbenchmark with an instrumented allocation counter, synthetic
frames and no audio output, WebView, native HUD, network or Star Citizen
process. Timings include counter overhead and vary by machine. Offline tick
wall time was essentially unchanged, and the idle schedule now runs 4 rather than
about 33 ticks per second. This does not measure actual Windows CPU, RAM,
GPU, alert latency or game FPS, and is **not** a measured comparison with
the legacy Python application.

## Repeat locally

From rust-rewrite:

    cargo run --locked --release --example perf_probe -- 500000

The preview workflow also writes perf-probe.json on its Windows runner.

## Real Windows A/B test

The read-only benchmark-windows.ps1 script is in the preview artifact and
in tools/. It samples the selected app process and its descendant processes,
including WebView2 children where present. It does not attach to game memory,
launch/stop processes or modify settings.

1. Close both overlays. Start **one** overlay only. For equivalent features,
   disable legacy capacitor OCR. Keep display resolution, ship, telemetry,
   app window state, audio settings and game graphics settings the same.
2. In Task Manager Details, find the selected overlay's main PID (not a
   WebView2 child). A PyInstaller bootloader may have a parent and child
   with identical names; select the outermost overlay process.
3. Run the script in PowerShell from the extracted artifact folder. Example
   (replace the example PID with the actual PID):

       .\benchmark-windows.ps1 -RootProcessId 12345 -Label "Python 2.6.1 idle" -Seconds 60 -OutputJson python-idle.json

4. Close the Python overlay. Repeat the same conditions with the Rust preview
   and its PID, using a new label and output filename.
5. Repeat three times for each of: offline idle, connected stationary flight,
   normal flight, and an equivalent in-game warning scenario. Keep the
   dashboard visible or minimized consistently. Avoid background tasks, idle
   launch/update checks, and different ship-art cache warmup states.

Compare mean machine CPU percent, one-core CPU percent, mean and peak
working-set MiB, private commit MiB, and process count. Working-set sums can
double-count shared pages; private commit is not physical RAM. Rapidly
created or exited children are flagged and their unobserved CPU is not
included; repeat sessions with high process churn. Detached processes outside
the selected process tree are not measured. The script itself has not yet
been run on Windows. Actual alert audio output latency and game FPS require
separate measured tests; use repeatable in-game conditions, not these synthetic
nanosecond timings, to assess them.
