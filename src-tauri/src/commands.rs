use crate::{
    artwork::{ArtworkKind, ArtworkResult, ArtworkService},
    epic,
    launching::{LaunchError, LaunchTarget},
    low_ram,
    models::{Game, Library, Preferences},
    persistence, steam,
};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use tauri::{Manager, State};

#[derive(Default)]
pub struct LibraryLock(Mutex<()>, Mutex<HashMap<String, Game>>, AtomicBool);

pub(crate) struct OperationGuard<'a>(Option<&'a AtomicBool>);

impl LibraryLock {
    pub(crate) fn claim_operation(&self) -> Result<OperationGuard<'_>, String> {
        self.2
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| "A game launch or GameVault update is already in progress.")?;
        Ok(OperationGuard(Some(&self.2)))
    }
}

impl Drop for OperationGuard<'_> {
    fn drop(&mut self) {
        if let Some(flag) = self.0 {
            flag.store(false, Ordering::Release);
        }
    }
}

#[tauri::command(async)]
pub fn get_library(
    app: tauri::AppHandle,
    state: State<'_, LibraryLock>,
) -> Result<Library, String> {
    let started = std::time::Instant::now();
    let mut library = steam::scan();
    let epic_path = epic::manifest_directory();
    let epic = epic::scan(&epic_path);
    library.epic_found = epic::launcher_installed();
    library.epic_manifest_path = Some(epic_path.to_string_lossy().into_owned());
    library.games.extend(epic.games);
    library.warnings.extend(epic.warnings);
    let path = persistence::data_path(&app)?;
    let _guard = state.0.lock().map_err(|_| "Library lock unavailable")?;
    match persistence::load(&path) {
        Ok(games) => library.games.extend(games),
        Err(e) => library.warnings.push(e),
    }
    library.games.sort_by_key(|g| g.name().to_lowercase());
    library.details = crate::updates::local_info(&library.games, &epic_path);
    library.scan_duration_ms = started.elapsed().as_secs_f64() * 1000.0;
    library.data_path = path.to_string_lossy().into_owned();
    *state.1.lock().map_err(|_| "Library cache unavailable")? = library
        .games
        .iter()
        .map(|g| (g.id().to_owned(), g.clone()))
        .collect();
    Ok(library)
}

#[tauri::command(async)]
pub fn pick_executable(window: tauri::WebviewWindow) -> Result<Option<String>, String> {
    #[cfg(windows)]
    return pick_local_file(&window, false);
    #[cfg(not(windows))]
    {
        let _ = window;
        Err("The executable picker requires Windows.".into())
    }
}

#[cfg(windows)]
pub(crate) fn pick_local_file(
    window: &tauri::WebviewWindow,
    shortcut: bool,
) -> Result<Option<String>, String> {
    use windows_sys::Win32::UI::Controls::Dialogs::{
        CommDlgExtendedError, GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
        OFN_NODEREFERENCELINKS, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };

    let owner = window.hwnd().map_err(|error| error.to_string())?;
    let (filter, title, flags) = if shortcut {
        (
            "Windows shortcuts (*.lnk)\0*.lnk\0\0",
            "Choose a trusted shortcut for administrator launch\0",
            OFN_NODEREFERENCELINKS,
        )
    } else {
        (
            "Windows executables (*.exe)\0*.exe\0\0",
            "Choose an executable\0",
            0,
        )
    };
    let filter: Vec<u16> = filter.encode_utf16().collect();
    let title: Vec<u16> = title.encode_utf16().collect();
    let mut path = vec![0_u16; 32768];
    let mut dialog = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner.0,
        lpstrFilter: filter.as_ptr(),
        lpstrTitle: title.as_ptr(),
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | flags,
        ..Default::default()
    };
    // The dialog only borrows these buffers for the duration of this call.
    if unsafe { GetOpenFileNameW(&mut dialog) } == 0 {
        let error = unsafe { CommDlgExtendedError() };
        return if error == 0 {
            Ok(None)
        } else {
            Err(format!(
                "The Windows file picker could not open ({error:#x})."
            ))
        };
    }
    let end = path
        .iter()
        .position(|&character| character == 0)
        .unwrap_or(path.len());
    String::from_utf16(&path[..end])
        .map(Some)
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn add_manual_game(
    app: tauri::AppHandle,
    state: State<'_, LibraryLock>,
    name: String,
    executable_path: String,
) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 120 {
        return Err("Enter a game name between 1 and 120 characters".into());
    }
    let executable = persistence::validate_executable(executable_path.trim())?;
    let _guard = state.0.lock().map_err(|_| "Library lock unavailable")?;
    let path = persistence::data_path(&app)?;
    let mut games = persistence::load(&path)?;
    if games.iter().any(|g| matches!(g, Game::Manual { executable_path, .. } if std::path::Path::new(executable_path).canonicalize().ok().as_ref() == Some(&executable))) {
        return Err("This executable is already in your library".into());
    }
    let id = format!("manual:{}", uuid::Uuid::new_v4());
    games.push(Game::Manual {
        id,
        name: name.to_owned(),
        executable_path: executable.to_string_lossy().into_owned(),
    });
    persistence::save(&path, &games)
}

#[tauri::command(async)]
pub fn remove_manual_game(
    app: tauri::AppHandle,
    state: State<'_, LibraryLock>,
    id: String,
) -> Result<(), String> {
    let _guard = state.0.lock().map_err(|_| "Library lock unavailable")?;
    let path = persistence::data_path(&app)?;
    let mut games = persistence::load(&path)?;
    let before = games.len();
    games.retain(|g| g.id() != id);
    if before == games.len() {
        return Err("Manual game was not found".into());
    }
    persistence::save(&path, &games)
}

#[tauri::command]
pub async fn launch_game(
    app: tauri::AppHandle,
    state: State<'_, LibraryLock>,
    id: String,
    use_shortcut: Option<bool>,
) -> Result<low_ram::LaunchResponse, String> {
    // Resolve IDs against current backend data; never accept a launch path from React.
    let game = if id.starts_with("steam:") {
        steam::scan().games.into_iter().find(|g| g.id() == id)
    } else if id.starts_with("epic:") {
        epic::scan(&epic::manifest_directory())
            .games
            .into_iter()
            .find(|g| g.id() == id)
    } else {
        let _guard = state.0.lock().map_err(|_| "Library lock unavailable")?;
        persistence::load(&persistence::data_path(&app)?)?
            .into_iter()
            .find(|g| g.id() == id)
    }
    .ok_or("Game is no longer available. Refresh your library.")?;
    let preferences = persistence::load_preferences(&app_file(&app, "preferences.json")?)?;
    let data = app_file(&app, "")?;
    let handle = app.clone();
    let mut operation = state.claim_operation()?;
    let use_shortcut = use_shortcut.unwrap_or(false);
    let result = tauri::async_runtime::spawn_blocking(move || -> Result<_, LaunchError> {
        let console = handle.state::<crate::console::Console>();
        if console.enabled() {
            if use_shortcut {
                return Err("Shortcut launch is available in GameVault Desktop.".into());
            }
            return Ok(console.launch(&handle, &game, &preferences)?);
        }
        let target = if use_shortcut {
            #[cfg(windows)]
            {
                let window = handle
                    .get_webview_window("main")
                    .ok_or("GameVault window unavailable.")?;
                LaunchTarget::pick_shortcut(&window, &game)?
            }
            #[cfg(not(windows))]
            return Err("Shortcut launch requires Windows.".into());
        } else {
            LaunchTarget::resolve(&game)?
        };
        low_ram::launch(&handle, &data, &game, &preferences, target)
    })
    .await
    .map_err(|e| e.to_string())?;
    let result = match result {
        Ok(result) => result,
        Err(LaunchError::ElevationRequired) => {
            return Ok(low_ram::LaunchResponse::ShortcutRequired);
        }
        Err(LaunchError::Cancelled) => return Ok(low_ram::LaunchResponse::Cancelled),
        Err(LaunchError::Failed(message)) => return Err(message),
    };
    if result.will_close {
        operation.0 = None;
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(350));
            app.exit(0);
        });
    }
    Ok(low_ram::LaunchResponse::Launched { outcome: result })
}

fn app_file(app: &tauri::AppHandle, name: &str) -> Result<PathBuf, String> {
    let manual = persistence::data_path(app)?;
    Ok(manual
        .parent()
        .ok_or("Invalid app data directory")?
        .join(name))
}
fn known_game(state: &LibraryLock, id: &str) -> Result<Game, String> {
    state
        .1
        .lock()
        .map_err(|_| "Library cache unavailable")?
        .get(id)
        .cloned()
        .ok_or_else(|| "Game unavailable. Refresh your library.".into())
}

#[tauri::command(async)]
pub fn get_preferences(
    app: tauri::AppHandle,
    state: State<'_, LibraryLock>,
) -> Result<Preferences, String> {
    let _guard = state.0.lock().map_err(|_| "Library lock unavailable")?;
    persistence::load_preferences(&app_file(&app, "preferences.json")?)
}

#[tauri::command(async)]
pub fn save_preferences(
    app: tauri::AppHandle,
    state: State<'_, LibraryLock>,
    preferences: Preferences,
    previous: Preferences,
) -> Result<(), String> {
    let _guard = state.0.lock().map_err(|_| "Library lock unavailable")?;
    let path = app_file(&app, "preferences.json")?;
    let parent = path.parent().ok_or("Preferences directory unavailable")?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let lock = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(parent.join("preferences.lock"))
        .map_err(|e| e.to_string())?;
    lock.lock().map_err(|e| e.to_string())?;
    // Preserve corrupt preference data rather than silently replacing it.
    let mut preferences = persistence::merge_preferences(
        persistence::load_preferences(&path)?,
        previous,
        preferences,
    );
    if preferences.favorites.len() > 10_000
        || preferences.favorites.iter().any(|id| id.len() > 1024)
    {
        return Err("Too many favorites or an invalid game identifier".into());
    }
    if !(1..=10).contains(&preferences.sample_interval_secs) {
        return Err("Sampling interval must be 1–10 seconds".into());
    }
    if preferences.process_matches.len() > 10000 {
        return Err("Too many tracking overrides".into());
    }
    for path in preferences.process_matches.values() {
        if !std::path::Path::new(path).is_absolute()
            || !std::path::Path::new(path)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
        {
            return Err("Tracking matches must be absolute .exe paths".into());
        }
    }
    if path.exists() && !path.with_extension("v0.2.backup.json").exists() {
        persistence::atomic_write(
            &path.with_extension("v0.2.backup.json"),
            &std::fs::read(&path).map_err(|e| e.to_string())?,
        )?;
    }
    preferences.favorites.sort();
    preferences.favorites.dedup();
    persistence::atomic_write(
        &path,
        &serde_json::to_vec_pretty(&preferences).map_err(|e| e.to_string())?,
    )
}

#[tauri::command]
pub async fn get_artwork(
    app: tauri::AppHandle,
    state: State<'_, LibraryLock>,
    artwork: State<'_, ArtworkService>,
    id: String,
    kind: ArtworkKind,
    retry: bool,
) -> Result<ArtworkResult, String> {
    let game = known_game(&state, &id)?;
    let directory = app_file(&app, "artwork")?;
    let artwork = artwork.inner().clone();
    tauri::async_runtime::spawn_blocking(move || artwork.get(&directory, &game, kind, retry))
        .await
        .map_err(|e| format!("Artwork task failed: {e}"))?
}

#[tauri::command]
pub async fn set_custom_artwork(
    app: tauri::AppHandle,
    state: State<'_, LibraryLock>,
    artwork: State<'_, ArtworkService>,
    request: tauri::ipc::Request<'_>,
) -> Result<(), String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("Expected a binary artwork upload".into());
    };
    let id: String = request
        .headers()
        .get("x-gamevault-game-id")
        .and_then(|header| header.to_str().ok())
        .and_then(|header| serde_json::from_str(header).ok())
        .ok_or("Missing or invalid artwork game ID")?;
    known_game(&state, &id)?;
    let directory = app_file(&app, "artwork")?;
    if bytes.len() as u64 > crate::artwork::MAX_BYTES {
        return Err("Choose an image under 8 MB.".into());
    }
    let bytes = bytes.clone();
    let artwork = artwork.inner().clone();
    tauri::async_runtime::spawn_blocking(move || artwork.set_custom(&directory, &id, &bytes))
        .await
        .map_err(|e| format!("Artwork task failed: {e}"))?
}

#[tauri::command]
pub async fn reset_custom_artwork(
    app: tauri::AppHandle,
    state: State<'_, LibraryLock>,
    artwork: State<'_, ArtworkService>,
    id: String,
) -> Result<(), String> {
    known_game(&state, &id)?;
    let directory = app_file(&app, "artwork")?;
    let artwork = artwork.inner().clone();
    tauri::async_runtime::spawn_blocking(move || artwork.reset_custom(&directory, &id))
        .await
        .map_err(|e| format!("Artwork task failed: {e}"))?
}

#[tauri::command]
pub async fn get_statistics(app: tauri::AppHandle) -> Result<crate::session::StatsReport, String> {
    let path = app_file(&app, "statistics.sqlite3")?;
    tauri::async_runtime::spawn_blocking(move || {
        crate::database::report(&crate::database::open(&path)?)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command(async)]
pub fn get_device_id(app: tauri::AppHandle) -> Result<String, String> {
    crate::device::load_or_create(&app_file(&app, "")?)
}
fn revisions(state: &LibraryLock) -> Result<std::collections::BTreeMap<String, String>, String> {
    let games: Vec<_> = state
        .1
        .lock()
        .map_err(|_| "Library cache unavailable")?
        .values()
        .cloned()
        .collect();
    let info = crate::updates::local_info(&games, &crate::epic::manifest_directory());
    Ok(games
        .iter()
        .map(|g| {
            let root = crate::storage::root(g)
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            (g.id().to_owned(), format!("{root}|{:?}", info.get(g.id())))
        })
        .collect())
}
#[tauri::command(async)]
pub fn get_storage(
    app: tauri::AppHandle,
    state: State<'_, LibraryLock>,
) -> Result<Vec<crate::storage::StorageMeasurement>, String> {
    crate::storage::cached(
        &crate::database::open(&app_file(&app, "statistics.sqlite3")?)?,
        &revisions(&state)?,
    )
}
#[tauri::command]
pub async fn measure_storage(
    app: tauri::AppHandle,
    state: State<'_, LibraryLock>,
    storage: State<'_, crate::storage::StorageState>,
    id: String,
) -> Result<crate::storage::StorageMeasurement, String> {
    let game = known_game(&state, &id)?;
    let root = crate::storage::root(&game)?;
    let revision = revisions(&state)?.remove(&id).unwrap_or_default();
    let path = app_file(&app, "statistics.sqlite3")?;
    if storage
        .busy
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return Err("Another storage scan is already running".into());
    }
    storage.cancel.store(false, Ordering::Release);
    let cancel = storage.cancel.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let value = crate::storage::measure(&id, &root, &cancel)?;
        crate::storage::save(&crate::database::open(&path)?, &value, &revision)?;
        Ok(value)
    })
    .await
    .map_err(|e| e.to_string());
    storage.busy.store(false, Ordering::Release);
    result?
}
#[tauri::command]
pub fn cancel_storage(storage: State<'_, crate::storage::StorageState>) {
    storage
        .cancel
        .store(true, std::sync::atomic::Ordering::Release);
}
#[tauri::command(async)]
pub fn open_platform_updates(app: tauri::AppHandle, platform: String) -> Result<(), String> {
    crate::updates::open_platform(&app, &platform)
}

#[tauri::command(async)]
pub fn get_session_samples(
    app: tauri::AppHandle,
    id: String,
) -> Result<Vec<crate::session::TelemetrySample>, String> {
    let db = crate::database::open(&app_file(&app, "statistics.sqlite3")?)?;
    db.prepare("SELECT timestamp,game_cpu,game_ram,system_cpu,system_ram,gpu,gpu_memory FROM samples WHERE session_id=?1 ORDER BY timestamp DESC LIMIT 120").and_then(|mut q|q.query_map([id],|r|Ok(crate::session::TelemetrySample{timestamp:r.get(0)?,game_cpu_percent:r.get(1)?,game_ram_bytes:r.get(2)?,system_cpu_percent:r.get(3)?,system_ram_bytes:r.get(4)?,gpu_percent:r.get(5)?,gpu_memory_bytes:r.get(6)?}))?.collect()).map_err(|e|e.to_string())
}
