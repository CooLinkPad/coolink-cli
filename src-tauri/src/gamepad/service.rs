use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::Serialize;

use super::provider::{GamepadError, GamepadProvider, GamepadStatus};
use super::state::GamepadState;

pub const DEFAULT_WATCHDOG_TIMEOUT_MS: u64 = 400;
const WATCHDOG_POLL_MS: u64 = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ApplyOutcome {
    Applied,
    IgnoredStale,
}

#[derive(Debug, Clone)]
pub enum GamepadServiceEvent {
    WatchdogReleased { status: GamepadStatus },
}

pub type GamepadEventListener = Arc<dyn Fn(GamepadServiceEvent) + Send + Sync>;

struct ServiceInner {
    provider: Box<dyn GamepadProvider>,
    last_sequence: Option<u64>,
    active_input: bool,
    last_input_at: Option<Instant>,
    watchdog_timeout: Duration,
    watchdog_releases: u64,
}

impl ServiceInner {
    fn release_all(&mut self) -> Result<(), GamepadError> {
        if self.provider.is_connected() {
            self.provider.release_all()?;
        }
        self.active_input = false;
        self.last_input_at = None;
        Ok(())
    }

    fn disconnect(&mut self) -> Result<(), GamepadError> {
        let release_result = if self.provider.is_connected() {
            self.provider.release_all()
        } else {
            Ok(())
        };

        let disconnect_result = if self.provider.is_connected() {
            self.provider.disconnect()
        } else {
            Ok(())
        };

        self.last_sequence = None;
        self.active_input = false;
        self.last_input_at = None;

        release_result.and(disconnect_result)
    }
}

/// Coordinates a [`GamepadProvider`] with input validation, sequence ordering,
/// and an automatic watchdog that releases all controls on timeout.
pub struct GamepadService {
    inner: Arc<Mutex<ServiceInner>>,
    stop_flag: Arc<AtomicBool>,
    watchdog_thread: Option<JoinHandle<()>>,
}

impl GamepadService {
    pub fn new(provider: Box<dyn GamepadProvider>, watchdog_timeout: Duration) -> Self {
        Self::create(provider, watchdog_timeout, None)
    }

    pub fn with_event_listener(
        provider: Box<dyn GamepadProvider>,
        watchdog_timeout: Duration,
        listener: GamepadEventListener,
    ) -> Self {
        Self::create(provider, watchdog_timeout, Some(listener))
    }

    fn create(
        provider: Box<dyn GamepadProvider>,
        watchdog_timeout: Duration,
        listener: Option<GamepadEventListener>,
    ) -> Self {
        let inner = Arc::new(Mutex::new(ServiceInner {
            provider,
            last_sequence: None,
            active_input: false,
            last_input_at: None,
            watchdog_timeout,
            watchdog_releases: 0,
        }));

        let stop_flag = Arc::new(AtomicBool::new(false));
        let watchdog_inner = Arc::clone(&inner);
        let watchdog_stop = Arc::clone(&stop_flag);

        let poll_interval = Duration::from_millis(WATCHDOG_POLL_MS)
            .min((watchdog_timeout / 4).max(Duration::from_millis(5)));

        let watchdog_thread = thread::Builder::new()
            .name("colink-gamepad-watchdog".into())
            .spawn(move || {
                while !watchdog_stop.load(Ordering::Acquire) {
                    thread::sleep(poll_interval);
                    if watchdog_stop.load(Ordering::Acquire) {
                        break;
                    }

                    let released_status = {
                        let mut guard = watchdog_inner
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner());

                        let timed_out = guard.provider.is_connected()
                            && guard.active_input
                            && guard
                                .last_input_at
                                .is_some_and(|ts| ts.elapsed() >= guard.watchdog_timeout);

                        if timed_out {
                            let _ = guard.provider.release_all();
                            guard.active_input = false;
                            guard.last_input_at = None;
                            guard.watchdog_releases = guard.watchdog_releases.saturating_add(1);
                            Some(Self::build_status(&guard))
                        } else {
                            None
                        }
                    };

                    if let (Some(status), Some(cb)) = (released_status, listener.as_ref()) {
                        cb(GamepadServiceEvent::WatchdogReleased { status });
                    }
                }
            })
            .ok();

        Self {
            inner,
            stop_flag,
            watchdog_thread,
        }
    }

    pub fn connect(&self) -> Result<GamepadStatus, GamepadError> {
        let mut guard = self.lock_inner();
        if !guard.provider.is_connected() {
            guard.provider.connect()?;
        }
        guard.last_sequence = None;
        guard.active_input = false;
        guard.last_input_at = None;
        Ok(Self::build_status(&guard))
    }

    pub fn apply_state(&self, raw_state: &GamepadState) -> Result<ApplyOutcome, GamepadError> {
        let state = raw_state.validate_and_clamp()?;
        let mut guard = self.lock_inner();

        if !guard.provider.is_connected() {
            return Err(GamepadError::NotConnected);
        }

        if let Some(last_seq) = guard.last_sequence
            && state.sequence <= last_seq
        {
            return Ok(ApplyOutcome::IgnoredStale);
        }

        guard.provider.update(&state)?;
        guard.last_sequence = Some(state.sequence);
        guard.active_input = !state.is_neutral();
        guard.last_input_at = if guard.active_input {
            Some(Instant::now())
        } else {
            None
        };

        Ok(ApplyOutcome::Applied)
    }

    pub fn release_all(&self) -> Result<(), GamepadError> {
        let mut guard = self.lock_inner();
        guard.release_all()
    }

    pub fn reset_sequence(&self) {
        let mut guard = self.lock_inner();
        guard.last_sequence = None;
    }

    pub fn disconnect(&self) -> Result<(), GamepadError> {
        let mut guard = self.lock_inner();
        guard.disconnect()
    }

    pub fn status(&self) -> GamepadStatus {
        let guard = self.lock_inner();
        Self::build_status(&guard)
    }

    fn lock_inner(&self) -> std::sync::MutexGuard<'_, ServiceInner> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn build_status(guard: &ServiceInner) -> GamepadStatus {
        GamepadStatus {
            connected: guard.provider.is_connected(),
            driver_name: guard.provider.driver_name().to_string(),
            player_slot: guard.provider.player_slot(),
            last_sequence: guard.last_sequence,
            active_input: guard.active_input,
            watchdog_timeout_ms: guard.watchdog_timeout.as_millis() as u64,
            watchdog_releases: guard.watchdog_releases,
        }
    }
}

impl Drop for GamepadService {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
        if let Some(handle) = self.watchdog_thread.take() {
            let _ = handle.join();
        }
        let mut guard = self.lock_inner();
        let _ = guard.disconnect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gamepad::state::GamepadButtons;

    #[derive(Default)]
    struct MockLog {
        connects: usize,
        disconnects: usize,
        releases: usize,
        updates: Vec<GamepadState>,
    }

    struct MockGamepadProvider {
        connected: bool,
        log: Arc<Mutex<MockLog>>,
    }

    impl MockGamepadProvider {
        fn new() -> (Self, Arc<Mutex<MockLog>>) {
            let log = Arc::new(Mutex::new(MockLog::default()));
            (
                Self {
                    connected: false,
                    log: Arc::clone(&log),
                },
                log,
            )
        }
    }

    impl GamepadProvider for MockGamepadProvider {
        fn driver_name(&self) -> &'static str {
            "mock"
        }

        fn connect(&mut self) -> Result<(), GamepadError> {
            self.connected = true;
            self.log.lock().unwrap().connects += 1;
            Ok(())
        }

        fn update(&mut self, state: &GamepadState) -> Result<(), GamepadError> {
            if !self.connected {
                return Err(GamepadError::NotConnected);
            }
            self.log.lock().unwrap().updates.push(*state);
            Ok(())
        }

        fn release_all(&mut self) -> Result<(), GamepadError> {
            if !self.connected {
                return Err(GamepadError::NotConnected);
            }
            self.log.lock().unwrap().releases += 1;
            Ok(())
        }

        fn disconnect(&mut self) -> Result<(), GamepadError> {
            self.connected = false;
            self.log.lock().unwrap().disconnects += 1;
            Ok(())
        }

        fn is_connected(&self) -> bool {
            self.connected
        }

        fn player_slot(&self) -> Option<u8> {
            self.connected.then_some(1)
        }
    }

    #[test]
    fn ignores_stale_sequences_and_resets_after_reconnect() {
        let (provider, log) = MockGamepadProvider::new();
        let service = GamepadService::new(Box::new(provider), Duration::from_millis(500));

        service.connect().unwrap();

        let mut s1 = GamepadState::neutral(10);
        s1.buttons.a = true;
        assert_eq!(service.apply_state(&s1).unwrap(), ApplyOutcome::Applied);

        let mut stale = GamepadState::neutral(10);
        stale.buttons.b = true;
        assert_eq!(
            service.apply_state(&stale).unwrap(),
            ApplyOutcome::IgnoredStale
        );

        let older = GamepadState::neutral(5);
        assert_eq!(
            service.apply_state(&older).unwrap(),
            ApplyOutcome::IgnoredStale
        );

        assert_eq!(log.lock().unwrap().updates.len(), 1);

        service.disconnect().unwrap();
        assert_eq!(log.lock().unwrap().releases, 1);
        assert_eq!(log.lock().unwrap().disconnects, 1);

        service.connect().unwrap();
        let s_new = GamepadState::neutral(1);
        assert_eq!(service.apply_state(&s_new).unwrap(), ApplyOutcome::Applied);
    }

    #[test]
    fn watchdog_releases_stuck_buttons_and_notifies_listener() {
        let (provider, log) = MockGamepadProvider::new();
        let events = Arc::new(Mutex::new(Vec::<GamepadStatus>::new()));
        let events_clone = Arc::clone(&events);

        let service = GamepadService::with_event_listener(
            Box::new(provider),
            Duration::from_millis(60),
            Arc::new(move |event| match event {
                GamepadServiceEvent::WatchdogReleased { status } => {
                    events_clone.lock().unwrap().push(status);
                }
            }),
        );

        service.connect().unwrap();

        let active = GamepadState {
            sequence: 1,
            buttons: GamepadButtons {
                a: true,
                ..Default::default()
            },
            ..Default::default()
        };
        service.apply_state(&active).unwrap();
        assert!(service.status().active_input);

        thread::sleep(Duration::from_millis(160));

        let status = service.status();
        assert!(!status.active_input);
        assert_eq!(status.watchdog_releases, 1);
        assert_eq!(log.lock().unwrap().releases, 1);

        let captured = events.lock().unwrap();
        assert_eq!(captured.len(), 1);
        assert!(!captured[0].active_input);
        assert_eq!(captured[0].watchdog_releases, 1);

        drop(captured);
        thread::sleep(Duration::from_millis(100));
        assert_eq!(log.lock().unwrap().releases, 1);
        assert_eq!(events.lock().unwrap().len(), 1);
    }

    #[test]
    fn drop_always_releases_and_disconnects() {
        let (provider, log) = MockGamepadProvider::new();
        {
            let service = GamepadService::new(Box::new(provider), Duration::from_secs(5));
            service.connect().unwrap();
            let mut active = GamepadState::neutral(1);
            active.buttons.start = true;
            service.apply_state(&active).unwrap();
        }

        let guard = log.lock().unwrap();
        assert_eq!(guard.releases, 1);
        assert_eq!(guard.disconnects, 1);
    }
}
