#![cfg_attr(windows, windows_subsystem = "windows")]
#[path = "../database.rs"]
pub mod database;
#[path = "../device.rs"]
pub mod device;
#[path = "../gpu.rs"]
pub mod gpu;
#[path = "../session.rs"]
pub mod session;
#[path = "../telemetry.rs"]
pub mod telemetry;
#[path = "../tracking.rs"]
pub mod tracking;

fn main() {
    let mut args = std::env::args_os().skip(1);
    let operation = args.next();
    if operation.as_deref() == Some(std::ffi::OsStr::new("--report")) {
        if let Some(path) = args.next().map(std::path::PathBuf::from)
            && let Ok(db) = database::open(&path)
            && let Ok(report) = database::report(&db)
            && let Ok(bytes) = serde_json::to_vec_pretty(&report)
        {
            let _ = std::fs::write(path.with_file_name("report.json"), bytes);
        }
        return;
    }
    if operation.as_deref() != Some(std::ffi::OsStr::new("--job")) {
        return;
    }
    let Some(path) = args.next().map(std::path::PathBuf::from) else {
        return;
    };
    let result = if let Some(launcher) = args.next() {
        wait_for_consent(&path, &launcher)
    } else {
        tracking::run(&path, || false)
    };
    if let Err(error) = result {
        let _ = std::fs::write(path.with_extension("error"), error);
    }
}

#[cfg(windows)]
fn wait_for_consent(path: &std::path::Path, launcher: &std::ffi::OsStr) -> Result<(), String> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::{
        Foundation::WAIT_TIMEOUT,
        System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
    };
    let pid = launcher
        .to_str()
        .and_then(|value| value.parse::<u32>().ok())
        .ok_or("Invalid GameVault process ID.")?;
    let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
    if handle.is_null() {
        return Err("The tracker could not observe GameVault during Windows consent.".into());
    }
    let launcher = unsafe { OwnedHandle::from_raw_handle(handle) };
    tracking::run(path, move || unsafe {
        WaitForSingleObject(launcher.as_raw_handle(), 0) == WAIT_TIMEOUT
    })
}

#[cfg(not(windows))]
fn wait_for_consent(_path: &std::path::Path, _launcher: &std::ffi::OsStr) -> Result<(), String> {
    Err("Shortcut launch requires Windows.".into())
}
