use crate::{epic, models::Game, persistence::validate_executable, steam};
use tauri_plugin_opener::OpenerExt;

pub fn launch(app: &tauri::AppHandle, game: &Game) -> Result<(), String> {
    if !cfg!(windows) {
        return Err("Game launching is supported on Windows only".into());
    }
    match game {
        Game::Steam { .. } => app
            .opener()
            .open_url(steam::launch_url(game)?, None::<&str>)
            .map_err(|e| {
                format!(
                    "Steam could not accept the launch request. Open Steam and try again. ({e})"
                )
            }),
        Game::Epic { .. } => {
            if !epic::launcher_installed() {
                return Err("Epic Games Launcher is not installed. Install or repair it to launch this game.".into());
            }
            app.opener()
                .open_url(epic::launch_url(game)?, None::<&str>)
                .map_err(|e| format!("Epic Games Launcher could not accept the launch request. Open Epic Games Launcher and try again. ({e})"))
        }
        Game::Manual {
            executable_path, ..
        } => {
            let path = validate_executable(executable_path)?;
            let parent = path.parent().ok_or("Executable has no parent directory")?;
            let mut child = std::process::Command::new(&path)
                .current_dir(parent)
                .spawn()
                .map_err(|error| {
                    if error.raw_os_error() == Some(740) {
                        return "Windows requires administrator approval for this executable. Launch it through its Windows shortcut.".into();
                    }
                    format!("Could not start executable: {error}")
                })?;
            // Reap the child without blocking the UI. Launch acknowledgement is not playtime tracking.
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            Ok(())
        }
    }
}
