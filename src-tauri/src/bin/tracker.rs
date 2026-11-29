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
    if let Err(error) = tracking::run(&path) {
        let _ = std::fs::write(path.with_extension("error"), error);
    }
}
