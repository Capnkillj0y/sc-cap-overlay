# RWR-X 3.0.1

## Shield HUD warnings

- SHIELD CRITICAL flashes amber at your configured shield threshold. SHIELDS DOWN flashes red when shields reach zero.
- Both warnings use the same text style and position as FLARE LOW. Preview them in HUD layout.
- Switch off Shield HUD in RWR setup to keep voice alerts only.
- After a warning, shields must recover 15 percentage points above the critical threshold for three seconds before it can repeat. Recovery is capped at 100%. A drop from critical to zero still triggers SHIELDS DOWN once.
