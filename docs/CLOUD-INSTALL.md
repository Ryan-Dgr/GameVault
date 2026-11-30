# Install GameVault Cloud

GameVault on the ThinkPad connects to your Ubuntu server over Tailscale HTTPS. Ubuntu sends Wake-on-LAN on the physical LAN and checks the gaming PC's Sunshine port over Tailscale. A small Windows startup task makes outbound HTTPS requests to pick up shutdown commands. You still use the existing Moonlight client to pair and stream directly from Sunshine.

If Phase 1 is already running, follow the [upgrade and rollback procedure](CLOUD-UPGRADE.md). For a new installation, complete the steps below, then follow the publisher setup in that guide to enable the dashboard library.

## 1. Prepare Ubuntu

Use the checkout containing this change on your HP OMEN. These steps assume a standalone, rootful Docker Engine managed by Portainer and Tailscale running on Ubuntu itself.

1. Look up the Ubuntu LAN IPv4 address and directed broadcast with `ip -4 addr`. Use the interface that reaches the gaming PC's Wake-on-LAN network. Reserve its source address in DHCP or configure a static address.
2. Get the MAC of the gaming PC adapter that already works with Wake-on-LAN. On the gaming PC, run `tailscale ip -4` to get the address for the Sunshine probe and Moonlight.
3. Generate two independent 32-byte random tokens as 64 lowercase hex characters. You can generate each with `openssl rand -hex 32` in a private terminal. Keep them in your password manager as **operator token** and **agent token**.
4. From the GameVault checkout on Ubuntu, install the example config with restricted read access and edit it outside the checkout.

   ```sh
   sudo install -d -o root -g 10001 -m 0750 /etc/gamevault
   sudo install -o root -g 10001 -m 0440 cloud/cloud.example.json /etc/gamevault/cloud.json
   sudoedit /etc/gamevault/cloud.json
   ```

   Set both tokens, your device name, `sunshineHost`, and all three `wake` fields. `sunshinePort` is the Sunshine GameStream HTTP TCP port, usually `47989`. Check that the file is owned by `root:10001` with mode `0440` after editing. The container reads it as numeric user and group `10001`. [Sunshine configuration](https://docs.lizardbyte.dev/projects/sunshine/latest/md_docs_2configuration.html)

## 2. Add the Portainer stack

1. Build the image on the same Ubuntu Docker Engine that Portainer manages.

   ```sh
   sudo install -d -o 10001 -g 10001 -m 0700 /var/lib/gamevault
   sudo docker build --pull -t gamevault-cloud:phase3 ./cloud
   ```

2. In Portainer, open the Ubuntu Docker Standalone environment. Choose **Stacks → Add stack → Web editor**, name it `gamevault-cloud`, paste [cloud/compose.yaml](../cloud/compose.yaml), and select **Deploy the stack**. The stack references the local image. [Portainer stack documentation](https://docs.portainer.io/user/docker/stacks/add)
3. Check the container logs for `GameVault Cloud listening on 127.0.0.1:8787.` On Ubuntu, run `sudo ss -ltnp 'sport = :8787'` and confirm that the only address is `127.0.0.1:8787`. From the host, `curl -i http://127.0.0.1:8787/v1/status` should return `401`. Linux host networking lets the container send directed UDP broadcast from your LAN interface and reach the PC's Tailscale address. [Docker host networking](https://docs.docker.com/engine/network/drivers/host/)

## 3. Set up private HTTPS

1. Review `sudo tailscale serve status` and `sudo tailscale funnel status` on Ubuntu. This example uses a dedicated HTTPS port, `8443`. Use a free port if you already have a listener on it. Keep GameVault out of Funnel, public reverse proxies, and router port forwards.
2. In your Tailscale access policy, allow TCP `8443` to the Ubuntu node only from the ThinkPad and gaming PC. Allow the Ubuntu node to reach the gaming PC's Sunshine TCP port, and retain the existing Moonlight streaming grants from the ThinkPad. Review existing wildcard grants as access rules are additive. Add a policy test for a device that should be denied. [Tailscale grants syntax](https://tailscale.com/docs/reference/syntax/grants)
3. With MagicDNS and HTTPS enabled, start Serve and keep the HTTPS URL it prints. Include the port in both clients.

   ```sh
   sudo tailscale serve --bg --https=8443 http://127.0.0.1:8787
   sudo tailscale serve status
   sudo tailscale funnel status
   ```

   Confirm that Serve lists the proxy as tailnet-only and that Funnel has no entry exposing it. From an allowed Tailscale device, an unauthenticated request to `/v1/status` should get `401` over HTTPS. Repeat from an off-tailnet device and a tailnet device without a grant. Neither should be able to connect. Also verify that the Ubuntu LAN address on port `8787` is unreachable from another machine. [Tailscale Serve documentation](https://tailscale.com/docs/reference/tailscale-cli/serve)

## 4. Set up the Windows shutdown worker

Enable **Run unattended** in the gaming PC's Tailscale preferences so it connects before sign-in. Use an elevated **Windows PowerShell** session on the gaming PC from a trusted checkout of this revision. The agent runs as SYSTEM to perform the local shutdown. If the installation directory already exists, review its ACL and contents before updating it. [Tailscale unattended mode](https://tailscale.com/docs/how-to/run-unattended)

```powershell
$agentDir = Join-Path $env:ProgramFiles 'GameVault Cloud Agent'
New-Item -ItemType Directory -Path $agentDir -ErrorAction Stop | Out-Null
icacls.exe $agentDir /inheritance:r /grant:r '*S-1-5-18:(OI)(CI)F' '*S-1-5-32-544:(OI)(CI)F'
if ($LASTEXITCODE) { throw 'Could not secure the agent directory' }
Copy-Item -LiteralPath .\cloud\windows\agent.ps1 -Destination $agentDir -ErrorAction Stop

$origin = Read-Host 'Enter the HTTPS Tailscale Serve URL'
$secret = Read-Host 'Enter the agent token' -AsSecureString
$token = [pscredential]::new('GameVault', $secret).GetNetworkCredential().Password
@{ origin = $origin; token = $token } | ConvertTo-Json |
    Set-Content -LiteralPath (Join-Path $agentDir 'agent.local.json') -Encoding UTF8 -ErrorAction Stop
Remove-Variable token, secret
icacls.exe "$agentDir\*"
```

Verify that only SYSTEM and Administrators can access the files. Then register and start the worker. It polls about every five seconds and exposes no Windows listener. This installation can coexist with your existing shutdown mechanism.

```powershell
$agentScript = Join-Path $agentDir 'agent.ps1'
$powershell = Join-Path ([Environment]::SystemDirectory) 'WindowsPowerShell\v1.0\powershell.exe'
$action = New-ScheduledTaskAction -Execute $powershell -Argument (
    '-NoProfile -NonInteractive -ExecutionPolicy RemoteSigned -File "{0}"' -f $agentScript
)
$trigger = New-ScheduledTaskTrigger -AtStartup
$settings = New-ScheduledTaskSettingsSet -MultipleInstances IgnoreNew -StartWhenAvailable `
    -ExecutionTimeLimit ([TimeSpan]::Zero) -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1)
Register-ScheduledTask -TaskName 'GameVault Cloud Agent' -Action $action -Trigger $trigger `
    -Settings $settings -User 'SYSTEM' -RunLevel Highest -ErrorAction Stop
Start-ScheduledTask -TaskName 'GameVault Cloud Agent'
```

## 5. Connect and verify

1. On the ThinkPad, open **Settings → GameVault Cloud** in the desktop app. Enter the HTTPS URL and **operator token**, then select **Connect**. The desktop keeps the token until disconnect or app exit and saves the URL in a separate local file.
2. Check **PC reachability**, **Windows agent**, and **Sunshine** independently. Sunshine reachability is a TCP check from Ubuntu. Confirm streaming from the ThinkPad too. If Sunshine is unreachable, check that it is listening and that the Ubuntu node can reach its Tailscale IP and port through Tailscale policy and Windows Firewall.
3. Save any open work and end the stream before selecting **Shut down PC** and confirming. The server queues a request for up to 20 seconds for the current Windows worker. The worker may receive it once and asks Windows to shut down without forcing applications to close. Open apps can block shutdown. Refresh after about 30 seconds to check reachability. A missing heartbeat and failed Sunshine probe can also be caused by sleep or loss of connectivity.
4. With the PC powered off, choose **Wake PC**. A successful response confirms Ubuntu sent the packet. Wait for Windows and Sunshine to start, then refresh. Verify the expected behavior both at sign-in and after signing in.
5. Open Moonlight and select your existing paired PC. If needed, use the **Moonlight host** IP displayed by GameVault to add the PC manually. Test a stream from outside your home LAN while on the tailnet.

6. Open the same Tailscale HTTPS URL in your browser and sign in with the operator token. The dashboard keeps the token in memory for the tab.

To rotate a token, update the protected Ubuntu config and restart the Portainer container. If you rotate the agent token, update the protected Windows config and restart the task too. To disable Cloud, stop the Portainer stack and run `Stop-ScheduledTask -TaskName 'GameVault Cloud Agent'` followed by `Disable-ScheduledTask -TaskName 'GameVault Cloud Agent'` on Windows. Remove the example Serve mapping with `sudo tailscale serve --https=8443 off` if you installed it on that port.
