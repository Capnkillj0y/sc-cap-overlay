# Hosted Windows CI only. The fixture installs and genuinely replaces v2.6.1.
$ErrorActionPreference = 'Stop'
$artifact = Join-Path $PWD 'target/production'
$oldAssets = Join-Path $env:RUNNER_TEMP 'rwr261-release'
$install = Join-Path $env:LOCALAPPDATA 'Programs/SC Capacitor Overlay'
$data = Join-Path $env:LOCALAPPDATA 'SC Capacitor Overlay'
$reg = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{A737BD14-5A13-44C5-BBFA-6A37FA93C870}_is1'
$start = Join-Path ([Environment]::GetFolderPath('Programs')) 'RWR-X.lnk'
$desktop = Join-Path ([Environment]::GetFolderPath('Desktop')) 'RWR-X.lnk'
$exe = Join-Path $install 'SC_Capacitor_Overlay.exe'
$setup = Join-Path $artifact 'RWR-X-Setup.exe'
$utf8 = [Text.UTF8Encoding]::new($false)
foreach ($path in @($install,$data,$reg,$start,$desktop)) {
  if (Test-Path $path) { throw "Expected a clean CI profile: $path" }
}
function Run([string]$File,[string[]]$Arguments,[int]$Timeout=120) {
  $p = Start-Process -FilePath $File -ArgumentList $Arguments -PassThru
  try {
    if (!$p.WaitForExit($Timeout * 1000)) { throw "Process timed out: $File" }
    return $p.ExitCode
  } finally {
    if (!$p.HasExited) { Stop-Process -Id $p.Id -Force }
  }
}
function Assert-Hash([string]$Path,[string]$Expected) {
  if (!(Test-Path $Path) -or (Get-FileHash $Path -Algorithm SHA256).Hash -ne $Expected) {
    throw "File missing or modified: $Path"
  }
}
function Assert-ReleaseHash([string]$Path) {
  $sum = (Get-Content "$Path.sha256" -Raw).Trim() -split '\s+'
  if ($sum.Count -ne 2 -or $sum[0] -notmatch '^[a-fA-F0-9]{64}$' -or $sum[1].TrimStart('*') -ne (Split-Path $Path -Leaf)) {
    throw "Invalid release checksum: $Path"
  }
  Assert-Hash $Path $sum[0]
}
New-Item -ItemType Directory -Path $oldAssets -Force | Out-Null
gh release download v2.6.1 --dir $oldAssets --pattern 'SC_Capacitor_Overlay.exe*' --pattern 'RWR-X-Setup.exe*'
if ($LASTEXITCODE -ne 0) { throw 'Unable to download published v2.6.1 upgrade fixture' }
$oldExe = Join-Path $oldAssets 'SC_Capacitor_Overlay.exe'
$oldSetup = Join-Path $oldAssets 'RWR-X-Setup.exe'
Assert-ReleaseHash $oldExe
Assert-ReleaseHash $oldSetup
$oldHash = (Get-FileHash $oldExe).Hash
$expected = (Get-FileHash (Join-Path $artifact 'SC_Capacitor_Overlay.exe')).Hash
$setupArgs = @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/TASKS=desktopicon')
if ((Run $oldSetup $setupArgs) -ne 0) { throw 'Legacy installer failed' }
Assert-Hash $exe $oldHash
if (!(Test-Path $start) -or !(Test-Path $desktop) -or !(Test-Path $reg)) { throw 'Legacy installation registration missing' }
New-Item -ItemType Directory -Path $data -Force | Out-Null
[IO.File]::WriteAllText((Join-Path $data 'rwr.json'),'{"Volume":42,"Flare low":"13","Noise low":"3","migration_probe":"v2"}',$utf8)
[IO.File]::WriteAllText((Join-Path $data 'config.json'),'{"overlay_anchor":"center-low","overlay_opacity":80,"migration_probe":"v2"}',$utf8)
[IO.File]::WriteAllText((Join-Path $data 'orbit-version.txt'),'2.6.1',$utf8)
# Same user-scoped Windows DPAPI format used by v2. No real credentials.
$blob = [Security.Cryptography.ProtectedData]::Protect([Text.Encoding]::UTF8.GetBytes('migration-fixture-key'),$null,[Security.Cryptography.DataProtectionScope]::CurrentUser)
[IO.File]::WriteAllBytes((Join-Path $data 'telemetry-key.dpapi'),$blob)
$hashes = @{}
foreach($path in @((Join-Path $data 'rwr.json'),(Join-Path $data 'config.json'),(Join-Path $data 'telemetry-key.dpapi'),$start,$desktop)) {
  $hashes[$path] = (Get-FileHash $path).Hash
}

# Exercise the actual existing updater helper with the new asset staged exactly
# as v2.6.1 does after its download and checksum validation.
$stage = Join-Path $install '.sc-update-ci-migration'
New-Item -ItemType Directory -Path $stage | Out-Null
$helper = Join-Path $stage 'update-helper.exe'
Copy-Item $oldExe $helper
Copy-Item (Join-Path $artifact 'SC_Capacitor_Overlay.exe') (Join-Path $stage 'new.exe')
$parent = Start-Process -FilePath $env:ComSpec -ArgumentList '/c exit 0' -PassThru -Wait
$manifest = Join-Path $stage 'update.json'
[IO.File]::WriteAllText($manifest,(@{target_name='SC_Capacitor_Overlay.exe';sha256=$expected.ToLowerInvariant();parent_pid=$parent.Id}|ConvertTo-Json -Compress),$utf8)
try {
  if ((Run $helper @('--apply-update',('"' + $manifest + '"'))) -ne 0) { throw 'Actual legacy updater failed' }
  Assert-Hash $exe $expected
  Assert-Hash "$exe.previous" $oldHash
  $deadline = [DateTime]::UtcNow.AddSeconds(60)
  do {
    Start-Sleep -Milliseconds 500
    $marker = Get-Content (Join-Path $data 'orbit-version.txt') -ErrorAction SilentlyContinue
    $version = (Get-ItemProperty $reg).DisplayVersion
    if ($marker -eq '3.0.0' -and $version -eq '3.0.0') { break }
  } while ([DateTime]::UtcNow -lt $deadline)
  if ($marker -ne '3.0.0' -or $version -ne '3.0.0') { throw 'Rust first paint/Whats New/installed version migration failed' }
  foreach($path in $hashes.Keys) { Assert-Hash $path $hashes[$path] }
} finally {
  Get-Process -Name 'SC_Capacitor_Overlay' -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -eq $exe } | Stop-Process -Force
}
# Explicit installed UI smoke, including legacy DPAPI read compatibility.
$env:RWR_SMOKE_LOG = Join-Path $env:RUNNER_TEMP 'rwr-prod-installed-smoke.log'
try {
  if ((Run $exe @('--installed-smoke') 60) -ne 0) { throw 'Installed Rust smoke failed' }
  if (!(Select-String -Path $env:RWR_SMOKE_LOG -Pattern 'Existing DPAPI telemetry key readable' -Quiet)) {
    throw 'Legacy credential compatibility was not exercised'
  }
} finally {
  if (Test-Path $env:RWR_SMOKE_LOG) { Get-Content $env:RWR_SMOKE_LOG | Write-Host }
  Remove-Item Env:RWR_SMOKE_LOG -ErrorAction SilentlyContinue
}
# Standalone installer must reuse the legacy registration and retain data.
if ((Run $setup $setupArgs) -ne 0) { throw 'RWR-X 3 installer reinstall failed' }
Assert-Hash $exe $expected
if ((Get-ItemProperty $reg).DisplayVersion -ne '3.0.0') { throw 'Incorrect Installed Apps version' }
foreach($path in @((Join-Path $data 'rwr.json'),(Join-Path $data 'config.json'),(Join-Path $data 'telemetry-key.dpapi'))) { Assert-Hash $path $hashes[$path] }
$shell = New-Object -ComObject WScript.Shell
foreach ($link in @($desktop,$start)) {
  if ($shell.CreateShortcut($link).TargetPath -ne $exe) { throw 'Shortcut does not reference upgraded EXE' }
}
# Downgrade guard and uninstaller, using a newer versioned system binary as inert fixture.
Move-Item $exe "$exe.test-backup"
try {
  Copy-Item (Join-Path $env:WINDIR 'System32/cmd.exe') $exe
  $hash = (Get-FileHash $exe).Hash
  if ((Run $setup $setupArgs) -eq 0) { throw 'Setup allowed downgrade' }
  Assert-Hash $exe $hash
} finally {
  Remove-Item $exe -Force
  Move-Item "$exe.test-backup" $exe
}
if ((Run (Join-Path $install 'unins000.exe') @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART')) -ne 0) { throw 'Uninstall failed' }
foreach($path in @($exe,"$exe.previous",$reg,$start,$desktop)) { if(Test-Path $path){throw "Uninstall left $path"} }
foreach($path in @((Join-Path $data 'rwr.json'),(Join-Path $data 'config.json'),(Join-Path $data 'telemetry-key.dpapi'))) { Assert-Hash $path $hashes[$path] }
Write-Host 'PASS: genuine v2.6.1 updater, settings and key preservation, shortcuts, installed version, reinstall and uninstall.'
