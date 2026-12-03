mod artwork;
mod cloud;
#[cfg(any(feature = "cloud-publisher", test))]
pub mod cloud_library;
mod commands;
mod console;
pub mod database;
pub mod device;
mod epic;
pub mod gpu;
mod launching;
mod low_ram;
mod models;
mod persistence;
mod self_update;
pub mod session;
mod steam;
mod storage;
pub mod telemetry;
pub mod tracking;
mod updates;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let console_mode = cfg!(windows) && std::env::args_os().any(|arg| arg == "--console-mode");
    #[cfg(windows)]
    let _console_instance = if console_mode {
        match console::acquire_instance() {
            Ok(Some(instance)) => Some(instance),
            Ok(None) => return,
            Err(error) => {
                eprintln!("{error}");
                return;
            }
        }
    } else {
        None
    };
    tauri::Builder::default()
        .manage(console::Console::new(console_mode))
        .manage(commands::LibraryLock::default())
        .manage(low_ram::WindowHandoff::default())
        .manage(artwork::ArtworkService::default())
        .manage(storage::StorageState::default())
        .manage(self_update::UpdaterState::default())
        .setup(move |app| {
            use tauri::Manager;
            if console_mode && let Some(window) = app.get_webview_window("main") {
                window.set_fullscreen(true)?;
            }
            if let Some(directory) = std::env::var_os("GAMEVAULT_DATA_DIR") {
                let directory = std::path::PathBuf::from(directory);
                if !directory.is_absolute() {
                    return Err("GAMEVAULT_DATA_DIR must be absolute".into());
                }
                std::fs::create_dir_all(directory.join("artwork"))?;
                app.asset_protocol_scope()
                    .allow_directory(directory.join("artwork"), false)?;
            }
            Ok(())
        })
        .plugin(tauri_plugin_opener::init())
        .plugin(
            tauri_plugin_updater::Builder::new()
                .pubkey(self_update::PUBLIC_KEY.trim())
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            commands::get_library,
            commands::pick_executable,
            commands::add_manual_game,
            commands::remove_manual_game,
            commands::launch_game,
            console::console_state,
            console::console_game_action,
            console::console_exit,
            console::console_shutdown,
            commands::get_preferences,
            commands::save_preferences,
            commands::get_artwork,
            commands::set_custom_artwork,
            commands::reset_custom_artwork,
            commands::get_statistics,
            commands::get_device_id,
            commands::get_session_samples,
            commands::get_storage,
            commands::measure_storage,
            commands::cancel_storage,
            commands::open_platform_updates,
            cloud::get_cloud_origin,
            cloud::cloud_connect,
            cloud::cloud_status,
            cloud::cloud_power,
            self_update::check_app_update,
            self_update::install_app_update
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
