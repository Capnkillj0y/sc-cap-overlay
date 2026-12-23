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
$expectedVersion = (Get-Item (Join-Path $artifact 'SC_Capacitor_Overlay.exe')).VersionInfo.ProductVersion
if ($expectedVersion -notmatch '^3\.\d+\.\d+ 'RWR-X-Setup.exe'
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
# Give the helper a real, short-lived process to wait on.
$parent = Start-Process -FilePath 'powershell.exe' -ArgumentList '-NoProfile -NonInteractive -Command "Start-Sleep -Seconds 8"' -PassThru
$manifest = Join-Path $stage 'update.json'
[IO.File]::WriteAllText($manifest,(@{target_name='SC_Capacitor_Overlay.exe';sha256=$expected.ToLowerInvariant();parent_pid=[int]$parent.Id}|ConvertTo-Json -Compress),$utf8)
$info = [Diagnostics.ProcessStartInfo]::new()
$info.FileName = $helper
$info.WorkingDirectory = $stage
$info.UseShellExecute = $false
$info.CreateNoWindow = $true
$info.Environment['PYINSTALLER_RESET_ENVIRONMENT'] = '1'
$info.Environment.Remove('GH_TOKEN') | Out-Null
$info.ArgumentList.Add('--apply-update')
$info.ArgumentList.Add($manifest)
$failure = Join-Path $stage 'update-error.txt'
try {
  Write-Host 'Launching v2.6.1 helper with staged Rust executable'
  $updater = [Diagnostics.Process]::Start($info)
  try {
    $limit = [DateTime]::UtcNow.AddSeconds(120)
    while (!$updater.WaitForExit(500)) {
      if (Test-Path $failure) { throw "Legacy updater error: $(Get-Content $failure -Raw)" }
      $updater.Refresh()
      if ($updater.MainWindowTitle -eq 'Warning' -and $updater.MainWindowHandle -ne 0) {
        Add-Type -AssemblyName UIAutomationClient
        Add-Type -AssemblyName UIAutomationTypes
        $dialog = [System.Windows.Automation.AutomationElement]::FromHandle($updater.MainWindowHandle)
        $children = $dialog.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
        $message = ($children | ForEach-Object { $_.Current.Name }) -join ' '
        Write-Host "Legacy helper warning: $message"
        if ($message -notmatch '(?i)failed to remove temporary directory' -or
            (Get-Content $manifest -Raw | ConvertFrom-Json).complete -ne $true) {
          throw 'Unexpected v2 helper warning'
        }
        Assert-Hash $exe $expected
        Assert-Hash "$exe.previous" $oldHash
        $ok = $children | Where-Object { $_.Current.Name -eq 'OK' } | Select-Object -First 1
        if (!$ok) { throw 'Unable to acknowledge legacy cleanup warning' }
        Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public static class LegacyCleanupDialog { [DllImport("user32.dll", SetLastError=true)] public static extern bool PostMessageW(IntPtr hwnd, uint msg, IntPtr wp, IntPtr lp); }'
        if (![LegacyCleanupDialog]::PostMessageW($updater.MainWindowHandle, 0x111, [IntPtr]1, [IntPtr]::Zero)) { throw 'Cleanup acknowledgement failed' }
        [void]$updater.WaitForExit(5000)
        Write-Warning 'Legacy helper needed confirmation for temporary directory cleanup after successful swap'
      }
      if ([DateTime]::UtcNow -ge $limit) { throw 'Legacy helper did not exit within 120 seconds' }
    }
    if ($updater.ExitCode -ne 0) { throw "Legacy helper exit code $($updater.ExitCode)" }
    if ((Get-Content $manifest -Raw | ConvertFrom-Json).complete -ne $true) { throw 'Missing legacy swap acknowledgement' }
    Write-Host 'Legacy updater completed executable replacement and restart'
  } catch {
    if (Test-Path $failure) { Write-Host (Get-Content $failure -Raw) }
    Write-Host "Staged EXE present=$(Test-Path (Join-Path $stage 'new.exe')), backup present=$(Test-Path "$exe.previous")"
    Get-Process -Name 'update-helper','SC_Capacitor_Overlay' -ErrorAction SilentlyContinue |
      Select-Object Id,ProcessName,MainWindowTitle | Out-String | Write-Host
    throw
  } finally {
    if (!$updater.HasExited) { & taskkill.exe /PID $updater.Id /T /F | Out-Null }
    $updater.Dispose()
    $parent.Dispose()
  }
  Assert-Hash $exe $expected
  Assert-Hash "$exe.previous" $oldHash
  $deadline = [DateTime]::UtcNow.AddSeconds(60)
  do {
    Start-Sleep -Milliseconds 500
    $marker = Get-Content (Join-Path $data 'orbit-version.txt') -ErrorAction SilentlyContinue
    $version = (Get-ItemProperty $reg).DisplayVersion
    if ($marker -eq $expectedVersion -and $version -eq $expectedVersion) { break }
  } while ([DateTime]::UtcNow -lt $deadline)
  if ($marker -ne $expectedVersion -or $version -ne $expectedVersion) { throw 'Rust first paint/Whats New/installed version migration failed' }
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
if ((Get-ItemProperty $reg).DisplayVersion -ne $expectedVersion) { throw 'Incorrect Installed Apps version' }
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
) { throw 'Invalid staged app version' }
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
# Give the helper a real, short-lived process to wait on.
$parent = Start-Process -FilePath 'powershell.exe' -ArgumentList '-NoProfile -NonInteractive -Command "Start-Sleep -Seconds 8"' -PassThru
$manifest = Join-Path $stage 'update.json'
[IO.File]::WriteAllText($manifest,(@{target_name='SC_Capacitor_Overlay.exe';sha256=$expected.ToLowerInvariant();parent_pid=[int]$parent.Id}|ConvertTo-Json -Compress),$utf8)
$info = [Diagnostics.ProcessStartInfo]::new()
$info.FileName = $helper
$info.WorkingDirectory = $stage
$info.UseShellExecute = $false
$info.CreateNoWindow = $true
$info.Environment['PYINSTALLER_RESET_ENVIRONMENT'] = '1'
$info.Environment.Remove('GH_TOKEN') | Out-Null
$info.ArgumentList.Add('--apply-update')
$info.ArgumentList.Add($manifest)
$failure = Join-Path $stage 'update-error.txt'
try {
  Write-Host 'Launching v2.6.1 helper with staged Rust executable'
  $updater = [Diagnostics.Process]::Start($info)
  try {
    $limit = [DateTime]::UtcNow.AddSeconds(120)
    while (!$updater.WaitForExit(500)) {
      if (Test-Path $failure) { throw "Legacy updater error: $(Get-Content $failure -Raw)" }
      $updater.Refresh()
      if ($updater.MainWindowTitle -eq 'Warning' -and $updater.MainWindowHandle -ne 0) {
        Add-Type -AssemblyName UIAutomationClient
        Add-Type -AssemblyName UIAutomationTypes
        $dialog = [System.Windows.Automation.AutomationElement]::FromHandle($updater.MainWindowHandle)
        $children = $dialog.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
        $message = ($children | ForEach-Object { $_.Current.Name }) -join ' '
        Write-Host "Legacy helper warning: $message"
        if ($message -notmatch '(?i)failed to remove temporary directory' -or
            (Get-Content $manifest -Raw | ConvertFrom-Json).complete -ne $true) {
          throw 'Unexpected v2 helper warning'
        }
        Assert-Hash $exe $expected
        Assert-Hash "$exe.previous" $oldHash
        $ok = $children | Where-Object { $_.Current.Name -eq 'OK' } | Select-Object -First 1
        if (!$ok) { throw 'Unable to acknowledge legacy cleanup warning' }
        Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public static class LegacyCleanupDialog { [DllImport("user32.dll", SetLastError=true)] public static extern bool PostMessageW(IntPtr hwnd, uint msg, IntPtr wp, IntPtr lp); }'
        if (![LegacyCleanupDialog]::PostMessageW($updater.MainWindowHandle, 0x111, [IntPtr]1, [IntPtr]::Zero)) { throw 'Cleanup acknowledgement failed' }
        [void]$updater.WaitForExit(5000)
        Write-Warning 'Legacy helper needed confirmation for temporary directory cleanup after successful swap'
      }
      if ([DateTime]::UtcNow -ge $limit) { throw 'Legacy helper did not exit within 120 seconds' }
    }
    if ($updater.ExitCode -ne 0) { throw "Legacy helper exit code $($updater.ExitCode)" }
    if ((Get-Content $manifest -Raw | ConvertFrom-Json).complete -ne $true) { throw 'Missing legacy swap acknowledgement' }
    Write-Host 'Legacy updater completed executable replacement and restart'
  } catch {
    if (Test-Path $failure) { Write-Host (Get-Content $failure -Raw) }
    Write-Host "Staged EXE present=$(Test-Path (Join-Path $stage 'new.exe')), backup present=$(Test-Path "$exe.previous")"
    Get-Process -Name 'update-helper','SC_Capacitor_Overlay' -ErrorAction SilentlyContinue |
      Select-Object Id,ProcessName,MainWindowTitle | Out-String | Write-Host
    throw
  } finally {
    if (!$updater.HasExited) { & taskkill.exe /PID $updater.Id /T /F | Out-Null }
    $updater.Dispose()
    $parent.Dispose()
  }
  Assert-Hash $exe $expected
  Assert-Hash "$exe.previous" $oldHash
  $deadline = [DateTime]::UtcNow.AddSeconds(60)
  do {
    Start-Sleep -Milliseconds 500
    $marker = Get-Content (Join-Path $data 'orbit-version.txt') -ErrorAction SilentlyContinue
    $version = (Get-ItemProperty $reg).DisplayVersion
    if ($marker -eq $expectedVersion -and $version -eq $expectedVersion) { break }
  } while ([DateTime]::UtcNow -lt $deadline)
  if ($marker -ne $expectedVersion -or $version -ne $expectedVersion) { throw 'Rust first paint/Whats New/installed version migration failed' }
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
if ((Get-ItemProperty $reg).DisplayVersion -ne $expectedVersion) { throw 'Incorrect Installed Apps version' }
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
