# Signed GameVault updates

GameVault uses GitHub Releases as its HTTPS update source. The manifest is at the latest published release. A check runs once, around five seconds after the Library loads. **Updates → Check now** also checks manually. An available update appears above the current page with **Update now** and **Dismiss**. Dismissing it hides that version's banner for the current app session. The **Updates** page still offers installation. Installation requires an explicit click, a verified package signature and no running tracker. GameVault closes its SQLite connection before launching setup. [GitHub update manifest](https://github.com/Ryan-Dgr/GameVault/releases/latest/download/latest.json)

## Set up production signing

1. From the repository root, run this in PowerShell. Choose a strong password when prompted.

   ```powershell
   $gamevaultSigningDir = Join-Path $env:USERPROFILE '.tauri'
   New-Item -ItemType Directory -Path $gamevaultSigningDir -Force | Out-Null
   $gamevaultSigningKey = Join-Path $gamevaultSigningDir 'gamevault.key'
   npm run tauri -- signer generate -w $gamevaultSigningKey
   Copy-Item -LiteralPath "$gamevaultSigningKey.pub" -Destination 'src-tauri/updater.pub'
   ```

2. Commit only `src-tauri/updater.pub` from the generated pair. The build requires it and the CLI includes it in the release configuration. Back up the encrypted private key in two independent secure places, such as a password manager and an offline encrypted backup. Keep the signing password in your password manager. Existing installations trust this key, so keep using the same pair for updates.
3. On GitHub under **Settings → Secrets and variables → Actions**, create `TAURI_SIGNING_PRIVATE_KEY` with the private file contents and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` with its password. Keep the private key and password outside the repo, logs and chat.
4. For a release, set the same version in `package.json`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json` and both lockfiles. Add Markdown release notes under `docs/releases` with the tag as the filename, for example `v0.4.4.md`. Push the matching tag. The [release workflow](../.github/workflows/release.yml) runs Windows CI first and builds the signed Windows x64 NSIS installer. It publishes the installer, `.sig` and `latest.json` together. The manifest uses a direct GitHub Releases download and includes the release notes.
5. Verify those three assets appear on the latest stable release and that the manifest lists the expected version and Windows download. The manifest and its package must be downloadable without GitHub credentials for the desktop updater to use them. Updater package signing is separate from Windows Authenticode signing. [Tauri updater](https://v2.tauri.app/plugin/updater/)

## Test v0.4.1 to v0.4.2

1. Back up the current GameVault data folder and close any tracked session. Install the v0.4.1 release and verify the existing local library, favorites, settings, artwork and recorded statistics. For a fresh profile add a local game and favorite and record a disposable session.
2. Push the v0.4.2 tag with the same signing pair configured and verify that the workflow published the v0.4.2 assets as the latest stable release.
3. On v0.4.1 wait for the banner, then verify that its version and notes agree with the manifest. Dismiss it, confirm it stays hidden, and check from **Updates → Check now**.
4. With a disposable tracked session running, confirm that **Install and restart** asks you to finish the session. After it ends, start the update and confirm download progress, relaunch and the new version.
5. Verify that manual entries, favorites, preferences, custom covers and statistics still open and that the helper launches and exits for a disposable game. Test interrupted downloads and an invalid signature with disposable build and release fixtures.

The owner confirmed that GameVault updated in-app from v0.4.1 to v0.4.2. A live test of the direct v0.4.4 download requires its published release.
