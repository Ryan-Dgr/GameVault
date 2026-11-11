mod artwork;
mod commands;
mod epic;
mod launching;
mod models;
mod persistence;
mod steam;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(commands::LibraryLock::default())
        .manage(artwork::ArtworkService::default())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            commands::get_library,
            commands::add_manual_game,
            commands::remove_manual_game,
            commands::launch_game,
            commands::get_preferences,
            commands::save_preferences,
            commands::get_artwork,
            commands::set_custom_artwork,
            commands::reset_custom_artwork
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod integration_tests {
    #[test]
    #[ignore = "Reads real Windows launcher metadata; never launches or modifies games"]
    fn local_discovery_report() {
        let steam = crate::steam::scan();
        let epic = crate::epic::scan(&crate::epic::manifest_directory());
        eprintln!(
            "Steam detected: {}; Steam games: {}; Epic launcher detected: {}; Epic games: {}; scan warnings: {}",
            steam.steam_found,
            steam.games.len(),
            crate::epic::launcher_installed(),
            epic.games.len(),
            steam.warnings.len() + epic.warnings.len()
        );
        let mut ids = std::collections::HashSet::new();
        for game in steam.games.iter().chain(epic.games.iter()) {
            assert!(ids.insert(game.id()));
            assert!(!game.name().trim().is_empty());
        }
    }
}
