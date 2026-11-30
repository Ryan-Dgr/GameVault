# Test the Windows PowerShell verifier with an in-memory test key and a disposable release.
param([string]$TransactionFixture)
$ErrorActionPreference = 'Stop'
$updater = Join-Path $PSScriptRoot 'update-windows.ps1'
$windowsPowerShell = Join-Path ([Environment]::SystemDirectory) 'WindowsPowerShell\v1.0\powershell.exe'

if ($TransactionFixture) {
    Set-StrictMode -Version Latest
    # Exercise the deployed file/journal helpers under Windows PowerShell 5.1.
    # The scheduler calls and filesystem security checks are mocked on fixture paths.
    $ast = [Management.Automation.Language.Parser]::ParseFile($updater, [ref]$null, [ref]$null)
    $helpers = @('Set-State', 'Get-State', 'Get-BackupPath', 'Install-Payload', 'Restore-IncompleteUpdate',
        'Set-PublisherSchedule')
    foreach ($definition in $ast.FindAll({
        param($item)
        $item -is [Management.Automation.Language.FunctionDefinitionAst] -and $item.Name -in $helpers
    }, $false)) {
        . ([scriptblock]::Create($definition.Extent.Text))
    }
    function Assert-ProtectedItem($Path) {}
    function Set-AgentOwner($Path) {}
    function Stop-CloudTask { $script:stopped++ }
    function Start-CloudTask($CheckPublisher) { $script:started++ }
    $script:stopped = 0
    $script:started = 0
    $directory = $TransactionFixture
    $files = @('agent.ps1')
    $backupName = 'cloud-backup-' + ('a' * 32)
    $backup = Join-Path $directory $backupName
    $null = New-Item -ItemType Directory -Path $backup
    $installed = Join-Path $directory 'agent.ps1'
    $original = Join-Path $backup 'agent.ps1'
    $pending = Join-Path $directory 'cloud-update-pending.json'
    try {
        [IO.File]::WriteAllText($installed, 'failed candidate')
        [IO.File]::WriteAllText($original, 'known-good agent')
        Set-State 'cloud-update-pending.json' @{ backup = $backupName; replacing = $false }
        Set-State 'cloud-update-pending.json' @{ backup = $backupName; replacing = $true }
        Restore-IncompleteUpdate
        if ([IO.File]::ReadAllText($installed) -cne 'known-good agent' -or
            (Test-Path -LiteralPath $pending) -or $script:stopped -ne 1 -or $script:started -ne 1) {
            throw 'Windows update recovery did not restore the original payload and clear the journal.'
        }
        Write-Output 'Windows PowerShell 5.1 atomic state and payload rollback verified.'
    } finally {
        if (Test-Path -LiteralPath $original) { Remove-Item -LiteralPath $original }
        if (Test-Path -LiteralPath $backup) { Remove-Item -LiteralPath $backup }
    }

    $taskName = 'Fixture publisher task'
    $taskScript = 'publisher.ps1'
    $files = @($taskScript)
    $publisherApp = Join-Path $directory 'cloud-publisher.exe'
    $watchArguments = 'watch "{0}"' -f (Join-Path $directory 'publisher.local.json')
    $arguments = '-File "{0}"'
    $powershell = $windowsPowerShell
    $wrapper = Join-Path $directory $taskScript
    $legacy = Join-Path $backup $taskScript
    $script:action = @{ Execute = $powershell; Argument = ($arguments -f $wrapper) }
    $script:trigger = $null
    $script:settings = $null
    function Get-ScheduledTask($TaskPath, $TaskName) {
        @{ Actions = @($script:action); Principal = @{ UserId = 'Fixture user' } }
    }
    function New-ScheduledTaskAction($Execute, $Argument) { @{ Execute = $Execute; Argument = $Argument } }
    function New-ScheduledTaskTrigger([switch]$AtLogOn, $User) { @{ AtLogOn = $AtLogOn; User = $User } }
    function New-ScheduledTaskSettingsSet($MultipleInstances, $ExecutionTimeLimit,
        [switch]$AllowStartIfOnBatteries, [switch]$DontStopIfGoingOnBatteries, [switch]$Disable) {
        @{ MultipleInstances = $MultipleInstances; ExecutionTimeLimit = $ExecutionTimeLimit; Disable = $Disable }
    }
    function Set-ScheduledTask($TaskName, $TaskPath, $Action, $Trigger, $Settings) {
        $script:action = $Action
        $script:trigger = $Trigger
        $script:settings = $Settings
    }
    try {
        [IO.File]::WriteAllText($wrapper, "# GameVaultPublisherTask: watch`r`n")
        if (-not (Set-PublisherSchedule) -or $script:action.Execute -ne $publisherApp -or
            $script:action.Argument -cne $watchArguments -or -not $script:trigger.AtLogOn -or
            $script:trigger.User -cne 'Fixture user' -or $script:settings.ExecutionTimeLimit -ne [TimeSpan]::Zero -or
            $script:settings.MultipleInstances -ne 'IgnoreNew' -or -not $script:settings.Disable) {
            throw 'Publisher migration did not configure the windowless, sign-in-only task.'
        }
        [IO.File]::WriteAllText($wrapper, '# Legacy publisher wrapper')
        if ((Set-PublisherSchedule) -or $script:action.Execute -ne $powershell -or
            $script:action.Argument -cne ($arguments -f $wrapper) -or -not $script:trigger.AtLogOn) {
            throw 'Publisher rollback did not restore the legacy logon-only action.'
        }
        Write-Output 'Windows Publisher task migration and legacy rollback verified with scheduler fixtures.'

        $null = New-Item -ItemType Directory -Path $backup
        [IO.File]::Copy($wrapper, $legacy)
        Set-State 'cloud-update-pending.json' @{ backup = $backupName; replacing = $false; wasDisabled = $true }
        Restore-IncompleteUpdate
        if ((Test-Path -LiteralPath $pending) -or $script:stopped -ne 1 -or $script:started -ne 1) {
            throw 'Recovery before payload replacement touched the disabled Publisher.'
        }

        [IO.File]::WriteAllText($wrapper, "# GameVaultPublisherTask: watch`r`n")
        $null = Set-PublisherSchedule
        Set-State 'cloud-update-pending.json' @{ backup = $backupName; replacing = $true; wasDisabled = $true }
        Restore-IncompleteUpdate
        if ([IO.File]::ReadAllText($wrapper) -cne '# Legacy publisher wrapper' -or
            (Test-Path -LiteralPath $pending) -or $script:stopped -ne 2 -or $script:started -ne 1 -or
            $script:action.Execute -ne $powershell -or -not $script:trigger.AtLogOn -or -not $script:settings.Disable) {
            throw 'Recovery after payload replacement did not restore the disabled legacy Publisher.'
        }
        Write-Output 'Interrupted migration preserves a disabled legacy Publisher.'
    } finally {
        if (Test-Path -LiteralPath $legacy) { Remove-Item -LiteralPath $legacy }
        if (Test-Path -LiteralPath $backup) { Remove-Item -LiteralPath $backup }
        if (Test-Path -LiteralPath $wrapper) { Remove-Item -LiteralPath $wrapper }
    }
    return
}

$root = Join-Path ([IO.Path]::GetTempPath()) ('gamevault-signing-test-' + [Guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $root
$private = [Security.Cryptography.RSA]::Create(3072)
$hash = [Security.Cryptography.HashAlgorithmName]::SHA256
$padding = [Security.Cryptography.RSASignaturePadding]::Pkcs1
$request = [Security.Cryptography.X509Certificates.CertificateRequest]::new('CN=Disposable Cloud test', $private, $hash, $padding)
$certificate = $request.CreateSelfSigned([DateTimeOffset]::UtcNow.AddMinutes(-1), [DateTimeOffset]::UtcNow.AddDays(1))
$certificatePath = Join-Path $root 'test.cer'
$zip = Join-Path $root 'cloud-windows.zip'
$manifest = Join-Path $root 'cloud-release.json'
$signature = Join-Path $root 'cloud-release.json.sig'

function Sign-Fixture([string]$Version) {
    $doc = [ordered]@{
        schema = 1; version = $Version; commit = ('a' * 40)
        image = ('ghcr.io/ryan-dgr/gamevault-cloud@sha256:' + ('a' * 64))
        assets = [ordered]@{
            'cloud-windows.zip' = (Get-FileHash -LiteralPath $zip).Hash.ToLowerInvariant()
            'update-linux.py' = '0' * 64; 'update-windows.ps1' = '0' * 64; 'compose.yaml' = '0' * 64
        }
    }
    $bytes = [Text.Encoding]::UTF8.GetBytes(($doc | ConvertTo-Json -Depth 4 -Compress))
    [IO.File]::WriteAllBytes($manifest, $bytes)
    [IO.File]::WriteAllBytes($signature, $private.SignData($bytes, $hash, $padding))
}

function Assert-Outcome([bool]$Success) {
    $ErrorActionPreference = 'Continue'
    $result = & $windowsPowerShell -NoProfile -NonInteractive -ExecutionPolicy RemoteSigned -File $updater `
        -VerifyOnly -CertificatePath $certificatePath -ApprovedVersion cloud-v1.2.3 -ReleaseDirectory $root 2>&1
    if (($LASTEXITCODE -eq 0) -ne $Success) { throw ($result | Out-String) }
}

try {
    [IO.File]::WriteAllBytes($certificatePath, $certificate.RawData)
    $payload = foreach ($name in 'agent.ps1', 'publisher.ps1', 'cloud-publisher.exe') {
        $file = Join-Path $root $name
        [IO.File]::WriteAllText($file, 'fixture')
        $file
    }
    Compress-Archive -LiteralPath $payload -DestinationPath $zip
    Sign-Fixture 'cloud-v1.2.3'
    Assert-Outcome $true
    [IO.File]::AppendAllText($manifest, ' ')
    Assert-Outcome $false
    Sign-Fixture 'cloud-v1.2.4'
    Assert-Outcome $false
    Sign-Fixture 'cloud-v1.2.3'
    [IO.File]::AppendAllText($zip, 'tamper')
    Assert-Outcome $false
    $foreign = Join-Path $root 'foreign.ps1'
    [IO.File]::WriteAllText($foreign, 'unexpected')
    Compress-Archive -LiteralPath ($payload + $foreign) -DestinationPath $zip -Force
    Sign-Fixture 'cloud-v1.2.3'
    Assert-Outcome $false
    Write-Output 'Verified signature, expected version, tamper rejection, and exact Windows package allowlist.'
    & $windowsPowerShell -NoProfile -NonInteractive -ExecutionPolicy RemoteSigned -File $PSCommandPath -TransactionFixture $root
    if ($LASTEXITCODE) { throw 'Windows PowerShell transaction fixture failed.' }
} finally {
    $certificate.Dispose()
    $private.Dispose()
    # Remove only files created in the fresh, non-recursive fixture directory.
    Get-ChildItem -LiteralPath $root -File | Remove-Item -ErrorAction Stop
    Remove-Item -LiteralPath $root
}
