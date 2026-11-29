use serde::Serialize;
use std::sync::Mutex;
use tauri::State;
use tauri_plugin_updater::{Update, UpdaterExt};

#[derive(Default)]
pub struct UpdaterState(Mutex<Option<Update>>);
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatus {
    configured: bool,
    current_version: String,
    available_version: Option<String>,
    notes: Option<String>,
    message: String,
}
fn configuration() -> Result<Option<(reqwest::Url, &'static str)>, String> {
    let (Some(endpoint), Some(key)) = (
        option_env!("GAMEVAULT_UPDATE_ENDPOINT"),
        option_env!("GAMEVAULT_UPDATER_PUBLIC_KEY"),
    ) else {
        return Ok(None);
    };
    if key.trim().is_empty() {
        return Err("Updater signing public key is empty".into());
    }
    let url = reqwest::Url::parse(endpoint).map_err(|e| e.to_string())?;
    if url.scheme() != "https" || url.host_str().is_none() {
        return Err("Updater endpoints must use HTTPS".into());
    }
    Ok(Some((url, key)))
}

#[tauri::command]
pub fn get_app_update_status(app: tauri::AppHandle) -> Result<UpdateStatus, String> {
    let configured = configuration()?.is_some();
    Ok(UpdateStatus {
        configured,
        current_version: app.package_info().version.to_string(),
        available_version: None,
        notes: None,
        message: if configured {
            "Ready to check for a signed GameVault update."
        } else {
            "Not configured. A trusted HTTPS release endpoint and signing public key are required."
        }
        .into(),
    })
}

#[tauri::command]
pub async fn check_app_update(
    app: tauri::AppHandle,
    state: State<'_, UpdaterState>,
) -> Result<UpdateStatus, String> {
    let Some((url, key)) = configuration()? else {
        return get_app_update_status(app);
    };
    let update = app
        .updater_builder()
        .pubkey(key)
        .endpoints(vec![url])
        .map_err(|e| e.to_string())?
        .build()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| e.to_string())?;
    if let Some(update) = &update
        && (update.download_url.scheme() != "https" || update.signature.is_empty())
    {
        return Err("Update was rejected: HTTPS and a valid signature are required".into());
    }
    let result = UpdateStatus {
        configured: true,
        current_version: app.package_info().version.to_string(),
        available_version: update.as_ref().map(|v| v.version.clone()),
        notes: update.as_ref().and_then(|v| v.body.clone()),
        message: if update.is_some() {
            "An update is available. Its package signature will be verified before installation."
        } else {
            "No newer GameVault release was returned by the configured endpoint."
        }
        .into(),
    };
    *state.0.lock().map_err(|_| "Updater state unavailable")? = update;
    Ok(result)
}
#[tauri::command]
pub async fn install_app_update(
    app: tauri::AppHandle,
    state: State<'_, UpdaterState>,
) -> Result<(), String> {
    let path = crate::persistence::data_path(&app)?.with_file_name("statistics.sqlite3");
    let db = crate::database::open(&path)?;
    crate::database::recover(&db)?;
    let active: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM sessions WHERE status IN ('pending','running')",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if active > 0 {
        return Err("Finish the tracked session before updating GameVault".into());
    }
    let update = state
        .0
        .lock()
        .map_err(|_| "Updater state unavailable")?
        .take()
        .ok_or("Check for a valid signed update first")?;
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|e| e.to_string())
}
