param([int]$RootPid,[ValidateSet('strict','tracking')][string]$Mode,[string]$Output)
$ErrorActionPreference='Stop'
try {
  $all=Get-CimInstance Win32_Process
} catch {
  $all=Get-Process | Select-Object @{n='ProcessId';e={$_.Id}},@{n='ParentProcessId';e={$_.Parent.Id}},@{n='Name';e={$_.ProcessName + '.exe'}}
}
$ids=[Collections.Generic.HashSet[int]]::new();[void]$ids.Add($RootPid)
do {$changed=$false;foreach($item in $all){if($ids.Contains([int]$item.ParentProcessId)-and $ids.Add([int]$item.ProcessId)){$changed=$true}}}while($changed)
$webIds=@($all|Where-Object{$ids.Contains([int]$_.ProcessId)-and $_.Name-eq'msedgewebview2.exe'}|ForEach-Object{[int]$_.ProcessId})
$wait=[Diagnostics.Stopwatch]::StartNew()
while(Get-Process -Id $RootPid -ErrorAction SilentlyContinue){if($wait.Elapsed.TotalSeconds-gt60){throw 'Timed out waiting for the test handoff.'};Start-Sleep -Milliseconds 100}
$exitWatch=[Diagnostics.Stopwatch]::StartNew()
do {$remaining=@($webIds|Where-Object{Get-Process -Id $_ -ErrorAction SilentlyContinue});if(!$remaining.Count){break};Start-Sleep -Milliseconds 100}while($exitWatch.Elapsed.TotalSeconds-lt10)
$helpers=@(Get-Process -Name gamevault-tracker -ErrorAction SilentlyContinue)
$fixture=Get-Process -Name gamevault-fixture -ErrorAction SilentlyContinue
$result=[pscustomobject]@{mode=$Mode;uiPid=$RootPid;rootExited=$true;associatedWebViewsBefore=$webIds.Count;remainingAssociatedWebViews=$remaining.Count;webViewCleanupMs=$exitWatch.ElapsedMilliseconds;helperCount=$helpers.Count;helperPids=@($helpers.Id);helperWorkingSetMB=($helpers.WorkingSet64|Measure-Object -Sum).Sum/1MB;fixtureAliveAtUiExit=[bool]$fixture;observedUtc=[DateTime]::UtcNow.ToString('o')}
$result|ConvertTo-Json -Depth 5|Set-Content -LiteralPath $Output -Encoding utf8
$result
if($remaining.Count-ne0){throw 'Associated WebView processes remained.'}
if($Mode-eq'strict'-and $helpers.Count-ne0){throw 'Strict mode unexpectedly started a tracker.'}
if($Mode-eq'tracking'-and $helpers.Count-ne1){throw 'Expected exactly one session helper.'}
if(!$fixture){throw 'The disposable fixture was not observed alive at UI exit.'}
