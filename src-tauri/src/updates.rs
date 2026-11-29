//! Locally observed versions, conservative tool classification, and supported launcher views.
use crate::models::{Game, GameInfo};
use std::{collections::BTreeMap, path::Path};
use tauri_plugin_opener::OpenerExt;

fn modified(path: &Path) -> Option<f64> {
    path.metadata()
        .ok()?
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|v| v.as_secs_f64())
}
pub fn is_tool(game: &Game) -> bool {
    match game {
        Game::Steam { app_id, name, .. } => {
            [228980, 431960].contains(app_id)
                || name.to_lowercase().ends_with(" dedicated server")
                || name.to_lowercase().ends_with(" dedicated server tool")
        }
        _ => false,
    }
}
pub fn local_info(games: &[Game], epic_dir: &Path) -> BTreeMap<String, GameInfo> {
    let mut result: BTreeMap<_, _> = games
        .iter()
        .map(|g| {
            (
                g.id().to_owned(),
                GameInfo {
                    is_tool: is_tool(g),
                    ..Default::default()
                },
            )
        })
        .collect();
    for game in games {
        if let Game::Steam {
            app_id,
            install_path,
            ..
        } = game
        {
            let Some(steamapps) = Path::new(install_path).parent().and_then(Path::parent) else {
                continue;
            };
            let path = steamapps.join(format!("appmanifest_{app_id}.acf"));
            let info = result.get_mut(game.id()).expect("known game");
            info.observed_at = modified(&path);
            info.version_source = "Steam appmanifest (local build ID)".into();
            if let Ok(text) = std::fs::read_to_string(&path)
                && let Ok(vdf) = keyvalues_parser::parse(text.trim_start_matches('\u{feff}'))
                && let Some(obj) = vdf.value.get_obj()
            {
                let value = |key: &str| {
                    obj.iter()
                        .find(|(k, _)| k.eq_ignore_ascii_case(key))
                        .and_then(|(_, v)| v.first())
                        .and_then(|v| v.get_str())
                };
                info.version = value("buildid").map(str::to_owned);
                info.reported_bytes = value("SizeOnDisk")
                    .and_then(|s| s.parse::<u64>().ok())
                    .filter(|bytes| *bytes > 0)
                    .map(|bytes| bytes as f64);
            }
        }
    }
    if let Ok(entries) = std::fs::read_dir(epic_dir) {
        for entry in entries.flatten() {
            if entry
                .path()
                .extension()
                .is_none_or(|s| !s.eq_ignore_ascii_case("item"))
            {
                continue;
            }
            if let Ok(text) = std::fs::read_to_string(entry.path())
                && let Ok(Some(game)) = crate::epic::parse_manifest(&text)
                && let Some(info) = result.get_mut(game.id())
            {
                info.observed_at = modified(&entry.path());
                info.version_source = "Epic installed .item manifest".into();
                if let Game::Epic { version, .. } = game {
                    info.version = version;
                }
            }
        }
    }
    result
}
pub fn open_platform(app: &tauri::AppHandle, platform: &str) -> Result<(), String> {
    let url = match platform {
        "steam" if crate::steam::scan().steam_found => "steam://nav/downloads",
        "epic" if crate::epic::launcher_installed() => "com.epicgames.launcher://store/library",
        "steam" | "epic" => {
            return Err("The original launcher is not installed or could not be detected".into());
        }
        _ => return Err("No update workflow is available for this platform".into()),
    };
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| e.to_string())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_recognizable_tools_are_hidden() {
        let game = |id, name: &str| Game::Steam {
            id: format!("steam:{id}"),
            app_id: id,
            name: name.into(),
            install_path: "C:/Games".into(),
        };
        assert!(is_tool(&game(228980, "Steamworks Common Redistributables")));
        assert!(is_tool(&game(999, "Example Dedicated Server")));
        assert!(!is_tool(&game(100, "The Server: A Game")));
        assert!(!is_tool(&game(101, "Runtime Adventure")));
    }
}
