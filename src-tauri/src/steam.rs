//! Read-only Steam adapter. Never interprets executable commands from metadata.
use crate::models::{Game, Library};
use keyvalues_parser::{Obj, Value};
use std::{
    collections::HashSet,
    fs,
    path::{Component, Path, PathBuf},
};

fn field<'a>(obj: &'a Obj<'_>, key: &str) -> Option<&'a str> {
    obj.iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))?
        .1
        .first()?
        .get_str()
}
pub fn parse_libraries(text: &str) -> Result<Vec<PathBuf>, String> {
    let vdf =
        keyvalues_parser::parse(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    if !vdf.key.eq_ignore_ascii_case("libraryfolders") {
        return Err("Expected libraryfolders root".into());
    }
    let obj = vdf
        .value
        .get_obj()
        .ok_or("Expected libraryfolders object")?;
    let mut paths = Vec::new();
    for (key, values) in obj.iter() {
        if key.parse::<u32>().is_err() {
            continue;
        }
        for value in values {
            let path = match value {
                Value::Str(s) => Some(s.as_ref()),
                Value::Obj(o) => field(o, "path"),
            };
            if let Some(path) = path.filter(|p| !p.is_empty()) {
                paths.push(PathBuf::from(path));
            }
        }
    }
    Ok(paths)
}
pub fn parse_manifest(
    text: &str,
    steamapps: &Path,
    expected_id: u32,
) -> Result<Option<Game>, String> {
    let vdf =
        keyvalues_parser::parse(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    if !vdf.key.eq_ignore_ascii_case("AppState") {
        return Err("Expected AppState root".into());
    }
    let obj = vdf.value.get_obj().ok_or("Expected AppState object")?;
    let id = field(obj, "appid")
        .ok_or("Missing appid")?
        .parse::<u32>()
        .map_err(|_| "Invalid appid")?;
    if id == 0 || id != expected_id {
        return Err("AppID does not match manifest filename".into());
    }
    let name = field(obj, "name")
        .filter(|s| !s.trim().is_empty())
        .ok_or("Missing game name")?;
    let dir = field(obj, "installdir").ok_or("Missing installdir")?;
    if dir.is_empty()
        || dir.contains(['/', '\\', ':'])
        || !Path::new(dir)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
    {
        return Err("Unsafe installdir".into());
    }
    let flags = field(obj, "StateFlags")
        .ok_or("Missing StateFlags")?
        .parse::<u32>()
        .map_err(|_| "Invalid StateFlags")?;
    if flags & 4 == 0 {
        return Ok(None);
    }
    let install = steamapps.join("common").join(dir);
    Ok(Some(Game::Steam {
        id: format!("steam:{id}"),
        app_id: id,
        name: name.to_owned(),
        install_path: install.to_string_lossy().into_owned(),
    }))
}
#[cfg(windows)]
fn installation_paths() -> Vec<PathBuf> {
    use winreg::{
        RegKey,
        enums::{
            HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
        },
    };
    let mut paths = Vec::new();
    for (hive, key, value) in [
        (HKEY_CURRENT_USER, "Software\\Valve\\Steam", "SteamPath"),
        (HKEY_LOCAL_MACHINE, "SOFTWARE\\Valve\\Steam", "InstallPath"),
    ] {
        for view in [KEY_WOW64_32KEY, KEY_WOW64_64KEY] {
            if let Ok(path) = RegKey::predef(hive)
                .open_subkey_with_flags(key, KEY_READ | view)
                .and_then(|key| key.get_value::<String, _>(value))
            {
                paths.push(PathBuf::from(path));
            }
        }
    }
    for variable in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(base) = std::env::var_os(variable) {
            paths.push(PathBuf::from(base).join("Steam"));
        }
    }
    paths
}
#[cfg(not(windows))]
fn installation_paths() -> Vec<PathBuf> {
    Vec::new()
}

pub fn scan() -> Library {
    scan_with_status().0
}

pub(crate) fn scan_with_status() -> (Library, bool) {
    scan_roots(installation_paths())
}

pub fn launch_url(game: &Game) -> Result<String, String> {
    match game {
        Game::Steam { app_id, .. } if *app_id > 0 => Ok(format!("steam://rungameid/{app_id}")),
        _ => Err("Invalid Steam AppID".into()),
    }
}

fn scan_roots(paths: Vec<PathBuf>) -> (Library, bool) {
    let mut result = Library::default();
    let mut complete = true;
    let mut roots = HashSet::new();
    for path in paths {
        match path.join("steam.exe").try_exists() {
            Ok(true) if path.join("steam.exe").is_file() => match path.canonicalize() {
                Ok(path) => {
                    roots.insert(path);
                }
                Err(_) => complete = false,
            },
            Ok(_) => {
                if path.is_absolute() && path.ancestors().last().is_some_and(|root| !root.is_dir())
                {
                    complete = false;
                }
            }
            Err(_) => complete = false,
        }
    }
    result.steam_found = !roots.is_empty();
    let mut libraries = roots.clone();
    for root in roots {
        let file = root.join("steamapps/libraryfolders.vdf");
        if matches!(file.try_exists(), Ok(false)) {
            continue;
        }
        match fs::read_to_string(&file)
            .map_err(|e| e.to_string())
            .and_then(|s| parse_libraries(&s))
        {
            Ok(paths) => {
                for path in paths {
                    match path.canonicalize() {
                        Ok(path) => {
                            libraries.insert(path);
                        }
                        Err(e) => result
                            .warnings
                            .push(format!("Library {} unavailable: {e}", path.display())),
                    }
                }
            }
            Err(e) => result.warnings.push(format!("{}: {e}", file.display())),
        }
    }
    complete &= result.warnings.is_empty();
    let mut libraries: Vec<_> = libraries.into_iter().collect();
    libraries.sort();
    let mut ids = HashSet::new();
    for library in libraries {
        result
            .library_paths
            .push(library.to_string_lossy().into_owned());
        let steamapps = library.join("steamapps");
        let entries = match fs::read_dir(&steamapps) {
            Ok(e) => e,
            Err(e) => {
                complete = false;
                result
                    .warnings
                    .push(format!("{}: {e}", steamapps.display()));
                continue;
            }
        };
        for entry in entries {
            let entry = match entry {
                Ok(e) => e,
                Err(e) => {
                    complete = false;
                    result.warnings.push(e.to_string());
                    continue;
                }
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(id) = name
                .strip_prefix("appmanifest_")
                .and_then(|s| s.strip_suffix(".acf"))
                .and_then(|s| s.parse::<u32>().ok())
            else {
                continue;
            };
            match fs::read_to_string(entry.path())
                .map_err(|e| e.to_string())
                .and_then(|s| parse_manifest(&s, &steamapps, id))
            {
                Ok(Some(game)) => {
                    if let Game::Steam { install_path, .. } = &game
                        && !Path::new(install_path).is_dir()
                    {
                        complete &= Path::new(install_path).try_exists().is_ok();
                        result
                            .warnings
                            .push(format!("{}: install directory missing", game.name()));
                        continue;
                    }
                    if ids.insert(id) {
                        result.games.push(game);
                    }
                }
                Ok(None) => {}
                Err(e) => {
                    complete = false;
                    result.warnings.push(format!("{name}: {e}"));
                }
            }
        }
    }
    (result, complete)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn modern_and_legacy_libraries() {
        let paths = parse_libraries(
            r#""libraryfolders" { // comment
            "0" { "path" "C:\\Steam" "apps" { "10" "20" } }
            "1" "D:\\Games" "contentstatsid" "123"
        }"#,
        )
        .unwrap();
        assert_eq!(
            paths,
            vec![PathBuf::from(r"C:\Steam"), PathBuf::from(r"D:\Games")]
        );
    }
    fn manifest(id: &str, dir: &str, flags: &str) -> String {
        format!(
            r#""AppState" {{ "appid" "{id}" "name" "A \"quoted\" game" "installdir" "{dir}" "StateFlags" "{flags}" }}"#
        )
    }
    #[test]
    fn installed_manifest() {
        let game = parse_manifest(&manifest("10", "Game", "4"), Path::new("steamapps"), 10)
            .unwrap()
            .unwrap();
        assert_eq!(game.id(), "steam:10");
        assert_eq!(game.name(), "A \"quoted\" game");
    }
    #[test]
    fn rejects_bad_ids_paths_and_metadata() {
        for (id, dir) in [
            ("0", "Game"),
            ("11", "Game"),
            ("abc", "Game"),
            ("10", ".."),
            ("10", "../outside"),
            ("10", "C:/outside"),
        ] {
            assert!(parse_manifest(&manifest(id, dir, "4"), Path::new("steamapps"), 10).is_err());
        }
        assert!(parse_manifest("broken {", Path::new("."), 10).is_err());
        assert!(parse_libraries("broken {").is_err());
        assert!(parse_manifest(r#""AppState" { "appid" "10" }"#, Path::new("."), 10).is_err());
    }
    #[test]
    fn skips_incomplete_install() {
        assert!(
            parse_manifest(&manifest("10", "Game", "2"), Path::new("."), 10)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn scans_multiple_libraries_and_keeps_good_manifests() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("Steam");
        let second = temp.path().join("Other library");
        for library in [&root, &second] {
            fs::create_dir_all(library.join("steamapps/common/Game")).unwrap();
        }
        fs::write(root.join("steam.exe"), "fixture only; never executed").unwrap();
        let escaped = second.to_string_lossy().replace('\\', "\\\\");
        fs::write(
            root.join("steamapps/libraryfolders.vdf"),
            format!(r#""libraryfolders" {{ "1" {{ "path" "{escaped}" }} }}"#),
        )
        .unwrap();
        fs::write(
            root.join("steamapps/appmanifest_10.acf"),
            manifest("10", "Game", "4"),
        )
        .unwrap();
        fs::write(
            second.join("steamapps/appmanifest_20.acf"),
            manifest("20", "Game", "4"),
        )
        .unwrap();
        fs::write(
            second.join("steamapps/appmanifest_10.acf"),
            manifest("10", "Game", "4"),
        )
        .unwrap();
        fs::write(second.join("steamapps/appmanifest_30.acf"), "invalid {").unwrap();
        let (result, complete) = scan_roots(vec![root.clone(), root]);
        assert!(!complete, "a malformed manifest makes this scan incomplete");
        assert!(result.steam_found);
        assert_eq!(result.games.len(), 2);
        assert_eq!(result.library_paths.len(), 2);
        assert_eq!(result.warnings.len(), 1);
    }

    #[test]
    fn missing_steam_is_an_empty_library() {
        let (result, complete) = scan_roots(vec![]);
        assert!(complete);
        assert!(!result.steam_found);
        assert!(result.games.is_empty());
    }
}
