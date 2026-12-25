use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter};

use crate::gamepad::GamepadStatus;
use crate::streaming::StreamingStats;

pub const EVENT_LOG: &str = "colink://log";
pub const EVENT_GAMEPAD_STATUS: &str = "colink://gamepad-status";
pub const EVENT_WEBRTC_SIGNAL: &str = "colink://webrtc-signal";
pub const EVENT_STREAM_STATS: &str = "colink://stream-stats";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum LogLevel {
    Debug,
    Info,
    Success,
    Warn,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum LogSource {
    Rust,
    Driver,
    Watchdog,
    Network,
    Streaming,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppLogEvent {
    pub timestamp_ms: u64,
    pub source: LogSource,
    pub level: LogLevel,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<Value>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebRtcSignalEvent {
    pub signal_type: String,
    pub payload: Value,
}

impl AppLogEvent {
    pub fn new(
        source: LogSource,
        level: LogLevel,
        message: impl Into<String>,
        details: Option<Value>,
    ) -> Self {
        let timestamp_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);

        Self {
            timestamp_ms,
            source,
            level,
            message: message.into(),
            details,
        }
    }
}

pub fn emit_log(
    app: &AppHandle,
    source: LogSource,
    level: LogLevel,
    message: impl Into<String>,
    details: Option<Value>,
) {
    let event = AppLogEvent::new(source, level, message, details);
    let _ = app.emit(EVENT_LOG, &event);
}

pub fn emit_gamepad_status(app: &AppHandle, status: &GamepadStatus) {
    let _ = app.emit(EVENT_GAMEPAD_STATUS, status);
}

pub fn emit_webrtc_signal(app: &AppHandle, signal: &WebRtcSignalEvent) {
    let _ = app.emit(EVENT_WEBRTC_SIGNAL, signal);
}

pub fn emit_stream_stats(app: &AppHandle, stats: &StreamingStats) {
    let _ = app.emit(EVENT_STREAM_STATS, stats);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn serializes_log_event_in_expected_shape() {
        let event = AppLogEvent::new(
            LogSource::Watchdog,
            LogLevel::Warn,
            "Watchdog liberou todos os controles",
            Some(json!({ "timeoutMs": 400 })),
        );

        let value = serde_json::to_value(&event).expect("serialize log event");
        assert_eq!(value["source"], "WATCHDOG");
        assert_eq!(value["level"], "WARN");
        assert_eq!(value["message"], "Watchdog liberou todos os controles");
        assert_eq!(value["details"]["timeoutMs"], 400);
        assert!(value["timestampMs"].as_u64().unwrap_or(0) > 0);
    }
}
