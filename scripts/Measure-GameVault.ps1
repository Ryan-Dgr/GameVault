param(
  [string]$Executable = "$PSScriptRoot\..\src-tauri\target\release\gamevault.exe",
  [int]$ProcessId = 0,
  [int]$WarmupSeconds = 8,
  [int]$Samples = 10,
  [string]$Output = "$PSScriptRoot\..\benchmarks\latest.json",
  [switch]$StopStartedProcess
)
$ErrorActionPreference = 'Stop'
if ($Samples -lt 2 -or $Samples -gt 120) { throw 'Samples must be 2–120.' }
$started = $false
$startup = $null
if (!$ProcessId) {
  $timer = [Diagnostics.Stopwatch]::StartNew()
  $launch = Start-Process -FilePath (Resolve-Path -LiteralPath $Executable) -PassThru -WindowStyle Hidden
  $ProcessId = $launch.Id; $started = $true
  while ($timer.Elapsed.TotalSeconds -lt 20) {
    $launch.Refresh()
    if ($launch.HasExited) { throw 'Application exited before startup could be measured.' }
    if ($launch.MainWindowHandle -ne 0) { $startup = $timer.ElapsedMilliseconds; break }
    Start-Sleep -Milliseconds 100
  }
}
$previous = @{}
$measurements = @()
$logicalCpus = [Environment]::ProcessorCount
$measuredExecutable = (Get-Process -Id $ProcessId -ErrorAction Stop).Path
try {
  Start-Sleep -Seconds $WarmupSeconds
  for ($i = 0; $i -lt $Samples; $i++) {
    try {
      $processes = @(Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId,Name)
    } catch {
      # PowerShell 7 exposes parent PIDs when access to CIM is restricted.
      $processes = @(Get-Process | Select-Object @{n='ProcessId';e={$_.Id}},@{n='ParentProcessId';e={$_.Parent.Id}},@{n='Name';e={$_.ProcessName + '.exe'}})
    }
    $treeIds = [Collections.Generic.HashSet[int]]::new()
    [void]$treeIds.Add($ProcessId)
    do {
      $added = $false
      foreach ($item in $processes) {
        if ($treeIds.Contains([int]$item.ParentProcessId) -and $treeIds.Add([int]$item.ProcessId)) { $added = $true }
      }
    } while ($added)
    $mainBytes = 0L; $webBytes = 0L; $totalBytes = 0L; $cpuSeconds = 0.0
    $now = [Diagnostics.Stopwatch]::GetTimestamp() / [Diagnostics.Stopwatch]::Frequency
    $count = 0
    foreach ($taskId in $treeIds) {
      $process = Get-Process -Id $taskId -ErrorAction SilentlyContinue
      if (!$process) { continue }
      $count++; $totalBytes += $process.WorkingSet64
      if ($taskId -eq $ProcessId) { $mainBytes = $process.WorkingSet64 }
      if ($process.ProcessName -eq 'msedgewebview2') { $webBytes += $process.WorkingSet64 }
      $key = "$taskId/$($process.StartTime.Ticks)"
      if ($previous.ContainsKey($key)) { $cpuSeconds += [Math]::Max(0, $process.TotalProcessorTime.TotalSeconds - $previous[$key].cpu) }
      $previous[$key] = @{cpu = $process.TotalProcessorTime.TotalSeconds}
    }
    $cpu = if ($i -gt 0) { 100 * $cpuSeconds / (($now - $lastTime) * $logicalCpus) } else { $null }
    $lastTime = $now
    $measurements += [pscustomobject]@{mainMB=$mainBytes/1MB;webViewMB=$webBytes/1MB;totalMB=$totalBytes/1MB;cpuPercent=$cpu;processes=$count}
    Start-Sleep -Seconds 1
  }
  $result = [ordered]@{
    capturedUtc = [DateTime]::UtcNow.ToString('o'); executable = $measuredExecutable; rootPid = $ProcessId
    startupToWindowMs = $startup; warmupSeconds = $WarmupSeconds; samples = $Samples; logicalProcessors = $logicalCpus
    meanMainWorkingSetMB = ($measurements.mainMB | Measure-Object -Average).Average
    meanWebViewWorkingSetMB = ($measurements.webViewMB | Measure-Object -Average).Average
    meanTotalWorkingSetMB = ($measurements.totalMB | Measure-Object -Average).Average
    meanCpuPercent = ($measurements.cpuPercent | Where-Object { $null -ne $_ } | Measure-Object -Average).Average
    warning = 'Summed process working sets include shared pages and do not equal uniquely allocated physical RAM. Startup measures first window handle, not full library/artwork readiness. Benchmark sampler overhead is outside the process tree.'
    observations = $measurements
  }
  $parent = Split-Path -Parent ([IO.Path]::GetFullPath($Output))
  New-Item -ItemType Directory -Force $parent | Out-Null
  $result | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $Output -Encoding utf8
  [pscustomobject]$result | Select-Object meanMainWorkingSetMB,meanWebViewWorkingSetMB,meanTotalWorkingSetMB,meanCpuPercent,startupToWindowMs
} finally {
  if ($started -and $StopStartedProcess) { Stop-Process -Id $ProcessId -ErrorAction SilentlyContinue }
}
