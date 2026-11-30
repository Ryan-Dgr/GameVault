# Deploy and update GameVault Cloud

GitHub Actions builds and tests a Cloud container on branch pushes and pull requests. The separate stable workflow publishes a tested image to `ghcr.io/ryan-dgr/gamevault-cloud` and a signed release manifest to GitHub Releases. An operator approves the exact version on each host. The release workflow has no access to your Ubuntu server, Windows tasks, Portainer, or Tailscale.

## One-time publication setup

1. Integrate the reviewed deployment workflow into protected `main`. Restrict changes to that branch and creation, deletion, or movement of `cloud-v*` tags. Create the `cloud-release` GitHub environment, restrict it to `main`, require a reviewer, and enable prevention of self-review. Keep the signing secret scoped to this environment. [GitHub environment protections](https://docs.github.com/en/actions/reference/workflows-and-actions/deployments-and-environments)
2. From a protected admin workspace outside the repository, generate a dedicated signing key and certificate. Record the DER file's SHA-256 fingerprint separately. Distribute the public DER certificate to the host administrators through a trusted channel.

   ```sh
   umask 077
   openssl req -x509 -newkey rsa:3072 -nodes -sha256 -days 3650 \
     -subj '/CN=GameVault Cloud release signing/' -outform DER \
     -keyout cloud-release-signing.pem -out cloud-release-signing.cer
   sha256sum cloud-release-signing.cer
   ```

   Set the environment secret `CLOUD_RELEASE_SIGNING_KEY_PEM` to the PEM private key. Set its environment variable `CLOUD_RELEASE_CERTIFICATE_DER_BASE64` to the base64 of the DER certificate, on one line. Keep a protected recovery copy of the private key and use a planned, out-of-band certificate replacement if the key changes. This trust anchor is separate from Desktop's Tauri updater signing key. Windows verifies a detached package signature against the pinned key.
3. When a stable Cloud version has explicit publication approval, create its `cloud-vX.Y.Z` tag at the exact protected `main` commit, then run **Publish stable GameVault Cloud** from that same `main` commit with the tag as input. Review the workflow checks before approving the publication job. Cloud releases are excluded from GitHub's latest release selection so Desktop keeps its release channel.
4. Use the published release's signed `cloud-release.json`, its `.sig`, and the listed assets. The digest in the manifest identifies the tested image. If GHCR keeps the package private, sign in on Ubuntu as root with a read-only package credential authorized for that package. Pass the credential to `docker login ghcr.io --password-stdin` from protected input. [GHCR authentication](https://docs.github.com/en/packages/working-with-a-github-packages-registry/working-with-the-container-registry)

If publication fails with a draft reserved, inspect that run, the draft, any pushed digest, and the protected tag before taking recovery action. Prefer a new reviewed stable version if the existing tag or digest might have been consumed. The workflow refuses to replace a reserved version or public release. An administrator can remove an unpublished failed draft and retry the same unchanged tag after confirming the version was never published.

## One-time Ubuntu and Portainer migration

Use a maintenance window. Prepare the files before stopping the old container. This procedure moves stack ownership from Portainer's stack editor to a root-managed local Compose project named `gamevault-cloud`. Portainer continues to show the project and its containers as externally managed. This avoids giving an updater API credentials for Portainer. Run later changes through the local updater.

1. Save the current Portainer stack YAML and identify the running local image (`gamevault-cloud:phase1` or `gamevault-cloud:phase3`). Keep that image and preserve the existing mounts, container user, and Tailscale Serve mapping. Confirm the stack uses the documented bind paths with no additional volumes or services before transferring ownership.
2. Download the assets for the exact approved Cloud release to a private directory using `gh release download cloud-vX.Y.Z --repo Ryan-Dgr/GameVault`. Obtain `cloud-release-signing.cer` from the trusted channel above, outside the download directory. Check its fingerprint against the independently recorded value.
3. Stage the files in a root-only directory and verify those exact copies before executing the updater or using the Compose file. In a root shell, replace the paths and example version. Compare the staged certificate's fingerprint to the independently recorded value before using it.

   ```sh
   version=cloud-v1.0.0
   download=/absolute/path/to/download
   umask 077
   scratch="$(mktemp -d /root/gamevault-bootstrap.XXXXXXXX)"
   for name in cloud-release.json cloud-release.json.sig update-linux.py compose.yaml; do
     install -m 0400 "$download/$name" "$scratch/$name"
   done
   cert="$scratch/cloud-release-signing.cer"
   install -m 0400 /trusted/path/cloud-release-signing.cer "$cert"
   sha256sum "$cert"
   cd "$scratch"
   # Continue after confirming the certificate fingerprint.
   openssl x509 -inform DER -in "$cert" -pubkey -noout > "$scratch/public.pem"
   openssl dgst -sha256 -verify "$scratch/public.pem" -sigopt rsa_padding_mode:pkcs1 \
     -signature cloud-release.json.sig cloud-release.json
   ```

   Continue only after OpenSSL reports `Verified OK`. Use the exact file just verified, from the same private directory.

   ```sh
   python3 -I - "$version" <<'PY'
   import hashlib, json, sys
   from pathlib import Path
   manifest = json.loads(Path("cloud-release.json").read_bytes())
   if manifest["schema"] != 1 or manifest["version"] != sys.argv[1]:
       raise SystemExit("Release did not match the approved version")
   for name in ("update-linux.py", "compose.yaml"):
       if hashlib.sha256(Path(name).read_bytes()).hexdigest() != manifest["assets"][name]:
           raise SystemExit(f"Asset verification failed for {name}")
   PY
   ```

   Continue only after both checks succeed. Install the verified files and pinned certificate using the host administrator account.

   ```sh
   install -d -o root -g root -m 0700 /etc/gamevault/deploy /var/backups/gamevault-cloud
   install -o root -g root -m 0500 update-linux.py /etc/gamevault/deploy/update-linux.py
   install -o root -g root -m 0400 compose.yaml /etc/gamevault/deploy/compose.yaml
   install -o root -g root -m 0400 "$cert" /etc/gamevault/deploy/cloud-release-signing.cer
   ```

4. Stop the original container in Portainer. From a root shell back up `/etc/gamevault/cloud.json` and the complete `/var/lib/gamevault` directory while the container is stopped, preserving owner and permissions with `cp -a`. Put the copies in a protected subdirectory of `/var/backups/gamevault-cloud`. For Phase 1, create the previously unused data directory with `install -d -o 10001 -g 10001 -m 0700 /var/lib/gamevault` if absent. Leave both bind sources in place. Remove the old stack definition in Portainer once the backup is complete. Keep the local image and saved YAML available.
5. Recreate the existing version under the root-managed project and verify Phase 1 before attempting a new release. Supply the local image tag you verified in step 1.

   ```sh
   sudo python3 -I /etc/gamevault/deploy/update-linux.py adopt gamevault-cloud:phase3
   ```

   If adoption fails, check the local listener and mount paths. A successful adoption takes over port `8787`. If you restore the original Portainer stack, first remove the adopted container so only one project owns that port.

## Approve an Ubuntu update

Download the signed manifest and signature for the exact approved stable version into a private directory. From that directory run:

```sh
sudo python3 -I /etc/gamevault/deploy/update-linux.py apply cloud-v1.0.0 "$PWD"
```

The updater verifies the signature and version, pulls by digest, and stops the container only after validating the current image. It snapshots the protected configuration and SQLite directory, checks the snapshot, then checks the running image and loopback readiness. A failed candidate restores the pre-update data and the previous locally retained image. Keep the prior image and snapshots when pruning Docker and disk space. Protect backups as credentials and monitor available space.

- Run the same updater with `recover` if power loss or interruption leaves a pending transaction. Check which image is active afterward. Recovery can clear a journal for an already-committed update, or restore the prior image if activation never committed. Stop once the intended image is active.
- Use `rollback` for the prior image with current data. If the old image requires its pre-update schema or data, explicitly use `rollback --restore-data`. That selects the paired snapshot and saves a fresh copy of the current data first. Normal forward updates require versions newer than the highest installed version.
- Verify `ss -ltn 'sport = :8787'`, `tailscale serve status`, and `tailscale funnel status` on Ubuntu. Only loopback should own port `8787`, with access through the existing private Serve mapping. Verify the dashboard on an allowed device and verify denied clients cannot connect. Plan hardware wake, shutdown, and Moonlight checks separately.

## One-time Windows updater installation

Keep the installed Phase 1 SYSTEM task and the optional Phase 2 gaming-user task. For an existing publisher, update it as the gaming user in its Local AppData folder. If the publisher was never installed, follow the publisher enrollment and task setup in the [Phase 3 upgrade guide](CLOUD-UPGRADE.md) using the already verified publisher files from the approved ZIP in place of locally built files.

1. Download the exact Cloud release. Before verification, copy `cloud-release.json`, its signature, the ZIP, and `update-windows.ps1` into a staging directory protected by the account that will install them. For an elevated Agent install use an Administrators-owned directory that grants access only to Administrators and SYSTEM. For the Publisher use the gaming account's protected directory. Independently compare the trusted DER certificate SHA-256 fingerprint using `Get-FileHash`. Verify and install from those same protected copies. In PowerShell, from the protected staging directory:

   ```powershell
   $approved = 'cloud-v1.0.0'
   $pinnedFile = 'C:\Trusted\cloud-release-signing.cer'
   $cert = [Security.Cryptography.X509Certificates.X509Certificate2]::new($pinnedFile)
   $rsa = [Security.Cryptography.X509Certificates.RSACertificateExtensions]::GetRSAPublicKey($cert)
   $body = [IO.File]::ReadAllBytes((Join-Path $PWD 'cloud-release.json'))
   $signature = [IO.File]::ReadAllBytes((Join-Path $PWD 'cloud-release.json.sig'))
   $valid = $rsa.VerifyData($body, $signature, [Security.Cryptography.HashAlgorithmName]::SHA256,
       [Security.Cryptography.RSASignaturePadding]::Pkcs1)
   $rsa.Dispose()
   $cert.Dispose()
   if (-not $valid) { throw 'Manifest signature did not verify' }
   $manifest = [Text.Encoding]::UTF8.GetString($body) | ConvertFrom-Json
   $updaterHash = (Get-FileHash -LiteralPath .\update-windows.ps1).Hash.ToLowerInvariant()
   if ($manifest.schema -ne 1 -or $manifest.version -cne $approved -or
       $updaterHash -cne $manifest.assets.'update-windows.ps1') { throw 'Updater asset did not verify' }
   $archiveHash = (Get-FileHash -LiteralPath .\cloud-windows.zip).Hash.ToLowerInvariant()
   if ($archiveHash -cne $manifest.assets.'cloud-windows.zip') { throw 'Windows package did not verify' }
   ```

2. Verify the existing Agent directory under Program Files and its files grant access only to SYSTEM and Administrators. If the Phase 1 setup left an individual administrator account as owner, use an elevated shell to make **Administrators** the owner while preserving the config contents. Inspect the directory for unexpected files or links first. If its ACL has extra grants, correct them before updating.

   ```powershell
   $agentDir = Join-Path $env:ProgramFiles 'GameVault Cloud Agent'
   Copy-Item -LiteralPath .\update-windows.ps1 -Destination $agentDir -ErrorAction Stop
   Copy-Item -LiteralPath $pinnedFile -Destination (Join-Path $agentDir 'cloud-release-signing.cer') -ErrorAction Stop
   icacls.exe $agentDir /setowner '*S-1-5-32-544' /T
   if ($LASTEXITCODE) { throw 'Agent ownership migration failed' }
   icacls.exe $agentDir
   ```

   For the publisher, as the gaming user verify its directory grants only the user, SYSTEM, and Administrators, then copy the same updater and pinned certificate under the same filenames into `%LOCALAPPDATA%\GameVault Cloud Publisher`. Keep the original JSON config in each directory. Recheck directory and file ownership after bootstrap. Use `Unblock-File` on the verified updater if Windows added a download zone marker.

   For a first Publisher installation, run the verified updater with `-VerifyOnly -ApprovedVersion $approved -ReleaseDirectory $PWD -CertificatePath $pinnedFile` to check the ZIP entries. After verification, extract the ZIP to a private folder and use just `publisher.ps1` and `cloud-publisher.exe` for the Publisher task.

## Approve a Windows update

Download the manifest, signature and Windows ZIP for the version, then invoke the installed updater. Update each role independently using its installed path and account.

```powershell
# Elevated Windows PowerShell
& "$env:ProgramFiles\GameVault Cloud Agent\update-windows.ps1" -Role Agent `
    -ApprovedVersion cloud-v1.0.0 -ReleaseDirectory 'C:\CloudUpdates\cloud-v1.0.0'

# Windows PowerShell as the gaming user
& "$env:LOCALAPPDATA\GameVault Cloud Publisher\update-windows.ps1" -Role Publisher `
    -ApprovedVersion cloud-v1.0.0 -ReleaseDirectory 'C:\CloudUpdates\cloud-v1.0.0'
```

The updater verifies the exact ZIP and allows only the three expected filenames. It backs up the selected role's files, preserves credentials and the task principal, and restores the prior files if activation fails. The Agent must stay running after restart. The Publisher runs its installed configuration check offline before the task restarts, so a temporary Cloud outage does not force a rollback. Confirm the Agent heartbeat and Publisher sync afterward from the private dashboard.

### Migrate the five-minute Publisher task

1. Update the Cloud server to the approved release that includes on-demand sync, following the signed Linux update procedure above. Keep the existing configuration and catalog mount.
2. As the gaming user, verify the matching release's `update-windows.ps1` against its signed manifest as described above and replace the installed Publisher updater with that verified copy. Run the **Publisher** update command with the matching version and release directory. Keep the existing `publisher.local.json` and pinned certificate. A disabled legacy task can stay disabled until the updater replaces its repeating trigger and action. The updater enables the new sign-in-only task and starts the windowless executable in the current session. If migration fails, recovery leaves a previously disabled legacy task disabled.
3. In Task Scheduler, confirm that **GameVault Cloud Publisher** has one sign-in trigger and runs `cloud-publisher.exe`. After the initial pass, click **Refresh** on the private dashboard and wait for the completion message. Sign out of Windows or turn off the PC and refresh again to confirm that the cached library is still visible.

The separate SYSTEM shutdown agent can remain on its installed version. If you roll back the Publisher to a pre-migration build, the updater restores the legacy one-shot action with a sign-in-only trigger. Dashboard-triggered sync resumes when the updated Publisher is reinstalled.

Use the same installed updater with `-Role Agent -Recover` or `-Role Publisher -Recover` after an interruption. Use the role with `-Rollback` to switch back to the recorded local backup. Preserve both role directories and their backups, and keep a protected backup of the existing JSON configs as part of host recovery.
