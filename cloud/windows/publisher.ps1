# Run as the gaming user. Keep this task separate from the SYSTEM shutdown agent.
# GameVaultPublisherTask: watch
# One-shot wrapper for legacy task registrations. The signed updater schedules the EXE directly.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$publisher = Join-Path $PSScriptRoot 'cloud-publisher.exe'
$config = Join-Path $PSScriptRoot 'publisher.local.json'
$process = Start-Process -FilePath $publisher -ArgumentList @('sync', ('"{0}"' -f $config)) `
    -WorkingDirectory $PSScriptRoot -WindowStyle Hidden -PassThru
try {
    if (-not $process.WaitForExit(210000)) {
        $process.Kill()
        $process.WaitForExit()
        exit 1
    }
    exit $process.ExitCode
} finally {
    $process.Dispose()
}
