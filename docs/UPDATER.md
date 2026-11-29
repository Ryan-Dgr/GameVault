# Signed GameVault updates

GameVault uses the official Tauri 2 updater. The **GameVault updates** card on **Updates** reads local configuration without a network request and disables the check button when the build has no trusted release source. See the [Tauri updater documentation](https://v2.tauri.app/plugin/updater/).

## Exact remaining release setup

1. Choose a real HTTPS release/manifest host. Keep identifier `com.personal.gamevault` stable. Back up its app-data directory before upgrade testing.
2. Generate a signing pair outside this repository:

   ```powershell
   npm run tauri -- signer generate -w "$env:USERPROFILE\.tauri\gamevault.key"
   ```

   Protect the private key/password in a secret store. The `.pub` file is public; never bundle/commit the private key. Updater signatures are separate from Windows Authenticode signing.
3. Set `bundle.createUpdaterArtifacts` to `true` in `src-tauri/tauri.conf.json`. Retain `externalBin` to package the helper and `plugins.updater.requireSignedVersion: true`.
4. Supply real values **at build time**:

   ```powershell
   $env:GAMEVAULT_UPDATE_ENDPOINT = Read-Host 'Actual HTTPS manifest URL'
   $env:GAMEVAULT_UPDATER_PUBLIC_KEY = Get-Content "$env:USERPROFILE\.tauri\gamevault.key.pub" -Raw
   $env:TAURI_SIGNING_PRIVATE_KEY = Get-Content "$env:USERPROFILE\.tauri\gamevault.key" -Raw
   # Supply TAURI_SIGNING_PRIVATE_KEY_PASSWORD through your release/CI secret store.
   npm run tauri -- build --bundles nsis
   ```

   GameVault's two configuration variables are compiled into the executable. Setting them after building cannot enable an existing binary.
5. Publish the actual generated installer/update artifact and signature over HTTPS. The static manifest needs the real newer `version`, `notes`, RFC3339 `pub_date`, and `platforms.windows-x86_64` containing the actual artifact `url` and exact `.sig` **contents** in `signature`. Sign and publish matching version/artifact. Dynamic endpoints may return the documented equivalent response.
6. Install an older configured release, then add a manual game, favorite, session and cover. Check and install the newer release through **Updates**. Verify both executables and the saved data survive. Test invalid signatures, HTTP URLs, network failures and interrupted downloads. Finish active tracked sessions before installation.

The backend rejects non-HTTPS endpoints/artifacts and empty signatures. The plugin verifies package signatures before installation; metadata itself is not claimed to be signed. Checks do not download packages; installation is explicit, with no background loop.

Migrations are additive and back up prior schemas. Unknown newer schemas are rejected. Installer upgrades must not clear app data. Do not downgrade against a newer database without restoring a compatible backup.

**Not verified:** real publication, production signing, update installation or rollback. Building an installer is not an end-to-end signed updater test.
