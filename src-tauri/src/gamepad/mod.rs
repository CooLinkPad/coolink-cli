pub mod provider;
pub mod service;
pub mod state;

#[cfg(windows)]
pub mod vigem;

pub use provider::{DriverDiagnostic, GamepadError, GamepadProvider, GamepadStatus};
pub use service::{
    ApplyOutcome, GamepadService, GamepadServiceEvent, DEFAULT_WATCHDOG_TIMEOUT_MS,
};
pub use state::{GamepadAxes, GamepadButtons, GamepadState, GamepadTriggers};

#[cfg(windows)]
pub use vigem::VigemGamepadProvider;
