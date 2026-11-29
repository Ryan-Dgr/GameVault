param(
  [ValidateSet('debug','release')][string]$Configuration='debug',
  [switch]$NoTelemetry,
  [string]$Executable,
  [string]$Output
)
$ErrorActionPreference='Stop'
$root=[IO.Path]::GetFullPath("$PSScriptRoot\..")
$helper=if ($Executable) { (Resolve-Path -LiteralPath $Executable).Path } else { Join-Path $root "src-tauri\target\$Configuration\gamevault-tracker.exe" }
$fixture=Join-Path $root '.checkpoints\gamevault-fixture.exe'
if (!(Test-Path -LiteralPath $helper)) { throw 'Build the tracking helper first.' }
if (!(Test-Path -LiteralPath $fixture)) {
  & rustc (Join-Path $root 'tests\fixture_game.rs') -O -o $fixture
  if ($LASTEXITCODE) {throw 'Fixture compilation failed.'}
}
$profile=Join-Path $root ".checkpoints\tracker-test-$([guid]::NewGuid())"
New-Item -ItemType Directory -Force (Join-Path $profile 'tracking') | Out-Null
$sessionId=[guid]::NewGuid().ToString()
$measurementName = if ($NoTelemetry) { "tracker-$Configuration-basic" } else { "tracker-$Configuration" }
if (!$Output) { $Output = Join-Path $root "benchmarks\$measurementName.json" }
$job=Join-Path $profile "tracking\$sessionId.json"
@{id=$sessionId;gameId='manual:disposable-tracker-test';gameName='Disposable tracker fixture';platform='manual';matcher=@{kind='exact';path=$fixture};telemetry=(!$NoTelemetry);intervalSecs=2} | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $job -Encoding utf8NoBOM
$tracker=Start-Process -FilePath $helper -ArgumentList @('--job',('"{0}"' -f $job)) -PassThru -WindowStyle Hidden
$game=$null
try {
  $timer=[Diagnostics.Stopwatch]::StartNew()
  while (!(Test-Path -LiteralPath ([IO.Path]::ChangeExtension($job,'ready')))) {
    if (Test-Path -LiteralPath ([IO.Path]::ChangeExtension($job,'error'))) {throw (Get-Content ([IO.Path]::ChangeExtension($job,'error')) -Raw)}
    if ($timer.Elapsed.TotalSeconds -gt 15) {throw 'Tracker did not become ready.'}
    Start-Sleep -Milliseconds 100
  }
  $game=Start-Process -FilePath $fixture -ArgumentList '20' -PassThru -WindowStyle Hidden
  Set-Content -LiteralPath ([IO.Path]::ChangeExtension($job,'armed')) -Value 'armed'
  & "$PSScriptRoot\Measure-GameVault.ps1" -ProcessId $tracker.Id -WarmupSeconds 4 -Samples 8 -Output $Output
  if (!$game.WaitForExit(30000)) {throw 'Fixture did not exit.'}
  if (!$tracker.WaitForExit(30000)) {throw 'Tracker did not stop after its session.'}
  $export=Start-Process -FilePath $helper -ArgumentList @('--report',('"{0}"' -f (Join-Path $profile 'statistics.sqlite3'))) -PassThru -WindowStyle Hidden
  $export.WaitForExit()
  $report=Get-Content (Join-Path $profile 'report.json') -Raw | ConvertFrom-Json
  if ($report.totalSessions -ne 1 -or $report.totalSeconds -lt 5 -or $report.recent[0].status -ne 'completed') {throw 'Tracker did not record the expected observed session.'}
  if (!$NoTelemetry -and $null -eq $report.recent[0].peakRamBytes) {throw 'Basic RAM telemetry was not recorded.'}
  if ($NoTelemetry -and $null -ne $report.recent[0].peakRamBytes) {throw 'Disabled telemetry unexpectedly recorded RAM.'}
  $benchmark=Get-Content -LiteralPath $Output -Raw | ConvertFrom-Json
  if ($benchmark.meanWebViewWorkingSetMB -ne 0) {throw 'Tracker unexpectedly has WebView children.'}
  [pscustomobject]@{profile=$profile;sessionSeconds=$report.totalSeconds;helperWorkingSetMB=$benchmark.meanMainWorkingSetMB;helperCpuPercent=$benchmark.meanCpuPercent;webViewMB=$benchmark.meanWebViewWorkingSetMB;helperExited=$tracker.HasExited}
} finally {
  if (!$tracker.HasExited) {Stop-Process -Id $tracker.Id -ErrorAction SilentlyContinue}
  if ($game -and !$game.HasExited) {Stop-Process -Id $game.Id -ErrorAction SilentlyContinue}
}
