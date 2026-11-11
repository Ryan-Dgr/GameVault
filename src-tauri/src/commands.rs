use crate::{
    artwork::{ArtworkKind, ArtworkResult, ArtworkService},
    epic, launching,
    models::{Game, Library, Preferences},
    persistence, steam,
};
use std::{collections::HashMap, path::PathBuf, sync::Mutex};
use tauri::State;

#[derive(Default)]
pub struct LibraryLock(Mutex<()>, Mutex<HashMap<String, Game>>);

#[tauri::command(async)]
pub fn get_library(
    app: tauri::AppHandle,
    state: State<'_, LibraryLock>,
) -> Result<Library, String> {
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
    library.data_path = path.to_string_lossy().into_owned();
    *state.1.lock().map_err(|_| "Library cache unavailable")? = library
        .games
        .iter()
        .map(|g| (g.id().to_owned(), g.clone()))
        .collect();
    Ok(library)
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

#[tauri::command(async)]
pub fn launch_game(
    app: tauri::AppHandle,
    state: State<'_, LibraryLock>,
    id: String,
) -> Result<(), String> {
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
    launching::launch(&app, &game)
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
    mut preferences: Preferences,
) -> Result<(), String> {
    if preferences.favorites.len() > 10_000
        || preferences.favorites.iter().any(|id| id.len() > 1024)
    {
        return Err("Too many favorites or an invalid game identifier".into());
    }
    let _guard = state.0.lock().map_err(|_| "Library lock unavailable")?;
    let path = app_file(&app, "preferences.json")?;
    // Preserve corrupt preference data rather than silently replacing it.
    persistence::load_preferences(&path)?;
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
    id: String,
    bytes: Vec<u8>,
) -> Result<(), String> {
    known_game(&state, &id)?;
    let directory = app_file(&app, "artwork")?;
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
