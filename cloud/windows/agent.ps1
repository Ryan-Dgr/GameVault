# Run from an administrator-controlled directory as a single startup task.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Net.Http

$configPath = Join-Path $PSScriptRoot 'agent.local.json'
try {
    $config = Get-Content -LiteralPath $configPath -Raw | ConvertFrom-Json
    if ($config.origin -isnot [string] -or
        $config.origin -cnotmatch '\Ahttps://[a-z0-9-]+\.[a-z0-9-]+\.ts\.net(?::[1-9][0-9]{0,4})?/?\z' -or
        $config.token -isnot [string] -or $config.token -cnotmatch '\A[0-9a-f]{64}\z') {
        throw 'Invalid configuration.'
    }
    $endpoint = [Uri]($config.origin.TrimEnd('/') + '/v1/agent/heartbeat')
} catch {
    throw 'Set a valid HTTPS Tailscale origin and agent token in agent.local.json.'
}

[System.Net.ServicePointManager]::SecurityProtocol = [System.Net.SecurityProtocolType]::Tls12
$handler = [System.Net.Http.HttpClientHandler]::new()
$handler.AllowAutoRedirect = $false
$handler.UseProxy = $false
$handler.UseCookies = $false
$client = [System.Net.Http.HttpClient]::new($handler)
$client.Timeout = [TimeSpan]::FromSeconds(4)
$client.MaxResponseContentBufferSize = 1024
$client.DefaultRequestHeaders.Authorization = [System.Net.Http.Headers.AuthenticationHeaderValue]::new('Bearer', $config.token)
$client.DefaultRequestHeaders.Add('GameVault-Agent-Run', [Guid]::NewGuid().ToString())
$shutdownExecutable = Join-Path ([Environment]::SystemDirectory) 'shutdown.exe'

try {
    while ($true) {
        $response = $null
        try {
            $response = $client.PostAsync($endpoint, $null).GetAwaiter().GetResult()
            if ([int]$response.StatusCode -eq 200) {
                $content = $response.Content.ReadAsStringAsync().GetAwaiter().GetResult()
                $message = ConvertFrom-Json -InputObject $content
                if ($message.command -is [string] -and $message.command -ceq 'shutdown') {
                    & $shutdownExecutable /s /t 0
                }
            }
        } catch {
            # Network failures expire on the server. Never replay a received command.
        } finally {
            if ($null -ne $response) { $response.Dispose() }
        }
        Start-Sleep -Seconds 5
    }
} finally {
    $client.Dispose()
}
