# RWR-X 3.0 alpha

## Native Rust preview
- Native telemetry warning engine, audio and transparent HUD overlays.
- Existing Orbit Glass design and ship artwork.
- Isolated Rust preview updates, SHA-256 verification and startup rollback.
- Weapon capacitor monitoring is awaiting telemetry implementation from CIG. Capacitor OCR and screen capture remain exclusive to the legacy Python version.
- Separate per-user Windows installer and shortcuts, with existing Python installation preserved.
- Reduced idle polling, removed redundant dashboard JSON updates and reduced warning-engine allocations.
