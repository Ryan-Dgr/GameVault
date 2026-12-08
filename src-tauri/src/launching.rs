use crate::{epic, models::Game, persistence::validate_executable, steam};
use std::path::PathBuf;
use tauri_plugin_opener::OpenerExt;

#[cfg(windows)]
pub(crate) mod shortcut;

#[derive(Debug)]
pub(crate) enum LaunchError {
    ElevationRequired,
    Cancelled,
    Failed(String),
}

impl From<String> for LaunchError {
    fn from(message: String) -> Self {
        Self::Failed(message)
    }
}

impl From<&str> for LaunchError {
    fn from(message: &str) -> Self {
        message.to_owned().into()
    }
}

impl std::fmt::Display for LaunchError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::ElevationRequired => {
                "Windows requires administrator approval for this executable."
            }
            Self::Cancelled => "Launch canceled.",
            Self::Failed(message) => message,
        })
    }
}

pub fn launch(app: &tauri::AppHandle, game: &Game) -> Result<(), String> {
    LaunchTarget::resolve(game)?
        .launch(app)
        .map_err(|error| error.to_string())
}

pub(crate) struct LaunchTarget(Target);

enum Target {
    Steam(String),
    Epic(String),
    Manual(PathBuf),
    #[cfg(windows)]
    Shortcut(shortcut::Shortcut),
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

    #[cfg(windows)]
    pub(crate) fn pick_shortcut(
        window: &tauri::WebviewWindow,
        game: &Game,
    ) -> Result<Self, LaunchError> {
        let Game::Manual {
            executable_path, ..
        } = game
        else {
            return Err("Choose a shortcut for a local entry.".into());
        };
        let executable = validate_executable(executable_path)?;
        let path = crate::commands::pick_local_file(window, true)?.ok_or(LaunchError::Cancelled)?;
        Ok(Self(Target::Shortcut(shortcut::Shortcut::load(
            std::path::Path::new(&path),
            executable,
        )?)))
    }

    pub(crate) fn launch(self, app: &tauri::AppHandle) -> Result<(), LaunchError> {
        #[cfg(windows)]
        if let Target::Shortcut(shortcut) = self.0 {
            use tauri::Manager;
            let window = app
                .get_webview_window("main")
                .ok_or("GameVault window unavailable.")?;
            return shortcut.launch(&window);
        }
        self.dispatch(|url| app.opener().open_url(url, None::<&str>))
    }

    pub(crate) fn waits_for_consent(&self) -> bool {
        #[cfg(windows)]
        {
            matches!(self.0, Target::Shortcut(_))
        }
        #[cfg(not(windows))]
        {
            false
        }
    }

    pub(crate) fn uses_platform_launcher(&self) -> bool {
        matches!(self.0, Target::Steam(_) | Target::Epic(_))
    }

    pub(crate) fn dispatch(
        self,
        open_url: impl FnOnce(String) -> Result<(), tauri_plugin_opener::Error>,
    ) -> Result<(), LaunchError> {
        match self.0 {
            Target::Steam(url) => open_url(url).map_err(|e| {
                format!(
                    "Steam could not accept the launch request. Open Steam and try again. ({e})"
                )
                .into()
            }),
            Target::Epic(url) => open_url(url).map_err(|e| {
                format!(
                    "Epic Games Launcher could not accept the launch request. \
                    Open Epic Games Launcher and try again. ({e})"
                )
                .into()
            }),
            Target::Manual(path) => {
                let parent = path.parent().ok_or("Executable has no parent directory")?;
                let mut child = std::process::Command::new(&path)
                    .current_dir(parent)
                    .spawn()
                    .map_err(manual_launch_error)?;
                // Reap the child without blocking the caller or tracking playtime.
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
                Ok(())
            }
            #[cfg(windows)]
            Target::Shortcut(_) => {
                Err("A shortcut can only be launched from GameVault Desktop.".into())
            }
        }
    }
}

fn manual_launch_error(error: std::io::Error) -> LaunchError {
    if error.raw_os_error() == Some(740) {
        LaunchError::ElevationRequired
    } else {
        format!("Could not start executable: {error}").into()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_elevation_required_offers_shortcut_recovery() {
        use super::{LaunchError, manual_launch_error};
        assert!(matches!(
            manual_launch_error(std::io::Error::from_raw_os_error(740)),
            LaunchError::ElevationRequired
        ));
        assert!(matches!(
            manual_launch_error(std::io::Error::from_raw_os_error(5)),
            LaunchError::Failed(_)
        ));
    }
}
