# Upgrade an existing GameVault Cloud installation

For signed stable releases distributed through GitHub Container Registry, use the [one-time deployment migration](CLOUD-DEPLOY.md).

Use the verified feature-branch revision on Ubuntu and on the Windows build machine. The current operator token, agent token, Tailnet address, and SYSTEM startup task carry forward. Use a new credential scoped to a separate library publisher.

## Upgrade the Ubuntu container

1. Save a copy of the current Portainer stack definition and keep the local `gamevault-cloud:phase1` image for rollback. Copy `/etc/gamevault/cloud.json` to a protected backup owned by `root:10001` with mode `0440`. Keep the current Tailscale Serve mapping and grants.
2. On the Ubuntu Docker host, build the replacement image and create the dedicated writable catalog directory.

   ```sh
   sudo install -d -o 10001 -g 10001 -m 0700 /var/lib/gamevault
   sudo docker build --pull -t gamevault-cloud:phase3 ./cloud
   ```

3. Change the existing Portainer stack to [cloud/compose.yaml](../cloud/compose.yaml) and use **Update the stack**. Confirm that any local stack customizations are carried forward. The service still uses host networking for directed LAN broadcast and listens only on `127.0.0.1:8787`. The new SQLite catalog is stored in the dedicated mount. Leave the config bind mount read-only.
4. Run `sudo ss -ltnp 'sport = :8787'` and verify the sole listener is `127.0.0.1:8787`. Run `sudo tailscale serve status` and `sudo tailscale funnel status` and confirm that the existing HTTPS origin remains tailnet-only. From an allowed device, the root URL should display GameVault Cloud and `/v1/status` without credentials should return 401. Verify that a device outside the grants cannot connect. Keep `gamevault.ryandgr.com` and other public ingress out of this setup.
5. Open the existing desktop settings on the ThinkPad and verify PC, Windows agent, and Sunshine status. Sign in to the dashboard at the same HTTPS origin using the existing operator token. The library shows its setup state until enrollment and the first sync succeed.

## Enroll and schedule the Windows library publisher

Run these steps as the Windows account that owns the GameVault library and uses Steam and Epic. The scheduled publisher needs that account's profile and Steam registry. The existing Phase 1 startup agent continues to handle shutdown at the sign-in screen, independently of library sync.

1. Build the Windows publisher from the verified revision. From the repository root in PowerShell, use the same Windows x64 Rust toolchain as GameVault Desktop.

   ```powershell
   npm ci
   npm run build
   node scripts/build-tracker.mjs
   cargo build --locked --manifest-path src-tauri/Cargo.toml --release --features cloud-publisher --bin cloud-publisher
   ```

2. Under the gaming account, obtain the UUID from that user's existing `device.json`. If the desktop uses a custom absolute `GAMEVAULT_DATA_DIR`, set it in this PowerShell session and use the same value for `dataDirectory` in the publisher config below. The default data directory is `%APPDATA%\com.personal.gamevault`. The windowless publisher writes the UUID to redirected output.

   ```powershell
   $app = (Resolve-Path .\src-tauri\target\release\cloud-publisher.exe).Path
   $output = [IO.Path]::GetTempFileName()
   try {
       $process = Start-Process -FilePath $app -ArgumentList 'device-id' -RedirectStandardOutput $output -Wait -PassThru
       if ($process.ExitCode) { throw 'Could not read the GameVault device ID' }
       Get-Content -LiteralPath $output
   } finally { Remove-Item -LiteralPath $output }
   ```
3. Generate a new publisher token privately with `openssl rand -hex 32` and store it in your password manager. On Ubuntu, edit `/etc/gamevault/cloud.json` to add this property alongside the existing properties, using the actual UUID and new token. Keep mode `0440`, owner `root:10001` and existing tokens. Restart the replacement container so it rereads the config.

   ```json
   "library": {
     "deviceId": "<device UUID>",
     "publisherToken": "<new 64-character lowercase hexadecimal token>"
   }
   ```

4. Install the executable and script under the gaming user's private Local AppData. Use a new folder. For an existing installation, verify its ACL and stop its publisher task before replacing files.

   ```powershell
   $publisherDir = Join-Path $env:LOCALAPPDATA 'GameVault Cloud Publisher'
   New-Item -ItemType Directory -Path $publisherDir -ErrorAction Stop | Out-Null
   $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
   icacls.exe $publisherDir /inheritance:r /grant:r ('*{0}:(OI)(CI)F' -f $identity.User.Value) `
       '*S-1-5-18:(OI)(CI)F' '*S-1-5-32-544:(OI)(CI)F'
   if ($LASTEXITCODE) { throw 'Could not secure the publisher directory' }
   Copy-Item -LiteralPath .\src-tauri\target\release\cloud-publisher.exe -Destination $publisherDir -ErrorAction Stop
   Copy-Item -LiteralPath .\cloud\windows\publisher.ps1 -Destination $publisherDir -ErrorAction Stop

   $origin = Read-Host 'Enter the existing HTTPS Tailscale Serve URL'
   $secret = Read-Host 'Enter the new publisher token' -AsSecureString
   $token = [pscredential]::new('GameVault', $secret).GetNetworkCredential().Password
   $publisherConfig = @{ origin = $origin; publisherToken = $token }
   if ($env:GAMEVAULT_DATA_DIR) { $publisherConfig.dataDirectory = $env:GAMEVAULT_DATA_DIR }
   $configPath = Join-Path $publisherDir 'publisher.local.json'
   $publisherConfig | ConvertTo-Json | Set-Content -LiteralPath $configPath -Encoding UTF8 -ErrorAction Stop
   Remove-Variable token, secret, publisherConfig
   icacls.exe "$publisherDir\*"
   ```

5. Verify that only the gaming user, SYSTEM and Administrators can access these files. A one-shot sync can verify enrollment before registering the task.

   ```powershell
   $app = Join-Path $publisherDir 'cloud-publisher.exe'
   $process = Start-Process -FilePath $app -ArgumentList ('sync "{0}"' -f $configPath) -Wait -PassThru
   if ($process.ExitCode) { throw 'Publisher sync failed' }
   ```

6. Register the limited-privilege, interactive task. It runs one sync at sign-in, then waits for dashboard Refresh requests while the user remains signed in. It can respond while Windows is locked or GameVault Desktop is closed.

   ```powershell
   $user = [Security.Principal.WindowsIdentity]::GetCurrent().Name
   $app = Join-Path $publisherDir 'cloud-publisher.exe'
   $action = New-ScheduledTaskAction -Execute $app -Argument ('watch "{0}"' -f $configPath)
   $atLogon = New-ScheduledTaskTrigger -AtLogOn -User $user
   $principal = New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive -RunLevel Limited
   $settings = New-ScheduledTaskSettingsSet -MultipleInstances IgnoreNew -ExecutionTimeLimit ([TimeSpan]::Zero) `
       -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries
   Register-ScheduledTask -TaskName 'GameVault Cloud Publisher' -Action $action -Trigger $atLogon `
       -Principal $principal -Settings $settings -ErrorAction Stop
   Start-ScheduledTask -TaskName 'GameVault Cloud Publisher'
   ```

   The task stays **Running** until sign-out or until stopped. In the private dashboard, click **Refresh** after the initial sync and check for **Gaming PC library sync complete**. Missing artwork is fetched and uploaded in bounded batches across syncs.
7. Verify that adding or removing a game is reflected after a complete scan. To check outage behavior, compare the dashboard while the PC is offline with the previous snapshot. Recheck the existing Wake-on-LAN, shutdown, and Moonlight flow during a planned power test on your hardware.

If the catalog returns HTTP 503 after enrollment, check the container log, the ownership of the catalog mount, and whether the configured UUID matches the stored catalog. Preserve the database while investigating. Phase 1 status and power controls remain available. Restart the container after correcting the catalog issue.

## Enable remote play

After updating both the server and the Windows Publisher through the signed Cloud update workflow, set `library.remoteLaunch` to `true` in the existing server `cloud.json` and set `remoteLaunch` to `true` at the top level of `publisher.local.json` on Windows. Restart the container and the interactive publisher task to load the settings. To disable Play, remove the flags or set them to `false` and restart both components. Keep the existing enrollment and catalog data.

On the client, connect to Tailscale, add the gaming PC's Tailscale address in Moonlight and pair with Sunshine. Ensure Sunshine offers a **Desktop** application with no commands configured. In the dashboard, open an installed game and select **Play**. After the launch is accepted, open the paired PC in Moonlight and select **Desktop**. GameVault Desktop is optional on the client. If a wake ends at the Windows sign-in screen or a lock screen, the gaming user must sign in or unlock the physical console before the request expires. [Sunshine configuration](https://docs.lizardbyte.dev/projects/sunshine/latest/md_docs_2configuration.html)

To browse and switch games entirely inside Moonlight, configure the separate [GameVault Console entry](CONSOLE-MODE.md).

Moonlight Qt on Windows, macOS and Linux also accepts `moonlight stream <paired-host> Desktop` from a local shortcut. The dashboard uses the manual Moonlight handoff because the reviewed Qt and iOS clients lack a supported browser URL handler and Android's native app shortcut is reserved for Android's launcher. Confirm picture and input in Moonlight after connecting. [Qt CLI](https://github.com/moonlight-stream/moonlight-qt/blob/master/app/cli/commandlineparser.cpp) · [Qt browser URI request](https://github.com/moonlight-stream/moonlight-qt/issues/1874) · [iOS URL scheme request](https://github.com/moonlight-stream/moonlight-ios/issues/742) · [Android manifest](https://github.com/moonlight-stream/moonlight-android/blob/master/app/src/main/AndroidManifest.xml)

## Roll back

1. Stop and disable the gaming user's `GameVault Cloud Publisher` task. Keep the existing `GameVault Cloud Agent` startup task running.
2. Restore the saved origin stack definition and the `gamevault-cloud:phase1` image in Portainer. Retain the catalog directory for a later upgrade. Restore the protected Phase 1 config backup if needed, preserving any intentional Phase 1 credential rotations made after the backup.
3. Check the loopback listener and private Tailscale Serve mapping. Verify status in GameVault Desktop. The original startup agent and Moonlight should continue using their existing settings.
