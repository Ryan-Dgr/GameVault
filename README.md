# GameVault 0.2

A Windows 11 desktop game library using Tauri 2, Rust, React, TypeScript, Vite, Tailwind CSS 4, and Lucide. This update improves the existing application; the original manual-game data file is unchanged.

## Start

Run from PowerShell:

```powershell
cd C:\Projecten\GameVault
npm ci
npm run tauri dev
```

If the installed tools are missing from your terminal's PATH, this session-only adjustment uses the installations found on this machine:

```powershell
$env:PATH = 'C:\Program Files\nodejs;C:\Users\ryand\.cargo\bin;' + $env:PATH
npm run tauri dev
```

Prerequisites remain Node compatible with Vite, Rust stable/MSVC, Microsoft C++ Build Tools, and WebView2. No system dependencies are installed automatically. `npm run dev` is a browser-only preview: local library operations require the desktop app. `npm run tauri build` creates a production installer; installer packaging was not tested in this update.

## Features

- Compact charcoal interface with Library, Favorites, and Settings; instant search; All / Steam / Epic Games / Local filters; name and platform sorting; responsive cover grid; installation details; loading, empty, and error states.
- Existing read-only Steam discovery, multiple-library VDF parsing, validated AppIDs, and launching through `steam://rungameid/<AppID>`.
- Epic discovery from `%PROGRAMDATA%\Epic\EpicGamesLauncher\Data\Manifests\*.item`. Corrupt manifests produce individual warnings. Incomplete installs and DLC/extras with a different parent application are skipped. Games need an existing absolute installation folder. Application IDs are deduplicated using their catalog identity.
- Epic launcher detection through its registered protocol executable, standard installation folders, and uninstall registry entries. Epic launches through `com.epicgames.launcher://apps/<namespace>%3A<catalogItemId>%3A<appName>?action=launch&silent=true`. Legacy manifests without both catalog fields use the AppName form. Names shown to users are never used as launch identifiers.
- Persistent favorites, platform filter, and sort order. No Recently Played navigation is shown because playtime tracking does not exist yet.
- Steam portrait cover artwork and separate larger hero artwork from Steam's public CDN, cached locally. High-resolution portrait artwork is tried first; unavailable assets use the standard portrait or header fallback. A missing hero can reuse an existing cover.
- Custom JPEG/PNG/WebP artwork for any game through **Choose cover**. This copies a validated, normalized image into GameVault's own storage. Reset removes only that custom cached image. Epic/local games use a neutral fallback unless you choose a cover; there is no title matching, scraping, external API key, or account login.
- Existing manual executable entry, duplicate checking, shell-free process launching, and removal of library entries.

Steam/Epic handle authentication, DRM, launcher prompts, and updates. A successful protocol request means the OS accepted the request; GameVault cannot confirm that a game subsequently reached its menu. Manual launch success means process creation succeeded, not that the process stayed running. Launching games was not exercised during this update.

## Artwork and security

The Rust artwork service constructs HTTPS URLs only for `shared.fastly.steamstatic.com/store_item_assets/steam/apps/<numeric-appid>/`. Redirects are disabled. No arbitrary URL can be passed from React or an Epic manifest.

Downloads have connection/request timeouts, an 8 MB encoded size limit, allowed image MIME types, byte-level format detection, decoder limits of 8192 pixels per side and 96 MB allocation, and JPEG normalization. SVG and executable content are rejected. Cache filenames are SHA-256 hashes of stable game IDs, preventing metadata from becoming filesystem paths. Writes are atomic.

Cards load near the viewport through IntersectionObserver. The frontend deduplicates requests and allows at most four in flight; the backend uses per-game locks to prevent competing image writes. Network requests and decoding run in `spawn_blocking`, because a blocking HTTP client must not run directly on Tauri's async executor.

Existing valid cache files are returned before constructing an HTTP client, including after a restart. Failed artwork requests get a one-hour negative cache to avoid repeated downloads on startup. **Retry artwork** bypasses the negative cache; it preserves valid cached artwork. Network failure never removes an existing valid cover.

The webview loads only local images through Tauri's asset protocol, scoped to `$APPDATA/artwork/*` (Tauri's app-specific data directory). CSP remains enabled. The frontend receives neither general filesystem nor opener permissions; backend commands open only the validated platform schemes or a saved manual executable. No installed game files or launcher manifests are modified.

## Storage and compatibility

Tauri resolves the app directory, normally `%APPDATA%\com.personal.gamevault\` on Windows:

```text
manual-games.json  Original v0.1 format; preserved without migration
preferences.json   Favorites, platform filter, sort order
artwork/           Normalized cached covers/heroes, custom covers, failure markers
```

Settings shows the actual manual-library path. Missing JSON files use defaults. Corrupt files are reported and preserved; write operations do not silently replace corrupt data. Manual entries and preferences use independent files and atomic replacement. Favorite IDs remain saved when a drive is temporarily disconnected.

There were no existing manual-game entries on the machine used for desktop verification. Compatibility is covered by a test that reads the original raw v0.1 JSON, writes preferences, and verifies that the manual file is unchanged byte-for-byte.

## Main code

```text
src-tauri/src/
  steam.rs        Steam discovery, VDF parsing, Steam launch URI
  epic.rs         Epic metadata parsing, launcher detection, Epic launch URI
  artwork.rs      Bounded fetching, decoding, local/custom cache
  launching.rs    Platform dispatch and manual executable launching
  persistence.rs  App-data paths, manual JSON, preferences, atomic writes
  models.rs       Authoritative game/library/preference types
  commands.rs     Tauri IPC and backend game-ID resolution
  lib.rs          App setup, command registration, managed services
src/
  App.tsx                       Navigation, selection, notifications
  App.css                       Minimal theme, Tailwind, responsive layouts
  components/                   Covers, custom-artwork controls, details, manual-entry modal
  pages/                        Library and Settings
  hooks/                        Library refresh and serialized preference saves
  services/models.ts            TypeScript DTOs generated from Rust
  services/library.ts           Typed IPC, labels, errors
  services/collection.ts        Search, filters, favorites, sorting
  services/artwork.ts           Request queue, deduplication, cache invalidation
  services/*.test.ts            Frontend behavior tests
```

React handles presentation and transient state; Rust handles registry/filesystem access, game identity validation, image processing, persistence, and launching. The `Game` enum has separate Steam, Epic, and Manual variants. Launch URL construction stays in each platform adapter, while `launching.rs` dispatches through the enum. No generic plugin framework or state-management dependency is introduced.

Game, Library, and Preferences TypeScript types are generated from Rust using the test-only `ts-rs` dependency. A normal Rust test checks that the checked-in TypeScript declarations match the Rust definitions. After intentionally editing these Rust DTOs, regenerate with:

```powershell
cargo test --manifest-path src-tauri/Cargo.toml export_frontend_types -- --ignored
```

## Verification

```powershell
npm run build
npm test
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo check --manifest-path src-tauri/Cargo.toml --all-targets
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
```

Opt-in checks (network/local installation dependent, never launch games):

```powershell
cargo test --manifest-path src-tauri/Cargo.toml live_steam_artwork -- --ignored --nocapture
cargo test --manifest-path src-tauri/Cargo.toml local_discovery_report -- --ignored --nocapture
```

Results during this update:

- TypeScript/Vite production build and eight Vitest tests passed.
- Rust formatting, compilation checks, and Clippy with warnings denied passed. Windows emitted harmless incremental-cache hard-link warnings and copied files instead.
- Nineteen ordinary Rust tests passed. Three explicit-only tests are skipped by default: live CDN download, real local discovery, and model generation. All three were run separately and passed.
- Existing Steam parsing and multiple-library tests passed. Epic tests cover complete/legacy/malformed/missing-field manifests, incomplete installs, DLC, identifier injection, duplicate entries, missing directories, and partial scan failures.
- Persistence tests verify the original manual JSON format, independent preferences, atomic replacement, and corrupt-data preservation.
- Artwork tests cover unsupported/corrupt/oversized images, fixed CDN URLs, safe filenames, local cache reuse with no HTTP client, custom image/reset behavior, negative caching, and offline hero fallback.
- Frontend tests cover combined search/platform/favorite filters, natural name sorting, platform sorting, missing favorites, request deduplication, four-request concurrency, failed IPC retry, invalidation, and custom-file rejection.
- Live read-only discovery found **5 Steam entries and 1 Epic game**, with both launchers detected and zero scan warnings. Steam manifests can include installed applications/tools as well as games.
- Live Portal portrait and hero downloads passed; a fresh service read the resulting cover without constructing an HTTP client.
- The actual Tauri app was reviewed: real Steam covers and Hogwarts Legacy hero loaded through the scoped asset protocol, Fortnite showed the intended fallback and correct Epic identity/version/install folder, platform filtering worked, search showed a no-results state, and a test favorite appeared in Favorites and saved to disk. That test favorite was removed afterward, and All / A–Z were restored.
- A blocking-client runtime panic found during desktop testing was fixed by moving artwork work to `spawn_blocking`; the restarted app loaded artwork successfully.
- Game launches, installer packaging, the native custom-file picker interaction, and exhaustive testing across window sizes were not performed. Custom-image storage/validation was exercised in Rust tests.

Earlier Phase 1 notes described Windows application-control/socket restrictions. Those restrictions did not block the final v0.2 test run or the desktop verification; system security settings were not changed.

## Manual acceptance checks

1. Start `npm run tauri dev`; compare Steam and Epic entries to their launchers and inspect the details before clicking Play.
2. Verify Steam and Epic each open the intended game through the original launcher. Check any authentication/update prompts there. This remains a local acceptance check, not an already verified launch result.
3. Search, filter each platform, change sorting, and favorite a game. Restart and check the saved favorite, filter, and sort.
4. Choose a JPEG/PNG/WebP cover for an Epic/local game; restart, check it remains, then reset it. Reject SVG/corrupt/oversized inputs.
5. Restart without a network connection after caching covers. Cached artwork should remain available; uncached artwork should show the neutral fallback. Reconnect and use Retry artwork if needed.
6. Add a trusted `.exe`, restart, then remove the entry. Confirm the original game files remain. Try a missing executable, relative path, non-.exe file, and duplicate path.
7. Resize the window; check keyboard focus, the details layout, modal Escape behavior, missing-launcher states, and disconnected library drives.

## Three Rust concepts in this update

1. **Enums and exhaustive matching.** `Game::Epic` carries Epic-specific identity fields, while `Game::Steam` carries an AppID. This maps to a TypeScript discriminated union. Rust's `match` makes the compiler require a launch branch for every platform, and generated TS types keep the same contract in React.
2. **`Arc<Mutex<T>>` and ownership across threads.** `Arc` shares ownership of the artwork service; `Mutex` grants one caller at a time access to mutable cache/client state. JavaScript promises usually coordinate work on one event loop; Rust worker threads can access memory concurrently, so ownership and synchronization must be explicit.
3. **Async versus blocking work.** An async function resembles a TypeScript promise, but blocking HTTP/image operations still occupy a thread and may manage their own runtime. `spawn_blocking(move || ...)` transfers owned data into a dedicated blocking worker; `.await` receives its result without tying up Tauri's async executor or the UI thread.

## Remaining scope

Epic automatic artwork is deliberately absent without a reliable account-free source; custom covers are available. Existing artwork is not automatically refreshed/evicted. There is no playtime tracking, recently played list, statistics, Xbox/GOG/EA integration, update dashboard, game downloading, or self-managed updating. Steam/Epic protocol acknowledgements cannot prove a game subsequently launched successfully. Multiple simultaneous GameVault instances are not coordinated for writes; use one instance.

## Sources consulted

- [Steamworks library artwork specifications](https://partner.steamgames.com/doc/store/assets/libraryassets)
- [Verified Steam portrait endpoint example](https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/400/library_600x900.jpg)
- [Verified Steam hero endpoint example](https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/400/library_hero.jpg)
- [Playnite Epic adapter source: local manifests and namespace/item/application launcher URLs](https://github.com/JosefNemec/PlayniteExtensions/blob/master/source/Libraries/EpicLibrary/EpicLauncher.cs)
- [Tauri 2 asset protocol scope](https://v2.tauri.app/security/asset-protocol/)
- [ts-rs generation and Serde compatibility](https://docs.rs/ts-rs/11.1.0/ts_rs/trait.TS.html)
