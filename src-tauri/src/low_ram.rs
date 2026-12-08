use crate::{
    launching::{LaunchError, LaunchTarget},
    models::{Game, LaunchMode, Preferences},
    persistence,
    session::{ProcessMatch, SessionJob},
    tracking,
};
use serde::Serialize;
use std::{
    path::{Path, PathBuf},
    process::{Child, Command},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};
use tauri::Manager;

#[derive(Default)]
pub struct WindowHandoff(AtomicU64);

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct LaunchOutcome {
    pub will_close: bool,
    pub tracking: bool,
    pub left_fullscreen: bool,
    pub message: String,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum LaunchResponse {
    Launched { outcome: LaunchOutcome },
    ShortcutRequired,
    Cancelled,
}

pub fn matcher(game: &Game, preferences: &Preferences) -> Result<ProcessMatch, String> {
    if let Some(path) = preferences.process_matches.get(game.id()) {
        let path = persistence::validate_executable(path)?;
        return Ok(ProcessMatch::Exact(path.to_string_lossy().into_owned()));
    }
    match game {
        Game::Manual {
            executable_path, ..
        } => {
            let path = persistence::validate_executable(executable_path)?;
            Ok(ProcessMatch::Exact(path.to_string_lossy().into_owned()))
        }
        Game::Steam { install_path, .. } | Game::Epic { install_path, .. } => {
            let path = Path::new(install_path)
                .canonicalize()
                .map_err(|e| e.to_string())?;
            if !path.is_dir() {
                return Err("Installation folder is unavailable for tracking".into());
            }
            Ok(ProcessMatch::Directory(path.to_string_lossy().into_owned()))
        }
    }
}

pub fn helper_path() -> Result<PathBuf, String> {
    let path = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .parent()
        .ok_or("Application directory unavailable")?
        .join("gamevault-tracker.exe");
    if !path.is_file() {
        return Err(
            "Tracking helper is missing. Rebuild/reinstall GameVault or choose Strict Low RAM."
                .into(),
        );
    }
    Ok(path)
}
pub(crate) fn launch(
    app: &tauri::AppHandle,
    data: &Path,
    game: &Game,
    preferences: &Preferences,
    target: LaunchTarget,
) -> Result<LaunchOutcome, LaunchError> {
    if preferences.launch_mode == LaunchMode::Strict {
        target.launch(app)?;
        return Ok(LaunchOutcome {
            will_close: true,
            tracking: false,
            left_fullscreen: false,
            message: "Launch request accepted. Closing GameVault without a tracker.".into(),
        });
    }
    let mut command = Command::new(helper_path()?);
    let job = SessionJob {
        id: uuid::Uuid::new_v4().to_string(),
        game_id: game.id().into(),
        game_name: game.name().into(),
        platform: game.platform().into(),
        matcher: matcher(game, preferences)?,
        telemetry: preferences.telemetry_enabled,
        interval_secs: preferences.sample_interval_secs.clamp(1, 10),
    };
    let directory = tracking::job_directory(data);
    std::fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
    let path = directory.join(format!("{}.json", job.id));
    persistence::atomic_write(&path, &serde_json::to_vec(&job).map_err(|e| e.to_string())?)?;
    command.arg("--job").arg(&path);
    let waits_for_consent = target.waits_for_consent();
    if waits_for_consent {
        command.arg(std::process::id().to_string());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000 | 0x00000200); // no console; independent process group
    }
    let mut child = command.spawn().map_err(|e| {
        let _ = std::fs::remove_file(&path);
        format!("Could not start tracking helper: {e}")
    })?;
    let mut window = None;
    let keep_open = preferences.launch_mode == LaunchMode::KeepOpen;
    let generation = app
        .state::<WindowHandoff>()
        .0
        .fetch_add(1, Ordering::SeqCst)
        + 1;
    let prepare_before_launch = target.uses_platform_launcher();
    let mut prepare_window = || {
        if keep_open
            && let Some(main) = app.get_webview_window("main")
            && main.is_fullscreen().unwrap_or(false)
            && main.set_fullscreen(false).is_ok()
        {
            window = Some(main);
        }
    };
    let handoff = hand_off(app, target, &path, &mut child, || {
        if prepare_before_launch {
            prepare_window();
        }
    });
    let requested_at = match handoff {
        Ok(requested_at) => requested_at,
        Err(error) => {
            if std::fs::write(path.with_extension("abort"), b"abort").is_err() && waits_for_consent
            {
                let _ = child.kill();
            }
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            return Err(error);
        }
    };
    if !prepare_before_launch {
        prepare_window();
    }
    let left_fullscreen = window.is_some();
    let statistics = data.join("statistics.sqlite3");
    std::thread::spawn(move || {
        #[cfg(windows)]
        let minimized = window.as_ref().is_some_and(|main| {
            give_game_foreground(main, &mut child, &job.matcher, requested_at, generation)
                && main.minimize().is_ok()
        });
        #[cfg(not(windows))]
        let minimized = false;
        let _ = child.wait();
        if minimized
            && let Some(main) = window
            && session_completed(&statistics, &job.id)
            && main.state::<WindowHandoff>().0.load(Ordering::SeqCst) == generation
            && main.is_minimized().unwrap_or(false)
        {
            restore_window(&main);
        }
    });
    Ok(LaunchOutcome {
        will_close: preferences.launch_mode == LaunchMode::Tracking,
        tracking: true,
        left_fullscreen,
        message:
            "Launch request accepted. The session tracker will wait for a matching game process."
                .into(),
    })
}

#[cfg(windows)]
fn give_game_foreground(
    main: &tauri::WebviewWindow,
    tracker: &mut Child,
    matcher: &ProcessMatch,
    requested_at: u64,
    generation: u64,
) -> bool {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    use windows_sys::{
        Win32::{
            Foundation::{HWND, LPARAM},
            UI::WindowsAndMessaging::{
                EnumWindows, GW_OWNER, GetForegroundWindow, GetWindow, GetWindowTextLengthW,
                GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetForegroundWindow,
            },
        },
        core::BOOL,
    };

    unsafe extern "system" fn collect(window: HWND, data: LPARAM) -> BOOL {
        unsafe {
            if IsWindowVisible(window) != 0
                && IsIconic(window) == 0
                && GetWindow(window, GW_OWNER).is_null()
                && GetWindowTextLengthW(window) > 0
            {
                let mut pid = 0;
                GetWindowThreadProcessId(window, &mut pid);
                let windows = &mut *(data as *mut Vec<(HWND, Pid)>);
                windows.push((window, Pid::from_u32(pid)));
            }
        }
        1
    }

    let deadline = Instant::now() + Duration::from_secs(90);
    let mut system = System::new();
    let mut requested_activation = std::collections::HashSet::new();
    while Instant::now() < deadline
        && tracker.try_wait().is_ok_and(|status| status.is_none())
        && main.state::<WindowHandoff>().0.load(Ordering::SeqCst) == generation
        && !main.is_minimized().unwrap_or(true)
        && !main.is_fullscreen().unwrap_or(true)
    {
        let mut windows: Vec<(HWND, Pid)> = Vec::new();
        unsafe { EnumWindows(Some(collect), &mut windows as *mut _ as LPARAM) };
        let pids: Vec<_> = windows.iter().map(|(_, pid)| *pid).collect();
        system.refresh_processes_specifics(
            ProcessesToUpdate::Some(&pids),
            true,
            ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet),
        );
        let eligible = windows
            .into_iter()
            .filter(|(_, pid)| {
                system.process(*pid).is_some_and(|process| {
                    process.start_time() >= requested_at
                        && process
                            .exe()
                            .is_some_and(|path| tracking::matches(matcher, path))
                })
            })
            .collect::<Vec<_>>();
        let foreground = unsafe { GetForegroundWindow() };
        if eligible.iter().any(|(window, _)| *window == foreground) {
            return true;
        }
        let mut foreground_pid = 0;
        if !foreground.is_null() {
            unsafe { GetWindowThreadProcessId(foreground, &mut foreground_pid) };
        }
        if foreground_pid == std::process::id()
            && let Some((window, _)) = eligible.first()
        {
            // Let Windows enforce foreground policy. Only minimize GameVault after
            // the game's own window is actually active.
            unsafe {
                if requested_activation.insert(*window as usize) {
                    SetForegroundWindow(*window);
                }
                if GetForegroundWindow() == *window {
                    return true;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    false
}

fn hand_off(
    app: &tauri::AppHandle,
    target: LaunchTarget,
    path: &Path,
    child: &mut Child,
    prepare_window: impl FnOnce(),
) -> Result<u64, LaunchError> {
    let wait = Instant::now();
    while !path.with_extension("ready").exists() {
        if let Ok(error) = std::fs::read_to_string(path.with_extension("error")) {
            return Err(error.into());
        }
        if child.try_wait().map_err(|e| e.to_string())?.is_some() {
            return Err("Tracking helper exited before launch. GameVault remains open.".into());
        }
        if wait.elapsed() > Duration::from_secs(8) {
            let _ = child.kill();
            return Err("Tracking helper did not become ready. No game was launched.".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    prepare_window();
    let requested_at = crate::session::now() as u64;
    target.launch(app)?;
    if child
        .try_wait()
        .map_err(|error| error.to_string())?
        .is_some()
    {
        return Err("The app was launched, but the tracker exited. GameVault remains open.".into());
    }
    std::fs::write(path.with_extension("armed"), b"armed").map_err(|e| {
        format!("Game launch was handed off, but tracking could not be armed. GameVault remains open: {e}")
    })?;
    Ok(requested_at)
}

fn session_completed(statistics: &Path, id: &str) -> bool {
    crate::database::open(statistics)
        .and_then(|db| {
            db.query_row(
                "SELECT status='completed' FROM sessions WHERE id=?1",
                [id],
                |row| row.get(0),
            )
            .map_err(|error| error.to_string())
        })
        .unwrap_or(false)
}

fn restore_window(window: &tauri::WebviewWindow) {
    if window.unminimize().is_ok() {
        let _ = window.set_focus();
    }
}
