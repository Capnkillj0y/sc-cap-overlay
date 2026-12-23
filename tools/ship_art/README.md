# Orbit ship artwork

This is an offline asset builder for RWR-X. It uses the [FleetYards API](https://api.fleetyards.net/v1) for the model catalog, identifiers and textured glTF files. The desktop app contains only the finished WebP stills in `assets/ship-art` and a separate planet background. The app does not need Node, Chromium, 3D models, developer packages or a FleetYards account.

## Refresh the pack

Run these commands from the repository root with Python 3.12 and Node.js 22. Use an isolated Python environment. A full regeneration can download several gigabytes and uses more memory for capital ships. Existing rendered ships are reused by default.

```sh
python -m pip install Pillow playwright
python -m playwright install chromium
npm ci --prefix tools/ship_art
npm run bundle --prefix tools/ship_art
python tools/ship_art/build.py
python -m unittest discover -s tests -p test_ship_art.py
python tools/ship_art/check_overview.py
```

The script reads every catalog page and uses exact, case-insensitive `scIdentifier` values for models marked `inGame`. It prefers the lighter textured model and tries the full textured model when the lighter one is absent. Three.js runs in a separate browser with local assets. It positions an orthographic camera, measures projected mesh bounds and lights each ship from three directions. Each transparent 640 × 460 still is checked before packaging. The pack stores the display name alongside its image. Variants can share the same source model.

- To refresh an existing ship, remove its WebP in `assets/ships/` and its GLB in `tools/ship_art/.cache/models/`, then rerun the builder.
- Use `--force` to refresh all ships. Use `--offline` to rely on the cached catalog and GLBs.
- Use `--offline --pack-only` to repackage existing stills without launching a renderer.
- Use `--allow-fallback` only if you accept FleetYards colored stills for unavailable models. The default keeps the previous pack intact if any custom renders are missing.
- Use `--chromium PATH` for a specific Chromium executable or `--cache PATH` for a different source cache.

The browser check cycles through every vehicle with simulated data, tests five window sizes and verifies that the dashboard makes no remote requests. Use `--captures <folder>` to save sample screenshots.

Review `coverage.json` for the image source and checksum of each model. The checked-in pack and coverage report must match. Only distribute the pack if you have permission for the underlying art. Star Citizen and its vehicles belong to their respective rights holders. RWR-X is an independent, unofficial fan project.
