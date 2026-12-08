//! Standalone, session-scoped tracker. Never opens a launcher, game, tray, or WebView.
use crate::{
    database,
    session::{ProcessMatch, SessionJob, TelemetrySample, now},
    telemetry,
};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

const DETECTION_WINDOW: Duration = Duration::from_secs(120);
const LAUNCHER_DETECTION_CAP: Duration = Duration::from_secs(600);
const END_GRACE_SECONDS: u64 = 12;
const MAX_SESSION_SECONDS: u64 = 24 * 60 * 60;
pub(crate) type ProcessKey = (u32, u64);

fn ignored_executable(path: &Path) -> bool {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    [
        "steam.exe",
        "epicgameslauncher.exe",
        "gamevault.exe",
        "gamevault-tracker.exe",
    ]
    .contains(&name.as_str())
        || ["_eac.exe", "_eac_eos.exe", "_be.exe"]
            .iter()
            .any(|suffix| name.ends_with(suffix))
        || [
            "launcher",
            "bootstrap",
            "crash",
            "anticheat",
            "anti-cheat",
            "battleye",
            "uninstall",
            "setup",
            "prereq",
            "redist",
            "cef",
        ]
        .iter()
        .any(|part| name.contains(part))
}
fn normalized(path: &Path) -> String {
    path.to_string_lossy()
        .trim_start_matches(r"\\?\")
        .replace('/', "\\")
        .to_lowercase()
}
pub fn matches(matcher: &ProcessMatch, path: &Path) -> bool {
    match matcher {
        ProcessMatch::Exact(expected) => normalized(path) == normalized(Path::new(expected)),
        ProcessMatch::Directory(root) => {
            !ignored_executable(path)
                && normalized(path).starts_with(
                    &(normalized(Path::new(root))
                        .trim_end_matches('\\')
                        .to_owned()
                        + "\\"),
                )
        }
    }
}

pub(crate) fn launcher_name(platform: &str) -> Option<&'static str> {
    match platform {
        "steam" => Some("steam.exe"),
        "epic" => Some("EpicGamesLauncher.exe"),
        _ => None,
    }
}

// Takes an elapsed monotonic duration so tests can advance the clock without sleeping.
pub(crate) fn detection_expired(elapsed: Duration, launcher_running: bool) -> bool {
    elapsed >= LAUNCHER_DETECTION_CAP || (elapsed >= DETECTION_WINDOW && !launcher_running)
}
pub(crate) fn refresh(system: &mut System) {
    let kind = ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet);
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
}
pub(crate) fn candidate_keys(
    system: &System,
    matcher: &ProcessMatch,
    excluded: &HashSet<ProcessKey>,
) -> HashSet<ProcessKey> {
    system
        .processes()
        .iter()
        .filter_map(|(pid, process)| {
            let key = (pid.as_u32(), process.start_time());
            (key.1 != 0
                && !excluded.contains(&key)
                && process.exe().is_some_and(|path| matches(matcher, path)))
            .then_some(key)
        })
        .collect()
}

fn observe_continuity(
    previous: &mut HashMap<ProcessKey, f64>,
    candidates: &HashSet<ProcessKey>,
    timestamp: f64,
) -> Option<f64> {
    let first = candidates
        .iter()
        .filter_map(|key| previous.get(key).copied())
        .reduce(f64::min);
    previous.retain(|key, _| candidates.contains(key));
    for &key in candidates {
        previous.insert(key, timestamp);
    }
    first
}

#[derive(Default)]
struct Summary {
    cpu: f64,
    cpu_count: u64,
    ram: Option<f64>,
    gpu: f64,
    gpu_count: u64,
}
impl Summary {
    fn add(&mut self, sample: &TelemetrySample) {
        if let Some(cpu) = sample.game_cpu_percent {
            self.cpu += cpu;
            self.cpu_count += 1;
        }
        if let Some(ram) = sample.game_ram_bytes {
            self.ram = Some(self.ram.unwrap_or(0.0).max(ram));
        }
        if let Some(gpu) = sample.gpu_percent {
            self.gpu += gpu;
            self.gpu_count += 1;
        }
    }
}

pub fn run(job_path: &Path, consent_pending: impl Fn() -> bool) -> Result<(), String> {
    let bytes = fs::read(job_path).map_err(|e| e.to_string())?;
    if bytes.len() > 65536 {
        return Err("Tracking job is too large".into());
    }
    let job: SessionJob = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if uuid::Uuid::parse_str(&job.id).is_err()
        || job_path.file_stem().unwrap_or_default() != std::ffi::OsStr::new(&job.id)
    {
        return Err("Invalid tracking job identity".into());
    }
    let directory = job_path.parent().ok_or("Invalid tracking directory")?;
    let parent = directory.parent().ok_or("Invalid data directory")?;
    let mut db = database::open(&parent.join("statistics.sqlite3"))?;
    let device_id = crate::device::load_or_create(parent)?;
    let mut system = System::new();
    refresh(&mut system);
    let helper_pid = std::process::id();
    let helper_started = system
        .process(Pid::from_u32(helper_pid))
        .ok_or("Could not identify tracker process")?
        .start_time();
    if helper_started == 0 {
        return Err("Could not identify tracker start time".into());
    }
    database::reserve(
        &mut db,
        &job,
        directory,
        &device_id,
        helper_pid,
        helper_started,
    )?;
    let result = track_reserved(job_path, &job, &mut db, &mut system, consent_pending);
    if let Err(error) = result {
        return match database::interrupt_with_error(&db, &job.id, &error) {
            Ok(()) => Err(error),
            Err(finish_error) => Err(format!(
                "{error}; could not close interrupted session: {finish_error}"
            )),
        };
    }
    cleanup(job_path);
    Ok(())
}

fn track_reserved(
    job_path: &Path,
    job: &SessionJob,
    db: &mut rusqlite::Connection,
    system: &mut System,
    consent_pending: impl Fn() -> bool,
) -> Result<(), String> {
    let excluded: HashSet<_> = system
        .processes()
        .iter()
        .map(|(pid, p)| (pid.as_u32(), p.start_time()))
        .collect();
    fs::write(job_path.with_extension("ready"), b"ready").map_err(|e| e.to_string())?;
    let handshake = Instant::now();
    while !job_path.with_extension("armed").exists() {
        if job_path.with_extension("abort").exists()
            || (handshake.elapsed() > Duration::from_secs(15) && !consent_pending())
        {
            database::finish(db, &job.id, "handoffFailed", None, None, None)?;
            return Ok(());
        }
        thread::sleep(Duration::from_millis(100));
    }
    drop(consent_pending);
    let detection = Instant::now();
    let launcher = launcher_name(&job.platform);
    let interval = Duration::from_secs(u64::from(job.interval_secs.clamp(1, 10)));
    let mut previous = HashMap::new();
    let mut started = None;
    let mut last_seen = now();
    let mut last_tick = Instant::now();
    let mut absent_since = None;
    let mut completed = false;
    let mut observed_seconds = 0.0;
    let mut batch = Vec::new();
    let mut summary = Summary::default();
    let mut warmed = false;
    let mut last_flush = Instant::now();
    let mut gpu = None;
    let mut gpu_attempted = false;
    loop {
        if job_path.with_extension("abort").exists() {
            break;
        }
        refresh(system);
        let timestamp = now();
        let tick = Instant::now();
        let elapsed = tick.duration_since(last_tick).as_secs_f64();
        last_tick = tick;
        let was_waiting = started.is_none();
        if was_waiting {
            if !database::is_pending(db, &job.id)? {
                return Ok(());
            }
            let waiting = tick.duration_since(detection);
            let launcher_running = waiting >= DETECTION_WINDOW
                && launcher.is_some_and(|name| {
                    system
                        .processes()
                        .values()
                        .any(|process| process.name().eq_ignore_ascii_case(name))
                });
            if detection_expired(waiting, launcher_running) {
                return database::finish(db, &job.id, "notDetected", None, None, None);
            }
        }
        let candidates = candidate_keys(system, &job.matcher, &excluded);

        // End grace allows a new match, but never bridges an unobserved interval.
        if absent_since.is_some_and(|absent: Instant| {
            absent.elapsed() >= Duration::from_secs(END_GRACE_SECONDS)
        }) {
            completed = true;
            break;
        }
        if elapsed >= interval.as_secs_f64() * 3.0 {
            previous.clear();
        }
        let observed = observe_continuity(&mut previous, &candidates, timestamp);
        if let Some(observed) = observed {
            let start = *started.get_or_insert(observed);
            observed_seconds += elapsed;
            last_seen = timestamp;
            absent_since = None;
            if job.telemetry {
                let pids: Vec<_> = candidates
                    .iter()
                    .map(|(pid, _)| Pid::from_u32(*pid))
                    .collect();
                let mut sample = telemetry::sample(system, &pids, warmed);
                if !gpu_attempted {
                    gpu = crate::gpu::GpuCounters::new();
                    gpu_attempted = true;
                }
                if let Some(counters) = gpu.as_mut() {
                    (sample.gpu_percent, sample.gpu_memory_bytes) =
                        counters.sample(&pids.iter().map(|pid| pid.as_u32()).collect::<Vec<_>>());
                }
                warmed = true;
                summary.add(&sample);
                batch.push(sample);
            }
            if was_waiting || last_flush.elapsed() > Duration::from_secs(15) {
                if !database::checkpoint(db, &job.id, start, last_seen, observed_seconds, &batch)? {
                    return Ok(());
                }
                batch.clear();
                last_flush = Instant::now();
            }
        } else if started.is_some() {
            absent_since.get_or_insert(tick);
        }
        if detection.elapsed() >= Duration::from_secs(MAX_SESSION_SECONDS) {
            break;
        }
        thread::sleep(interval);
    }
    if let Some(start) = started
        && !database::checkpoint(db, &job.id, start, last_seen, observed_seconds, &batch)?
    {
        return Ok(());
    }
    let status = if completed {
        "completed"
    } else {
        "interrupted"
    };
    database::finish(
        db,
        &job.id,
        status,
        (summary.cpu_count > 0).then(|| summary.cpu / summary.cpu_count as f64),
        summary.ram,
        (summary.gpu_count > 0).then(|| summary.gpu / summary.gpu_count as f64),
    )
}
fn cleanup(path: &Path) {
    for extension in ["json", "ready", "armed", "abort"] {
        let _ = fs::remove_file(path.with_extension(extension));
    }
}

pub fn job_directory(data: &Path) -> PathBuf {
    data.join("tracking")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detection_requires_the_same_process_in_consecutive_observations() {
        let mut previous = HashMap::new();
        let boot = HashSet::from([(10, 100)]);
        let game = HashSet::from([(20, 200)]);
        assert_eq!(observe_continuity(&mut previous, &boot, 1.0), None);
        assert_eq!(observe_continuity(&mut previous, &game, 3.0), None);
        assert_eq!(observe_continuity(&mut previous, &game, 5.0), Some(3.0));
        assert_eq!(
            observe_continuity(&mut previous, &HashSet::new(), 7.0),
            None
        );
        assert_eq!(observe_continuity(&mut previous, &game, 9.0), None);
    }

    #[test]
    fn overlapping_game_processes_continue_but_pid_reuse_does_not() {
        let mut previous = HashMap::new();
        let first = (10, 100);
        let second = (20, 200);
        let reused = (20, 202);
        assert_eq!(
            observe_continuity(&mut previous, &HashSet::from([first]), 1.0),
            None
        );
        assert_eq!(
            observe_continuity(&mut previous, &HashSet::from([first, second]), 3.0),
            Some(1.0)
        );
        assert_eq!(
            observe_continuity(&mut previous, &HashSet::from([second]), 5.0),
            Some(3.0)
        );
        assert_eq!(
            observe_continuity(&mut previous, &HashSet::from([reused]), 7.0),
            None
        );
        assert_eq!(
            observe_continuity(&mut previous, &HashSet::from([reused]), 9.0),
            Some(7.0)
        );
    }
    #[test]
    fn match_does_not_count_launchers_or_neighbor_directories() {
        let matcher = ProcessMatch::Directory(r"C:\Games\One".into());
        assert!(matches(&matcher, Path::new(r"C:\Games\One\bin\Game.exe")));
        assert!(!matches(&matcher, Path::new(r"C:\Games\OneMore\Game.exe")));
        assert!(!matches(&matcher, Path::new(r"C:\Games\One\Launcher.exe")));
        for name in [
            "FortniteClient-Win64-Shipping_EAC_EOS.exe",
            "Game_EAC.exe",
            "Game_BE.exe",
            "BEService_BattlEye.exe",
            "EasyAntiCheat_EOS.exe",
        ] {
            assert!(!matches(&matcher, &Path::new(r"C:\Games\One").join(name)));
        }
        assert!(matches(
            &matcher,
            Path::new(r"C:\Games\One\FortniteClient-Win64-Shipping.exe")
        ));
        assert!(matches(
            &ProcessMatch::Exact(r"C:\Games\One\SomethingLauncher.exe".into()),
            Path::new(r"c:\games\one\somethinglauncher.exe")
        ));
        assert!(matches(
            &ProcessMatch::Exact(r"C:\Games\One\Game.exe".into()),
            Path::new(r"c:\games\one\game.EXE")
        ));
    }

    #[test]
    fn slow_platform_starts_require_two_observations_and_respect_the_cap() {
        let elapsed = Duration::from_secs;
        assert_eq!(launcher_name("steam"), Some("steam.exe"));
        assert_eq!(launcher_name("epic"), Some("EpicGamesLauncher.exe"));
        assert_eq!(launcher_name("manual"), None);
        assert!(!detection_expired(elapsed(119), false));
        assert!(detection_expired(elapsed(120), false));
        let mut previous = HashMap::new();
        let game = HashSet::from([(40, 200)]);
        for (seconds, expected) in [(240, None), (242, Some(240.0))] {
            assert!(!detection_expired(elapsed(seconds), true));
            assert_eq!(
                observe_continuity(&mut previous, &game, f64::from(seconds as u32)),
                expected
            );
        }
        assert!(detection_expired(elapsed(242), false));
        assert!(!detection_expired(elapsed(599), true));
        assert!(detection_expired(elapsed(600), true));
    }
}
