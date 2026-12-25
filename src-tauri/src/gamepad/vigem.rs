use std::sync::{
    atomic::{AtomicU8, Ordering},
    Arc,
};
use std::thread;
use std::time::Duration;

use vigem_rust::{
    BusError, Client, ClientError, NotificationReceiver, TargetHandle, X360Button,
    X360Notification, X360Report, Xbox360,
};

use super::provider::{DriverDiagnostic, GamepadError, GamepadProvider};
use super::state::{axis_to_i16, trigger_to_u8, GamepadState};

const UNASSIGNED_SLOT: u8 = u8::MAX;
const RELEASE_RETRY_ATTEMPTS: usize = 5;
const RELEASE_RETRY_DELAY_MS: u64 = 5;

pub struct VigemGamepadProvider {
    client: Option<Client>,
    pad: Option<TargetHandle<Xbox360>>,
    notifications: Option<NotificationReceiver<X360Notification>>,
    player_slot: Arc<AtomicU8>,
}

impl Default for VigemGamepadProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl VigemGamepadProvider {
    pub fn new() -> Self {
        Self {
            client: None,
            pad: None,
            notifications: None,
            player_slot: Arc::new(AtomicU8::new(UNASSIGNED_SLOT)),
        }
    }

    pub fn check_driver() -> DriverDiagnostic {
        match Client::builder().max_targets(1).connect() {
            Ok(_client) => DriverDiagnostic {
                available: true,
                driver_name: "vigem-x360".into(),
                message: "Driver ViGEmBus detectado e pronto para criar controles Xbox 360 virtuais.".into(),
            },
            Err(err) => {
                let mapped = Self::map_error(err);
                DriverDiagnostic {
                    available: false,
                    driver_name: "vigem-x360".into(),
                    message: mapped.to_string(),
                }
            }
        }
    }

    fn map_error(err: ClientError) -> GamepadError {
        match err {
            ClientError::Bus(BusError::BusNotFound { .. }) => GamepadError::DriverNotFound(
                "ViGEmBus driver not installed or service not running. Install Nefarius ViGEmBus v1.22.0.".into(),
            ),
            other => GamepadError::Backend(other.to_string()),
        }
    }

    pub fn to_x360_report(state: &GamepadState) -> X360Report {
        let mut buttons = X360Button::empty();
        let b = &state.buttons;
        if b.up {
            buttons |= X360Button::DPAD_UP;
        }
        if b.down {
            buttons |= X360Button::DPAD_DOWN;
        }
        if b.left {
            buttons |= X360Button::DPAD_LEFT;
        }
        if b.right {
            buttons |= X360Button::DPAD_RIGHT;
        }
        if b.start {
            buttons |= X360Button::START;
        }
        if b.select {
            buttons |= X360Button::BACK;
        }
        if b.l3 {
            buttons |= X360Button::LEFT_THUMB;
        }
        if b.r3 {
            buttons |= X360Button::RIGHT_THUMB;
        }
        if b.lb {
            buttons |= X360Button::LEFT_SHOULDER;
        }
        if b.rb {
            buttons |= X360Button::RIGHT_SHOULDER;
        }
        if b.a {
            buttons |= X360Button::A;
        }
        if b.b {
            buttons |= X360Button::B;
        }
        if b.x {
            buttons |= X360Button::X;
        }
        if b.y {
            buttons |= X360Button::Y;
        }

        X360Report {
            buttons,
            left_trigger: trigger_to_u8(state.triggers.left),
            right_trigger: trigger_to_u8(state.triggers.right),
            thumb_lx: axis_to_i16(state.axes.left_x),
            thumb_ly: axis_to_i16(state.axes.left_y),
            thumb_rx: axis_to_i16(state.axes.right_x),
            thumb_ry: axis_to_i16(state.axes.right_y),
        }
    }

    fn poll_led_notifications(&self) {
        if let Some(rx) = &self.notifications {
            while let Ok(notification) = rx.try_recv() {
                if notification.led_number <= 3 {
                    self.player_slot
                        .store(notification.led_number, Ordering::Release);
                }
            }
        }
    }

    fn send_neutral_with_retry(pad: &TargetHandle<Xbox360>) -> Result<(), GamepadError> {
        let neutral = X360Report::default();
        for attempt in 0..RELEASE_RETRY_ATTEMPTS {
            match pad.update(&neutral) {
                Ok(()) => return Ok(()),
                Err(ClientError::Bus(BusError::TargetNotReady { .. }))
                    if attempt + 1 < RELEASE_RETRY_ATTEMPTS =>
                {
                    thread::sleep(Duration::from_millis(RELEASE_RETRY_DELAY_MS));
                }
                Err(err) => return Err(Self::map_error(err)),
            }
        }
        Ok(())
    }
}

impl GamepadProvider for VigemGamepadProvider {
    fn driver_name(&self) -> &'static str {
        "vigem-x360"
    }

    fn connect(&mut self) -> Result<(), GamepadError> {
        if self.pad.is_some() {
            return Ok(());
        }

        let client = Client::builder()
            .max_targets(1)
            .connect()
            .map_err(Self::map_error)?;

        let pad = client
            .new_x360_target()
            .plug()
            .map_err(Self::map_error)?
            .wait_for_ready()
            .map_err(Self::map_error)?;

        self.player_slot.store(UNASSIGNED_SLOT, Ordering::Release);

        let notifications = pad.register_notification().ok();
        if let Some(rx) = &notifications
            && let Ok(initial) = rx.recv_timeout(Duration::from_millis(150))
            && initial.led_number <= 3
        {
            self.player_slot
                .store(initial.led_number, Ordering::Release);
        }

        Self::send_neutral_with_retry(&pad)?;

        self.client = Some(client);
        self.pad = Some(pad);
        self.notifications = notifications;
        Ok(())
    }

    fn update(&mut self, state: &GamepadState) -> Result<(), GamepadError> {
        self.poll_led_notifications();
        let pad = self.pad.as_ref().ok_or(GamepadError::NotConnected)?;
        let report = Self::to_x360_report(state);

        match pad.update(&report) {
            Ok(()) => Ok(()),
            // If host had no pending read for a single frame during continuous streaming,
            // do not tear down the session unless this is a neutral/release packet.
            Err(ClientError::Bus(BusError::TargetNotReady { .. })) if !state.is_neutral() => Ok(()),
            Err(ClientError::Bus(BusError::TargetNotReady { .. })) => {
                Self::send_neutral_with_retry(pad)
            }
            Err(err) => Err(Self::map_error(err)),
        }
    }

    fn release_all(&mut self) -> Result<(), GamepadError> {
        let pad = self.pad.as_ref().ok_or(GamepadError::NotConnected)?;
        Self::send_neutral_with_retry(pad)
    }

    fn disconnect(&mut self) -> Result<(), GamepadError> {
        self.notifications = None;
        if let Some(pad) = self.pad.take() {
            let _ = Self::send_neutral_with_retry(&pad);
            let _ = pad.unplug();
        }
        self.client = None;
        self.player_slot.store(UNASSIGNED_SLOT, Ordering::Release);
        Ok(())
    }

    fn is_connected(&self) -> bool {
        self.pad.is_some()
    }

    fn player_slot(&self) -> Option<u8> {
        self.poll_led_notifications();
        let slot = self.player_slot.load(Ordering::Acquire);
        (slot <= 3).then_some(slot)
    }
}

impl Drop for VigemGamepadProvider {
    fn drop(&mut self) {
        let _ = self.disconnect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gamepad::state::{GamepadAxes, GamepadButtons, GamepadTriggers};

    #[test]
    fn maps_gamepad_state_to_x360_report() {
        let state = GamepadState {
            sequence: 1,
            buttons: GamepadButtons {
                a: true,
                rb: true,
                start: true,
                up: true,
                ..Default::default()
            },
            axes: GamepadAxes {
                left_x: 1.0,
                left_y: -1.0,
                right_x: 0.0,
                right_y: 0.5,
            },
            triggers: GamepadTriggers {
                left: 0.0,
                right: 1.0,
            },
        };

        let report = VigemGamepadProvider::to_x360_report(&state);
        assert!(report.buttons.contains(X360Button::A));
        assert!(report.buttons.contains(X360Button::RIGHT_SHOULDER));
        assert!(report.buttons.contains(X360Button::START));
        assert!(report.buttons.contains(X360Button::DPAD_UP));
        assert!(!report.buttons.contains(X360Button::B));
        assert_eq!(report.thumb_lx, i16::MAX);
        assert_eq!(report.thumb_ly, i16::MIN);
        assert_eq!(report.left_trigger, 0);
        assert_eq!(report.right_trigger, 255);
    }
}
