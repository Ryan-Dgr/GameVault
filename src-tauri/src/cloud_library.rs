//! Library publisher for the gaming user's scheduled task. It does not start the launcher.
use crate::{
    artwork::{self, ArtworkKind, ArtworkService},
    cloud, device, epic,
    models::Game,
    persistence, steam,
};
use reqwest::{Method, Url, blocking::Client, redirect::Policy};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

#[cfg(windows)]
mod remote_launch;

const ROUTE: &str = "/v1/agent/library";
const COVER_LIMIT: usize = 96 * 1024;
const MAX_GAMES: usize = 1000;
const MAX_COVER_FETCHES: usize = 4;
const MAX_COVER_UPLOADS: usize = 24;
const THUMBNAIL_HEADER: usize = 64;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Config {
    origin: String,
    publisher_token: String,
    data_directory: Option<PathBuf>,
    #[serde(default)]
    remote_launch: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    game_id: String,
    name: String,
    platform: &'static str,
    installed: bool,
    cover: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    schema_version: u8,
    device_id: String,
    revision: u64,
    complete_platforms: Vec<&'static str>,
    games: Vec<Entry>,
}

#[derive(Deserialize)]
struct Revision {
    revision: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Receipt {
    missing_covers: Vec<String>,
}

#[derive(Clone)]
struct Publisher {
    origin: Url,
    client: Client,
    token: String,
}

impl Publisher {
    fn new(config: Config) -> Result<Self, String> {
        let token = config.publisher_token;
        if token.len() != 64
            || !token
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err("Set a valid Cloud publisher token in the protected configuration.".into());
        }
        let origin = cloud::origin(&config.origin)?;
        let client = Client::builder()
            .https_only(true)
            .no_proxy()
            .redirect(Policy::none())
            .retry(reqwest::retry::never())
            .connect_timeout(Duration::from_secs(4))
            .timeout(Duration::from_secs(7))
            .build()
            .map_err(|_| "Could not initialize the Cloud publisher.")?;
        Ok(Self {
            origin,
            client,
            token,
        })
    }

    fn request<T: DeserializeOwned>(
        &self,
        method: Method,
        route: &str,
        body: Option<(&str, Vec<u8>)>,
    ) -> Result<T, String> {
        let mut request = self.request_builder(method, route)?;
        if let Some((content_type, bytes)) = body {
            request = request.header("Content-Type", content_type).body(bytes);
        }
        Self::read_response(request)
    }

    fn request_builder(
        &self,
        method: Method,
        route: &str,
    ) -> Result<reqwest::blocking::RequestBuilder, String> {
        let url = self
            .origin
            .join(route)
            .map_err(|_| "Invalid Cloud publisher route.")?;
        Ok(self.client.request(method, url).bearer_auth(&self.token))
    }

    fn read_response<T: DeserializeOwned>(
        request: reqwest::blocking::RequestBuilder,
    ) -> Result<T, String> {
        let response = request
            .send()
            .map_err(|_| "Could not reach the Cloud publisher endpoint.")?;
        if response.status() != reqwest::StatusCode::OK {
            return Err(format!(
                "Cloud publisher request returned HTTP {}.",
                response.status().as_u16()
            ));
        }
        let bytes = bounded_read(response, 72 * 1024)
            .ok_or("Could not read the Cloud publisher response.")?;
        serde_json::from_slice(&bytes).map_err(|_| "Invalid Cloud publisher response.".into())
    }

    fn poll(&self, run: &str, finished: Option<&(String, &str)>) -> Result<Option<String>, String> {
        #[derive(Deserialize)]
        struct Reply {
            command: serde_json::Value,
        }

        let mut request = self
            .request_builder(Method::GET, ROUTE)?
            .timeout(Duration::from_secs(35))
            .header("GameVault-Publisher-Run", run);
        if let Some((id, result)) = finished {
            request = request
                .header("GameVault-Library-Refresh", id)
                .header("GameVault-Library-Result", *result);
        }
        match Self::read_response::<Reply>(request)?.command {
            serde_json::Value::Null => Ok(None),
            serde_json::Value::String(id)
                if Uuid::parse_str(&id)
                    .is_ok_and(|uuid| uuid.get_version_num() == 4 && uuid.to_string() == id) =>
            {
                Ok(Some(id))
            }
            _ => Err("Invalid Cloud library refresh command.".into()),
        }
    }

    fn acknowledge(&self, run: &str, id: &str) -> Result<(), String> {
        #[derive(Deserialize)]
        struct Reply {
            started: bool,
        }
        let request = self
            .request_builder(Method::GET, ROUTE)?
            .timeout(Duration::from_secs(3))
            .header("GameVault-Publisher-Run", run)
            .header("GameVault-Library-Refresh", id)
            .header("GameVault-Library-Result", "started");
        Self::read_response::<Reply>(request)?
            .started
            .then_some(())
            .ok_or_else(|| "Cloud library refresh is no longer available.".into())
    }

    #[cfg(windows)]
    fn watch(&self, config_path: &Path, directory: PathBuf, remote_launch: bool) -> ! {
        if remote_launch {
            let publisher = self.clone();
            thread::spawn(move || remote_launch::watch(&publisher, &directory));
        }
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            if self.request::<Revision>(Method::GET, ROUTE, None).is_ok() {
                let _ = sync_worker(config_path);
                break;
            }
            if Instant::now() >= deadline {
                break;
            }
            thread::sleep(Duration::from_secs(5));
        }
        let run = Uuid::new_v4().to_string();
        let mut finished = None;
        let mut retry = 5;
        loop {
            match self.poll(&run, finished.as_ref()) {
                Ok(command) => {
                    retry = 5;
                    finished = command.and_then(|id| {
                        self.acknowledge(&run, &id)
                            .or_else(|_| self.acknowledge(&run, &id))
                            .ok()?;
                        let result = if sync_worker(config_path) {
                            "complete"
                        } else {
                            "failed"
                        };
                        Some((id, result))
                    });
                    if finished.is_none() {
                        thread::sleep(Duration::from_millis(250));
                    }
                }
                Err(_) => {
                    thread::sleep(Duration::from_secs(retry));
                    retry = (retry * 2).min(60);
                }
            }
        }
    }
}

#[cfg(windows)]
fn sync_worker(config_path: &Path) -> bool {
    use std::{
        os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::{Command, Stdio},
        ptr::null,
    };
    use windows_sys::Win32::{
        Foundation::WAIT_OBJECT_0,
        System::{
            JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
                JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
                SetInformationJobObject,
            },
            Threading::WaitForSingleObject,
        },
    };

    let job = unsafe { CreateJobObjectW(null(), null()) };
    if job.is_null() {
        return false;
    }
    // This anonymous, non-inheritable job ends the scan on timeout or watcher exit.
    let job = unsafe { OwnedHandle::from_raw_handle(job) };
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    let configured = unsafe {
        SetInformationJobObject(
            job.as_raw_handle(),
            JobObjectExtendedLimitInformation,
            std::ptr::from_ref(&limits).cast(),
            std::mem::size_of_val(&limits) as u32,
        )
    };
    if configured == 0 {
        return false;
    }
    let Ok(executable) = std::env::current_exe() else {
        return false;
    };
    let Ok(mut child) = Command::new(executable)
        .arg("sync")
        .arg(config_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    if unsafe { AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) } == 0 {
        let _ = child.kill();
        let _ = child.wait();
        return false;
    }
    let exited = unsafe { WaitForSingleObject(child.as_raw_handle(), 210_000) } == WAIT_OBJECT_0;
    drop(job);
    child.wait().is_ok_and(|status| exited && status.success())
}

fn bounded_read(reader: impl Read, limit: usize) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take(limit as u64 + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() <= limit).then_some(bytes)
}

fn scan(directory: &Path) -> Result<(Vec<Game>, Vec<&'static str>), String> {
    let (steam, steam_complete) = steam::scan_with_status();
    let epic = epic::scan(&epic::manifest_directory());
    let mut complete = Vec::new();
    if steam_complete {
        complete.push("steam");
    }
    if !epic.incomplete {
        complete.push("epic");
    }
    let mut games = steam.games;
    games.extend(epic.games);
    if let Ok(manual) = persistence::load(&directory.join("manual-games.json")) {
        complete.push("manual");
        games.extend(manual);
    }
    games.retain(|game| !crate::updates::is_tool(game));
    games.sort_unstable_by(|a, b| a.id().cmp(b.id()));
    games.dedup_by(|a, b| a.id() == b.id());
    if games.len() > MAX_GAMES {
        return Err("The Cloud catalog currently supports up to 1,000 games.".into());
    }
    Ok((games, complete))
}

fn game_cover(
    directory: &Path,
    game: &Game,
    service: &ArtworkService,
    budget: &mut usize,
) -> Option<(String, PathBuf)> {
    let desktop = directory.join("artwork");
    let cloud = directory.join("cloud-artwork");
    let automatic = artwork::cache_path(&cloud, game.id(), "cover");
    let cached = automatic.with_extension("thumb");
    for path in [
        artwork::cache_path(&desktop, game.id(), "custom"),
        artwork::cache_path(&desktop, game.id(), "cover"),
        automatic.clone(),
    ] {
        if let Some(cover) = thumbnail(&path, &cached) {
            return Some(cover);
        }
    }
    if *budget == 0
        || matches!(game, Game::Manual { .. })
        || (matches!(game, Game::Epic { .. }) && artwork::local_epic_artwork(game).is_none())
        || artwork::recent_failure(&automatic.with_extension("miss"))
    {
        return None;
    }
    *budget -= 1;
    let path = service
        .get(&cloud, game, ArtworkKind::Cover, false)
        .ok()
        .and_then(|art| art.path);
    if path.is_none() && matches!(game, Game::Epic { .. }) {
        let _ = persistence::atomic_write(&automatic.with_extension("miss"), b"unavailable");
    }
    thumbnail(Path::new(&path?), &cached)
}

fn thumbnail(source: &Path, cached: &Path) -> Option<(String, PathBuf)> {
    let file = File::open(source).ok()?;
    let info = file.metadata().ok()?;
    if !info.is_file() || info.len() > artwork::MAX_BYTES {
        return None;
    }
    let mut fingerprint = Sha256::new();
    fingerprint.update(b"GameVault cover thumbnail v1");
    fingerprint.update(source.as_os_str().as_encoded_bytes());
    fingerprint.update(info.len().to_le_bytes());
    fingerprint.update(
        info.modified()
            .ok()?
            .duration_since(UNIX_EPOCH)
            .ok()?
            .as_nanos()
            .to_le_bytes(),
    );
    let fingerprint: [u8; 32] = fingerprint.finalize().into();
    let mut header = [0_u8; THUMBNAIL_HEADER];
    if File::open(cached).is_ok_and(|mut file| {
        let sizes = (THUMBNAIL_HEADER as u64 + 1)..=(THUMBNAIL_HEADER + COVER_LIMIT) as u64;
        file.metadata()
            .is_ok_and(|info| sizes.contains(&info.len()))
            && file.read_exact(&mut header).is_ok()
    }) && header[..32] == fingerprint
    {
        let digest: [u8; 32] = header[32..].try_into().ok()?;
        return Some((
            format!("{:x}", sha2::digest::Output::<Sha256>::from(digest)),
            cached.to_owned(),
        ));
    }

    let bytes = bounded_read(file, artwork::MAX_BYTES as usize)?;
    let thumbnail = artwork::cloud_thumbnail(&bytes)?;
    if thumbnail.len() > COVER_LIMIT {
        return None;
    }
    let digest = Sha256::digest(&thumbnail);
    let mut saved = Vec::with_capacity(THUMBNAIL_HEADER + thumbnail.len());
    saved.extend_from_slice(&fingerprint);
    saved.extend_from_slice(&digest);
    saved.extend_from_slice(&thumbnail);
    persistence::atomic_write(cached, &saved).ok()?;
    Some((format!("{digest:x}"), cached.to_owned()))
}

fn entry(game: &Game, cover: Option<String>) -> Entry {
    let installed = match game {
        Game::Manual {
            executable_path, ..
        } => {
            let path = Path::new(executable_path);
            path.is_absolute()
                && path.is_file()
                && path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
        }
        _ => true,
    };
    let name: String = game
        .name()
        .chars()
        .filter(|c| !c.is_control())
        .take(128)
        .collect();
    Entry {
        game_id: game.id().to_owned(),
        name: if name.trim().is_empty() {
            game.id().chars().take(128).collect()
        } else {
            name
        },
        platform: game.platform(),
        installed,
        cover,
    }
}

fn sync(publisher: &Publisher, directory: &Path) -> Result<(), String> {
    let revision: Revision = publisher.request(Method::GET, ROUTE, None)?;
    let (mut games, complete_platforms) = scan(directory)?;
    if !games.is_empty() {
        let slot = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
            / 300;
        let start = (slot as usize % games.len()) * MAX_COVER_FETCHES % games.len();
        games.rotate_left(start);
    }
    let service = ArtworkService::default();
    let mut budget = MAX_COVER_FETCHES;
    let mut covers = BTreeMap::new();
    let mut entries = Vec::with_capacity(games.len());
    for game in &games {
        let cover = game_cover(directory, game, &service, &mut budget).map(|(hash, path)| {
            covers.insert(hash.clone(), path);
            hash
        });
        entries.push(entry(game, cover));
    }
    let snapshot = Snapshot {
        schema_version: 1,
        device_id: device::load_or_create(directory)?.to_ascii_lowercase(),
        revision: revision
            .revision
            .checked_add(1)
            .ok_or("Invalid Cloud library revision.")?,
        complete_platforms,
        games: entries,
    };
    let bytes = serde_json::to_vec(&snapshot).map_err(|_| "Could not encode the Cloud library.")?;
    let receipt: Receipt =
        publisher.request(Method::PUT, ROUTE, Some(("application/json", bytes)))?;
    for hash in receipt.missing_covers.into_iter().take(MAX_COVER_UPLOADS) {
        let Some(path) = covers.get(&hash) else {
            continue;
        };
        let Some(mut bytes) = File::open(path)
            .ok()
            .and_then(|file| bounded_read(file, THUMBNAIL_HEADER + COVER_LIMIT))
        else {
            continue;
        };
        if bytes.len() <= THUMBNAIL_HEADER {
            continue;
        }
        let bytes = bytes.split_off(THUMBNAIL_HEADER);
        if format!("{:x}", Sha256::digest(&bytes)) != hash {
            let _ = std::fs::remove_file(path);
            continue;
        }
        publisher.request::<serde_json::Value>(
            Method::PUT,
            &format!("{ROUTE}/covers/{hash}"),
            Some(("image/jpeg", bytes)),
        )?;
    }
    Ok(())
}

fn data_directory(path: Option<PathBuf>) -> Result<PathBuf, String> {
    let path = path
        .or_else(|| std::env::var_os("GAMEVAULT_DATA_DIR").map(PathBuf::from))
        .or_else(|| {
            std::env::var_os("APPDATA")
                .map(|root| PathBuf::from(root).join("com.personal.gamevault"))
        })
        .filter(|path| path.is_absolute())
        .ok_or("Set an absolute GameVault desktop data directory for the gaming user.")?;
    Ok(path)
}

pub fn run(arguments: impl IntoIterator<Item = OsString>) -> Result<(), String> {
    let arguments: Vec<_> = arguments.into_iter().collect();
    match arguments.as_slice() {
        [command] if command == "device-id" => {
            println!("{}", device::load_or_create(&data_directory(None)?)?);
            Ok(())
        }
        [command, config_path]
            if (command == "sync" || command == "self-check" || command == "watch")
                && Path::new(config_path).is_absolute() =>
        {
            let bytes = File::open(config_path)
                .ok()
                .and_then(|file| bounded_read(file, 16 * 1024))
                .ok_or("Could not read the protected Cloud publisher configuration.")?;
            let config: Config =
                serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes))
                    .map_err(|_| "Invalid Cloud publisher configuration.")?;
            let directory = data_directory(config.data_directory.clone())?;
            let remote_launch = config.remote_launch;
            let publisher = Publisher::new(config)?;
            match command.to_str() {
                Some("sync") => sync(&publisher, &directory),
                #[cfg(windows)]
                Some("watch") => publisher.watch(Path::new(config_path), directory, remote_launch),
                _ => Ok(()),
            }
        }
        _ => Err(
            "Use device-id, sync, watch, or self-check. Supply an absolute config path except for device-id."
                .into(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    #[cfg(windows)]
    fn remote_launch_requires_explicit_publisher_opt_in() {
        let mut config = serde_json::json!({
            "origin": "https://gamevault.example.com",
            "publisherToken": "fixture"
        });
        assert!(
            !serde_json::from_value::<Config>(config.clone())
                .unwrap()
                .remote_launch
        );
        config["remoteLaunch"] = serde_json::Value::Bool(true);
        assert!(
            serde_json::from_value::<Config>(config)
                .unwrap()
                .remote_launch
        );
    }

    #[test]
    fn manual_entries_reuse_saved_identity_and_only_publish_metadata() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("game.exe");
        let game = Game::Manual {
            id: "manual:existing".into(),
            name: "Saved game".into(),
            executable_path: path.to_string_lossy().into_owned(),
        };
        let first = entry(&game, None);
        assert!(!first.installed);
        fs::write(&path, []).unwrap();
        assert_eq!(
            serde_json::to_value(entry(&game, None)).unwrap(),
            serde_json::json!({
                "gameId": "manual:existing", "name": "Saved game", "platform": "manual",
                "installed": true, "cover": null
            })
        );
        fs::remove_file(path).unwrap();
        assert!(!entry(&game, None).installed);
    }

    #[test]
    fn recomputes_a_truncated_thumbnail_and_preserves_its_digest() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("source.jpg");
        let cached = directory.path().join("cloud.thumb");
        image::RgbImage::new(450, 600).save(&source).unwrap();

        let (hash, _) = thumbnail(&source, &cached).unwrap();
        let contents = fs::read(&cached).unwrap();
        let bytes = &contents[THUMBNAIL_HEADER..];
        assert_eq!(hash, format!("{:x}", Sha256::digest(bytes)));
        assert!(bytes.len() < COVER_LIMIT);
        let decoded = image::load_from_memory(bytes).unwrap();
        assert!(decoded.width() <= 300 && decoded.height() <= 450);

        fs::write(&cached, &contents[..THUMBNAIL_HEADER]).unwrap();
        assert_eq!(thumbnail(&source, &cached).unwrap().0, hash);
        assert_eq!(fs::read(&cached).unwrap(), contents);
    }
}
