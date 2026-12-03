# GameVault 0.5.1

Windows 11 game library built with Tauri 2, Rust, React, TypeScript, Vite, Tailwind CSS and Lucide. See the [v0.4.4 Windows verification](docs/V0_4_4.md), the [v0.4.1 release notes](docs/V0_4_1.md) and the [v0.4 redesign notes](docs/V0_4.md).

[GameVault Cloud installation on Ubuntu and Portainer](docs/CLOUD-INSTALL.md) · [GameVault Console setup for Sunshine and Moonlight](docs/CONSOLE-MODE.md)

## Run, build and check

Run these commands in PowerShell from the repository root after adding the [Tauri public key](docs/UPDATER.md).

```powershell
# Optional PATH adjustment for this PowerShell session
$env:PATH = "C:\Program Files\nodejs;$env:USERPROFILE\.cargo\bin;" + $env:PATH
npm ci
npm run tauri dev
```

Tauri's pre-start command builds the standalone tracker automatically. `npm run dev` alone is a browser preview without local library operations. Prerequisites: compatible Node, stable Rust/MSVC, Microsoft C++ Build Tools and WebView2. No system dependencies are installed silently.

```powershell
npm test
npx tsc --noEmit
npm run build
cargo fmt --manifest-path src-tauri/Cargo.toml --check
node scripts/build-tracker.mjs
cargo test --manifest-path src-tauri/Cargo.toml --lib
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
npm run tauri -- build --bundles nsis
```

Installer output: `src-tauri\target\release\bundle\nsis`. For an unpackaged release use `npm run tauri -- build --no-bundle`, then run `src-tauri\target\release\gamevault.exe` with `gamevault-tracker.exe` beside it. Helper build script currently targets Windows x64.

## Using GameVault

- **Library / Favorites:** the Library opens first. Continue playing and Recently played use local recorded history when available. Ctrl+K focuses game search. Favorites share the same covers, filters and sort options. Add local game includes a Windows executable picker. Settings → Show tools and software reveals recognized entries such as Steamworks Common Redistributables, Wallpaper Engine and dedicated servers.
- **Launch behavior:** **Keep GameVault open** tracks the session. Launching from fullscreen releases fullscreen and minimizes GameVault once the game window takes focus. GameVault restores windowed when the tracked game closes. **Low RAM + Tracking** records the same session with the library closed. **Strict Low RAM** closes GameVault after handoff with no session helper.
- **Tracking:** observes newly started non-launcher executables in Steam/Epic install folders; manual games match their saved executable. Game details let you save an exact observation executable when automatic matching is unreliable. This does not alter launching or DRM. Process detection is approximate, not guaranteed for every game.
- **Stats:** recorded total and per-game playtime, last played, session average and most played. Stats refreshes during tracked sessions. Days, ISO weeks and months use the time zone recorded at the start of each session. Failed attempts appear with the session history and add zero gameplay.
- **Telemetry:** opt-in CPU/RAM and available Windows GPU counters at 1/2/5/10 seconds. Unsupported metrics show Unavailable. FPS, frame times, 1% lows and temperatures remain unavailable. See [performance and optional PresentMon setup](docs/PERFORMANCE.md).
- **Storage:** game details → Measure folder. Asynchronous, cancellable measurements are cached and marked stale after install metadata changes. Size sorting uses known values first. Total storage sums known entries; shared folders may overlap. Values are logical file sizes, not uniquely allocated disk.
- **Artwork:** Steam CDN/custom covers remain. Fortnite can use its identity-validated installed splash, normalized into app cache for offline reuse. Other Epic games retain manual/fallback artwork without a verified source. No title guessing, authentication-cache scraping or invented keys.
- **Updates:** local installed versions/builds with date/source; Steam downloads and Epic library actions open the original launcher. Rescan after updating there. Remote availability/progress/queues remain unknown rather than inferred from installation.
- **Fullscreen/controller:** use the toolbar or F11 to switch window modes. Enable controller navigation in Settings to use a standard controller in either mode while GameVault is focused. D-pad and stick move, A / Cross selects, X / Square toggles the current game's favorite, B / Circle goes back and the shoulder buttons change sections. Moving the mouse or using the keyboard switches away from the controller focus style.
- **Console Mode:** start GameVault with `--console-mode` on the gaming PC to browse, launch and switch games inside a Sunshine and Moonlight stream. Use the [Console Mode guide](docs/CONSOLE-MODE.md) for the application entry, controller shortcut and Windows session requirements.
- **GameVault updater:** GameVault checks GitHub Releases once after loading the Library. An available update appears above the current page with **Update now** and **Dismiss**. Use **Updates → Check now** to check manually. Installation requires a click and a verified release signature. [Updater setup](docs/UPDATER.md)

A successful launch request means supported Steam/Epic protocol acceptance or manual process creation, not proof a game reached its menu. GameVault never terminates Steam, Epic or a game to save memory.

## Data compatibility

Default: `%APPDATA%\com.personal.gamevault`; actual manual-library path appears in Settings.

```text
manual-games.json                 Original format, unchanged
preferences.json                  Existing fields plus v0.3 options
preferences.lock                  Coordinates preference writes across Desktop and Console
preferences.v0.2.backup.json       One-time backup before preferences upgrade
artwork/                          Existing covers retained
statistics.sqlite3                Schema v3 for sessions, telemetry samples and size cache
statistics.v1.backup.sqlite3       Prior schema v1 snapshot when needed
statistics.v2.backup.sqlite3       Prior schema v2 snapshot when needed
device.json                       Stable local installation ID
tracking/                         Temporary jobs; errors retained for diagnosis
```

Old preferences retain favorites/filter/sort and receive safe defaults. Corrupt JSON is reported and preserved. SQLite migrations use transactions and back up prior schemas; newer unsupported schemas are rejected. Existing cached covers are not regenerated. Tests cover original manual JSON, preferences, favorites and artwork compatibility.

Set `GAMEVAULT_DATA_DIR` to an **absolute** disposable directory for isolated tests. All data moves to that profile; asset access is restricted to its artwork directory. Remove the variable to return to normal storage. Fixtures do not populate the normal profile with fake sessions.

## Architecture and verification

Rust handles platform discovery, launching, persistence and sampling. React handles views, choices and input. Generated TypeScript DTOs and a contract test keep IPC aligned. [Architecture](docs/ARCHITECTURE.md)

See the [v0.4.1 report](docs/V0_4_1.md) for native tests, benchmark results and the gaming-PC checklist. Benchmark JSON and disposable profiles are local outputs of the scripts.

GameVault is available under the [MIT License](LICENSE).
