<#
Read-only process-tree benchmark. Run once per app and per scenario with the
other overlay closed. Includes WebView child processes when descended from the
selected root. Does not launch, terminate, read game memory, or change settings.
#>
param(
  [Parameter(Mandatory=$true)][int]$RootProcessId,
  [Parameter(Mandatory=$true)][string]$Label,
  [ValidateRange(10,600)][int]$Seconds=60,
  [ValidateRange(0,120)][int]$WarmupSeconds=10,
  [ValidateRange(500,5000)][int]$IntervalMs=1000,
  [string]$OutputJson
)
$ErrorActionPreference='Stop'
$cores=[Environment]::ProcessorCount
function Read-Tree {
  $all=@(Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId)
  $ids=[Collections.Generic.HashSet[int]]::new()
  [void]$ids.Add($RootProcessId)
  do {
    $added=$false
    foreach($proc in $all) {
      if($ids.Contains([int]$proc.ParentProcessId) -and $ids.Add([int]$proc.ProcessId)) {$added=$true}
    }
  } while($added)
  $table=@{}
  foreach($procId in $ids) {
    try {
      $p=Get-Process -Id $procId -ErrorAction Stop
      $key="$procId/$($p.StartTime.ToUniversalTime().Ticks)"
      $table[$key]=[pscustomobject]@{cpu=$p.TotalProcessorTime.TotalSeconds;ws=$p.WorkingSet64;private=$p.PrivateMemorySize64;id=$procId}
    } catch { if($procId -eq $RootProcessId){throw "Root process $RootProcessId exited or cannot be read."} }
  }
  return $table
}
Write-Host "Sampling $Label, PID $RootProcessId, after $WarmupSeconds s warmup..."
Start-Sleep -Seconds $WarmupSeconds
$clock=[Diagnostics.Stopwatch]::StartNew()
$last=Read-Tree
$lastTime=$clock.Elapsed.TotalSeconds
$startTime=$lastTime
$rootKey=@($last.Keys | Where-Object { $last[$_].id -eq $RootProcessId })[0]
$rows=[Collections.Generic.List[object]]::new()
while($lastTime-$startTime -lt $Seconds) {
  Start-Sleep -Milliseconds $IntervalMs
  $current=Read-Tree
  if(!$current.ContainsKey($rootKey)){throw 'Root PID was reused; discard this run.'}
  $now=$clock.Elapsed.TotalSeconds
  $dt=$now-$lastTime
  $cpu=0.0
  $new=0
  foreach($key in $current.Keys) {
    if($last.ContainsKey($key)){ $cpu += [Math]::Max(0.0,($current[$key].cpu-$last[$key].cpu)) }
    else {$new++} # don't attribute CPU from before observation
  }
  $gone=@($last.Keys | Where-Object {!$current.ContainsKey($_)}).Count
  $rows.Add([pscustomobject]@{
    timestamp_s=$now; elapsed_s=$dt; cpu_s=$cpu;
    cpu_one_core_pct=100*$cpu/$dt; cpu_machine_pct=100*$cpu/$dt/$cores;
    working_set_mib=($current.Values | Measure-Object -Property ws -Sum).Sum/1MB;
    private_commit_mib=($current.Values | Measure-Object -Property private -Sum).Sum/1MB;
    processes=$current.Count; new_processes=$new; exited_processes=$gone
  })
  $last=$current; $lastTime=$now
}
$elapsed=($rows | Measure-Object elapsed_s -Sum).Sum
$cpuTotal=($rows | Measure-Object cpu_s -Sum).Sum
$result=[ordered]@{
  label=$Label; root_pid=$RootProcessId; logical_processors=$cores;
  elapsed_s=[Math]::Round($elapsed,3); samples=$rows.Count;
  mean_cpu_one_core_pct=[Math]::Round(100*$cpuTotal/$elapsed,3);
  mean_cpu_machine_pct=[Math]::Round(100*$cpuTotal/$elapsed/$cores,3);
  mean_working_set_mib=[Math]::Round(($rows | Measure-Object working_set_mib -Average).Average,2);
  peak_working_set_mib=[Math]::Round(($rows | Measure-Object working_set_mib -Maximum).Maximum,2);
  mean_private_commit_mib=[Math]::Round(($rows | Measure-Object private_commit_mib -Average).Average,2);
  peak_private_commit_mib=[Math]::Round(($rows | Measure-Object private_commit_mib -Maximum).Maximum,2);
  process_churn=($rows | Measure-Object new_processes -Sum).Sum+($rows | Measure-Object exited_processes -Sum).Sum;
  detail=$rows
}
$json=$result | ConvertTo-Json -Depth 5
if($OutputJson){[IO.File]::WriteAllText($OutputJson,$json,[Text.UTF8Encoding]::new($false))}
$json
