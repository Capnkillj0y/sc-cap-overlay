# Fresh Windows hosted CI only. Never run this fixture on a user's profile.
$ErrorActionPreference = 'Stop'
$install = Join-Path $env:LOCALAPPDATA 'Programs/RWR-X 3 Preview'
$legacyInstall = Join-Path $env:LOCALAPPDATA 'Programs/SC Capacitor Overlay'
$data = Join-Path $env:LOCALAPPDATA 'RWR-X 3 Preview'
$legacy = Join-Path $env:LOCALAPPDATA 'SC Capacitor Overlay'
$reg = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{D6DDB272-B08C-4CEF-8E88-86579EAF5399}_is1'
$desktop = Join-Path ([Environment]::GetFolderPath('Desktop')) 'RWR-X 3 Preview.lnk'
$start = Join-Path ([Environment]::GetFolderPath('Programs')) 'RWR-X 3 Preview.lnk'
$oldStart = Join-Path ([Environment]::GetFolderPath('Programs')) 'RWR-X.lnk'
$artifact = Join-Path $PWD 'target/preview'
$setup = Join-Path $artifact 'RWR-X-3-Preview-Setup.exe'
$exe = Join-Path $install 'RWR-X-3-Preview.exe'
foreach ($path in @($install,$legacyInstall,$data,$legacy,$reg,$desktop,$start,$oldStart)) {
  if (Test-Path $path) { throw "Expected a clean CI profile: $path" }
}
function Invoke-Process([string]$File,[string[]]$Arguments,[int]$Timeout=90) {
  $p = Start-Process -FilePath $File -ArgumentList $Arguments -PassThru
  try {
    if (!$p.WaitForExit($Timeout * 1000)) { throw "Process timed out: $File" }
    return $p.ExitCode
  } finally {
    if (!$p.HasExited) { Stop-Process -Id $p.Id -Force }
  }
}
function Assert-Hash([string]$Path,[string]$Expected) {
  if (!(Test-Path $Path) -or (Get-FileHash $Path).Hash -ne $Expected) {
    throw "File missing or modified: $Path"
  }
}
$utf8 = [Text.UTF8Encoding]::new($false)
New-Item -ItemType Directory -Path $legacy,$legacyInstall -Force | Out-Null
$legacySettings = Join-Path $legacy 'rwr.json'
$legacyLayout = Join-Path $legacy 'config.json'
[IO.File]::WriteAllText($legacySettings, '{"volume":42,"migration_probe":"legacy"}', $utf8)
[IO.File]::WriteAllText($legacyLayout, '{"overlay_pos":"Center Low"}', $utf8)
$legacyExe = Join-Path $legacyInstall 'SC_Capacitor_Overlay.exe'
[IO.File]::WriteAllText($legacyExe, 'legacy executable sentinel', $utf8)
$shell = New-Object -ComObject WScript.Shell
$oldShortcut = $shell.CreateShortcut($oldStart)
$oldShortcut.TargetPath = $legacyExe
$oldShortcut.Save()
$oldHashes = @{}
foreach ($path in @($legacySettings,$legacyLayout,$legacyExe,$oldStart)) { $oldHashes[$path] = (Get-FileHash $path).Hash }

$setupArgs = @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/TASKS=desktopicon')
$code = Invoke-Process $setup $setupArgs
if ($code -ne 0) { throw "Preview setup failed: $code" }
$expected = (Get-FileHash (Join-Path $artifact 'RWR-X-3-Preview.exe')).Hash
Assert-Hash $exe $expected
if (!(Test-Path $reg)) { throw 'Missing Installed Apps registration' }
foreach ($link in @($desktop,$start)) {
  if (!(Test-Path $link)) { throw "Missing shortcut: $link" }
  $shortcut = $shell.CreateShortcut($link)
  if ($shortcut.TargetPath -ne $exe -or ($shortcut.IconLocation -replace ',\s*0$', '').Trim('"') -ne $exe) {
    throw "Incorrect shortcut target/icon: $link"
  }
  if ($shortcut.WorkingDirectory -ne $install) { throw "Incorrect shortcut working directory: $link" }
}
# Real installed startup, but diagnostic mode suppresses telemetry and update network calls.
$env:RWR_SMOKE_LOG = Join-Path $env:RUNNER_TEMP 'rwr-installed-smoke.log'
Remove-Item $env:RWR_SMOKE_LOG -ErrorAction SilentlyContinue
try {
  if ((Invoke-Process $exe @('--installed-smoke') 60) -ne 0) { throw 'Installed preview first-paint/HUD smoke failed' }
} finally {
  if (Test-Path $env:RWR_SMOKE_LOG) { Get-Content $env:RWR_SMOKE_LOG | Write-Host }
  Remove-Item Env:RWR_SMOKE_LOG -ErrorAction SilentlyContinue
}
$settings = Join-Path $data 'rwr.json'
$config = Join-Path $data 'config.json'
Assert-Hash $settings $oldHashes[$legacySettings]
Assert-Hash $config $oldHashes[$legacyLayout]
if (Test-Path (Join-Path $install 'rwr.json')) { throw 'Settings leaked into install folder' }
# Changing the preview settings must not change or re-import the original.
[IO.File]::WriteAllText($settings, '{"volume":17,"migration_probe":"preview"}', $utf8)
$settingsHash = (Get-FileHash $settings).Hash
if ((Invoke-Process $setup $setupArgs) -ne 0) { throw 'Reinstall failed' }
Assert-Hash $settings $settingsHash

# A newer Windows-versioned binary stands in for an EXE installed by the updater.
# Never execute this fixture; restore immediately after verifying setup rejects downgrade.
$newer = Join-Path $env:WINDIR 'System32/cmd.exe'
if ((Get-Item $newer).VersionInfo.FileMajorPart -le 3) { throw 'No suitable newer-version fixture' }
$backup = "$exe.test-backup"
Move-Item $exe $backup
try {
  Copy-Item $newer $exe
  $hash = (Get-FileHash $exe).Hash
  if ((Invoke-Process $setup $setupArgs) -eq 0) { throw 'Older setup was allowed to overwrite a newer EXE' }
  Assert-Hash $exe $hash
} finally {
  Remove-Item $exe -Force
  Move-Item $backup $exe
}
$uninstaller = Join-Path $install 'unins000.exe'
if (!(Test-Path $uninstaller)) { throw 'Missing uninstaller' }
Copy-Item $exe "$exe.previous"
if ((Invoke-Process $uninstaller @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART')) -ne 0) { throw 'Uninstall failed' }
foreach ($path in @($exe,"$exe.previous",$reg,$desktop,$start)) {
  if (Test-Path $path) { throw "Uninstall left $path" }
}
Assert-Hash $settings $settingsHash
foreach ($path in $oldHashes.Keys) { Assert-Hash $path $oldHashes[$path] }
Write-Host 'PASS: isolated install, shortcut icons, installed startup, copy-only settings migration, reinstall, downgrade guard and data-preserving uninstall.'
