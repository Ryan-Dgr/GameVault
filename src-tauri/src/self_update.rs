use serde::Serialize;
use std::{path::Path, sync::Mutex, time::Duration};
use tauri::{State, ipc::Channel};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::commands::LibraryLock;

pub const PUBLIC_KEY: &str = include_str!("../updater.pub");

#[derive(Default)]
pub struct UpdaterState(Mutex<Option<Update>>);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatus {
    available_version: Option<String>,
    notes: Option<String>,
    message: &'static str,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "stage")]
pub enum InstallProgress {
    Downloading { downloaded: u64, total: Option<u64> },
    Verifying,
    Installing,
}

#[tauri::command]
pub async fn check_app_update(
    app: tauri::AppHandle,
    state: State<'_, UpdaterState>,
) -> Result<UpdateStatus, String> {
    let update = app
        .updater_builder()
        .timeout(Duration::from_secs(15))
        .configure_client(|client| client.https_only(true))
        .build()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| format!("Could not check GitHub Releases: {e}"))?;
    if let Some(update) = &update
        && (update.download_url.scheme() != "https" || update.signature.trim().is_empty())
    {
        return Err("The update needs an HTTPS download and a package signature.".into());
    }
    let result = UpdateStatus {
        available_version: update.as_ref().map(|v| v.version.clone()),
        notes: update.as_ref().and_then(|v| v.body.clone()),
        message: if update.is_some() {
            "A signed GameVault update is available."
        } else {
            "You have the latest version available."
        },
    };
    *state.0.lock().map_err(|_| "Updater state unavailable")? = update;
    Ok(result)
}

fn prepare_for_install(path: &Path) -> Result<(), String> {
    let db = crate::database::open(path)?;
    crate::database::recover(&db)?;
    let active: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sessions WHERE status IN ('pending','running'))",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let mut system = sysinfo::System::new();
    system.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::All,
        true,
        sysinfo::ProcessRefreshKind::nothing(),
    );
    if active
        || system
            .processes()
            .values()
            .any(|p| p.name().eq_ignore_ascii_case("gamevault-tracker.exe"))
    {
        return Err("Finish the tracked session before updating GameVault.".into());
    }
    let busy: i64 = db
        .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0))
        .map_err(|e| format!("Could not checkpoint GameVault statistics: {e}"))?;
    if busy != 0 {
        return Err("GameVault statistics are busy. Try installing again in a moment.".into());
    }
    db.close()
        .map_err(|(_, error)| format!("Could not close GameVault statistics: {error}"))
}

#[tauri::command]
pub async fn install_app_update(
    app: tauri::AppHandle,
    state: State<'_, UpdaterState>,
    library: State<'_, LibraryLock>,
    version: String,
    progress: Channel<InstallProgress>,
) -> Result<(), String> {
    let _guard = library.claim_operation()?;
    let update = state
        .0
        .lock()
        .map_err(|_| "Updater state unavailable")?
        .as_ref()
        .filter(|update| update.version == version)
        .cloned()
        .ok_or("Check for a signed update first.")?;
    let path = crate::persistence::data_path(&app)?.with_file_name("statistics.sqlite3");
    let before_download = path.clone();
    tauri::async_runtime::spawn_blocking(move || prepare_for_install(&before_download))
        .await
        .map_err(|e| e.to_string())??;

    let mut downloaded = 0;
    let mut last_reported = 0;
    let mut initial = true;
    let package = update
        .download(
            |chunk, total| {
                downloaded += chunk as u64;
                if initial || downloaded - last_reported >= 128 * 1024 || total == Some(downloaded)
                {
                    let _ = progress.send(InstallProgress::Downloading { downloaded, total });
                    initial = false;
                    last_reported = downloaded;
                }
            },
            || {
                let _ = progress.send(InstallProgress::Verifying);
            },
        )
        .await
        .map_err(|e| format!("Could not download or verify the update: {e}"))?;

    tauri::async_runtime::spawn_blocking(move || {
        prepare_for_install(&path)?;
        let _ = progress.send(InstallProgress::Installing);
        update
            .install(package)
            .map_err(|e| format!("Could not start the update installer: {e}"))
    })
    .await
    .map_err(|e| e.to_string())?
}
