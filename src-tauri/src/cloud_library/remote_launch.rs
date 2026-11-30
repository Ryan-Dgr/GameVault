use super::{Publisher, device, epic, persistence, steam};
use crate::{launching::LaunchTarget, low_ram, models::Preferences, tracking, updates};
use reqwest::{Method, blocking::RequestBuilder};
use serde::Deserialize;
use std::{
    ffi::c_void,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::Path,
    ptr::{from_mut, null_mut},
    thread,
    time::{Duration, Instant},
};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use uuid::{Uuid, Variant, Version};
use windows_sys::Win32::{
    Foundation::HANDLE,
    Security::{
        GetTokenInformation, IsWellKnownSid, TOKEN_ELEVATION, TOKEN_QUERY, TOKEN_USER,
        TokenElevation, TokenUser, WinLocalServiceSid, WinLocalSystemSid, WinNetworkServiceSid,
    },
    System::{
        RemoteDesktop::{
            ProcessIdToSessionId, WTS_SESSIONSTATE_LOCK, WTS_SESSIONSTATE_UNLOCK, WTSActive,
            WTSFreeMemory, WTSGetActiveConsoleSessionId, WTSINFOEXW, WTSQuerySessionInformationW,
            WTSSessionInfoEx,
        },
        StationsAndDesktops::{
            CloseDesktop, DESKTOP_READOBJECTS, GetProcessWindowStation, GetUserObjectInformationW,
            OpenInputDesktop, UOI_NAME,
        },
        Threading::{GetCurrentProcess, OpenProcessToken},
    },
};

const ROUTE: &str = "/v1/agent/launch";
const CLAIM_TIMEOUT: Duration = Duration::from_secs(3);
const OFFER_TIMEOUT: Duration = Duration::from_secs(10);
const MIN_POLL_INTERVAL: Duration = Duration::from_secs(2);

#[derive(Deserialize)]
struct Poll {
    command: Option<Command>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Command {
    id: String,
    device_id: String,
    game_id: String,
}

impl Command {
    fn platform(&self, expected_device: &str) -> Option<&str> {
        if self.device_id != expected_device
            || !Uuid::parse_str(&self.id).is_ok_and(|id| {
                id.get_version() == Some(Version::Random)
                    && id.get_variant() == Variant::RFC4122
                    && id.to_string() == self.id
            })
            || self.game_id.encode_utf16().count() > 800
        {
            return None;
        }
        let (platform, suffix) = self.game_id.split_once(':')?;
        (!suffix.is_empty()
            && matches!(platform, "steam" | "epic" | "manual")
            && !self
                .game_id
                .chars()
                .any(|ch| ch.is_control() || ch.is_whitespace()))
        .then_some(platform)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Session {
    Ready,
    Locked,
    Unavailable,
}

impl Session {
    fn header(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Locked => "locked",
            Self::Unavailable => "unavailable",
        }
    }
}

fn standard_user_token() -> bool {
    let mut token = null_mut();
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return false;
    }
    // OpenProcessToken returned an owned handle, closed by OwnedHandle.
    let token = unsafe { OwnedHandle::from_raw_handle(token) };
    let mut elevation = TOKEN_ELEVATION::default();
    let mut returned = 0;
    if unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenElevation,
            from_mut(&mut elevation).cast(),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut returned,
        )
    } == 0
        || elevation.TokenIsElevated != 0
    {
        return false;
    }

    // Space for the TOKEN_USER and its SID, aligned for the returned TOKEN_USER.
    let mut user = [0_usize; 32];
    if unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            user.as_mut_ptr().cast(),
            size_of_val(&user) as u32,
            &mut returned,
        )
    } == 0
        || returned < size_of::<TOKEN_USER>() as u32
    {
        return false;
    }
    let sid = unsafe { (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid };
    !sid.is_null()
        && [WinLocalSystemSid, WinLocalServiceSid, WinNetworkServiceSid]
            .iter()
            .all(|kind| unsafe { IsWellKnownSid(sid, *kind) } == 0)
}

fn process_session(pid: u32) -> Option<u32> {
    let mut session = 0;
    (unsafe { ProcessIdToSessionId(pid, &mut session) } != 0).then_some(session)
}

fn console_lock_state(session: u32) -> Session {
    let mut buffer = null_mut();
    let mut bytes = 0;
    if unsafe {
        WTSQuerySessionInformationW(
            null_mut(),
            session,
            WTSSessionInfoEx,
            &mut buffer,
            &mut bytes,
        )
    } == 0
        || buffer.is_null()
    {
        return Session::Unavailable;
    }
    let mut state = Session::Unavailable;
    if bytes >= size_of::<WTSINFOEXW>() as u32 {
        let info = unsafe { &*buffer.cast::<WTSINFOEXW>() };
        if info.Level == 1 {
            let data = unsafe { info.Data.WTSInfoExLevel1 };
            if data.SessionId == session && data.SessionState == WTSActive && data.UserName[0] != 0
            {
                state = match data.SessionFlags as u32 {
                    WTS_SESSIONSTATE_UNLOCK => Session::Ready,
                    WTS_SESSIONSTATE_LOCK => Session::Locked,
                    _ => Session::Unavailable,
                };
            }
        }
    }
    unsafe { WTSFreeMemory(buffer.cast()) };
    state
}

fn named_user_object(object: HANDLE, expected: &str) -> bool {
    if object.is_null() {
        return false;
    }
    let mut name = [0_u16; 32];
    let mut bytes = 0;
    if unsafe {
        GetUserObjectInformationW(
            object,
            UOI_NAME,
            name.as_mut_ptr().cast::<c_void>(),
            size_of_val(&name) as u32,
            &mut bytes,
        )
    } == 0
    {
        return false;
    }
    let Some(end) = name.iter().position(|character| *character == 0) else {
        return false;
    };
    name[..end].iter().copied().eq(expected.encode_utf16())
}

fn session() -> Session {
    let Some(console) = process_session(std::process::id()) else {
        return Session::Unavailable;
    };
    if console == 0
        || console != unsafe { WTSGetActiveConsoleSessionId() }
        || !standard_user_token()
        || !named_user_object(unsafe { GetProcessWindowStation() }, "WinSta0")
    {
        return Session::Unavailable;
    }
    let lock_state = console_lock_state(console);
    if lock_state != Session::Ready {
        return lock_state;
    }

    // OpenInputDesktop alone can return the reconnect target for a disconnected session.
    // Require the same active physical console both before and after the desktop check.
    let desktop = unsafe { OpenInputDesktop(0, 0, DESKTOP_READOBJECTS) };
    let default_desktop = named_user_object(desktop, "Default");
    if !desktop.is_null() {
        unsafe { CloseDesktop(desktop) };
    }
    if console != unsafe { WTSGetActiveConsoleSessionId() } {
        Session::Unavailable
    } else if default_desktop {
        Session::Ready
    } else {
        Session::Locked
    }
}

fn local_target(directory: &Path, platform: &str, id: &str) -> Result<LaunchTarget, &'static str> {
    let games = match platform {
        "steam" => steam::scan().games,
        "epic" => epic::scan(&epic::manifest_directory()).games,
        "manual" => {
            persistence::load(&directory.join("manual-games.json")).map_err(|_| "failed")?
        }
        _ => return Err("notInstalled"),
    };
    let game = games
        .iter()
        .find(|game| game.id() == id && !updates::is_tool(game))
        .ok_or("notInstalled")?;
    if !super::entry(game, None).installed {
        return Err("notInstalled");
    }
    let target = LaunchTarget::resolve(game).map_err(|_| "failed")?;
    if let (Ok(matcher), Some(session)) = (
        low_ram::matcher(game, &Preferences::default()),
        process_session(std::process::id()),
    ) {
        let mut system = System::new();
        let kind = ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet);
        system.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
        if system.processes().iter().any(|(pid, process)| {
            process
                .exe()
                .is_some_and(|path| tracking::matches(&matcher, path))
                && process_session(pid.as_u32()) == Some(session)
        }) {
            return Err("alreadyRunning");
        }
    }
    Ok(target)
}

struct Watcher<'a> {
    publisher: &'a Publisher,
    run: String,
    device: String,
    directory: &'a Path,
}

impl Watcher<'_> {
    fn request(&self, method: Method) -> Result<RequestBuilder, String> {
        Ok(self
            .publisher
            .request_builder(method, ROUTE)?
            .header("GameVault-Publisher-Run", &self.run)
            .header("GameVault-Device-Id", &self.device))
    }

    fn report(&self, id: &str, result: &str) -> Result<bool, String> {
        #[derive(Deserialize)]
        struct Reply {
            accepted: bool,
        }

        let request = self
            .request(Method::POST)?
            .timeout(CLAIM_TIMEOUT)
            .header("GameVault-Launch-Id", id)
            .header("GameVault-Launch-Result", result);
        Ok(Publisher::read_response::<Reply>(request)?.accepted)
    }

    fn poll(&self) -> Result<(), String> {
        let request = self
            .request(Method::GET)?
            .timeout(Duration::from_secs(27))
            .header("GameVault-Session", session().header());
        if let Some(command) = Publisher::read_response::<Poll>(request)?.command {
            self.handle(command);
        }
        Ok(())
    }

    fn handle(&self, command: Command) {
        let received = Instant::now();
        let Some(platform) = command.platform(&self.device) else {
            return;
        };
        if session() != Session::Ready {
            return;
        }
        let target = local_target(self.directory, platform, &command.game_id);
        if received.elapsed() >= OFFER_TIMEOUT || session() != Session::Ready {
            return;
        }
        let claim = Instant::now();
        // Never retry an ambiguous claim. A response must arrive inside the local budget.
        if !matches!(self.report(&command.id, "claim"), Ok(true)) {
            return;
        }
        let result = if session() != Session::Ready {
            "locked"
        } else if claim.elapsed() >= CLAIM_TIMEOUT || received.elapsed() >= OFFER_TIMEOUT {
            "failed"
        } else {
            match target {
                Ok(target) => {
                    match target.dispatch(|url| tauri_plugin_opener::open_url(url, None::<&str>)) {
                        Ok(()) => "complete",
                        Err(_) => "failed",
                    }
                }
                Err(result) => result,
            }
        };
        let _ = self.report(&command.id, result);
    }
}

pub(super) fn watch(publisher: &Publisher, directory: &Path) {
    let Ok(device) = device::load_or_create(directory) else {
        return;
    };
    let watcher = Watcher {
        publisher,
        run: Uuid::new_v4().to_string(),
        device: device.to_ascii_lowercase(),
        directory,
    };
    let mut retry = 5;
    loop {
        let started = Instant::now();
        if watcher.poll().is_ok() {
            retry = 5;
            thread::sleep(MIN_POLL_INTERVAL.saturating_sub(started.elapsed()));
        } else {
            thread::sleep(Duration::from_secs(retry));
            retry = (retry * 2).min(60);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_requires_enrolled_device_canonical_uuid_and_exact_game_identity() {
        let device = Uuid::new_v4().to_string();
        let mut command = Command {
            id: Uuid::new_v4().to_string(),
            device_id: device.clone(),
            game_id: "epic:::local".into(),
        };
        assert_eq!(command.platform(&device), Some("epic"));
        assert!(command.platform("other-device").is_none());
        command.game_id = "shell:calc.exe".into();
        assert!(command.platform(&device).is_none());
        command.game_id = "manual:one two".into();
        assert!(command.platform(&device).is_none());
        command.game_id = "steam:42".into();
        command.id = "00000000-0000-4000-0000-000000000000".into();
        assert!(command.platform(&device).is_none());
    }

    #[test]
    fn rejects_command_fields_that_could_supply_a_path_or_arguments() {
        let command =
            r#"{"id":"id","deviceId":"device","gameId":"manual:1","arguments":["remote"]}"#;
        assert!(serde_json::from_str::<Command>(command).is_err());
    }

    #[test]
    fn resolves_only_an_installed_saved_manual_id_without_dispatch() {
        let directory = tempfile::tempdir().unwrap();
        let executable = directory.path().join("fixture.exe");
        let manual_file = directory.path().join("manual-games.json");
        persistence::save(
            &manual_file,
            &[crate::models::Game::Manual {
                id: "manual:existing".into(),
                name: "Fixture".into(),
                executable_path: executable.to_string_lossy().into_owned(),
            }],
        )
        .unwrap();
        assert_eq!(
            local_target(directory.path(), "manual", "manual:existing").err(),
            Some("notInstalled")
        );
        std::fs::write(executable, []).unwrap();
        assert_eq!(
            local_target(directory.path(), "manual", "manual:unknown").err(),
            Some("notInstalled")
        );
        assert!(local_target(directory.path(), "manual", "manual:existing").is_ok());
    }

    #[test]
    fn recognizes_a_matching_manual_process_in_the_same_session_without_dispatch() {
        let directory = tempfile::tempdir().unwrap();
        let executable = std::env::current_exe().unwrap();
        persistence::save(
            &directory.path().join("manual-games.json"),
            &[crate::models::Game::Manual {
                id: "manual:running".into(),
                name: "Running fixture".into(),
                executable_path: executable.to_string_lossy().into_owned(),
            }],
        )
        .unwrap();
        assert_eq!(
            local_target(directory.path(), "manual", "manual:running").err(),
            Some("alreadyRunning")
        );
    }
}
