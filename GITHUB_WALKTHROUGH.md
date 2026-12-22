# Publish RWR-X v2.6.0

## In-app changelog

Before building, add `releases/vX.Y.Z.md` matching the exact application version. Use one heading, a short summary and bullets. Orbit Glass displays this bundled file offline. Editing the GitHub release description after building does not update the installed copy.

## Overview artwork

The installer and updater both use the bundled `assets/ship-art` and `assets/orbit-planet.png`. Normal builds use these files offline. See [the artwork builder](tools/ship_art/README.md) to add models. Check the coverage report and rights to distribute the artwork before publishing it. Keep source models and developer tools out of the app.

## Build the Windows release

1. Open **Actions → Build Windows release → Run workflow**.
2. Choose `test/telemetry-v1.3.0` and check that the selected commit contains RWR-X 2.6.0.
3. Start a fresh run. Wait for the Windows tests, EXE, installer and migration checks to finish.
4. Open **Releases** and review the v2.6.0 draft against [the release notes](releases/v2.6.0.md).
5. Test the draft before publishing. Keep both the installer and the legacy EXE with their checksums so existing updaters can find the download.

Do not rerun a successful build for the same version while its release exists.
Use a new version for another release, or delete an unpublished failed draft
before retrying that version.

## Test the installer before publishing

1. Download **RWR-X-Setup.exe** from the draft.
2. Close every old copy of the app.
3. Run Setup and choose the program location (the default is recommended).
4. If your settings still live beside your old EXE, choose that old folder on
   **Keep your existing settings**. Otherwise leave this optional field blank.
5. Keep **Create a desktop shortcut** checked if you want one, then install.
6. Launch from the new shortcut. Confirm the Orbit Glass icon and version 2.6.0.
7. Confirm calibration, hotkeys and preferences survived the import. Test monitoring.
8. Check minimize/restore, the rounded corners and the UPDATES button.
9. Open **RWR-X Settings Folder** from Start to inspect the data location.
10. Publish the draft as a normal latest release after testing.

The draft contains FOUR assets:

| File | Purpose |
| --- | --- |
| RWR-X-Setup.exe | Recommended download for installing the app |
| RWR-X-Setup.exe.sha256 | Installer checksum |
| SC_Capacitor_Overlay.exe | Required by existing in-app updaters |
| SC_Capacitor_Overlay.exe.sha256 | Required by existing in-app updaters |

Keep the exact filenames and all four assets. Pushing code alone does not update
installed copies; publishing the release makes it available to the updater.

## Where files live

- Program files default to `%LOCALAPPDATA%\Programs\SC Capacitor Overlay`.
- All user data lives in `%LOCALAPPDATA%\SC Capacitor Overlay`.
- `config.json`: calibration, hotkeys and overlay preferences.
- `update_settings.json`: saved updater preferences, if customized previously.
- Logs, calibration debug image and migration state live in the same data folder.

Program location is selectable. The per-user settings location stays stable so
updates and reinstalls do not scatter or replace personal data. Setup normally
needs no administrator access. Uninstall via Windows Installed apps removes the
program and shortcuts but retains the data folder. Close the app and manually
delete that folder if you want to remove personal data too.

## Existing portable copies and auto-updates

Updating an old EXE to 1.2.0 automatically imports missing settings from beside
that EXE into the central data folder. Original files are left intact. Migration
is recorded so resetting your settings does not import old calibration again.
When installing into a different folder, Setup's optional import page lets you
point to the old folder. Existing central settings are never overwritten.

Run Setup once for desktop/Start shortcuts and an Installed apps entry. Future
in-app updates replace only the EXE in the installation folder, retain settings,
and refresh the Installed apps version on launch. Keep the standalone EXE assets
in every release for compatibility with older updaters. If a future version needs
more installed files, update the release/updater design before distributing it.

## First-time GitHub setup

Create a GitHub account and install GitHub Desktop. Choose **File → New repository**,
name it `sc-cap-overlay`, and copy the contents of this package into its folder.
Commit, then **Publish repository** with **Keep this code private** unchecked.
Use the build/release steps above. The workflow automatically embeds your
repository name in the app; users do not enter a GitHub link.

## Future releases

Change `__version__` near the top of `sc_capacitor_ocr.py` to a new three-part
version, for example `2.6.0`. Commit, push, run the workflow, test the draft, and
publish. Do not reuse a published version tag.

## Local builds and troubleshooting

Local Windows builds require Python 3.12 and [Inno Setup 6](https://jrsoftware.org/isinfo.php).
Set `repository` in `update_config.json` to your `username/repository`, then run
`build.bat`. The build stops if the EXE or installer fails. Upload all four files
from `dist` if publishing manually. GitHub's Windows runner already includes
Inno Setup and embeds the repository automatically.

If import fails, the app explains the problem and leaves old files untouched;
restore access to the old folder and launch again. A failed download verification
never replaces the running EXE. Failed update diagnostics are in
`.sc-update-*/update-error.txt` beside the program; the previous EXE is retained
as `.exe.previous`. Choose a writable installation folder for in-app updates.

Local automated tests cover settings migration, non-overwrite behavior, retry
safety, reset behavior, hotkeys and updates. The new Windows installer workflow
must still complete in your repository; then manually review setup and shortcuts.

## Official documentation

- https://docs.github.com/en/desktop/adding-and-cloning-repositories/adding-an-existing-project-to-github-using-github-desktop
- https://docs.github.com/en/actions/managing-workflow-runs/manually-running-a-workflow
- https://docs.github.com/en/repositories/releasing-projects-on-github/managing-releases-in-a-repository
- https://jrsoftware.org/ishelp/
