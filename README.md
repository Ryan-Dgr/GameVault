# GameVault 0.4

Windows 11 game library built with Tauri 2, Rust, React, TypeScript, Vite, Tailwind CSS and Lucide. See the [v0.4 release notes](docs/V0_4.md). Original v0.2 notes are archived in [docs/V0_2.md](docs/V0_2.md).

## Run, build and check

PowerShell from `C:\Projecten\GameVault`:

```powershell
# Session-only PATH adjustment for the tools already installed on this machine:
$env:PATH = 'C:\Program Files\nodejs;C:\Users\ryand\.cargo\bin;' + $env:PATH
npm ci
npm run tauri dev
```

Tauri's pre-start command builds the standalone tracker automatically. `npm run dev` alone is a browser preview without local library operations. Prerequisites: compatible Node, stable Rust/MSVC, Microsoft C++ Build Tools and WebView2. No system dependencies are installed silently.

```powershell
npm test
npm run build
cargo test --manifest-path src-tauri/Cargo.toml --lib
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
npm run tauri -- build --bundles nsis
```

Installer output: `src-tauri\target\release\bundle\nsis`. For an unpackaged release use `npm run tauri -- build --no-bundle`, then run `src-tauri\target\release\gamevault.exe` with `gamevault-tracker.exe` beside it. Helper build script currently targets Windows x64.

## Using GameVault

- **Library / Favorites:** the Library opens first. Continue playing and Recently played use local recorded history when available. Ctrl+K focuses game search. Favorites share the same covers, filters and sort options. Add local game includes a Windows executable picker. Settings → Show tools and software reveals recognized entries such as Steamworks Common Redistributables, Wallpaper Engine and dedicated servers.
- **Launch behavior:** Settings offers Keep GameVault open (old behavior, no tracking), **Strict Low RAM** (supported launch handoff, then UI/WebView exit, no helper/tray/reopen) and **Low RAM + Tracking** (recommended for statistics; UI exits, session-scoped Rust helper remains). Strict cannot record live sessions.
- **Tracking:** observes newly started non-launcher executables in Steam/Epic install folders; manual games match their saved executable. Game details let you save an exact observation executable when automatic matching is unreliable. This does not alter launching or DRM. Process detection is approximate, not guaranteed for every game.
- **Stats:** actual recorded total/per-game playtime, last played, session average, most played and daily/weekly/monthly bars. No historical playtime is invented/imported. UTC periods group by session start, including sessions crossing midnight. Failed attempts are visible and not counted as gameplay.
- **Telemetry:** opt-in CPU/RAM and available Windows GPU counters at 1/2/5/10 seconds. Unsupported metrics show Unavailable. FPS, frame times, 1% lows and temperatures remain unavailable. See [performance and optional PresentMon setup](docs/PERFORMANCE.md).
- **Storage:** game details → Measure folder. Asynchronous, cancellable measurements are cached and marked stale after install metadata changes. Size sorting uses known values first. Total storage sums known entries; shared folders may overlap. Values are logical file sizes, not uniquely allocated disk.
- **Artwork:** Steam CDN/custom covers remain. Fortnite can use its identity-validated installed splash, normalized into app cache for offline reuse. Other Epic games retain manual/fallback artwork without a verified source. No title guessing, authentication-cache scraping or invented keys.
- **Updates:** local installed versions/builds with date/source; Steam downloads and Epic library actions open the original launcher. Rescan after updating there. Remote availability/progress/queues remain unknown rather than inferred from installation.
- **Fullscreen/controller:** toolbar toggle or F11, F11 returns windowed. Enable standard Gamepad API navigation in Settings. D-pad/stick move; A selects; B backs out; shoulders change sections. Visible focus scrolls into view. Polling requires a connected standard controller, fullscreen, enabled, visible and focused window. Keyboard/mouse remain available.
- **GameVault updater:** the separate card on Updates shows local configuration status and enables checks only for a configured HTTPS release source and signing public key. See the [updater configuration](docs/UPDATER.md).

A successful launch request means supported Steam/Epic protocol acceptance or manual process creation, not proof a game reached its menu. GameVault never terminates Steam, Epic or a game to save memory.

## Data compatibility

Default: `%APPDATA%\com.personal.gamevault`; actual manual-library path appears in Settings.

```text
manual-games.json                 Original format, unchanged
preferences.json                  Existing fields plus v0.3 options
preferences.v0.2.backup.json       One-time backup before preferences upgrade
artwork/                          Existing covers retained
statistics.sqlite3                Additive schema v2: sessions/samples/size cache
statistics.v1.backup.sqlite3       Only when migrating a v1 SQLite database
tracking/                         Temporary jobs; errors retained for diagnosis
```

Old preferences retain favorites/filter/sort and receive safe defaults. Corrupt JSON is reported and preserved. SQLite migrations use transactions and back up prior schemas; newer unsupported schemas are rejected. Existing cached covers are not regenerated. Tests cover original manual JSON, preferences, favorites and artwork compatibility.

Set `GAMEVAULT_DATA_DIR` to an **absolute** disposable directory for isolated tests. All data moves to that profile; asset access is restricted to its artwork directory. Remove the variable to return to normal storage. Fixtures do not populate the normal profile with fake sessions.

No Git repository was present. Original source checkpoint: `.checkpoints\gamevault-v0.2-restorable.zip`; baseline executable: `.checkpoints\gamevault-v0.2.exe`.

## Architecture and v0.3 verification history

[Architecture, changed modules and five Rust concepts](docs/ARCHITECTURE.md) explains the boundary: Rust handles local discovery, launching, persistence and sampling; React handles views, choices, input and focus. Generated DTOs and a contract test keep IPC types consistent.

Final automated checks: **29 Rust tests passed, 3 explicitly ignored; 12 frontend tests passed; TypeScript/Vite and Clippy passed.** Ignored tests are live CDN, local discovery and intentional DTO generation. Local discovery was additionally run explicitly. Junction safety passed outside the filesystem sandbox, without administrator elevation.

Isolated desktop smoke tests verified launch error handling; Strict UI/WebView exit without helper; Tracking UI/WebView exit while a disposable process remained alive; SQLite session completion, CPU/RAM samples and helper exit; fullscreen/F11; local Fortnite artwork; local version/build display; cancellable size workflow. [Benchmarks and exact limits](docs/PERFORMANCE.md) distinguish release measurements from debug observations.

Actual Steam/Epic gameplay, physical controllers, Radeon game GPU counters, PresentMon capture, installer installation and signed self-updating still require manual verification.

The **v0.3 NSIS installer built successfully**. Release Strict handoff verified the fixture alive with zero remaining UI/WebViews/helpers. The Stats page displayed a real saved fixture session and CPU/RAM samples; the updater check returned its explicit unconfigured state. Idle summed working set was 403.95 MiB versus a fresh v0.2 baseline of 390.29 MiB. Tracking without telemetry used 8.72 MiB and no WebViews. These are measured short runs, not promised physical RAM savings; full details are in the performance document.

## Later releases

Test process profiles against real multi-process/anti-cheat games; validate physical Xbox-compatible controllers and Radeon counters; optionally import validated PresentMon frame records; configure/test signed releases; expand Epic identity-based artwork only with legitimate sources; improve crossing-midnight calendar attribution. No permanent services or independent Steam/Epic patching are planned.
