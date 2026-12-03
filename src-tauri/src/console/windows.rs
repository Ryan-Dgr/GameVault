use super::{Console, GameAction};
use crate::{
    launching,
    low_ram::{self, LaunchOutcome},
    models::{Game, Preferences},
    session::ProcessMatch,
    tracking::{self, ProcessKey},
};
use std::{
    collections::HashSet,
    ffi::OsString,
    os::windows::{ffi::OsStringExt, process::CommandExt},
    path::PathBuf,
    process::Command,
    sync::mpsc,
    time::{Duration, Instant},
};
use sysinfo::{Pid, System};
use tauri::{Manager, WebviewWindow};
use windows_sys::{
    Win32::{
        Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM},
        System::{
            RemoteDesktop::ProcessIdToSessionId, SystemInformation::GetSystemDirectoryW,
            Threading::CreateMutexW,
        },
        UI::{
            Input::XboxController::{
                XINPUT_GAMEPAD_LEFT_THUMB, XINPUT_GAMEPAD_RIGHT_THUMB, XINPUT_STATE, XInputGetState,
            },
            WindowsAndMessaging::{
                EnumWindows, GW_OWNER, GetForegroundWindow, GetWindow, GetWindowTextLengthW,
                GetWindowThreadProcessId, IsIconic, IsWindowVisible, PostMessageW, SW_RESTORE,
                SetForegroundWindow, ShowWindowAsync, WM_CLOSE,
            },
        },
    },
    core::BOOL,
};

pub(crate) struct Instance(HANDLE);

impl Instance {
    pub(super) fn acquire() -> Result<Option<Self>, String> {
        let name: Vec<_> = "Local\\GameVault.ConsoleMode"
            .encode_utf16()
            .chain([0])
            .collect();
        unsafe {
            let handle = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
            let error = GetLastError();
            if handle.is_null() {
                return Err(format!("Could not start GameVault Console ({error})."));
            }
            let instance = Self(handle);
            Ok((error != ERROR_ALREADY_EXISTS).then_some(instance))
        }
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

pub(super) fn shutdown() -> Result<(), String> {
    let mut buffer = [0; 32768];
    let length = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    if length == 0 || length >= buffer.len() {
        return Err("Windows system directory unavailable.".into());
    }
    let path = PathBuf::from(OsString::from_wide(&buffer[..length])).join("shutdown.exe");
    let status = Command::new(path)
        .args(["/s", "/t", "0"])
        .creation_flags(0x08000000)
        .status()
        .map_err(|error| error.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("Windows rejected shutdown ({status})."))
    }
}

fn process_session(pid: u32) -> Option<u32> {
    let mut session = 0;
    (unsafe { ProcessIdToSessionId(pid, &mut session) } != 0).then_some(session)
}

pub(super) fn launch(
    console: &Console,
    app: &tauri::AppHandle,
    game: &Game,
    preferences: &Preferences,
) -> Result<LaunchOutcome, String> {
    {
        let session = console
            .state
            .lock()
            .map_err(|_| "Console state unavailable.")?;
        if session.actions.is_some() || session.shutting_down || session.exiting {
            return Err("Wait for the current game to exit before launching another.".into());
        }
    }
    let main = app
        .get_webview_window("main")
        .ok_or("Console window unavailable.")?;
    let session_id = process_session(std::process::id()).ok_or("Windows session unavailable.")?;
    let matcher = low_ram::matcher(game, preferences)?;
    let launcher = tracking::launcher_name(game.platform());
    let mut system = System::new();
    tracking::refresh(&mut system);
    let baseline = tracking::candidate_keys(&system, &matcher, &HashSet::new());
    if baseline
        .iter()
        .any(|(pid, _)| process_session(*pid) == Some(session_id))
    {
        return Err("A matching game process is already open. Exit it before starting this game from Console Mode.".into());
    }

    let (sender, actions) = mpsc::sync_channel(1);
    let (begin, start) = mpsc::channel();
    let mut monitor = Monitor {
        main,
        session_id,
        matcher,
        launcher,
        system,
        baseline,
    };
    std::thread::Builder::new()
        .name("gamevault-console".into())
        .spawn(move || {
            if start.recv().is_ok() {
                monitor.run(actions);
            }
        })
        .map_err(|error| format!("Could not start the Console game monitor: {error}"))?;

    launching::launch(app, game)?;
    console.publish(app, |session| {
        session.status.game_id = Some(game.id().into());
        session.status.game_name = Some(game.name().into());
        session.status.launch_id = session.status.revision + 1;
        session.status.notice = None;
        session.actions = Some(sender);
    });
    let _ = begin.send(());
    Ok(LaunchOutcome {
        will_close: false,
        tracking: false,
        left_fullscreen: false,
        message: "Waiting for the game to open.".into(),
    })
}

struct Monitor {
    main: WebviewWindow,
    session_id: u32,
    matcher: ProcessMatch,
    launcher: Option<&'static str>,
    system: System,
    baseline: HashSet<ProcessKey>,
}

impl Monitor {
    fn candidates(&mut self) -> HashSet<ProcessKey> {
        tracking::refresh(&mut self.system);
        let mut candidates = tracking::candidate_keys(&self.system, &self.matcher, &self.baseline);
        candidates.retain(|(pid, _)| process_session(*pid) == Some(self.session_id));
        candidates
    }

    fn run(&mut self, actions: mpsc::Receiver<GameAction>) {
        use super::{Lifecycle, Observation, Shortcut};
        let started = Instant::now();
        let mut next_scan = started;
        let mut lifecycle = Lifecycle::default();
        let mut candidates = HashSet::new();
        let mut shortcuts = [Shortcut::default(); 4];
        let mut handed_off = false;
        let mut preferred = None;
        let notice = loop {
            let now = Instant::now();
            if now >= next_scan {
                let current = self.candidates();
                candidates = current.intersection(&lifecycle.previous).copied().collect();
                match lifecycle.observe(&current, started.elapsed()) {
                    Observation::Started => self.publish(|status| status.running = true),
                    Observation::Exited => break None,
                    Observation::Waiting => {
                        let launcher_running = self.launcher.is_some_and(|name| {
                            self.system
                                .processes()
                                .values()
                                .any(|process| process.name().eq_ignore_ascii_case(name))
                        });
                        if tracking::detection_expired(started.elapsed(), launcher_running) {
                            break Some(
                                "No game process detected. If the launcher opened, exit the game there before trying again. Check the process match in Desktop settings.",
                            );
                        }
                    }
                    Observation::Running => {}
                }
                if lifecycle.running
                    && !handed_off
                    && let Some(game) = game_window(&candidates, None)
                    && (game.handle == unsafe { GetForegroundWindow() }
                        || (window_pid(unsafe { GetForegroundWindow() }) == std::process::id()
                            && activate(game.handle)))
                {
                    handed_off = true;
                    preferred = Some(game);
                    let _ = self.main.minimize();
                }
                next_scan = Instant::now()
                    + if lifecycle.running {
                        Duration::from_secs(2)
                    } else {
                        Duration::from_millis(750)
                    };
            }

            if lifecycle.running {
                let requested =
                    shortcuts
                        .iter_mut()
                        .enumerate()
                        .fold(false, |triggered, (index, shortcut)| {
                            shortcut.update(sticks_held(index as u32), started.elapsed())
                                || triggered
                        });
                if requested {
                    let foreground = unsafe { GetForegroundWindow() };
                    let foreground_pid = window_pid(foreground);
                    if !candidates.iter().any(|(pid, _)| *pid == foreground_pid) {
                        continue;
                    }
                    handed_off = true;
                    if let Some(window) = game_window(&candidates, None)
                        && window.handle == foreground
                    {
                        preferred = Some(window);
                    }
                    let result = restore(&self.main);
                    self.publish(|status| {
                        status.menu_request += 1;
                        status.notice = result.err();
                    });
                }
            }

            match actions.recv_timeout(Duration::from_millis(if lifecycle.running {
                100
            } else {
                250
            })) {
                Ok(action) => {
                    let mut current = self.candidates();
                    current.retain(|key| candidates.contains(key));
                    let result = self.game_action(action, &current, preferred);
                    if let Ok(window) = result.as_ref() {
                        handed_off = true;
                        preferred = Some(*window);
                    }
                    self.publish(|status| {
                        status.notice = match result {
                            Ok(_) if matches!(action, GameAction::Close) => {
                                Some("Close requested. Confirm any save prompt in the game.".into())
                            }
                            Err(error) => Some(error),
                            _ => None,
                        }
                    });
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        };
        let restore_error = restore(&self.main).err();
        let console = self.main.state::<Console>();
        console.publish(self.main.app_handle(), |session| {
            session.status.game_id = None;
            session.status.game_name = None;
            session.status.running = false;
            session.status.notice = restore_error.or_else(|| notice.map(String::from));
            session.actions = None;
        });
    }

    fn publish(&self, change: impl FnOnce(&mut super::ConsoleState)) {
        self.main
            .state::<Console>()
            .publish(self.main.app_handle(), |session| {
                change(&mut session.status)
            });
    }

    fn game_action(
        &self,
        action: GameAction,
        candidates: &HashSet<ProcessKey>,
        preferred: Option<GameWindow>,
    ) -> Result<GameWindow, String> {
        let target = game_window(candidates, preferred).ok_or(
            "No unambiguous game window. Use the game's own Exit menu or set an exact process match in Desktop.",
        )?;
        let window = target.handle;
        let (pid, start_time) = target.key;
        // Reject stale HWNDs and PIDs even if the observation thread just saw them.
        let mut live = System::new();
        live.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::Some(&[Pid::from_u32(pid)]),
            true,
            sysinfo::ProcessRefreshKind::nothing().with_exe(sysinfo::UpdateKind::Always),
        );
        let valid = live.process(Pid::from_u32(pid)).is_some_and(|process| {
            start_time == process.start_time()
                && process
                    .exe()
                    .is_some_and(|path| tracking::matches(&self.matcher, path))
        });
        if !valid || process_session(pid) != Some(self.session_id) || window_pid(window) != pid {
            return Err("The game window changed. Try again.".into());
        }
        let activated = activate(window);
        if matches!(action, GameAction::Resume) && !activated {
            return Err(
                "Windows did not switch to the game. Use Moonlight keyboard input and Alt+Tab."
                    .into(),
            );
        }
        if matches!(action, GameAction::Close)
            && (window_pid(window) != pid || unsafe { PostMessageW(window, WM_CLOSE, 0, 0) } == 0)
        {
            return Err("Windows rejected the close request. Use the game's own Exit menu.".into());
        }
        if activated {
            let _ = self.main.minimize();
        }
        Ok(target)
    }
}

fn restore(main: &WebviewWindow) -> Result<(), String> {
    main.unminimize().map_err(|error| error.to_string())?;
    main.set_fullscreen(true)
        .map_err(|error| error.to_string())?;
    main.set_focus().map_err(|error| error.to_string())?;
    let window = main.hwnd().map_err(|error| error.to_string())?;
    if activate(window.0) {
        Ok(())
    } else {
        Err("Windows kept another window in front. Use Moonlight keyboard input and Alt+Tab to reach GameVault.".into())
    }
}

fn sticks_held(index: u32) -> bool {
    let mut state = XINPUT_STATE::default();
    let chord = XINPUT_GAMEPAD_LEFT_THUMB | XINPUT_GAMEPAD_RIGHT_THUMB;
    unsafe { XInputGetState(index, &mut state) == 0 && state.Gamepad.wButtons & chord == chord }
}

fn window_pid(window: HWND) -> u32 {
    let mut pid = 0;
    if !window.is_null() {
        unsafe { GetWindowThreadProcessId(window, &mut pid) };
    }
    pid
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct GameWindow {
    handle: HWND,
    key: ProcessKey,
}

fn game_window(
    candidates: &HashSet<ProcessKey>,
    preferred: Option<GameWindow>,
) -> Option<GameWindow> {
    unsafe extern "system" fn collect(window: HWND, data: LPARAM) -> BOOL {
        unsafe {
            if IsWindowVisible(window) != 0
                && GetWindow(window, GW_OWNER).is_null()
                && GetWindowTextLengthW(window) > 0
            {
                let windows = &mut *(data as *mut Vec<HWND>);
                windows.push(window);
            }
        }
        1
    }
    if candidates.is_empty() {
        return None;
    }
    let mut windows: Vec<HWND> = Vec::new();
    unsafe { EnumWindows(Some(collect), &mut windows as *mut _ as LPARAM) };
    let foreground = unsafe { GetForegroundWindow() };
    let matching = windows.into_iter().filter_map(|handle| {
        let window_pid = window_pid(handle);
        candidates
            .iter()
            .find(|(pid, _)| *pid == window_pid)
            .map(|&key| GameWindow { handle, key })
    });
    choose_window(matching, foreground, preferred)
}

fn choose_window(
    mut matching: impl Iterator<Item = GameWindow>,
    foreground: HWND,
    preferred: Option<GameWindow>,
) -> Option<GameWindow> {
    let first = matching.next()?;
    let mut choice = None;
    let mut unique = true;
    for window in std::iter::once(first).chain(matching) {
        if Some(window) == preferred {
            return Some(window);
        }
        if window.handle == foreground {
            choice = Some(window);
        }
        unique &= window == first;
    }
    choice.or_else(|| unique.then_some(first))
}

fn activate(window: HWND) -> bool {
    unsafe {
        if IsIconic(window) != 0 {
            ShowWindowAsync(window, SW_RESTORE);
        }
        if GetForegroundWindow() != window {
            SetForegroundWindow(window);
        }
    }
    // Cross-thread activation is asynchronous. Minimize only after Windows has
    // actually given the game foreground.
    for _ in 0..5 {
        if unsafe { GetForegroundWindow() } == window {
            return true;
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_actions_require_a_known_foreground_or_unambiguous_window() {
        let a = GameWindow {
            handle: 1 as HWND,
            key: (10, 1),
        };
        let b = GameWindow {
            handle: 2 as HWND,
            key: (20, 1),
        };
        let no_foreground = std::ptr::null_mut();
        assert!(choose_window([a, b].into_iter(), no_foreground, None).is_none());
        assert!(choose_window([a, b].into_iter(), b.handle, None) == Some(b));
        assert!(choose_window([a, b].into_iter(), no_foreground, Some(a)) == Some(a));
        let reused = GameWindow { key: (10, 2), ..a };
        assert!(choose_window([reused, b].into_iter(), no_foreground, Some(a)).is_none());
    }
}
