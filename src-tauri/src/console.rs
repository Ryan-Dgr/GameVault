use crate::{
    commands::LibraryLock,
    low_ram::LaunchOutcome,
    models::{Game, Preferences},
};
use serde::Serialize;
use std::sync::{Mutex, mpsc};
#[cfg(any(windows, test))]
use std::{collections::HashSet, time::Duration};
#[cfg(windows)]
use tauri::Emitter;
use tauri::State;

#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub(crate) fn acquire_instance() -> Result<Option<windows::Instance>, String> {
    windows::Instance::acquire()
}

#[derive(Clone, Default, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ConsoleState {
    enabled: bool,
    revision: u32,
    launch_id: u32,
    game_id: Option<String>,
    game_name: Option<String>,
    running: bool,
    menu_request: u32,
    notice: Option<String>,
}

pub struct Console {
    state: Mutex<Session>,
}

#[derive(Default)]
struct Session {
    status: ConsoleState,
    actions: Option<mpsc::SyncSender<GameAction>>,
    shutting_down: bool,
    exiting: bool,
}

impl Session {
    fn prepare_exit(&mut self, confirmed: bool) -> Result<(), String> {
        if !self.status.enabled || self.shutting_down || self.exiting {
            return Err("Exit is available from an active GameVault Console.".into());
        }
        if self.status.game_id.is_some() && !confirmed {
            return Err("Confirm before exiting GameVault while a game is active.".into());
        }
        self.exiting = true;
        // Disconnect the observer without requesting any action on the game.
        self.actions = None;
        Ok(())
    }
}

#[derive(Clone, Copy, serde::Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "ConsoleGameAction"))]
#[serde(rename_all = "camelCase")]
pub enum GameAction {
    Resume,
    Close,
}

impl Console {
    pub fn new(enabled: bool) -> Self {
        Self {
            state: Mutex::new(Session {
                status: ConsoleState {
                    enabled,
                    ..Default::default()
                },
                ..Default::default()
            }),
        }
    }

    pub fn enabled(&self) -> bool {
        self.state
            .lock()
            .is_ok_and(|session| session.status.enabled)
    }

    #[cfg(windows)]
    fn publish(&self, app: &tauri::AppHandle, change: impl FnOnce(&mut Session)) {
        let Ok(mut session) = self.state.lock() else {
            return;
        };
        if session.exiting {
            return;
        }
        change(&mut session);
        session.status.revision += 1;
        let status = session.status.clone();
        drop(session);
        let _ = app.emit("console-state", status);
    }

    pub fn launch(
        &self,
        app: &tauri::AppHandle,
        game: &Game,
        preferences: &Preferences,
    ) -> Result<LaunchOutcome, String> {
        #[cfg(windows)]
        return windows::launch(self, app, game, preferences);
        #[cfg(not(windows))]
        {
            let _ = (app, game, preferences);
            Err("Console Mode requires Windows.".into())
        }
    }
}

#[tauri::command]
pub fn console_state(console: State<'_, Console>) -> Result<ConsoleState, String> {
    Ok(console
        .state
        .lock()
        .map_err(|_| "Console state unavailable.")?
        .status
        .clone())
}

#[tauri::command]
pub fn console_exit(
    app: tauri::AppHandle,
    console: State<'_, Console>,
    library: State<'_, LibraryLock>,
    confirmed: bool,
) -> Result<(), String> {
    let _operation = library.claim_operation()?;
    console
        .state
        .lock()
        .map_err(|_| "Console state unavailable.")?
        .prepare_exit(confirmed)?;
    app.exit(0);
    Ok(())
}

#[tauri::command]
pub fn console_game_action(
    console: State<'_, Console>,
    action: GameAction,
    launch_id: u32,
    confirmed: bool,
) -> Result<(), String> {
    let session = console
        .state
        .lock()
        .map_err(|_| "Console state unavailable.")?;
    if !session.status.enabled
        || session.shutting_down
        || session.exiting
        || !session.status.running
        || session.status.launch_id != launch_id
    {
        return Err("This game is no longer active in Console Mode.".into());
    }
    if matches!(action, GameAction::Close) && !confirmed {
        return Err("Confirm before closing the game.".into());
    }
    session
        .actions
        .as_ref()
        .ok_or("Console game controls are unavailable.")?
        .try_send(action)
        .map_err(|_| "A game action is already in progress. Try again.".into())
}

#[tauri::command(async)]
pub fn console_shutdown(
    console: State<'_, Console>,
    library: State<'_, LibraryLock>,
    confirmed: bool,
) -> Result<(), String> {
    let _operation = library.claim_operation()?;
    {
        let mut session = console
            .state
            .lock()
            .map_err(|_| "Console state unavailable.")?;
        if !session.status.enabled || !confirmed || session.shutting_down || session.exiting {
            return Err("Confirm shutdown from an active GameVault Console.".into());
        }
        session.shutting_down = true;
    }
    #[cfg(windows)]
    let result = windows::shutdown();
    #[cfg(not(windows))]
    let result: Result<(), String> = Err("Console Mode requires Windows.".into());
    // Windows may cancel a graceful shutdown if another app blocks it.
    if let Ok(mut session) = console.state.lock() {
        session.shutting_down = false;
    }
    result
}

#[cfg(any(windows, test))]
#[derive(Default)]
struct Lifecycle {
    previous: HashSet<crate::tracking::ProcessKey>,
    running: bool,
    absent: Option<Duration>,
}

#[cfg(any(windows, test))]
#[derive(Debug, PartialEq, Eq)]
enum Observation {
    Waiting,
    Started,
    Running,
    Exited,
}

#[cfg(any(windows, test))]
impl Lifecycle {
    fn observe(
        &mut self,
        current: &HashSet<crate::tracking::ProcessKey>,
        now: Duration,
    ) -> Observation {
        let stable = !self.previous.is_disjoint(current);
        self.previous.clone_from(current);
        if self.running {
            if stable {
                self.absent = None;
            } else if now.saturating_sub(*self.absent.get_or_insert(now)) >= Duration::from_secs(6)
            {
                return Observation::Exited;
            }
            Observation::Running
        } else if stable {
            self.running = true;
            Observation::Started
        } else {
            Observation::Waiting
        }
    }
}

#[cfg(any(windows, test))]
#[derive(Clone, Copy, Default)]
struct Shortcut {
    held_since: Option<Duration>,
    fired: bool,
}

#[cfg(any(windows, test))]
impl Shortcut {
    fn update(&mut self, held: bool, now: Duration) -> bool {
        if !held {
            *self = Self::default();
            return false;
        }
        if !self.fired
            && now.saturating_sub(*self.held_since.get_or_insert(now))
                >= Duration::from_millis(1500)
        {
            self.fired = true;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn console_exit_requires_confirmation_during_game_start_and_play() {
        for running in [false, true] {
            let (sender, receiver) = mpsc::sync_channel(1);
            let mut session = Session {
                status: ConsoleState {
                    enabled: true,
                    game_id: Some("steam:1".into()),
                    running,
                    ..Default::default()
                },
                actions: Some(sender),
                ..Default::default()
            };
            assert!(session.prepare_exit(false).is_err());
            assert!(!session.exiting);
            assert!(matches!(
                receiver.try_recv(),
                Err(mpsc::TryRecvError::Empty)
            ));
            assert!(session.prepare_exit(true).is_ok());
            assert!(session.exiting);
            assert!(matches!(
                receiver.try_recv(),
                Err(mpsc::TryRecvError::Disconnected)
            ));
        }
    }

    #[test]
    fn console_exit_allows_idle_console_only_once() {
        let mut session = Session::default();
        assert!(session.prepare_exit(true).is_err());
        session.status.enabled = true;
        session.shutting_down = true;
        assert!(session.prepare_exit(true).is_err());
        session.shutting_down = false;
        assert!(session.prepare_exit(false).is_ok());
        assert!(session.prepare_exit(true).is_err());
    }

    #[test]
    fn match_must_survive_two_scans_and_can_handoff_before_exit_grace() {
        let mut lifecycle = Lifecycle::default();
        let mut observe = |at, processes: &[_]| {
            lifecycle.observe(
                &processes.iter().copied().collect(),
                Duration::from_secs(at),
            )
        };
        assert_eq!(observe(0, &[(10, 1)]), Observation::Waiting);
        assert_eq!(observe(1, &[(10, 2)]), Observation::Waiting); // reused PID
        assert_eq!(observe(2, &[(10, 2)]), Observation::Started);
        assert_eq!(observe(4, &[]), Observation::Running);
        assert_eq!(observe(6, &[(20, 6)]), Observation::Running);
        assert_eq!(observe(8, &[(20, 6)]), Observation::Running);
        assert_eq!(observe(10, &[]), Observation::Running);
        assert_eq!(observe(16, &[]), Observation::Exited);
    }

    #[test]
    fn shortcut_requires_hold_and_release_to_rearm() {
        let mut shortcut = Shortcut::default();
        let mut update = |held, millis| shortcut.update(held, Duration::from_millis(millis));
        assert!(!update(true, 0));
        assert!(!update(true, 1499));
        assert!(update(true, 1500));
        assert!(!update(true, 5000));
        assert!(!update(false, 5100));
        assert!(!update(true, 5200));
        assert!(update(true, 6700));
    }
}
