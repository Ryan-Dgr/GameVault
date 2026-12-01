# Architecture and Rust learning notes

## Rust modules (`src-tauri/src`)

| Files | Responsibility |
| --- | --- |
| `steam.rs`, `epic.rs` | Read-only platform discovery and validated manifests; VDF parser for Steam |
| `models.rs`, `commands.rs` | Game/preferences DTOs, typed IPC, work scheduling and duplicate launch guard |
| `launching.rs`, `low_ram.rs` | Supported launches, helper-ready handshake, UI exit after accepted handoff |
| `persistence.rs` | Original JSON, validation, backups and atomic writes |
| `session.rs`, `database.rs`, `device.rs` | Shared types, SQLite migrations and backups, checkpoints, retention, summaries, local device ID |
| `tracking.rs`, `bin/tracker.rs` | Standalone bounded process observation; no Tauri runtime or WebView |
| `telemetry.rs`, `gpu.rs` | Optional sysinfo CPU/RAM; Windows PDH GPU counters |
| `storage.rs` | Cancellable directory measurement and SQLite cache, skips reparse points |
| `updates.rs`, `self_update.rs` | Local game metadata/original launcher actions; separate signed app updater |
| `artwork.rs` | Bounded image validation, Steam CDN, local Epic identity matching and cache |

The tracking helper shares session and database modules and starts no UI runtime. The desktop backend and opted-in interactive publisher share validated game launch handling. Synchronous desktop work uses `spawn_blocking` to keep Tauri's async executor responsive.

## React organization

`src/pages`: Library, Stats, Updates, Settings; Favorites reuses Library. `src/components`: game/detail/options, artwork and dialogs. `src/hooks`: library/preferences/storage and controller lifecycle. `src/services`: typed IPC, artwork request concurrency, collection filtering and controller input. `models.ts` is generated from Rust; a normal test checks drift, an explicitly ignored test regenerates it.

The frontend has no general filesystem, shell or opener permission. The executable picker is a Windows dialog exposed through a narrow IPC command. Saving a selected path still goes through the existing executable validation. Images use scoped local asset access and CSP remains enabled. Controller support uses the browser Gamepad API with keyboard and mouse fallback.

## GameVault Cloud

Cloud settings call `src-tauri/src/cloud.rs` through fixed Tauri commands. The Rust client sends authenticated requests to the configured Tailscale Serve origin. The desktop saves that origin separately from local preferences. It fetches Cloud status on connect or refresh and keeps the operator token in memory for the current app session.

`cloud/server.mjs` owns the versioned HTTP API and transient power state. `cloud/config.mjs` validates the configured host, network destinations, and publisher enrollment. `cloud/network.mjs` sends a UDP magic packet from Ubuntu's physical LAN interface and probes the Windows Sunshine port over Tailscale. Sunshine and Moonlight handle streaming directly.

`cloud/windows/agent.ps1` connects outbound from the Windows SYSTEM startup task and can receive one fixed shutdown action bound to the current worker. A separate, interactive task runs the windowless `cloud-publisher.exe` as the gaming user. It syncs once at sign-in and then waits on the existing publisher route for explicit dashboard Refresh requests. It reuses desktop game detection and artwork normalization without starting a WebView. It publishes a metadata allowlist and bounded cover thumbnails using its own credential. `cloud/library.mjs` stores the device's last-known catalog and content-addressed covers in a dedicated SQLite mount.

The browser dashboard in `cloud/web` is served by the same loopback server behind private Tailscale Serve. It holds the operator credential in memory and uses the shared status and power API. See the [installation guide](CLOUD-INSTALL.md), [upgrade procedure](CLOUD-UPGRADE.md), and [Cloud contract](CLOUD-CONTRACT.md).

`cloud/launch.mjs` coordinates optional remote Play. It holds launch receipts in memory, uses existing Wake-on-LAN and Sunshine checks, and issues a short-lived dispatch grant to the enrolled interactive publisher. The publisher uses its existing outbound HTTPS origin, verifies the Windows console and resolves the exact game against the installed library. The SYSTEM task handles shutdown independently. After dispatch the operator opens a direct Sunshine Desktop stream in Moonlight.

The [GameVault Console entry](CONSOLE-MODE.md) starts Desktop with `--console-mode` in the gaming user's Windows session. `console.rs` and `console/windows.rs` reuse local game dispatch and process matching, observe one launch at a time, and restore the fullscreen window after exit. The Windows worker handles the XInput shortcut while the WebView is minimized. Sunshine manages the stream independently of the detached GameVault process.

## Five Rust concepts compared with TypeScript

1. **Enums carrying data:** `Game::Steam`, `Epic`, `Manual` resemble a TypeScript discriminated union. Rust's exhaustive `match` requires every variant. Serde preserves that tagged representation across IPC. `ProcessMatch` explicitly separates exact-file and directory matching.
2. **Ownership/borrowing:** `&Path` borrows a path without copying/owning it. A connection owns its database handle; `&mut Connection` grants exclusive mutable access for transactions. TypeScript uses garbage-collected references without compile-time exclusive-access checks.
3. **`Option` / `Result`:** unsupported GPU/FPS is `Option<f64>` serialized as null, not zero. Fallible functions return `Result<T, String>`; `?` propagates failure. Compare nullable TS types and rejected Promises, but Rust places success/error handling directly in the signature.
4. **`Arc`, locks and atomics:** `Arc<AtomicBool>` shares a cancellation flag between UI and storage worker. Mutexes protect shared cache/update state; a launch atomic prevents concurrent handoffs. Rust threads actually run concurrently, unlike ordinary JavaScript event-loop callbacks, so synchronization matters. Locks are not held across awaited network requests.
5. **RAII / `Drop`:** PDH query handles close automatically in `Drop`, including early-error returns. SQLite statements/transactions also have scoped cleanup. Compare `try/finally` or explicit resource management in TypeScript. A checkpoint transaction commits session and samples together; unfinished writes roll back.

Think of `spawn_blocking` as handing synchronous work to a Node worker rather than blocking NestJS's request event loop.
