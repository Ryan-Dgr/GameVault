# Performance and tracking

## Lifecycle and accuracy

Keep GameVault open and Low RAM + Tracking use the same session helper. The helper snapshots existing process identities, announces readiness and starts observing after the launch handoff. Low RAM + Tracking closes the UI after handoff. Strict Low RAM closes the UI without starting a helper. Failed handoff keeps the UI open and aborts tracking.

Detection requires the same new process in two consecutive observations. The deadline is **120 seconds** for manual games and whenever the relevant launcher is absent. After 120 seconds, a running `steam.exe` or `EpicGamesLauncher.exe` keeps detection open for its platform, up to **10 minutes total**. Automatic folder matching excludes known launcher, bootstrap, crash, anti-cheat and prerequisite filenames. A validated exact executable can match any filename. The initial process snapshot excludes already-running instances.

Polling defaults to 2 seconds (configurable 1–10). Since v0.4, an interval counts only when at least one matching PID and start-time pair appears at both ends. Overlapping game processes count once per interval. The helper excludes launcher waiting, end grace and long suspended-machine gaps. After **12 seconds** without confirmed continuity the session closes at the last confirmed observation, with detection limited by the polling interval. A monotonic **24-hour** deadline caps each run. The helper exits after saving and never reopens the UI.

Very short sessions can be missed. Protected executables, out-of-folder children and ambiguous multi-process games can be unsupported or approximate. Configure an exact path where possible. Process disappearance leaves the exit cause unknown. Period charts group by the local calendar date of the session start and use ISO week years.

First confirmed observation is saved immediately, then writes batch roughly every 15 seconds and at exit. Interruption can lose the latest unsaved batch. Recovery stops at the last saved observation and labels the record interrupted. Select Play again to replace an earlier attempt that is still waiting after handoff. A confirmed session keeps its reservation. Stats shows the reason in the details of the replaced attempt or a tracker error. Summaries are retained. At completion, samples older than 30 days are pruned and only the latest 100,000 retained. The ongoing session can temporarily add rows until completion.

## Telemetry

| Metric | Meaning / limitation |
| --- | --- |
| Game CPU | Sum for matched processes divided by logical CPU count; first sample unavailable |
| Game RAM | Matched process resident memory; shared pages may overlap |
| System CPU/RAM | sysinfo Windows counters, only during telemetry-enabled gameplay |
| GPU usage | Matching PID Windows PDH GPU Engine counters; busiest engine, not whole-adapter utilization |
| GPU memory | Matching process dedicated GPU counters when exposed |
| FPS, frame times, 1% lows | Unavailable; no capture component installed/integrated |
| Temperatures | Unavailable; no reliable low-privilege sensor integration |

Process identity discovery continues during bounded tracking; CPU/RAM refresh is restricted to targets. GPU queries initialize lazily during gameplay. Missing counters return null. CPU/RAM persistence was verified with a CPU-only fixture, not Radeon rendering workloads. Average GPU means average available busiest-engine observations.

[Microsoft PDH documentation](https://learn.microsoft.com/en-us/windows/win32/api/pdh/nf-pdh-pdhgetformattedcounterarrayw) describes wildcard buffers. Backend buffers/allocations are bounded and statuses validated. No service, driver, injection or game hook is used.

## Optional PresentMon setup

The [official standalone console documentation](https://github.com/GameTechDev/PresentMon/blob/main/README-ConsoleApplication.md) describes supported ETW capture. It was investigated but not installed/tested. Obtain the standalone x64 console from the official GameTechDev/PresentMon release, inspect its `--help`, identify the real game PID and capture to your own output directory. Documented 2.3.1 example:

```powershell
$gameProcessId = [int](Read-Host 'Actual running game PID')
& .\PresentMon-2.3.1-x64.exe --process_id $gameProcessId --output_file .\capture.csv --timed 60 --terminate_after_timed --terminate_on_proc_exit --no_console_stats --no_track_input
```

This is an external diagnostic, not GameVault FPS integration; CSV import is not implemented. ETW permissions may prevent capture. Do not automatically restart elevated/install a service; keep FPS unavailable. A future importer must validate frame types/dropped frames and sample sufficiency and define frame-time percentile calculations before showing 1% lows.

## Reproducible release measurement

Use the same Windows/WebView2 version, display size, library, cached artwork and idle Library page. Close the previous instance first. Debug/Vite is not comparable to release.

```powershell
npm run tauri -- build --bundles nsis
.\scripts\Measure-GameVault.ps1 -Output .\benchmarks\v0.3-release.json -StopStartedProcess
.\scripts\Test-Tracker.ps1 -Configuration release
.\scripts\Test-Tracker.ps1 -Configuration release -NoTelemetry
```

Main/WebView descendant working sets are sampled 10 times after 8-second warmup. CPU is normalized to 16 logical processors; zero means no increase detected at this sampling resolution. Startup is launch-to-first-window-handle, not full artwork/library readiness. Settings displays metadata scan duration separately. Sampler overhead is outside the measured tree.

**Summed working sets include shared pages; they are not uniquely allocated physical RAM.** The earlier approximate 179 MB Task Manager observation is not directly comparable. A fresh v0.2 release was measured by the same script.

`Test-Tracker.ps1` uses a disposable sleeping Rust process and isolated profile, verifies saved duration/RAM, helper exit and no WebViews. Cleanup may stop only its own fixture/helper. `Watch-LowRam.ps1` can be armed before Play against the UI PID to inspect handoff. Neither benchmark modifies or launches a real game.

Raw results: local `benchmarks/*.json`; profiles/source checkpoints: `.checkpoints/`.

## Measured on this machine, 11 November 2026

| Release condition | Main/helper MiB | WebView MiB | Total MiB | CPU observed | First window |
| --- | ---: | ---: | ---: | ---: | ---: |
| Fresh v0.2, idle Library | 33.96 | 356.33 | 390.29 | 0% | 302 ms |
| v0.3, idle Library | 31.99 | 371.96 | 403.95 | 0% | 218 ms |
| Tracking helper, telemetry off | 8.72 | 0 | 8.72 | 0% | No window |
| Tracking helper, telemetry on | 15.58 | 0 | 15.58 | 0% | No window |

All MiB values use 1,048,576 bytes. UI runs used 8-second warmup/10 samples; helpers used 4-second warmup/8 samples. These are single short runs, not statistical guarantees. CPU activity below the sampler's resolution can appear as zero. The final telemetry-enabled run recorded 18.27 seconds of the 20-second fixture, saved peak RAM of about 11.8 MiB, and exited automatically; unsupported GPU/FPS values stayed null. An earlier telemetry-enabled run measured 15.46 MiB, demonstrating small run-to-run variation.

Idle combined working set increased 13.66 MiB (about 3.5%) in this run, mainly in WebView processes; runtime/cache/image variability and the additional views/dependencies prevent attributing that difference to one cause. v0.3 does **not** demonstrate a smaller idle total. Its principal in-game saving is terminating the entire UI. The earlier approximate 179 MB observation is shown only as historical context, not a comparable baseline or a promised target.

The release Settings page reported a **7.3 ms** metadata scan in the isolated smoke profile (5 Steam entries, 1 Epic, 2 manual fixtures; 2 tools hidden). This excludes folder-size scans and artwork loading. Read-only local discovery independently found 5 Steam/1 Epic entries with no warnings.

Strict release handoff (`strict-release-handoff.json`) observed the disposable fixture alive after main exit, **zero** remaining associated WebViews and **zero** helpers. Six WebViews existed before handoff; the watcher observed cleanup within 113 ms after noticing main exit. This is one 100-ms-polling observation, not a timing guarantee. An initial sandbox-hosted attempt lost its child fixture when the host ended; the successful rerun kept the test host alive to avoid that environment cleanup.

Tracking UI handoff (`tracking-handoff-result.json`, development build) observed the fixture alive, UI exited, zero associated WebViews and one helper. Standalone release helper tests separately confirmed SQLite completion, non-null CPU/RAM telemetry when enabled, null telemetry when disabled, and automatic helper exit. Telemetry-off fixture recorded 18.06 seconds from a 20-second lifetime; sampling intentionally omits undetected startup/end intervals.

The production NSIS installer built successfully: `src-tauri/target/release/bundle/nsis/GameVault_0.3.0_x64-setup.exe` (3,729,391 bytes). It has not been installed or used for a signed self-update test. Initial sandbox networking could not download NSIS; retrying outside that restriction completed the local packaging step without system-wide installation.
