param([ValidateSet('debug','release')][string]$Configuration = 'release')
$ErrorActionPreference = 'Stop'
$project = [IO.Path]::GetFullPath("$PSScriptRoot\..")
$helper = Join-Path $project "src-tauri\target\$Configuration\gamevault-tracker.exe"
if (!(Test-Path -LiteralPath $helper)) { throw 'Build the tracking helper first.' }
$fixture = Join-Path $project '.checkpoints\gamevault-fixture.exe'
if (!(Test-Path -LiteralPath $fixture)) {
  New-Item -ItemType Directory -Path (Split-Path $fixture) -Force | Out-Null
  & rustc (Join-Path $project 'tests\fixture_game.rs') -O -o $fixture
  if ($LASTEXITCODE) { throw 'Fixture compilation failed.' }
}
$root = Join-Path $project ".checkpoints\v0.4-lifecycle-$([guid]::NewGuid())"
$games = New-Item -ItemType Directory -Path "$root\install" -Force
@('pre-existing.exe', 'persistent-launcher.exe', 'game-main.exe', 'game-render.exe') | ForEach-Object {
  Copy-Item -LiteralPath $fixture -Destination (Join-Path $games.FullName $_)
}
$owned = [Collections.Generic.List[Diagnostics.Process]]::new()
function Start-Owned($binary, $parameters) {
  $process = Start-Process -FilePath $binary -ArgumentList $parameters -PassThru -WindowStyle Hidden
  $owned.Add($process)
  return $process
}
function Start-JobCase($name) {
  $casePath = (New-Item -ItemType Directory -Path "$root\$name\tracking" -Force).FullName
  $id = [guid]::NewGuid().ToString()
  $job = Join-Path $casePath "$id.json"
  @{id=$id;gameId="fixture:$name";gameName=$name;platform="manual";matcher=@{kind="directory";path=$games.FullName};telemetry=$false;intervalSecs=1} |
    ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $job -Encoding utf8NoBOM
  $process = Start-Owned $helper @('--job', ('"{0}"' -f $job))
  $limit = [Diagnostics.Stopwatch]::StartNew()
  while (!(Test-Path -LiteralPath ([IO.Path]::ChangeExtension($job, 'ready')))) {
    if ($process.HasExited -or $limit.Elapsed.TotalSeconds -gt 10) { throw "Tracker failed to become ready: $name" }
    Start-Sleep -Milliseconds 100
  }
  return @{ job=$job; process=$process; profile=Split-Path $casePath }
}
function Read-Case($case) {
  $database = Join-Path $case.profile 'statistics.sqlite3'
  $export = Start-Owned $helper @('--report', ('"{0}"' -f $database))
  if (!$export.WaitForExit(10000)) { throw 'Statistics report timed out.' }
  return Get-Content -LiteralPath (Join-Path $case.profile 'report.json') -Raw | ConvertFrom-Json
}
try {
  $preexisting = Start-Owned (Join-Path $games 'pre-existing.exe') '150'
  $launcher = Start-Owned (Join-Path $games 'persistent-launcher.exe') '150'
  $delayed = Start-JobCase 'delayed-multi'
  $abort = Start-JobCase 'failed-handoff'
  $unarmedCase = Start-JobCase 'unarmed-handoff'
  Set-Content -LiteralPath ([IO.Path]::ChangeExtension($abort.job, 'abort')) -Value 'abort'
  Set-Content -LiteralPath ([IO.Path]::ChangeExtension($delayed.job, 'armed')) -Value 'armed'
  Start-Sleep -Seconds 5
  $first = Start-Owned (Join-Path $games 'game-main.exe') '7'
  Start-Sleep -Seconds 4
  $second = Start-Owned (Join-Path $games 'game-render.exe') '7'
  if (!$delayed.process.WaitForExit(35000)) { throw 'Delayed tracking did not shut down.' }
  if ($preexisting.HasExited -or $launcher.HasExited -or !$first.HasExited -or !$second.HasExited) { throw 'Unexpected fixture process lifecycle.' }
  $multi = Read-Case $delayed
  if ($multi.totalSessions -ne 1 -or $multi.recent[0].status -ne 'completed' -or $multi.totalSeconds -lt 8 -or $multi.totalSeconds -gt 12) { throw "Unexpected observed multi-process session: $($multi | ConvertTo-Json -Depth 7 -Compress)" }
  $failed = Read-Case $abort
  if ($failed.totalSessions -ne 0 -or $failed.recent[0].status -ne 'handoffFailed') { throw 'Failed handoff counted as gameplay.' }
  if (!$unarmedCase.process.WaitForExit(2000)) { throw 'Unarmed tracker did not stop.' }
  $unarmed = Read-Case $unarmedCase
  if ($unarmed.recent[0].status -ne 'handoffFailed' -or $unarmed.totalSessions -ne 0) { throw 'Unarmed handshake was not closed cleanly.' }
  $noGame = Start-JobCase 'armed-without-game'
  $timer = [Diagnostics.Stopwatch]::StartNew()
  Set-Content -LiteralPath ([IO.Path]::ChangeExtension($noGame.job, 'armed')) -Value 'armed'
  if (!$noGame.process.WaitForExit(130000)) { throw 'Detection timeout exceeded the bound.' }
  $noMatch = Read-Case $noGame
  if ($noMatch.totalSessions -ne 0 -or $noMatch.recent[0].status -ne 'notDetected') { throw 'No-game timeout counted as gameplay.' }
  $result = [pscustomobject]@{delayedBySeconds=5;overlappingProcesses=2;observedSeconds=$multi.totalSeconds;preexistingMatchIgnored=$true;launcherStillRunningAtCompletion=$true;failedHandoff=$failed.recent[0].status;unarmed=$unarmed.recent[0].status;noGame=$noMatch.recent[0].status;timeoutObservedSeconds=[Math]::Round($timer.Elapsed.TotalSeconds, 2)}
  $output = Join-Path $project 'benchmarks'
  New-Item -ItemType Directory -Path $output -Force | Out-Null
  $result | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $output 'v0.4-lifecycle.json') -Encoding utf8
  $result
} finally {
  foreach ($process in $owned) {
    if (!$process.HasExited) { Stop-Process -Id $process.Id -ErrorAction SilentlyContinue }
  }
}
