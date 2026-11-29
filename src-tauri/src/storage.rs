use serde::Serialize;
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
#[derive(Default)]
pub struct StorageState {
    pub busy: AtomicBool,
    pub cancel: Arc<AtomicBool>,
}
#[derive(Clone, Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct StorageMeasurement {
    pub game_id: String,
    pub root: String,
    pub bytes: f64,
    pub measured_at: f64,
    pub skipped: u32,
    pub partial: bool,
    pub stale: bool,
}

fn reparse(metadata: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    metadata.file_type().is_symlink()
}
pub fn measure(id: &str, root: &Path, cancel: &AtomicBool) -> Result<StorageMeasurement, String> {
    if reparse(&std::fs::symlink_metadata(root).map_err(|e| e.to_string())?) {
        return Err(
            "Root is a symbolic link or junction; choose the physical installation directory"
                .into(),
        );
    }
    let mut pending = vec![root.to_owned()];
    let mut bytes = 0_u64;
    let mut skipped = 0_u32;
    let mut visited = 0_u64;
    while let Some(directory) = pending.pop() {
        if cancel.load(Ordering::Relaxed) {
            return Err("Storage scan cancelled; previous measurement was preserved".into());
        }
        let entries = match std::fs::read_dir(directory) {
            Ok(e) => e,
            Err(_) => {
                skipped = skipped.saturating_add(1);
                continue;
            }
        };
        for entry in entries {
            if cancel.load(Ordering::Relaxed) {
                return Err("Storage scan cancelled; previous measurement was preserved".into());
            }
            visited += 1;
            if visited > 2_000_000 {
                return Err("Scan stopped at the two-million-entry safety limit".into());
            }
            let entry = match entry {
                Ok(e) => e,
                Err(_) => {
                    skipped = skipped.saturating_add(1);
                    continue;
                }
            };
            let metadata = match std::fs::symlink_metadata(entry.path()) {
                Ok(m) => m,
                Err(_) => {
                    skipped = skipped.saturating_add(1);
                    continue;
                }
            };
            if reparse(&metadata) {
                skipped = skipped.saturating_add(1);
                continue;
            }
            if metadata.is_dir() {
                pending.push(entry.path());
            } else if metadata.is_file() {
                bytes = bytes.saturating_add(metadata.len());
            }
        }
    }
    Ok(StorageMeasurement {
        game_id: id.into(),
        root: root.to_string_lossy().into_owned(),
        bytes: bytes as f64,
        measured_at: crate::session::now(),
        skipped,
        partial: skipped > 0,
        stale: false,
    })
}
pub fn root(game: &crate::models::Game) -> Result<PathBuf, String> {
    let root = match game {
        crate::models::Game::Steam { install_path, .. }
        | crate::models::Game::Epic { install_path, .. } => PathBuf::from(install_path),
        crate::models::Game::Manual {
            executable_path, ..
        } => Path::new(executable_path)
            .parent()
            .ok_or("No executable directory")?
            .to_owned(),
    };
    // Do not canonicalize before the scan: that would hide a root junction.
    if !root.is_absolute() || !root.is_dir() {
        return Err("Installation directory is unavailable".into());
    }
    Ok(root)
}
pub fn save(
    db: &rusqlite::Connection,
    value: &StorageMeasurement,
    revision: &str,
) -> Result<(), String> {
    db.execute("INSERT INTO storage(game_id,root,bytes,measured_at,skipped,partial,revision) VALUES(?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(game_id) DO UPDATE SET root=excluded.root,bytes=excluded.bytes,measured_at=excluded.measured_at,skipped=excluded.skipped,partial=excluded.partial,revision=excluded.revision",rusqlite::params![value.game_id,value.root,value.bytes,value.measured_at,value.skipped,value.partial,revision]).map_err(|e|e.to_string())?;
    Ok(())
}
pub fn cached(
    db: &rusqlite::Connection,
    revisions: &std::collections::BTreeMap<String, String>,
) -> Result<Vec<StorageMeasurement>, String> {
    db.prepare("SELECT game_id,root,bytes,measured_at,skipped,partial,revision FROM storage")
        .and_then(|mut q| {
            q.query_map([], |r| {
                let id: String = r.get(0)?;
                let revision: String = r.get(6)?;
                Ok(StorageMeasurement {
                    stale: revisions.get(&id) != Some(&revision),
                    game_id: id,
                    root: r.get(1)?,
                    bytes: r.get(2)?,
                    measured_at: r.get(3)?,
                    skipped: r.get(4)?,
                    partial: r.get(5)?,
                })
            })?
            .collect()
        })
        .map_err(|e| e.to_string())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn measurement_and_cancellation() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("file"), vec![0; 17]).unwrap();
        let cancel = AtomicBool::new(false);
        assert_eq!(measure("g", dir.path(), &cancel).unwrap().bytes, 17.0);
        cancel.store(true, Ordering::Relaxed);
        assert!(measure("g", dir.path(), &cancel).is_err());
    }
    #[cfg(windows)]
    #[test]
    fn does_not_follow_junctions() {
        let dir = tempfile::tempdir().unwrap();
        let external = tempfile::tempdir().unwrap();
        std::fs::write(external.path().join("outside"), vec![0; 50]).unwrap();
        let link = dir.path().join("junction");
        let status = std::process::Command::new("cmd.exe")
            .args(["/c", "mklink", "/J"])
            .arg(&link)
            .arg(external.path())
            .output()
            .unwrap();
        assert!(
            status.status.success(),
            "junction creation failed: {} {}",
            String::from_utf8_lossy(&status.stdout),
            String::from_utf8_lossy(&status.stderr)
        );
        let measured = measure("g", dir.path(), &AtomicBool::new(false)).unwrap();
        assert_eq!(measured.bytes, 0.0);
        assert_eq!(measured.skipped, 1);
        std::fs::remove_dir(link).unwrap();
    }
}
