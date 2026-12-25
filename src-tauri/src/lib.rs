pub mod capture;
pub mod config;
pub mod encoder;
pub mod events;
pub mod gamepad;
pub mod network;
pub mod streaming;

use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use tauri::{AppHandle, Manager, State, WindowEvent};

use crate::capture::{enumerate_capture_targets, CaptureTarget};
use crate::config::{load_config, save_config, CoLinkConfig};
use crate::events::{emit_gamepad_status, emit_log, LogLevel, LogSource};
use crate::gamepad::{
    ApplyOutcome, DriverDiagnostic, GamepadService, GamepadServiceEvent, GamepadState,
    GamepadStatus, DEFAULT_WATCHDOG_TIMEOUT_MS,
};
use crate::network::{NetworkProvider, NetworkStatus, TailscaleNetworkProvider};
use crate::streaming::{StreamingService, StreamingStartOptions, StreamingStats};

struct ManagedGamepad(Arc<GamepadService>);
struct ManagedStreaming(Arc<StreamingService>);

#[cfg(windows)]
fn create_gamepad_service(app_handle: AppHandle) -> Arc<GamepadService> {
    Arc::new(GamepadService::with_event_listener(
        Box::new(crate::gamepad::VigemGamepadProvider::new()),
        Duration::from_millis(DEFAULT_WATCHDOG_TIMEOUT_MS),
        Arc::new(move |event| match event {
            GamepadServiceEvent::WatchdogReleased { status } => {
                emit_log(
                    &app_handle,
                    LogSource::Watchdog,
                    LogLevel::Warn,
                    format!(
                        "Timeout de {}ms sem heartbeat atingido — todos os botoes e eixos foram liberados automaticamente.",
                        status.watchdog_timeout_ms
                    ),
                    Some(json!({
                        "watchdogReleases": status.watchdog_releases,
                        "playerSlot": status.player_slot
                    })),
                );
                emit_gamepad_status(&app_handle, &status);
            }
        }),
    ))
}

#[tauri::command]
fn gamepad_check_driver(app: AppHandle) -> DriverDiagnostic {
    #[cfg(windows)]
    let diag = crate::gamepad::VigemGamepadProvider::check_driver();
    #[cfg(not(windows))]
    let diag = DriverDiagnostic {
        available: false,
        driver_name: "unsupported".into(),
        message: "Driver de gamepad virtual suportado apenas no Windows.".into(),
    };

    emit_log(
        &app,
        LogSource::Driver,
        if diag.available {
            LogLevel::Success
        } else {
            LogLevel::Error
        },
        &diag.message,
        Some(json!({
            "available": diag.available,
            "driverName": diag.driver_name
        })),
    );

    diag
}

#[tauri::command]
fn gamepad_status(service: State<'_, ManagedGamepad>) -> GamepadStatus {
    service.0.status()
}

#[tauri::command]
fn gamepad_connect(
    app: AppHandle,
    service: State<'_, ManagedGamepad>,
) -> Result<GamepadStatus, String> {
    emit_log(
        &app,
        LogSource::Driver,
        LogLevel::Info,
        "Conectando ao ViGEmBus e plugando controle Xbox 360 virtual...",
        None,
    );

    match service.0.connect() {
        Ok(status) => {
            let slot_text = match status.player_slot {
                Some(slot) => format!("XInput Slot {} (Jogador {})", slot, slot + 1),
                None => "slot XInput pendente".into(),
            };
            emit_log(
                &app,
                LogSource::Driver,
                LogLevel::Success,
                format!("Controle virtual conectado: {slot_text}."),
                Some(json!({
                    "driverName": status.driver_name,
                    "playerSlot": status.player_slot,
                    "watchdogTimeoutMs": status.watchdog_timeout_ms
                })),
            );
            emit_gamepad_status(&app, &status);
            Ok(status)
        }
        Err(err) => {
            let msg = err.to_string();
            emit_log(
                &app,
                LogSource::Driver,
                LogLevel::Error,
                format!("Falha ao conectar controle virtual: {msg}"),
                None,
            );
            Err(msg)
        }
    }
}

#[tauri::command]
fn gamepad_disconnect(
    app: AppHandle,
    service: State<'_, ManagedGamepad>,
) -> Result<GamepadStatus, String> {
    match service.0.disconnect() {
        Ok(()) => {
            let status = service.0.status();
            emit_log(
                &app,
                LogSource::Driver,
                LogLevel::Info,
                "Todos os botoes liberados e controle virtual desconectado.",
                None,
            );
            emit_gamepad_status(&app, &status);
            Ok(status)
        }
        Err(err) => {
            let msg = err.to_string();
            emit_log(
                &app,
                LogSource::Driver,
                LogLevel::Error,
                format!("Erro ao desconectar controle virtual: {msg}"),
                None,
            );
            Err(msg)
        }
    }
}

#[tauri::command]
fn gamepad_update(
    app: AppHandle,
    service: State<'_, ManagedGamepad>,
    state: GamepadState,
) -> Result<ApplyOutcome, String> {
    match service.0.apply_state(&state) {
        Ok(ApplyOutcome::IgnoredStale) => {
            emit_log(
                &app,
                LogSource::Rust,
                LogLevel::Warn,
                format!(
                    "Pacote fora de ordem ignorado (sequence={}).",
                    state.sequence
                ),
                Some(json!({ "sequence": state.sequence })),
            );
            Ok(ApplyOutcome::IgnoredStale)
        }
        Ok(ApplyOutcome::Applied) => Ok(ApplyOutcome::Applied),
        Err(err) => {
            let msg = err.to_string();
            emit_log(
                &app,
                LogSource::Rust,
                LogLevel::Error,
                format!("Erro ao aplicar estado do controle: {msg}"),
                Some(json!({ "sequence": state.sequence })),
            );
            Err(msg)
        }
    }
}

#[tauri::command]
fn gamepad_release_all(
    app: AppHandle,
    service: State<'_, ManagedGamepad>,
) -> Result<GamepadStatus, String> {
    match service.0.release_all() {
        Ok(()) => {
            let status = service.0.status();
            emit_log(
                &app,
                LogSource::Rust,
                LogLevel::Info,
                "Release All executado — botoes soltos e eixos zerados.",
                None,
            );
            emit_gamepad_status(&app, &status);
            Ok(status)
        }
        Err(err) => {
            let msg = err.to_string();
            emit_log(
                &app,
                LogSource::Rust,
                LogLevel::Error,
                format!("Erro ao executar Release All: {msg}"),
                None,
            );
            Err(msg)
        }
    }
}

#[tauri::command]
fn network_status(app: AppHandle) -> NetworkStatus {
    let provider = TailscaleNetworkProvider::new();
    let status = provider.status();

    emit_log(
        &app,
        LogSource::Network,
        if status.connected {
            LogLevel::Success
        } else {
            LogLevel::Warn
        },
        &status.message,
        Some(json!({
            "installed": status.installed,
            "connected": status.connected,
            "ipv4": status.ipv4,
            "lanIpv4": status.lan_ipv4,
            "dnsName": status.dns_name
        })),
    );

    status
}

#[tauri::command]
fn config_load() -> CoLinkConfig {
    load_config()
}

#[tauri::command]
fn config_save(app: AppHandle, config: CoLinkConfig) -> Result<CoLinkConfig, String> {
    let saved = save_config(&config)?;
    emit_log(
        &app,
        LogSource::Rust,
        LogLevel::Info,
        format!(
            "Preferencias salvas ({} @ {}fps, {} Mbps, audio={}).",
            saved.resolution,
            saved.fps,
            saved.bitrate_mbps,
            if saved.audio_enabled { "ON" } else { "OFF" }
        ),
        None,
    );
    Ok(saved)
}

#[tauri::command]
fn capture_list_targets() -> Vec<CaptureTarget> {
    enumerate_capture_targets()
}

#[tauri::command]
async fn stream_start(
    app: AppHandle,
    gamepad: State<'_, ManagedGamepad>,
    streaming: State<'_, ManagedStreaming>,
    options: StreamingStartOptions,
) -> Result<StreamingStats, String> {
    streaming
        .0
        .start(app, Arc::clone(&gamepad.0), options)
        .await
}

#[tauri::command]
async fn stream_stop(
    app: AppHandle,
    gamepad: State<'_, ManagedGamepad>,
    streaming: State<'_, ManagedStreaming>,
) -> Result<StreamingStats, String> {
    streaming.0.stop(&app, &gamepad.0).await;
    Ok(streaming.0.stats())
}

#[tauri::command]
async fn stream_handle_remote_signal(
    app: AppHandle,
    streaming: State<'_, ManagedStreaming>,
    signal_type: String,
    payload: Value,
) -> Result<(), String> {
    streaming
        .0
        .handle_remote_signal(&app, &signal_type, payload)
        .await
}

#[tauri::command]
fn stream_stats(streaming: State<'_, ManagedStreaming>) -> StreamingStats {
    streaming.0.stats()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let gamepad = create_gamepad_service(app.handle().clone());
            let streaming = Arc::new(StreamingService::new());
            app.manage(ManagedGamepad(gamepad));
            app.manage(ManagedStreaming(streaming));
            emit_log(
                app.handle(),
                LogSource::Rust,
                LogLevel::Info,
                "Backend nativo CoLink inicializado (ViGEmBus + WGC + OpenH264 + WASAPI/Opus + WebRTC).",
                None,
            );
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { .. } = event {
                let app_handle = window.app_handle().clone();
                if let (Some(gp), Some(st)) = (
                    window.try_state::<ManagedGamepad>(),
                    window.try_state::<ManagedStreaming>(),
                ) {
                    let gp_arc = Arc::clone(&gp.0);
                    let st_arc = Arc::clone(&st.0);
                    tauri::async_runtime::block_on(async move {
                        st_arc.stop(&app_handle, &gp_arc).await;
                    });
                    let _ = gp.0.disconnect();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            gamepad_check_driver,
            gamepad_status,
            gamepad_connect,
            gamepad_disconnect,
            gamepad_update,
            gamepad_release_all,
            network_status,
            config_load,
            config_save,
            capture_list_targets,
            stream_start,
            stream_stop,
            stream_handle_remote_signal,
            stream_stats,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
