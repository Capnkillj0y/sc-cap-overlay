RWR-X 3.0.0 production candidate — TEST ARTIFACT ONLY

Do not publish the candidate until Windows migration and live game tests pass.
The production candidate deliberately uses the existing SC_Capacitor_Overlay.exe
asset name and checksum so the v2.6.1 updater can replace the executable.
It uses the existing Windows app identity, install registration, settings folder
and protected credential format. Close Star Citizen and both RWR-X versions
before testing. Back up the old install and data first. The old updater retains
the previous executable; if WebView2 is missing, install Microsoft's Evergreen
runtime or restore the .previous executable after closing RWR-X.

For clean installations, use RWR-X-Setup.exe. This setup upgrades the prior
installed application instead of installing a second RWR-X. The candidate
does not replace the isolated alpha preview. Windows WebView2 is required.
The executable is unsigned. No GitHub Release is created by this workflow.
