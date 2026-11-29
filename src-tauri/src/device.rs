use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{ErrorKind, Write},
    path::Path,
};
use uuid::Uuid;

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Device {
    device_id: String,
}

pub fn load_or_create(directory: &Path) -> Result<String, String> {
    let path = directory.join("device.json");
    match fs::read(&path) {
        Ok(bytes) => return read(&bytes),
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(format!("Could not read device.json: {error}")),
    }
    fs::create_dir_all(directory).map_err(|error| error.to_string())?;
    let device = Device {
        device_id: Uuid::new_v4().to_string(),
    };
    let bytes = serde_json::to_vec_pretty(&device).map_err(|error| error.to_string())?;
    let mut temp = tempfile::NamedTempFile::new_in(directory).map_err(|error| error.to_string())?;
    temp.write_all(&bytes)
        .and_then(|()| temp.as_file().sync_all())
        .map_err(|error| error.to_string())?;
    match temp.persist_noclobber(&path) {
        Ok(_) => Ok(device.device_id),
        Err(error) if error.error.kind() == ErrorKind::AlreadyExists => {
            read(&fs::read(&path).map_err(|error| error.to_string())?)
        }
        Err(error) => Err(format!("Could not save device.json: {error}")),
    }
}

fn read(bytes: &[u8]) -> Result<String, String> {
    let valid = serde_json::from_slice::<Device>(bytes)
        .ok()
        .filter(|device| {
            Uuid::parse_str(&device.device_id)
                .is_ok_and(|id| id.get_version() == Some(uuid::Version::Random))
        });
    valid
        .map(|device| device.device_id)
        .ok_or_else(|| "Device ID is invalid. The existing device.json was preserved.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concurrent_first_reads_share_one_id_and_preserve_invalid_files() {
        let data = tempfile::tempdir().unwrap();
        let left = std::thread::scope(|scope| {
            let other = scope.spawn(|| load_or_create(data.path()).unwrap());
            let id = load_or_create(data.path()).unwrap();
            assert_eq!(id, other.join().unwrap());
            id
        });
        assert_eq!(load_or_create(data.path()).unwrap(), left);
        let path = data.path().join("device.json");
        fs::write(&path, "invalid").unwrap();
        assert!(load_or_create(data.path()).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "invalid");
    }
}
