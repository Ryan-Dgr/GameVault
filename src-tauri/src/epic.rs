//! Epic's installed .item metadata and launcher protocol; no account or catalog API.
use crate::models::Game;
use serde::Deserialize;
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Manifest {
    display_name: Option<String>,
    app_name: Option<String>,
    catalog_namespace: Option<String>,
    catalog_item_id: Option<String>,
    install_location: Option<String>,
    app_version_string: Option<String>,
    main_game_app_name: Option<String>,
    #[serde(default, rename = "bIsIncompleteInstall")]
    incomplete: bool,
    #[serde(rename = "bIsApplication")]
    is_application: Option<bool>,
}

pub fn valid_identifier(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().next().is_some_and(|c| c.is_ascii_alphanumeric())
        && id.len() <= 256
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.'))
}

pub fn parse_manifest(text: &str) -> Result<Option<Game>, String> {
    let manifest: Manifest =
        serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    if manifest.incomplete || manifest.is_application == Some(false) {
        return Ok(None);
    }
    let app_name = manifest
        .app_name
        .filter(|s| valid_identifier(s))
        .ok_or("Missing or invalid Epic AppName")?;
    if manifest
        .main_game_app_name
        .as_ref()
        .is_some_and(|s| !s.is_empty() && s != &app_name)
    {
        return Ok(None);
    } // DLC / extras
    let name = manifest
        .display_name
        .filter(|s| !s.trim().is_empty())
        .ok_or("Missing display name")?;
    let install_path = manifest
        .install_location
        .filter(|s| Path::new(s).is_absolute())
        .ok_or("Missing or non-absolute install directory")?;
    let namespace = manifest.catalog_namespace.filter(|s| !s.is_empty());
    let item = manifest.catalog_item_id.filter(|s| !s.is_empty());
    if namespace
        .iter()
        .chain(item.iter())
        .any(|s| !valid_identifier(s))
    {
        return Err("Invalid Epic catalog identifier".into());
    }
    let id = format!(
        "epic:{}:{}:{app_name}",
        namespace.as_deref().unwrap_or(""),
        item.as_deref().unwrap_or("")
    );
    Ok(Some(Game::Epic {
        id,
        name,
        app_name,
        catalog_namespace: namespace,
        catalog_item_id: item,
        install_path,
        version: manifest.app_version_string.filter(|s| !s.is_empty()),
    }))
}

pub fn launch_url(game: &Game) -> Result<String, String> {
    let Game::Epic {
        app_name,
        catalog_namespace,
        catalog_item_id,
        ..
    } = game
    else {
        return Err("Expected an Epic game".into());
    };
    if !valid_identifier(app_name)
        || catalog_namespace
            .iter()
            .chain(catalog_item_id.iter())
            .any(|s| !valid_identifier(s))
    {
        return Err("Invalid Epic launch identity".into());
    }
    // Current Epic desktop shortcuts identify namespace:catalog item:application.
    // Older manifests may only carry AppName, for which Epic supports the legacy form.
    let identity = match (catalog_namespace, catalog_item_id) {
        (Some(namespace), Some(item)) => format!("{namespace}%3A{item}%3A{app_name}"),
        _ => app_name.to_owned(),
    };
    Ok(format!(
        "com.epicgames.launcher://apps/{identity}?action=launch&silent=true"
    ))
}

pub fn manifest_directory() -> PathBuf {
    PathBuf::from(std::env::var_os("PROGRAMDATA").unwrap_or_else(|| "C:\\ProgramData".into()))
        .join("Epic/EpicGamesLauncher/Data/Manifests")
}

#[cfg(windows)]
pub fn launcher_installed() -> bool {
    use winreg::{
        RegKey,
        enums::{
            HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY,
            KEY_WOW64_64KEY,
        },
    };
    // Inspect the registered executable, but never execute registry command text.
    if let Ok(command) = RegKey::predef(HKEY_CLASSES_ROOT)
        .open_subkey("com.epicgames.launcher\\shell\\open\\command")
        .and_then(|k| k.get_value::<String, _>(""))
    {
        let command = command.trim();
        let executable = if let Some(rest) = command.strip_prefix('"') {
            rest.split('"').next()
        } else {
            command
                .to_ascii_lowercase()
                .find(".exe")
                .map(|end| &command[..end + 4])
        };
        if executable.is_some_and(|s| {
            let p = Path::new(s);
            p.is_absolute()
                && p.is_file()
                && p.file_name()
                    .is_some_and(|n| n.eq_ignore_ascii_case("EpicGamesLauncher.exe"))
        }) {
            return true;
        }
    }
    let mut roots = Vec::new();
    for env in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(path) = std::env::var_os(env) {
            roots.push(PathBuf::from(path).join("Epic Games"));
        }
    }
    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        for view in [KEY_WOW64_32KEY, KEY_WOW64_64KEY] {
            if let Ok(uninstall) = RegKey::predef(hive).open_subkey_with_flags(
                "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
                KEY_READ | view,
            ) {
                for name in uninstall.enum_keys().flatten() {
                    if let Ok(key) = uninstall.open_subkey(name)
                        && key
                            .get_value::<String, _>("DisplayName")
                            .is_ok_and(|name| name == "Epic Games Launcher")
                        && let Ok(path) = key.get_value::<String, _>("InstallLocation")
                    {
                        roots.push(PathBuf::from(path));
                    }
                }
            }
        }
    }
    roots.into_iter().any(|p| {
        ["Win32", "Win64"].iter().any(|arch| {
            p.join(format!(
                "Launcher/Portal/Binaries/{arch}/EpicGamesLauncher.exe"
            ))
            .is_file()
        })
    })
}
#[cfg(not(windows))]
pub fn launcher_installed() -> bool {
    false
}

#[derive(Default)]
pub struct EpicScan {
    pub games: Vec<Game>,
    pub warnings: Vec<String>,
    pub incomplete: bool,
}
pub fn scan(directory: &Path) -> EpicScan {
    let mut result = EpicScan::default();
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return result,
        Err(e) => {
            result.incomplete = true;
            result.warnings.push(format!("Epic manifests: {e}"));
            return result;
        }
    };
    let mut paths = Vec::new();
    for entry in entries {
        match entry {
            Ok(entry) => paths.push(entry.path()),
            Err(e) => {
                result.incomplete = true;
                result.warnings.push(format!("Epic manifest entry: {e}"));
            }
        }
    }
    paths.sort();
    let mut seen = HashSet::new();
    for path in paths {
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("item"))
        {
            continue;
        }
        match fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|s| parse_manifest(&s))
        {
            Ok(Some(game)) => {
                let Game::Epic { install_path, .. } = &game else {
                    continue;
                };
                if !Path::new(install_path).is_dir() {
                    let path = Path::new(install_path);
                    result.incomplete |= path.try_exists().is_err()
                        || path.ancestors().last().is_some_and(|root| !root.is_dir());
                    result.warnings.push(format!(
                        "{}: Epic install directory is missing",
                        game.name()
                    ));
                    continue;
                }
                if seen.insert(game.id().to_owned()) {
                    result.games.push(game);
                }
            }
            Ok(None) => {}
            Err(e) => {
                result.incomplete = true;
                result.warnings.push(format!(
                    "Epic {}: {e}",
                    path.file_name().unwrap_or_default().to_string_lossy()
                ));
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    fn metadata(path: &Path) -> serde_json::Value {
        serde_json::json!({ "DisplayName":"A real title", "AppName":"artifact-1", "CatalogNamespace":"namespace", "CatalogItemId":"item", "InstallLocation":path, "LaunchExecutable":"NEVER EXECUTED.exe", "LaunchCommand":"ignored", "bIsIncompleteInstall":false })
    }
    #[test]
    fn parses_complete_and_legacy_manifests() {
        let directory = tempfile::tempdir().unwrap();
        let mut json = metadata(directory.path());
        let game = parse_manifest(&json.to_string()).unwrap().unwrap();
        assert_eq!(game.name(), "A real title");
        assert_eq!(
            launch_url(&game).unwrap(),
            "com.epicgames.launcher://apps/namespace%3Aitem%3Aartifact-1?action=launch&silent=true"
        );
        json.as_object_mut().unwrap().remove("CatalogNamespace");
        json.as_object_mut().unwrap().remove("CatalogItemId");
        assert!(
            launch_url(&parse_manifest(&json.to_string()).unwrap().unwrap())
                .unwrap()
                .contains("/artifact-1?")
        );
    }
    #[test]
    fn skips_incomplete_installs_and_dlc() {
        let directory = tempfile::tempdir().unwrap();
        let mut json = metadata(directory.path());
        json["bIsIncompleteInstall"] = true.into();
        assert!(parse_manifest(&json.to_string()).unwrap().is_none());
        json["bIsIncompleteInstall"] = false.into();
        json["MainGameAppName"] = "base-game".into();
        assert!(parse_manifest(&json.to_string()).unwrap().is_none());
    }
    #[test]
    fn rejects_bad_or_missing_fields_and_url_injection() {
        assert!(parse_manifest("{").is_err());
        assert!(parse_manifest("null").is_err());
        assert!(parse_manifest("{}").is_err());
        let directory = tempfile::tempdir().unwrap();
        for id in ["", "bad?evil=1", "x/y", "a%3Ab", "x:y", "a&action=install"] {
            let mut json = metadata(directory.path());
            json["AppName"] = id.into();
            assert!(parse_manifest(&json.to_string()).is_err());
        }
        let mut json = metadata(directory.path());
        json["InstallLocation"] = "relative/game".into();
        assert!(parse_manifest(&json.to_string()).is_err());
    }
    #[test]
    fn scan_deduplicates_and_survives_partial_failure() {
        let directory = tempfile::tempdir().unwrap();
        let install = directory.path().join("game");
        fs::create_dir(&install).unwrap();
        for name in ["first.item", "duplicate.item"] {
            fs::write(directory.path().join(name), metadata(&install).to_string()).unwrap();
        }
        fs::write(directory.path().join("broken.item"), "{").unwrap();
        let result = scan(directory.path());
        assert_eq!(result.games.len(), 1);
        assert_eq!(result.warnings.len(), 1);
        fs::remove_dir(&install).unwrap();
        assert!(scan(directory.path()).games.is_empty());
        assert!(scan(&directory.path().join("missing")).games.is_empty());
    }
}
