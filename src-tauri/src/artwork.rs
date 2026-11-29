//! Fixed Steam CDN requests and bounded, normalized local images. No arbitrary URL fetching.
use crate::{models::Game, persistence::atomic_write};
use image::{ImageFormat, ImageReader, codecs::jpeg::JpegEncoder};
use reqwest::{Url, blocking::Client, redirect::Policy};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    io::{Cursor, Read},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, SystemTime},
};

pub const MAX_BYTES: u64 = 8 * 1024 * 1024;
const CDN: &str = "shared.fastly.steamstatic.com";

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ArtworkKind {
    Cover,
    Hero,
}
impl ArtworkKind {
    fn key(self) -> &'static str {
        match self {
            Self::Cover => "cover",
            Self::Hero => "hero",
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtworkResult {
    pub path: Option<String>,
    pub source: &'static str,
    pub message: Option<String>,
}
impl ArtworkResult {
    fn file(path: &Path, source: &'static str) -> Self {
        Self {
            path: Some(path.to_string_lossy().into_owned()),
            source,
            message: None,
        }
    }
    fn missing(message: &str) -> Self {
        Self {
            path: None,
            source: "fallback",
            message: Some(message.into()),
        }
    }
}

type ImageLocks = HashMap<String, Arc<Mutex<()>>>;
#[derive(Clone, Default)]
pub struct ArtworkService {
    locks: Arc<Mutex<ImageLocks>>,
    client: Arc<Mutex<Option<Client>>>,
}
impl ArtworkService {
    fn lock_for(&self, id: &str) -> Result<Arc<Mutex<()>>, String> {
        let mut locks = self.locks.lock().map_err(|_| "Artwork lock unavailable")?;
        Ok(locks.entry(id.to_owned()).or_default().clone())
    }

    pub fn get(
        &self,
        directory: &Path,
        game: &Game,
        kind: ArtworkKind,
        retry: bool,
    ) -> Result<ArtworkResult, String> {
        let lock = self.lock_for(game.id())?;
        let _guard = lock.lock().map_err(|_| "Artwork lock unavailable")?;
        fs::create_dir_all(directory).map_err(|e| e.to_string())?;
        let custom = cache_path(directory, game.id(), "custom");
        if valid_cached(&custom) {
            return Ok(ArtworkResult::file(&custom, "custom"));
        }
        let path = cache_path(directory, game.id(), kind.key());
        if valid_cached(&path) {
            return Ok(ArtworkResult::file(
                &path,
                if matches!(game, Game::Steam { .. }) {
                    "steam"
                } else {
                    "local"
                },
            ));
        }
        if let Some(local) = local_epic_artwork(game)
            && let Ok(file) = fs::File::open(local)
        {
            let mut bytes = Vec::new();
            if file.take(MAX_BYTES + 1).read_to_end(&mut bytes).is_ok()
                && let Ok(image) = normalize_image_inner(&bytes, kind, true)
            {
                atomic_write(&path, &image)?;
                return Ok(ArtworkResult::file(&path, "local"));
            }
        }
        let Game::Steam { app_id, .. } = game else {
            return Ok(ArtworkResult::missing(
                "No automatic artwork source. Choose a custom cover.",
            ));
        };
        let marker = path.with_extension("miss");
        if !retry && recent_failure(&marker) {
            if let Some(cover) = cover_fallback(directory, game, kind) {
                return Ok(cover);
            }
            return Ok(ArtworkResult::missing(
                "Artwork unavailable. Retry when connected, or choose a cover.",
            ));
        }
        let client = {
            let mut cached = self
                .client
                .lock()
                .map_err(|_| "HTTP client lock unavailable")?;
            if cached.is_none() {
                *cached = Some(
                    Client::builder()
                        .https_only(true)
                        .redirect(Policy::none())
                        .connect_timeout(Duration::from_secs(5))
                        .timeout(Duration::from_secs(12))
                        .user_agent("GameVault/0.2 artwork")
                        .build()
                        .map_err(|e| e.to_string())?,
                );
            }
            cached.as_ref().ok_or("HTTP client unavailable")?.clone()
        };
        for url in steam_urls(*app_id, kind)? {
            match download(&client, &url).and_then(|bytes| normalize_image(&bytes, kind)) {
                Ok(bytes) => {
                    atomic_write(&path, &bytes)?;
                    let _ = fs::remove_file(&marker);
                    return Ok(ArtworkResult::file(&path, "steam"));
                }
                Err(FetchError::Unavailable) => continue,
                Err(FetchError::Network) => break,
            }
        }
        // Persist a bounded negative cache, avoiding repeated failed requests on startup.
        let _ = atomic_write(&marker, b"unavailable");
        // A portrait cover is preferable to an empty hero in the detail view, offline too.
        if let Some(cover) = cover_fallback(directory, game, kind) {
            return Ok(cover);
        }
        Ok(ArtworkResult::missing(
            "Could not load Steam artwork. Cached images remain available offline.",
        ))
    }

    pub fn set_custom(&self, directory: &Path, id: &str, bytes: &[u8]) -> Result<(), String> {
        let image = normalize_image(bytes, ArtworkKind::Cover).map_err(
            |_| "Choose a valid JPEG, PNG, or WebP image under 8 MB and 8192 pixels per side",
        )?;
        let lock = self.lock_for(id)?;
        let _guard = lock.lock().map_err(|_| "Artwork lock unavailable")?;
        atomic_write(&cache_path(directory, id, "custom"), &image)
    }

    pub fn reset_custom(&self, directory: &Path, id: &str) -> Result<(), String> {
        let lock = self.lock_for(id)?;
        let _guard = lock.lock().map_err(|_| "Artwork lock unavailable")?;
        match fs::remove_file(cache_path(directory, id, "custom")) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

#[derive(Debug)]
enum FetchError {
    Unavailable,
    Network,
}

pub(crate) fn cache_path(directory: &Path, id: &str, kind: &str) -> PathBuf {
    directory.join(format!("{:x}-{kind}.jpg", Sha256::digest(id.as_bytes())))
}
fn valid_cached(path: &Path) -> bool {
    fs::File::open(path)
        .ok()
        .and_then(|file| {
            let mut bytes = Vec::new();
            file.take(MAX_BYTES + 1).read_to_end(&mut bytes).ok()?;
            Some(bytes)
        })
        .filter(|bytes| bytes.len() as u64 <= MAX_BYTES)
        .is_some_and(|bytes| decode_image(&bytes, false).is_ok())
}
fn cover_fallback(directory: &Path, game: &Game, kind: ArtworkKind) -> Option<ArtworkResult> {
    let path = cache_path(directory, game.id(), "cover");
    (matches!(kind, ArtworkKind::Hero) && valid_cached(&path))
        .then(|| ArtworkResult::file(&path, "steam"))
}
pub(crate) fn recent_failure(path: &Path) -> bool {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|time| SystemTime::now().duration_since(time).ok())
        .is_some_and(|age| age < Duration::from_secs(3600))
}

#[cfg(any(feature = "cloud-publisher", test))]
pub(crate) fn cloud_thumbnail(bytes: &[u8]) -> Option<Vec<u8>> {
    let image = decode_image(bytes, false)
        .ok()?
        .thumbnail(300, 450)
        .to_rgb8();
    let mut output = Vec::new();
    JpegEncoder::new_with_quality(&mut output, 75)
        .encode_image(&image)
        .ok()?;
    Some(output)
}
fn steam_urls(app_id: u32, kind: ArtworkKind) -> Result<Vec<Url>, String> {
    if app_id == 0 {
        return Err("Invalid Steam AppID".into());
    }
    let names: &[&str] = match kind {
        ArtworkKind::Cover => &["library_600x900_2x.jpg", "library_600x900.jpg"],
        ArtworkKind::Hero => &["library_hero.jpg", "header.jpg"],
    };
    names
        .iter()
        .map(|name| {
            let url = Url::parse(&format!(
                "https://{CDN}/store_item_assets/steam/apps/{app_id}/{name}"
            ))
            .map_err(|e| e.to_string())?;
            if url.scheme() != "https" || url.host_str() != Some(CDN) {
                return Err("Untrusted artwork URL".into());
            }
            Ok(url)
        })
        .collect()
}
fn download(client: &Client, url: &Url) -> Result<Vec<u8>, FetchError> {
    let response = client
        .get(url.clone())
        .send()
        .map_err(|_| FetchError::Network)?;
    if !response.status().is_success() {
        return Err(FetchError::Unavailable);
    }
    if response.content_length().is_some_and(|len| len > MAX_BYTES) {
        return Err(FetchError::Unavailable);
    }
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("");
    if !matches!(content_type, "image/jpeg" | "image/png" | "image/webp") {
        return Err(FetchError::Unavailable);
    }
    let mut bytes = Vec::new();
    response
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| FetchError::Network)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(FetchError::Unavailable);
    }
    Ok(bytes)
}
fn normalize_image(bytes: &[u8], kind: ArtworkKind) -> Result<Vec<u8>, FetchError> {
    normalize_image_inner(bytes, kind, false)
}
fn normalize_image_inner(
    bytes: &[u8],
    kind: ArtworkKind,
    local_bmp: bool,
) -> Result<Vec<u8>, FetchError> {
    let image = decode_image(bytes, local_bmp)?;
    let image = match kind {
        ArtworkKind::Cover => image.thumbnail(600, 900),
        ArtworkKind::Hero => image.thumbnail(1600, 900),
    }
    .to_rgb8();
    let mut output = Vec::new();
    JpegEncoder::new_with_quality(&mut output, 88)
        .encode_image(&image)
        .map_err(|_| FetchError::Unavailable)?;
    Ok(output)
}
fn decode_image(bytes: &[u8], local_bmp: bool) -> Result<image::DynamicImage, FetchError> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err(FetchError::Unavailable);
    }
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| FetchError::Unavailable)?;
    if !(local_bmp && reader.format() == Some(ImageFormat::Bmp))
        && !matches!(
            reader.format(),
            Some(ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP)
        )
    {
        return Err(FetchError::Unavailable);
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(96 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().map_err(|_| FetchError::Unavailable)
}
pub(crate) fn local_epic_artwork(game: &Game) -> Option<PathBuf> {
    // Use an identity-specific, actually installed game asset; never scan browser/auth caches
    // or guess a cover from a display title. No engine-default splash is used.
    let Game::Epic {
        app_name,
        catalog_namespace,
        install_path,
        ..
    } = game
    else {
        return None;
    };
    if app_name != "Fortnite" || catalog_namespace.as_deref() != Some("fn") {
        return None;
    }
    let root = Path::new(install_path).canonicalize().ok()?;
    let asset = root
        .join("FortniteGame/Content/Splash/Splash.bmp")
        .canonicalize()
        .ok()?;
    (asset.starts_with(&root) && asset.is_file()).then_some(asset)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Vec<u8> {
        let mut bytes = Vec::new();
        image::DynamicImage::new_rgb8(20, 30)
            .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
            .unwrap();
        bytes
    }
    fn steam_game() -> Game {
        Game::Steam {
            id: "steam:400".into(),
            name: "Portal".into(),
            app_id: 400,
            install_path: "C:/Steam/Portal".into(),
        }
    }
    #[test]
    fn epic_local_art_requires_catalog_identity_and_reuses_offline_cache() {
        let install = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        let asset = install
            .path()
            .join("FortniteGame/Content/Splash/Splash.bmp");
        fs::create_dir_all(asset.parent().unwrap()).unwrap();
        image::DynamicImage::new_rgb8(20, 30).save(&asset).unwrap();
        let mut game = Game::Epic {
            id: "epic:fn:Fortnite".into(),
            name: "Fortnite".into(),
            app_name: "Fortnite".into(),
            catalog_namespace: Some("wrong".into()),
            catalog_item_id: Some("item".into()),
            version: None,
            install_path: install.path().to_string_lossy().into_owned(),
        };
        assert!(local_epic_artwork(&game).is_none());
        if let Game::Epic {
            catalog_namespace, ..
        } = &mut game
        {
            *catalog_namespace = Some("fn".into());
        }
        let service = ArtworkService::default();
        let result = service
            .get(cache.path(), &game, ArtworkKind::Cover, false)
            .unwrap();
        assert_eq!(result.source, "local");
        assert!(result.path.is_some());
        fs::remove_file(asset).unwrap();
        assert!(
            service
                .get(cache.path(), &game, ArtworkKind::Cover, false)
                .unwrap()
                .path
                .is_some()
        );
        assert!(service.client.lock().unwrap().is_none());
    }
    #[test]
    fn rejects_unsafe_images_and_limits_size() {
        assert!(normalize_image(b"<svg onload='bad'>", ArtworkKind::Cover).is_err());
        assert!(normalize_image(&vec![0; MAX_BYTES as usize + 1], ArtworkKind::Cover).is_err());
        assert!(normalize_image(b"\xff\xd8corrupt", ArtworkKind::Cover).is_err());
        assert!(normalize_image(&sample(), ArtworkKind::Cover).is_ok());
    }
    #[test]
    fn urls_and_filenames_cannot_escape_scope() {
        assert!(steam_urls(0, ArtworkKind::Cover).is_err());
        for url in steam_urls(400, ArtworkKind::Hero).unwrap() {
            assert_eq!(url.host_str(), Some(CDN));
            assert_eq!(url.scheme(), "https");
        }
        let directory = Path::new("artwork");
        assert_eq!(
            cache_path(directory, "../../secret", "cover").parent(),
            Some(directory)
        );
    }
    #[test]
    fn cache_and_custom_images_work_without_network() {
        let directory = tempfile::tempdir().unwrap();
        let game = steam_game();
        let service = ArtworkService::default();
        let path = cache_path(directory.path(), game.id(), "cover");
        atomic_write(
            &path,
            &normalize_image(&sample(), ArtworkKind::Cover).unwrap(),
        )
        .unwrap();
        assert_eq!(
            service
                .get(directory.path(), &game, ArtworkKind::Cover, false)
                .unwrap()
                .source,
            "steam"
        );
        service
            .set_custom(directory.path(), game.id(), &sample())
            .unwrap();
        assert_eq!(
            service
                .get(directory.path(), &game, ArtworkKind::Hero, false)
                .unwrap()
                .source,
            "custom"
        );
        service.reset_custom(directory.path(), game.id()).unwrap();
        assert!(valid_cached(&path));
        // Even the HTTP client is not constructed when serving the local cache.
        assert!(service.client.lock().unwrap().is_none());
    }
    #[test]
    fn missing_and_corrupt_cache_use_fallback_without_network() {
        let directory = tempfile::tempdir().unwrap();
        let game = steam_game();
        let service = ArtworkService::default();
        let path = cache_path(directory.path(), game.id(), "cover");
        atomic_write(&path, b"corrupt").unwrap();
        atomic_write(&path.with_extension("miss"), b"unavailable").unwrap();
        assert!(
            service
                .get(directory.path(), &game, ArtworkKind::Cover, false)
                .unwrap()
                .path
                .is_none()
        );
    }

    #[test]
    fn cached_cover_is_used_when_hero_is_unavailable_offline() {
        let directory = tempfile::tempdir().unwrap();
        let game = steam_game();
        let cover = cache_path(directory.path(), game.id(), "cover");
        atomic_write(
            &cover,
            &normalize_image(&sample(), ArtworkKind::Cover).unwrap(),
        )
        .unwrap();
        atomic_write(
            &cache_path(directory.path(), game.id(), "hero").with_extension("miss"),
            b"unavailable",
        )
        .unwrap();
        let service = ArtworkService::default();
        assert_eq!(
            service
                .get(directory.path(), &game, ArtworkKind::Hero, false)
                .unwrap()
                .path,
            Some(cover.to_string_lossy().into_owned())
        );
        assert!(service.client.lock().unwrap().is_none());
    }

    #[test]
    #[ignore = "Uses the public Steam artwork CDN; run explicitly with network access"]
    fn live_steam_artwork() {
        let directory = tempfile::tempdir().unwrap();
        let game = steam_game();
        let service = ArtworkService::default();
        for kind in [ArtworkKind::Cover, ArtworkKind::Hero] {
            let result = service.get(directory.path(), &game, kind, true).unwrap();
            let path = result
                .path
                .expect("Steam artwork should download for Portal");
            assert!(valid_cached(Path::new(&path)));
        }
        // Fresh service serves the same images with no HTTP client, as on an offline restart.
        let offline = ArtworkService::default();
        assert!(
            offline
                .get(directory.path(), &game, ArtworkKind::Cover, false)
                .unwrap()
                .path
                .is_some()
        );
        assert!(offline.client.lock().unwrap().is_none());
    }
}
