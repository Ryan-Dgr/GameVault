use crate::{
    launching,
    models::{Game, LaunchMode, Preferences},
    persistence,
    session::{ProcessMatch, SessionJob},
    tracking,
};
use serde::Serialize;
use std::{
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchOutcome {
    pub will_close: bool,
    pub tracking: bool,
    pub message: String,
}

pub fn matcher(game: &Game, preferences: &Preferences) -> Result<ProcessMatch, String> {
    if let Some(path) = preferences.process_matches.get(game.id()) {
        let path = persistence::validate_executable(path)?;
        if tracking::ignored_executable(&path) {
            return Err("Choose the actual game executable rather than a launcher/bootstrapper for tracking".into());
        }
        return Ok(ProcessMatch::Exact(path.to_string_lossy().into_owned()));
    }
    match game {
        Game::Manual {
            executable_path, ..
        } => {
            let path = persistence::validate_executable(executable_path)?;
            if tracking::ignored_executable(&path) {
                return Err("This executable is a launcher/bootstrapper. Configure the actual game executable in its details, or choose Strict Low RAM.".into());
            }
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
pub fn launch(
    app: &tauri::AppHandle,
    data: &Path,
    game: &Game,
    preferences: &Preferences,
) -> Result<LaunchOutcome, String> {
    if preferences.launch_mode != LaunchMode::Tracking {
        launching::launch(app, game)?;
        let closes = preferences.launch_mode == LaunchMode::Strict;
        return Ok(LaunchOutcome {
            will_close: closes,
            tracking: false,
            message: if closes {
                "Launch request accepted. Closing GameVault without a tracker."
            } else {
                "Launch request accepted. Session tracking is disabled in Keep open mode."
            }
            .into(),
        });
    }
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
    let mut command = Command::new(helper_path()?);
    command.arg("--job").arg(&path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000 | 0x00000200); // no console; independent process group
    }
    let mut child = command
        .spawn()
        .map_err(|e| format!("Could not start tracking helper: {e}"))?;
    let wait = Instant::now();
    while !path.with_extension("ready").exists() {
        if let Ok(error) = std::fs::read_to_string(path.with_extension("error")) {
            return Err(error);
        }
        if child.try_wait().map_err(|e| e.to_string())?.is_some() {
            return Err("Tracking helper exited before launch; GameVault will remain open".into());
        }
        if wait.elapsed() > Duration::from_secs(8) {
            let _ = child.kill();
            return Err("Tracking helper did not become ready. No game was launched.".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    if let Err(error) = launching::launch(app, game) {
        let _ = std::fs::write(path.with_extension("abort"), b"abort");
        return Err(error);
    }
    std::fs::write(path.with_extension("armed"),b"armed").map_err(|e|format!("Game launch was handed off, but tracking could not be armed; GameVault remains open: {e}"))?;
    Ok(LaunchOutcome{will_close:true,tracking:true,message:"Launch request accepted. Closing the UI; the session-only tracker will wait up to two minutes for a new matching process.".into()})
}
