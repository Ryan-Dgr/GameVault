use crate::{epic, models::Game, persistence::validate_executable, steam};
use std::path::PathBuf;
use tauri_plugin_opener::OpenerExt;

pub fn launch(app: &tauri::AppHandle, game: &Game) -> Result<(), String> {
    LaunchTarget::resolve(game)?.dispatch(|url| app.opener().open_url(url, None::<&str>))
}

pub(crate) struct LaunchTarget(Target);

enum Target {
    Steam(String),
    Epic(String),
    Manual(PathBuf),
}

impl LaunchTarget {
    pub(crate) fn resolve(game: &Game) -> Result<Self, String> {
        if !cfg!(windows) {
            return Err("Game launching is supported on Windows only".into());
        }
        Ok(Self(match game {
            Game::Steam { .. } => Target::Steam(steam::launch_url(game)?),
            Game::Epic { .. } => {
                if !epic::launcher_installed() {
                    return Err("Epic Games Launcher is not installed. Install or repair it to launch this game.".into());
                }
                Target::Epic(epic::launch_url(game)?)
            }
            Game::Manual {
                executable_path, ..
            } => Target::Manual(validate_executable(executable_path)?),
        }))
    }

    pub(crate) fn dispatch(
        self,
        open_url: impl FnOnce(String) -> Result<(), tauri_plugin_opener::Error>,
    ) -> Result<(), String> {
        match self.0 {
            Target::Steam(url) => open_url(url).map_err(|e| {
                format!(
                    "Steam could not accept the launch request. Open Steam and try again. ({e})"
                )
            }),
            Target::Epic(url) => open_url(url).map_err(|e| {
                format!(
                    "Epic Games Launcher could not accept the launch request. \
                    Open Epic Games Launcher and try again. ({e})"
                )
            }),
            Target::Manual(path) => {
                let parent = path.parent().ok_or("Executable has no parent directory")?;
                let mut child = std::process::Command::new(&path)
                    .current_dir(parent)
                    .spawn()
                    .map_err(|error| {
                        if error.raw_os_error() == Some(740) {
                            return "Windows requires administrator approval for this executable. \
                                Launch it through its Windows shortcut."
                                .into();
                        }
                        format!("Could not start executable: {error}")
                    })?;
                // Reap the child without blocking the caller or tracking playtime.
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
                Ok(())
            }
        }
    }
}
