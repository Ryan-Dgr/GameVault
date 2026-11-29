use crate::models::Game;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
use tauri::Manager;

pub fn data_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    if let Some(directory) = std::env::var_os("GAMEVAULT_DATA_DIR") {
        let directory = PathBuf::from(directory);
        if !directory.is_absolute() {
            return Err("GAMEVAULT_DATA_DIR must be absolute".into());
        }
        return Ok(directory.join("manual-games.json"));
    }
    app.path()
        .app_data_dir()
        .map(|p| p.join("manual-games.json"))
        .map_err(|e| e.to_string())
}
pub fn load(path: &Path) -> Result<Vec<Game>, String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("Cannot read manual library: {e}")),
    };
    let games: Vec<Game> = serde_json::from_str(&text)
        .map_err(|e| format!("Manual library is invalid; it has been preserved: {e}"))?;
    if games.iter().any(|g| !matches!(g, Game::Manual { .. })) {
        return Err("Manual library contains an unsupported game source".into());
    }
    Ok(games)
}
pub fn save(path: &Path, games: &[Game]) -> Result<(), String> {
    atomic_write(
        path,
        &serde_json::to_vec_pretty(games).map_err(|e| e.to_string())?,
    )
}

pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path.parent().ok_or("Invalid data path")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    // Atomic replacement preserves the old library if serialization or writing fails.
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    file.write_all(bytes).map_err(|e| e.to_string())?;
    file.as_file().sync_all().map_err(|e| e.to_string())?;
    file.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn load_preferences(path: &Path) -> Result<crate::models::Preferences, String> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|e| format!("Preferences are invalid and have been preserved: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Ok(crate::models::Preferences::default())
        }
        Err(e) => Err(format!("Could not read preferences: {e}")),
    }
}
pub fn validate_executable(path: &str) -> Result<PathBuf, String> {
    let path = Path::new(path);
    if !path.is_absolute() {
        return Err("Choose an absolute executable path".into());
    }
    let path = path
        .canonicalize()
        .map_err(|e| format!("Executable unavailable: {e}"))?;
    if !path.is_file()
        || !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
    {
        return Err("Choose an existing Windows .exe file".into());
    }
    Ok(path)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn persistence_replaces_and_preserves_corrupt_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("games.json");
        assert!(load(&path).unwrap().is_empty());
        let games = vec![Game::Manual {
            id: "manual:1".into(),
            name: "Game".into(),
            executable_path: "C:\\game.exe".into(),
        }];
        save(&path, &games).unwrap();
        assert_eq!(load(&path).unwrap().len(), 1);
        save(&path, &[]).unwrap();
        assert!(load(&path).unwrap().is_empty());
        fs::write(&path, "invalid").unwrap();
        assert!(load(&path).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "invalid");
    }
    #[test]
    fn rejects_relative_executable() {
        assert!(validate_executable("game.exe").is_err());
    }
    #[test]
    fn v02_preferences_keep_favorites_and_get_safe_new_defaults() {
        let old = br#"{"favorites":["steam:400"],"platform":"epic","sort":"platform"}"#;
        let preferences: crate::models::Preferences = serde_json::from_slice(old).unwrap();
        assert_eq!(preferences.favorites, vec!["steam:400"]);
        assert_eq!(preferences.launch_mode, crate::models::LaunchMode::KeepOpen);
        assert_eq!(preferences.sample_interval_secs, 2);
        assert!(!preferences.telemetry_enabled);
        assert!(!preferences.controller_enabled);
    }
    #[test]
    fn original_manual_json_and_preferences_remain_independent() {
        let directory = tempfile::tempdir().unwrap();
        let manual = directory.path().join("manual-games.json");
        let original = br#"[{"platform":"manual","id":"manual:existing","name":"Existing game","executable_path":"C:\\Games\\game.exe"}]"#;
        fs::write(&manual, original).unwrap();
        let preferences = directory.path().join("preferences.json");
        assert!(load_preferences(&preferences).unwrap().favorites.is_empty());
        let value = crate::models::Preferences {
            favorites: vec!["manual:existing".into()],
            platform: crate::models::PlatformFilter::Epic,
            sort: crate::models::SortOrder::Platform,
            ..Default::default()
        };
        atomic_write(&preferences, &serde_json::to_vec(&value).unwrap()).unwrap();
        assert_eq!(
            load_preferences(&preferences).unwrap().favorites,
            vec!["manual:existing"]
        );
        assert_eq!(load(&manual).unwrap()[0].id(), "manual:existing");
        assert_eq!(fs::read(&manual).unwrap(), original);
        fs::write(&preferences, "bad json").unwrap();
        assert!(load_preferences(&preferences).is_err());
        assert_eq!(fs::read_to_string(&preferences).unwrap(), "bad json");
    }
}
