# Requires Windows PowerShell 5.1 or later. The normal updater uses the installed trust anchor.
[CmdletBinding(DefaultParameterSetName = 'Update')]
param(
    [Parameter(Mandatory, ParameterSetName = 'Update')]
    [Parameter(Mandatory, ParameterSetName = 'Verify')]
    [ValidatePattern('\Acloud-v(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})\z')]
    [string]$ApprovedVersion,
    [Parameter(Mandatory, ParameterSetName = 'Update')]
    [Parameter(Mandatory, ParameterSetName = 'Verify')]
    [string]$ReleaseDirectory,
    [Parameter(Mandatory, ParameterSetName = 'Update')]
    [Parameter(Mandatory, ParameterSetName = 'Recover')]
    [Parameter(Mandatory, ParameterSetName = 'Rollback')]
    [ValidateSet('Agent', 'Publisher')]
    [string]$Role,
    [Parameter(Mandatory, ParameterSetName = 'Verify')]
    [switch]$VerifyOnly,
    [Parameter(Mandatory, ParameterSetName = 'Verify')]
    [string]$CertificatePath,
    [Parameter(Mandatory, ParameterSetName = 'Recover')]
    [switch]$Recover,
    [Parameter(Mandatory, ParameterSetName = 'Rollback')]
    [switch]$Rollback
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression
$assetNames = @('cloud-windows.zip', 'update-linux.py', 'update-windows.ps1', 'compose.yaml')
$packageFiles = @('agent.ps1', 'publisher.ps1', 'cloud-publisher.exe')

function Read-SmallFile([string]$Path, [int]$Limit) {
    $file = [IO.File]::Open($Path, 'Open', 'Read', 'Read')
    try {
        if ($file.Length -lt 1 -or $file.Length -gt $Limit) { throw 'Unexpected release file size.' }
        $reader = [IO.BinaryReader]::new($file)
        return ,$reader.ReadBytes([int]$file.Length)
    } finally { $file.Dispose() }
}

function Read-VerifiedRelease([string]$Certificate) {
    $body = Read-SmallFile (Join-Path $ReleaseDirectory 'cloud-release.json') 8192
    $signature = Read-SmallFile (Join-Path $ReleaseDirectory 'cloud-release.json.sig') 1024
    $cert = [Security.Cryptography.X509Certificates.X509Certificate2]::new($Certificate)
    $key = [Security.Cryptography.X509Certificates.RSACertificateExtensions]::GetRSAPublicKey($cert)
    try {
        if ($null -eq $key -or $key.KeySize -lt 3072 -or
            -not $key.VerifyData($body, $signature, [Security.Cryptography.HashAlgorithmName]::SHA256,
                [Security.Cryptography.RSASignaturePadding]::Pkcs1)) {
            throw 'Cloud release signature did not verify against the pinned certificate.'
        }
    } finally {
        if ($null -ne $key) { $key.Dispose() }
        $cert.Dispose()
    }
    $json = [Text.UTF8Encoding]::new($false, $true).GetString($body)
    if ($json.Contains('\')) { throw 'Cloud release manifest does not use the canonical field spelling.' }
    $manifest = $json | ConvertFrom-Json
    $fields = @('schema', 'version', 'commit', 'image', 'assets')
    foreach ($field in $fields + $assetNames) {
        if ([regex]::Matches($json, ('"{0}"\s*:' -f [regex]::Escape($field))).Count -ne 1) {
            throw 'Unexpected or duplicate Cloud manifest field.'
        }
    }
    if (@($manifest.PSObject.Properties.Name).Count -ne $fields.Count -or
        @($manifest.assets.PSObject.Properties.Name).Count -ne $assetNames.Count -or
        ($manifest.schema -isnot [int] -and $manifest.schema -isnot [long]) -or $manifest.schema -ne 1 -or
        $manifest.version -isnot [string] -or $manifest.commit -isnot [string] -or $manifest.image -isnot [string] -or
        $manifest.version -cne $ApprovedVersion -or
        $manifest.commit -cnotmatch '\A[0-9a-f]{40}\z' -or
        $manifest.image -cnotmatch '\Aghcr\.io/ryan-dgr/gamevault-cloud@sha256:[0-9a-f]{64}\z') {
        throw 'Manifest does not match the approved Cloud release.'
    }
    foreach ($name in $assetNames) {
        if ($manifest.assets.$name -isnot [string] -or $manifest.assets.$name -cnotmatch '\A[0-9a-f]{64}\z') {
            throw 'Invalid asset hash.'
        }
    }
    return $manifest
}

function Open-VerifiedPackage($Manifest, [string]$Destination) {
    $file = [IO.File]::Open((Join-Path $ReleaseDirectory 'cloud-windows.zip'), 'Open', 'Read', 'Read')
    $sha = [Security.Cryptography.SHA256]::Create()
    try {
        if ($file.Length -gt 16MB) { throw 'Windows package exceeds its size limit.' }
        $hash = ([BitConverter]::ToString($sha.ComputeHash($file))).Replace('-', '').ToLowerInvariant()
        if ($hash -cne $Manifest.assets.'cloud-windows.zip') { throw 'Windows package hash did not verify.' }
        $file.Position = 0
        $zip = [IO.Compression.ZipArchive]::new($file, [IO.Compression.ZipArchiveMode]::Read, $true)
        try {
            if ($zip.Entries.Count -ne $packageFiles.Count) { throw 'Unexpected Windows package contents.' }
            foreach ($name in $packageFiles) {
                $entries = @($zip.Entries | Where-Object { $_.FullName -ceq $name })
                if ($entries.Count -ne 1 -or $entries[0].Length -lt 1) { throw 'Invalid Windows package entry.' }
                $entry = $entries[0]
                $unixType = ($entry.ExternalAttributes -shr 16) -band 0xf000
                if ($unixType -notin @(0, 0x8000) -or ($entry.ExternalAttributes -band 0x10)) {
                    throw 'Windows package entry is not a regular file.'
                }
                $limit = if ($name.EndsWith('.exe')) { 16MB } else { 64KB }
                if ($entry.Length -gt $limit) { throw 'Windows payload exceeds its size limit.' }
                if ($Destination) {
                    $inputStream = $entry.Open()
                    try {
                        $reader = [IO.BinaryReader]::new($inputStream)
                        $data = $reader.ReadBytes([int]$entry.Length)
                        if ($data.Length -ne $entry.Length -or $inputStream.ReadByte() -ne -1) {
                            throw 'Invalid Windows package entry length.'
                        }
                        [IO.File]::WriteAllBytes((Join-Path $Destination $name), $data)
                        if ($name.EndsWith('.ps1')) {
                            $parseErrors = $null
                            $null = [Management.Automation.Language.Parser]::ParseFile(
                                (Join-Path $Destination $name), [ref]$null, [ref]$parseErrors)
                            if ($parseErrors.Count) { throw 'Signed script did not parse.' }
                        }
                    } finally { $inputStream.Dispose() }
                }
            }
        } finally { $zip.Dispose() }
    } finally {
        $sha.Dispose()
        $file.Dispose()
    }
}

if ($VerifyOnly) {
    $manifest = Read-VerifiedRelease $CertificatePath
    Open-VerifiedPackage $manifest ''
    Write-Output "Verified Windows package for $ApprovedVersion."
    return
}

$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$admin = [Security.Principal.WindowsPrincipal]::new($identity)
$systemSid = 'S-1-5-18'
$adminSid = 'S-1-5-32-544'
$trustedSids = @($systemSid, $adminSid)
$powershell = Join-Path ([Environment]::SystemDirectory) 'WindowsPowerShell\v1.0\powershell.exe'
if ($Role -eq 'Agent') {
    if (-not $admin.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
        throw 'Run the Agent update from an elevated PowerShell session.'
    }
    $directory = Join-Path ([Environment]::GetFolderPath('ProgramFiles')) 'GameVault Cloud Agent'
    $taskName = 'GameVault Cloud Agent'
    $taskScript = 'agent.ps1'
    $files = @($taskScript)
    $taskSid = $systemSid
    $arguments = '-NoProfile -NonInteractive -ExecutionPolicy RemoteSigned -File "{0}"'
} else {
    if ($identity.User.Value -eq $systemSid) { throw 'Run the Publisher update as the gaming user.' }
    $directory = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'GameVault Cloud Publisher'
    $taskName = 'GameVault Cloud Publisher'
    $taskScript = 'publisher.ps1'
    $files = @($taskScript, 'cloud-publisher.exe')
    $taskSid = $identity.User.Value
    $trustedSids += $taskSid
    $arguments = '-NoProfile -NonInteractive -WindowStyle Hidden -ExecutionPolicy RemoteSigned -File "{0}"'
    $publisherApp = Join-Path $directory 'cloud-publisher.exe'
    $publisherConfig = Join-Path $directory 'publisher.local.json'
    $watchArguments = 'watch "{0}"' -f $publisherConfig
}

function Assert-ProtectedItem([string]$Path) {
    $item = Get-Item -LiteralPath $Path -Force
    if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Updater path is a reparse point.' }
    $acl = Get-Acl -LiteralPath $Path
    $owner = $acl.GetOwner([Security.Principal.SecurityIdentifier]).Value
    if ($owner -notin $trustedSids) { throw 'Updater path has an unexpected owner.' }
    foreach ($rule in $acl.GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier])) {
        if ($rule.AccessControlType -eq 'Allow' -and $rule.IdentityReference.Value -notin $trustedSids) {
            throw 'Updater path is accessible to an unexpected identity.'
        }
    }
}

function Set-AgentOwner([string]$Path) {
    if ($Role -eq 'Agent') {
        $icacls = Join-Path ([Environment]::SystemDirectory) 'icacls.exe'
        & $icacls $Path /setowner ('*' + $adminSid) | Out-Null
        if ($LASTEXITCODE) { throw 'Could not secure the new Agent file owner.' }
    }
}

function Resolve-Sid([string]$User) {
    if ($User -match '\AS-1-') { return $User }
    return [Security.Principal.NTAccount]::new($User).Translate([Security.Principal.SecurityIdentifier]).Value
}

for ($item = [IO.DirectoryInfo]::new($directory); $null -ne $item; $item = $item.Parent) {
    if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Updater path traverses a reparse point.' }
}
Assert-ProtectedItem $directory
$task = Get-ScheduledTask -TaskPath '\' -TaskName $taskName
$legacyAction = $task.Actions[0].Execute -eq $powershell -and
    $task.Actions[0].Arguments -eq ($arguments -f (Join-Path $directory $taskScript))
$watchAction = $Role -eq 'Publisher' -and $task.Actions[0].Execute -eq $publisherApp -and
    $task.Actions[0].Arguments -eq $watchArguments
if (@($task.Actions).Count -ne 1 -or
    (Resolve-Sid $task.Principal.UserId) -ne $taskSid -or
    (-not $legacyAction -and -not $watchAction) -or
    ($Role -eq 'Publisher' -and ($task.Principal.RunLevel -ne 'Limited' -or $task.Principal.LogonType -ne 'Interactive'))) {
    throw 'Existing scheduled task does not match the supported installation.'
}

function Set-State([string]$Name, $Value) {
    $destination = Join-Path $directory $Name
    $temporary = Join-Path $directory ([Guid]::NewGuid().ToString('N') + '.tmp')
    [IO.File]::WriteAllText($temporary, ($Value | ConvertTo-Json -Depth 5 -Compress))
    Set-AgentOwner $temporary
    if (Test-Path -LiteralPath $destination) {
        Assert-ProtectedItem $destination
        [IO.File]::Replace($temporary, $destination, [NullString]::Value)
    } else { [IO.File]::Move($temporary, $destination) }
}

function Get-State([string]$Name) {
    $path = Join-Path $directory $Name
    if (Test-Path -LiteralPath $path) {
        Assert-ProtectedItem $path
        return (Get-Content -LiteralPath $path -Raw | ConvertFrom-Json)
    }
}

function Stop-CloudTask {
    $existing = Get-ScheduledTask -TaskName $taskName -TaskPath '\'
    if ($existing.State -ne 'Disabled') {
        $null = Disable-ScheduledTask -InputObject $existing
        Stop-ScheduledTask -InputObject $existing
    }
    for ($i = 0; $i -lt 20; $i++) {
        if ((Get-ScheduledTask -TaskName $taskName -TaskPath '\').State -ne 'Running') {
            if ($Role -eq 'Agent') { return }
            try {
                $app = Join-Path $directory 'cloud-publisher.exe'
                $exclusive = [IO.File]::Open($app, 'Open', 'ReadWrite', 'None')
                $exclusive.Dispose()
                return
            } catch [IO.IOException] {
                # The task wrapper may have left a completing one-shot publisher process.
            }
        }
        Start-Sleep -Milliseconds 500
    }
    throw 'The Cloud task did not stop.'
}

function Set-PublisherSchedule {
    $script = Join-Path $directory $taskScript
    $watch = [bool](Select-String -LiteralPath $script -Pattern '^# GameVaultPublisherTask: watch$' -CaseSensitive -Quiet)
    $existing = Get-ScheduledTask -TaskPath '\' -TaskName $taskName
    if ($watch) {
        $action = New-ScheduledTaskAction -Execute $publisherApp -Argument $watchArguments
        $limit = [TimeSpan]::Zero
    } elseif ($existing.Actions[0].Execute -eq $publisherApp) {
        # Rolling back across the migration retains a logon-only task.
        $action = New-ScheduledTaskAction -Execute $powershell -Argument ($arguments -f $script)
        $limit = New-TimeSpan -Minutes 4
    } else {
        return $false
    }
    $logon = New-ScheduledTaskTrigger -AtLogOn -User $existing.Principal.UserId
    $settings = New-ScheduledTaskSettingsSet -MultipleInstances IgnoreNew -ExecutionTimeLimit $limit `
        -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -Disable
    $null = Set-ScheduledTask -TaskName $taskName -TaskPath '\' -Action $action -Trigger $logon -Settings $settings
    return $watch
}

function Start-CloudTask([bool]$CheckPublisher) {
    $watch = $false
    if ($Role -eq 'Publisher') {
        if ($CheckPublisher) {
            Assert-ProtectedItem $publisherConfig
            $check = Start-Process -FilePath $publisherApp -ArgumentList ('self-check "{0}"' -f $publisherConfig) `
                -WindowStyle Hidden -Wait -PassThru
            try {
                if ($check.ExitCode) { throw 'Installed publisher failed its offline configuration check.' }
            } finally { $check.Dispose() }
        }
        $watch = Set-PublisherSchedule
    }
    $null = Enable-ScheduledTask -TaskName $taskName -TaskPath '\'
    Start-ScheduledTask -TaskName $taskName -TaskPath '\'
    if ($Role -eq 'Agent' -or $watch) {
        Start-Sleep -Seconds 5
        if ((Get-ScheduledTask -TaskName $taskName -TaskPath '\').State -ne 'Running') {
            throw "The Cloud $Role task did not stay running."
        }
    }
}

function Get-BackupPath([string]$Name) {
    if ($Name -cnotmatch '\Acloud-backup-[a-f0-9]{32}\z') { throw 'Invalid rollback directory.' }
    $path = Join-Path $directory $Name
    Assert-ProtectedItem $path
    return $path
}

function Install-Payload([string]$From) {
    foreach ($name in $files) {
        $source = Join-Path $From $name
        $destination = Join-Path $directory $name
        Assert-ProtectedItem $source
        if (Test-Path -LiteralPath $destination) { Assert-ProtectedItem $destination }
        $temporary = Join-Path $directory ([Guid]::NewGuid().ToString('N') + '.tmp')
        [IO.File]::Copy($source, $temporary)
        Set-AgentOwner $temporary
        if (Test-Path -LiteralPath $destination) {
            [IO.File]::Replace($temporary, $destination, [NullString]::Value)
        } else { [IO.File]::Move($temporary, $destination) }
    }
}

function Restore-IncompleteUpdate {
    $journal = Get-State 'cloud-update-pending.json'
    if ($null -eq $journal) { return }
    $state = Get-State 'cloud-update.json'
    if ($null -eq $state -or $state.backup -cne $journal.backup) {
        if ($journal.replacing) {
            Stop-CloudTask
            Install-Payload (Get-BackupPath $journal.backup)
        }
        if ($null -ne $journal.PSObject.Properties['wasDisabled'] -and $journal.wasDisabled) {
            if ($journal.replacing) { $null = Set-PublisherSchedule }
        } else {
            Start-CloudTask $false
        }
    }
    Remove-Item -LiteralPath (Join-Path $directory 'cloud-update-pending.json')
}

$lockPath = Join-Path $directory 'cloud-update.lock'
if (Test-Path -LiteralPath $lockPath) { Assert-ProtectedItem $lockPath }
$lock = [IO.File]::Open($lockPath, 'OpenOrCreate', 'ReadWrite', 'None')
try {
    Set-AgentOwner $lockPath
    if ($Recover) { Restore-IncompleteUpdate; return }
    if ($null -ne (Get-State 'cloud-update-pending.json')) {
        throw 'Use -Recover to finish the interrupted update first.'
    }
    $wasDisabled = (Get-ScheduledTask -TaskName $taskName -TaskPath '\').State -eq 'Disabled'
    if ($wasDisabled -and ($Role -ne 'Publisher' -or -not $legacyAction -or $Rollback)) {
        throw 'Enable the existing task before updating it.'
    }
    $state = Get-State 'cloud-update.json'
    if ($null -eq $state) { $state = @{ current = ''; highest = ''; backup = ''; previous = '' } }
    $highest = $state.highest
    if ($Rollback) {
        $source = Get-BackupPath $state.backup
        $newVersion = $state.previous
    } else {
        if ($highest -and ([version]$ApprovedVersion.Substring(7)) -le ([version]$highest.Substring(7))) {
            throw 'Forward updates must be newer than the highest installed version.'
        }
        $certificate = Join-Path $directory 'cloud-release-signing.cer'
        Assert-ProtectedItem $certificate
        $manifest = Read-VerifiedRelease $certificate
        $source = Join-Path $directory ('cloud-stage-' + [Guid]::NewGuid().ToString('N'))
        $null = New-Item -ItemType Directory -Path $source
        Set-AgentOwner $source
        Open-VerifiedPackage $manifest $source
        foreach ($name in $packageFiles) { Set-AgentOwner (Join-Path $source $name) }
        $newVersion = $ApprovedVersion
        $highest = $ApprovedVersion
    }
    $backupName = 'cloud-backup-' + [Guid]::NewGuid().ToString('N')
    $backup = Join-Path $directory $backupName
    $null = New-Item -ItemType Directory -Path $backup
    Set-AgentOwner $backup
    foreach ($name in $files) {
        $path = Join-Path $directory $name
        Assert-ProtectedItem $path
        [IO.File]::Copy($path, (Join-Path $backup $name))
        Set-AgentOwner (Join-Path $backup $name)
    }
    $journal = @{ backup = $backupName; replacing = $false; wasDisabled = $wasDisabled }
    Set-State 'cloud-update-pending.json' $journal
    try {
        Stop-CloudTask
        $journal.replacing = $true
        Set-State 'cloud-update-pending.json' $journal
        Install-Payload $source
        Start-CloudTask (-not $Rollback)
        Set-State 'cloud-update.json' @{
            current = $newVersion; highest = $highest; backup = $backupName; previous = $state.current
        }
        Remove-Item -LiteralPath (Join-Path $directory 'cloud-update-pending.json')
    } catch {
        Restore-IncompleteUpdate
        throw
    }
    Write-Output "Cloud $Role update finished. The previous files are in $backupName."
} finally { $lock.Dispose() }
