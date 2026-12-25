use std::fmt;

use serde::Serialize;

use super::state::GamepadState;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GamepadError {
    DriverNotFound(String),
    NotConnected,
    InvalidInput(String),
    Backend(String),
}

impl fmt::Display for GamepadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DriverNotFound(msg) => write!(f, "Virtual gamepad driver not found: {msg}"),
            Self::NotConnected => write!(f, "Virtual gamepad is not connected"),
            Self::InvalidInput(msg) => write!(f, "Invalid gamepad input: {msg}"),
            Self::Backend(msg) => write!(f, "Gamepad backend error: {msg}"),
        }
    }
}

impl std::error::Error for GamepadError {}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DriverDiagnostic {
    pub available: bool,
    pub driver_name: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GamepadStatus {
    pub connected: bool,
    pub driver_name: String,
    pub player_slot: Option<u8>,
    pub last_sequence: Option<u64>,
    pub active_input: bool,
    pub watchdog_timeout_ms: u64,
    pub watchdog_releases: u64,
}

pub trait GamepadProvider: Send {
    fn driver_name(&self) -> &'static str;
    fn connect(&mut self) -> Result<(), GamepadError>;
    fn update(&mut self, state: &GamepadState) -> Result<(), GamepadError>;
    fn release_all(&mut self) -> Result<(), GamepadError>;
    fn disconnect(&mut self) -> Result<(), GamepadError>;
    fn is_connected(&self) -> bool;

    fn player_slot(&self) -> Option<u8> {
        None
    }
}
