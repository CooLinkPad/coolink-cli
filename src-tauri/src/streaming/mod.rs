use std::sync::{
    atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    Arc,
};
use std::time::{Duration, Instant};

use bytes::Bytes;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::AppHandle;
use tokio::sync::{mpsc, Mutex};
use webrtc::api::interceptor_registry::register_default_interceptors;
use webrtc::api::media_engine::{MediaEngine, MIME_TYPE_H264, MIME_TYPE_OPUS};
use webrtc::api::APIBuilder;
use webrtc::data_channel::data_channel_init::RTCDataChannelInit;
use webrtc::data_channel::data_channel_message::DataChannelMessage;
use webrtc::ice_transport::ice_candidate::RTCIceCandidateInit;
use webrtc::ice_transport::ice_server::RTCIceServer;
use webrtc::interceptor::registry::Registry;
use webrtc::media::Sample;
use webrtc::peer_connection::configuration::RTCConfiguration;
use webrtc::peer_connection::sdp::session_description::RTCSessionDescription;
use webrtc::peer_connection::RTCPeerConnection;
use webrtc::rtp_transceiver::rtp_codec::RTCRtpCodecCapability;
use webrtc::track::track_local::track_local_static_sample::TrackLocalStaticSample;
use webrtc::track::track_local::TrackLocal;

use crate::capture::{LatestFrameSlot, VideoCaptureHandle};
use crate::config::CoLinkConfig;
use crate::encoder::create_best_video_encoder;
use crate::events::{
    emit_gamepad_status, emit_log, emit_stream_stats, emit_webrtc_signal, LogLevel, LogSource,
    WebRtcSignalEvent,
};
use crate::gamepad::{GamepadService, GamepadState};

#[cfg(windows)]
use crate::capture::audio::AudioCaptureHandle;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IceServerConfig {
    pub urls: Vec<String>,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub credential: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamingStartOptions {
    pub target_id: String,
    pub resolution: String,
    pub fps: u32,
    pub bitrate_mbps: u32,
    pub audio_enabled: bool,
    pub capture_cursor: bool,
    #[serde(default)]
    pub ice_servers: Vec<IceServerConfig>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamingStats {
    pub active: bool,
    pub ice_state: String,
    pub peer_state: String,
    pub data_channel_state: String,
    pub target_title: String,
    pub width: u32,
    pub height: u32,
    pub target_fps: u32,
    pub actual_fps: f32,
    pub bitrate_kbps: u32,
    pub video_frames_sent: u64,
    pub audio_packets_sent: u64,
    pub gamepad_packets_received: u64,
    pub gamepad_packets_per_sec: u32,
    pub audio_active: bool,
    pub encoder_name: String,
}

impl Default for StreamingStats {
    fn default() -> Self {
        Self {
            active: false,
            ice_state: "new".into(),
            peer_state: "new".into(),
            data_channel_state: "closed".into(),
            target_title: String::new(),
            width: 1280,
            height: 720,
            target_fps: 60,
            actual_fps: 0.0,
            bitrate_kbps: 0,
            video_frames_sent: 0,
            audio_packets_sent: 0,
            gamepad_packets_received: 0,
            gamepad_packets_per_sec: 0,
            audio_active: false,
            encoder_name: String::new(),
        }
    }
}

struct ActiveStream {
    peer: Arc<RTCPeerConnection>,
    stop_flag: Arc<AtomicBool>,
    keyframe_requested: Arc<AtomicBool>,
    frame_slot: Arc<LatestFrameSlot>,
    encoder_thread: Option<std::thread::JoinHandle<()>>,
    #[cfg(windows)]
    video_capture: Option<VideoCaptureHandle>,
    #[cfg(windows)]
    audio_capture: Option<AudioCaptureHandle>,
    tasks: Vec<tauri::async_runtime::JoinHandle<()>>,
}

pub struct StreamingService {
    active: Mutex<Option<ActiveStream>>,
    stats: Arc<std::sync::Mutex<StreamingStats>>,
}

impl Default for StreamingService {
    fn default() -> Self {
        Self::new()
    }
}

impl StreamingService {
    pub fn new() -> Self {
        Self {
            active: Mutex::new(None),
            stats: Arc::new(std::sync::Mutex::new(StreamingStats::default())),
        }
    }

    pub fn stats(&self) -> StreamingStats {
        self.stats
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    pub async fn start(
        &self,
        app: AppHandle,
        gamepad: Arc<GamepadService>,
        options: StreamingStartOptions,
    ) -> Result<StreamingStats, String> {
        self.stop(&app, &gamepad).await;

        let cfg = CoLinkConfig {
            resolution: options.resolution.clone(),
            fps: options.fps,
            bitrate_mbps: options.bitrate_mbps,
            audio_enabled: options.audio_enabled,
            capture_cursor: options.capture_cursor,
        }
        .sanitized();

        let (dst_w, dst_h) = cfg.target_dimensions();
        let fps = cfg.fps;
        let bitrate_bps = cfg.bitrate_mbps * 1_000_000;

        // Ensure virtual gamepad is plugged for Player 2
        if !gamepad.status().connected {
            match gamepad.connect() {
                Ok(gp_status) => emit_gamepad_status(&app, &gp_status),
                Err(err) => {
                    emit_log(
                        &app,
                        LogSource::Driver,
                        LogLevel::Warn,
                        format!("Streaming iniciado sem gamepad virtual: {err}"),
                        None,
                    );
                }
            }
        }

        let mut media_engine = MediaEngine::default();
        media_engine
            .register_default_codecs()
            .map_err(|e| format!("Falha ao registrar codecs WebRTC: {e}"))?;

        let mut registry = Registry::new();
        registry = register_default_interceptors(registry, &mut media_engine)
            .map_err(|e| format!("Falha nos interceptors WebRTC: {e}"))?;

        let api = APIBuilder::new()
            .with_media_engine(media_engine)
            .with_interceptor_registry(registry)
            .build();

        let ice_servers: Vec<RTCIceServer> = if options.ice_servers.is_empty() {
            vec![RTCIceServer {
                urls: vec![
                    "stun:stun.cloudflare.com:3478".to_owned(),
                    "stun:stun.l.google.com:19302".to_owned(),
                ],
                ..Default::default()
            }]
        } else {
            options
                .ice_servers
                .iter()
                .filter(|s| !s.urls.is_empty())
                .map(|s| RTCIceServer {
                    urls: s.urls.clone(),
                    username: s.username.clone(),
                    credential: s.credential.clone(),
                })
                .collect()
        };

        let has_turn = ice_servers
            .iter()
            .any(|s| s.urls.iter().any(|u| u.starts_with("turn:") || u.starts_with("turns:")));

        emit_log(
            &app,
            LogSource::Streaming,
            LogLevel::Info,
            if has_turn {
                format!(
                    "WebRTC ICE configurado com STUN + TURN ({} servidores).",
                    ice_servers.len()
                )
            } else {
                format!(
                    "WebRTC ICE configurado somente com STUN gratuito ({} servidores).",
                    ice_servers.len()
                )
            },
            None,
        );

        let peer = Arc::new(
            api.new_peer_connection(RTCConfiguration {
                ice_servers,
                ..Default::default()
            })
            .await
            .map_err(|e| format!("Falha ao criar RTCPeerConnection: {e}"))?,
        );

        let video_track = Arc::new(TrackLocalStaticSample::new(
            RTCRtpCodecCapability {
                mime_type: MIME_TYPE_H264.to_owned(),
                ..Default::default()
            },
            "colink-video".to_owned(),
            "colink-stream".to_owned(),
        ));

        let video_sender = peer
            .add_track(Arc::clone(&video_track) as Arc<dyn TrackLocal + Send + Sync>)
            .await
            .map_err(|e| format!("Falha ao adicionar trilha de video: {e}"))?;

        let audio_track = Arc::new(TrackLocalStaticSample::new(
            RTCRtpCodecCapability {
                mime_type: MIME_TYPE_OPUS.to_owned(),
                ..Default::default()
            },
            "colink-audio".to_owned(),
            "colink-stream".to_owned(),
        ));

        let audio_sender = peer
            .add_track(Arc::clone(&audio_track) as Arc<dyn TrackLocal + Send + Sync>)
            .await
            .map_err(|e| format!("Falha ao adicionar trilha de audio: {e}"))?;

        let stop_flag = Arc::new(AtomicBool::new(false));
        let keyframe_requested = Arc::new(AtomicBool::new(true));
        let video_frames_sent = Arc::new(AtomicU64::new(0));
        let video_bytes_window = Arc::new(AtomicU64::new(0));
        let video_frames_window = Arc::new(AtomicU32::new(0));
        let audio_packets_sent = Arc::new(AtomicU64::new(0));
        let gamepad_packets_received = Arc::new(AtomicU64::new(0));
        let gamepad_packets_window = Arc::new(AtomicU32::new(0));

        // Create low-latency unordered/unreliable DataChannel for GamepadState
        let dc_init = RTCDataChannelInit {
            ordered: Some(false),
            max_retransmits: Some(0),
            ..Default::default()
        };
        let data_channel = peer
            .create_data_channel("gamepad", Some(dc_init))
            .await
            .map_err(|e| format!("Falha ao criar DataChannel gamepad: {e}"))?;

        {
            let stats_ref = Arc::clone(&self.stats);
            let app_ref = app.clone();
            let kf_ref = Arc::clone(&keyframe_requested);
            let gp_ref = Arc::clone(&gamepad);
            data_channel.on_open(Box::new(move || {
                gp_ref.reset_sequence();
                kf_ref.store(true, Ordering::Release);
                let snapshot = {
                    let mut s = stats_ref.lock().unwrap_or_else(|p| p.into_inner());
                    s.data_channel_state = "open".into();
                    s.clone()
                };
                emit_stream_stats(&app_ref, &snapshot);
                emit_log(
                    &app_ref,
                    LogSource::Streaming,
                    LogLevel::Success,
                    "DataChannel 'gamepad' aberto! Recebendo comandos do celular em baixa latencia.",
                    None,
                );
                Box::pin(async {})
            }));
        }

        {
            let gp_ref = Arc::clone(&gamepad);
            let gp_total = Arc::clone(&gamepad_packets_received);
            let gp_win = Arc::clone(&gamepad_packets_window);
            data_channel.on_message(Box::new(move |msg: DataChannelMessage| {
                if let Ok(state) = serde_json::from_slice::<GamepadState>(&msg.data)
                    && gp_ref.apply_state(&state).is_ok()
                {
                    gp_total.fetch_add(1, Ordering::Relaxed);
                    gp_win.fetch_add(1, Ordering::Relaxed);
                }
                Box::pin(async {})
            }));
        }

        {
            let stats_ref = Arc::clone(&self.stats);
            let app_ref = app.clone();
            let gp_ref = Arc::clone(&gamepad);
            data_channel.on_close(Box::new(move || {
                let _ = gp_ref.release_all();
                let snapshot = {
                    let mut s = stats_ref.lock().unwrap_or_else(|p| p.into_inner());
                    s.data_channel_state = "closed".into();
                    s.clone()
                };
                emit_stream_stats(&app_ref, &snapshot);
                emit_log(
                    &app_ref,
                    LogSource::Streaming,
                    LogLevel::Warn,
                    "DataChannel 'gamepad' fechado — controles liberados automaticamente.",
                    None,
                );
                Box::pin(async {})
            }));
        }

        // ICE candidates -> Frontend Angular -> coolink-api -> Mobile
        {
            let app_ref = app.clone();
            peer.on_ice_candidate(Box::new(move |candidate| {
                let app_inner = app_ref.clone();
                Box::pin(async move {
                    if let Some(cand) = candidate
                        && let Ok(init) = cand.to_json()
                        && let Ok(payload) = serde_json::to_value(&init)
                    {
                        emit_webrtc_signal(
                            &app_inner,
                            &WebRtcSignalEvent {
                                signal_type: "ice-candidate".into(),
                                payload,
                            },
                        );
                    }
                })
            }));
        }

        // ICE connection state telemetry & safety release
        {
            let stats_ref = Arc::clone(&self.stats);
            let app_ref = app.clone();
            let gp_ref = Arc::clone(&gamepad);
            let kf_ref = Arc::clone(&keyframe_requested);
            peer.on_ice_connection_state_change(Box::new(move |ice_state| {
                let state_str = format!("{ice_state:?}").to_lowercase();
                if state_str.contains("connected") || state_str.contains("completed") {
                    kf_ref.store(true, Ordering::Release);
                }
                if state_str.contains("disconnected")
                    || state_str.contains("failed")
                    || state_str.contains("closed")
                {
                    let _ = gp_ref.release_all();
                }
                let snapshot = {
                    let mut s = stats_ref.lock().unwrap_or_else(|p| p.into_inner());
                    s.ice_state = state_str.clone();
                    s.clone()
                };
                emit_stream_stats(&app_ref, &snapshot);
                emit_log(
                    &app_ref,
                    LogSource::Streaming,
                    if state_str.contains("connected") || state_str.contains("completed") {
                        LogLevel::Success
                    } else if state_str.contains("failed") || state_str.contains("disconnected") {
                        LogLevel::Warn
                    } else {
                        LogLevel::Info
                    },
                    format!("WebRTC ICE state: {state_str}"),
                    None,
                );
                Box::pin(async {})
            }));
        }

        {
            let stats_ref = Arc::clone(&self.stats);
            let app_ref = app.clone();
            peer.on_peer_connection_state_change(Box::new(move |peer_state| {
                let state_str = format!("{peer_state:?}").to_lowercase();
                let snapshot = {
                    let mut s = stats_ref.lock().unwrap_or_else(|p| p.into_inner());
                    s.peer_state = state_str;
                    s.clone()
                };
                emit_stream_stats(&app_ref, &snapshot);
                Box::pin(async {})
            }));
        }

        // Start WGC video capture
        let frame_slot = Arc::new(LatestFrameSlot::default());
        #[cfg(windows)]
        let video_capture = VideoCaptureHandle::start(
            &options.target_id,
            dst_w,
            dst_h,
            fps,
            cfg.capture_cursor,
            Arc::clone(&frame_slot),
        )?;
        #[cfg(windows)]
        let target_title = video_capture.target_title.clone();
        #[cfg(not(windows))]
        let target_title = "Unsupported".to_string();

        // Optional WASAPI loopback audio capture -> Opus
        let mut tasks = Vec::new();
        #[cfg(windows)]
        let mut audio_capture: Option<AudioCaptureHandle> = None;
        let mut audio_active = false;

        #[cfg(windows)]
        if cfg.audio_enabled {
            let (audio_tx, mut audio_rx) = mpsc::channel::<Vec<u8>>(16);
            match AudioCaptureHandle::start(audio_tx) {
                Ok(handle) => {
                    audio_capture = Some(handle);
                    audio_active = true;
                    let audio_track_ref = Arc::clone(&audio_track);
                    let audio_stop = Arc::clone(&stop_flag);
                    let audio_count = Arc::clone(&audio_packets_sent);
                    tasks.push(tauri::async_runtime::spawn(async move {
                        while !audio_stop.load(Ordering::Acquire) {
                            match tokio::time::timeout(
                                Duration::from_millis(200),
                                audio_rx.recv(),
                            )
                            .await
                            {
                                Ok(Some(opus_bytes)) => {
                                    let sample = Sample {
                                        data: Bytes::from(opus_bytes),
                                        duration: Duration::from_millis(20),
                                        ..Default::default()
                                    };
                                    if audio_track_ref.write_sample(&sample).await.is_ok() {
                                        audio_count.fetch_add(1, Ordering::Relaxed);
                                    }
                                }
                                Ok(None) => break,
                                Err(_) => continue,
                            }
                        }
                    }));
                }
                Err(err) => {
                    emit_log(
                        &app,
                        LogSource::Streaming,
                        LogLevel::Warn,
                        format!("Audio WASAPI indisponivel (continuando somente video): {err}"),
                        None,
                    );
                }
            }
        }

        // Drain RTCP packets on audio sender so internal interceptor buffers never stall
        {
            let rtcp_stop = Arc::clone(&stop_flag);
            tasks.push(tauri::async_runtime::spawn(async move {
                let mut rtcp_buf = vec![0u8; 1500];
                while !rtcp_stop.load(Ordering::Acquire) {
                    match tokio::time::timeout(
                        Duration::from_millis(500),
                        audio_sender.read(&mut rtcp_buf),
                    )
                    .await
                    {
                        Ok(Ok(_)) => {}
                        Ok(Err(_)) => break,
                        Err(_) => continue,
                    }
                }
            }));
        }

        // RTCP reader task (handles PLI / FIR keyframe requests from browser with 750ms cooldown
        // to prevent keyframe storms over high-RTT internet routes)
        {
            let rtcp_stop = Arc::clone(&stop_flag);
            let kf_ref = Arc::clone(&keyframe_requested);
            tasks.push(tauri::async_runtime::spawn(async move {
                let mut rtcp_buf = vec![0u8; 1500];
                let pli_cooldown = Duration::from_millis(750);
                let mut last_pli_at: Option<Instant> = None;
                while !rtcp_stop.load(Ordering::Acquire) {
                    match tokio::time::timeout(
                        Duration::from_millis(250),
                        video_sender.read(&mut rtcp_buf),
                    )
                    .await
                    {
                        Ok(Ok((packets, _))) => {
                            let wants_kf = packets.iter().any(|pkt| {
                                let debug = format!("{pkt:?}");
                                debug.contains("PictureLossIndication")
                                    || debug.contains("FullIntraRequest")
                            });
                            if wants_kf {
                                let allowed = last_pli_at
                                    .is_none_or(|prev| prev.elapsed() >= pli_cooldown);
                                if allowed {
                                    last_pli_at = Some(Instant::now());
                                    kf_ref.store(true, Ordering::Release);
                                }
                            }
                        }
                        Ok(Err(_)) => break,
                        Err(_) => continue,
                    }
                }
            }));
        }

        // Dedicated OS thread for H.264 encoding (Media Foundation GPU HW first, OpenH264 CPU fallback).
        // Event-driven via Condvar directly from WGC for VSync-locked smoothness + real monotonic timestamps.
        let (encoded_tx, mut encoded_rx) = mpsc::channel::<(Bytes, Duration)>(2);
        let encoder_thread = {
            let enc_stop = Arc::clone(&stop_flag);
            let kf_ref = Arc::clone(&keyframe_requested);
            let slot_ref = Arc::clone(&frame_slot);
            let stats_ref = Arc::clone(&self.stats);
            let app_ref = app.clone();

            std::thread::Builder::new()
                .name("colink-video-encoder".into())
                .spawn(move || {
                    let (mut encoder, hw_fallback_reason) =
                        match create_best_video_encoder(dst_w, dst_h, bitrate_bps, fps) {
                            Ok(pair) => pair,
                            Err(err) => {
                                emit_log(&app_ref, LogSource::Streaming, LogLevel::Error, err, None);
                                return;
                            }
                        };

                    let enc_name = encoder.name().to_string();
                    {
                        let mut s = stats_ref.lock().unwrap_or_else(|p| p.into_inner());
                        s.encoder_name = enc_name.clone();
                    }

                    if let Some(reason) = hw_fallback_reason {
                        emit_log(
                            &app_ref,
                            LogSource::Streaming,
                            LogLevel::Warn,
                            format!(
                                "Encoder GPU indisponivel ({reason}) — usando {enc_name} com controle estrito de bitrate."
                            ),
                            None,
                        );
                    } else {
                        emit_log(
                            &app_ref,
                            LogSource::Streaming,
                            LogLevel::Success,
                            format!(
                                "Encoder acelerado por hardware ativo: {enc_name} ({dst_w}x{dst_h} @ {fps}fps, {} Mbps CBR).",
                                bitrate_bps / 1_000_000
                            ),
                            None,
                        );
                    }

                    let stream_started = Instant::now();
                    let mut last_version = 0u64;
                    let mut last_sent_at = Instant::now();
                    let min_dur = Duration::from_millis(8);
                    let max_dur = Duration::from_millis(250);

                    while !enc_stop.load(Ordering::Acquire) {
                        let Some((frame, version, is_new)) =
                            slot_ref.wait_next(last_version, Duration::from_millis(200))
                        else {
                            break;
                        };

                        if enc_stop.load(Ordering::Acquire) {
                            break;
                        }

                        let force_kf = kf_ref.swap(false, Ordering::AcqRel);
                        if !is_new && !force_kf && last_sent_at.elapsed() < Duration::from_millis(200)
                        {
                            continue;
                        }

                        last_version = version;
                        if force_kf {
                            encoder.force_keyframe();
                        }

                        let ts_ms = stream_started.elapsed().as_millis() as u64;
                        if let Ok(h264_bytes) = encoder.encode_frame(&frame, ts_ms)
                            && !h264_bytes.is_empty()
                        {
                            let now = Instant::now();
                            let elapsed = now
                                .saturating_duration_since(last_sent_at)
                                .clamp(min_dur, max_dur);
                            last_sent_at = now;

                            // Non-blocking try_send: drops stale frame if RTP writer is behind
                            let _ = encoded_tx.try_send((Bytes::from(h264_bytes), elapsed));
                        }
                    }
                })
                .ok()
        };

        // Lean async RTP sample writer
        {
            let rtp_stop = Arc::clone(&stop_flag);
            let track_ref = Arc::clone(&video_track);
            let frames_total = Arc::clone(&video_frames_sent);
            let frames_win = Arc::clone(&video_frames_window);
            let bytes_win = Arc::clone(&video_bytes_window);

            tasks.push(tauri::async_runtime::spawn(async move {
                while !rtp_stop.load(Ordering::Acquire) {
                    match tokio::time::timeout(Duration::from_millis(200), encoded_rx.recv()).await
                    {
                        Ok(Some((data, duration))) => {
                            let len = data.len() as u64;
                            let sample = Sample {
                                data,
                                duration,
                                ..Default::default()
                            };
                            if track_ref.write_sample(&sample).await.is_ok() {
                                frames_total.fetch_add(1, Ordering::Relaxed);
                                frames_win.fetch_add(1, Ordering::Relaxed);
                                bytes_win.fetch_add(len, Ordering::Relaxed);
                            }
                        }
                        Ok(None) => break,
                        Err(_) => continue,
                    }
                }
            }));
        }

        // Telemetry ticker (every 1s)
        {
            let stat_stop = Arc::clone(&stop_flag);
            let stats_ref = Arc::clone(&self.stats);
            let frames_total = Arc::clone(&video_frames_sent);
            let frames_win = Arc::clone(&video_frames_window);
            let bytes_win = Arc::clone(&video_bytes_window);
            let audio_total = Arc::clone(&audio_packets_sent);
            let gp_total = Arc::clone(&gamepad_packets_received);
            let gp_win = Arc::clone(&gamepad_packets_window);
            let app_ref = app.clone();

            tasks.push(tauri::async_runtime::spawn(async move {
                let mut last_tick = Instant::now();
                let mut interval = tokio::time::interval(Duration::from_secs(1));
                loop {
                    interval.tick().await;
                    if stat_stop.load(Ordering::Acquire) {
                        break;
                    }
                    let elapsed = last_tick.elapsed().as_secs_f32().max(0.1);
                    last_tick = Instant::now();

                    let fw = frames_win.swap(0, Ordering::AcqRel);
                    let bw = bytes_win.swap(0, Ordering::AcqRel);
                    let gw = gp_win.swap(0, Ordering::AcqRel);

                    let snapshot = {
                        let mut s = stats_ref.lock().unwrap_or_else(|p| p.into_inner());
                        s.actual_fps = ((fw as f32 / elapsed) * 10.0).round() / 10.0;
                        s.bitrate_kbps = (((bw * 8) as f32 / elapsed) / 1000.0) as u32;
                        s.video_frames_sent = frames_total.load(Ordering::Relaxed);
                        s.audio_packets_sent = audio_total.load(Ordering::Relaxed);
                        s.gamepad_packets_received = gp_total.load(Ordering::Relaxed);
                        s.gamepad_packets_per_sec = (gw as f32 / elapsed).round() as u32;
                        s.clone()
                    };
                    emit_stream_stats(&app_ref, &snapshot);
                }
            }));
        }

        // Create and emit SDP Offer
        let offer = peer
            .create_offer(None)
            .await
            .map_err(|e| format!("Falha ao criar SDP Offer: {e}"))?;
        peer.set_local_description(offer.clone())
            .await
            .map_err(|e| format!("Falha ao definir local description: {e}"))?;

        let offer_payload =
            serde_json::to_value(&offer).map_err(|e| format!("Falha ao serializar Offer: {e}"))?;

        let initial_stats = StreamingStats {
            active: true,
            ice_state: "checking".into(),
            peer_state: "connecting".into(),
            data_channel_state: "connecting".into(),
            target_title: target_title.clone(),
            width: dst_w as u32,
            height: dst_h as u32,
            target_fps: fps,
            actual_fps: 0.0,
            bitrate_kbps: 0,
            video_frames_sent: 0,
            audio_packets_sent: 0,
            gamepad_packets_received: 0,
            gamepad_packets_per_sec: 0,
            audio_active,
            encoder_name: "Inicializando...".into(),
        };

        {
            let mut s = self.stats.lock().unwrap_or_else(|p| p.into_inner());
            *s = initial_stats.clone();
        }

        {
            let mut active_guard = self.active.lock().await;
            *active_guard = Some(ActiveStream {
                peer,
                stop_flag,
                keyframe_requested,
                frame_slot,
                encoder_thread,
                #[cfg(windows)]
                video_capture: Some(video_capture),
                #[cfg(windows)]
                audio_capture,
                tasks,
            });
        }

        emit_stream_stats(&app, &initial_stats);
        emit_webrtc_signal(
            &app,
            &WebRtcSignalEvent {
                signal_type: "offer".into(),
                payload: offer_payload,
            },
        );
        emit_log(
            &app,
            LogSource::Streaming,
            LogLevel::Info,
            format!(
                "Streaming iniciado: \"{target_title}\" ({dst_w}x{dst_h} @ {fps}fps, {} Mbps, audio={}). SDP Offer enviado.",
                cfg.bitrate_mbps,
                if audio_active { "ON" } else { "OFF" }
            ),
            Some(json!({
                "target": target_title,
                "width": dst_w,
                "height": dst_h,
                "fps": fps,
                "bitrateMbps": cfg.bitrate_mbps,
                "audioActive": audio_active
            })),
        );

        Ok(initial_stats)
    }

    pub async fn handle_remote_signal(
        &self,
        app: &AppHandle,
        signal_type: &str,
        payload: Value,
    ) -> Result<(), String> {
        let (peer, kf_ref) = {
            let guard = self.active.lock().await;
            let Some(active) = guard.as_ref() else {
                return Err("Nenhum streaming WebRTC ativo no Host.".into());
            };
            (Arc::clone(&active.peer), Arc::clone(&active.keyframe_requested))
        };

        match signal_type {
            "answer" => {
                let answer: RTCSessionDescription = serde_json::from_value(payload)
                    .map_err(|e| format!("SDP Answer invalido: {e}"))?;
                peer.set_remote_description(answer)
                    .await
                    .map_err(|e| format!("Falha ao aplicar SDP Answer: {e}"))?;
                kf_ref.store(true, Ordering::Release);
                emit_log(
                    app,
                    LogSource::Streaming,
                    LogLevel::Success,
                    "SDP Answer recebido do celular e aplicado no Peer WebRTC.",
                    None,
                );
                Ok(())
            }
            "ice-candidate" => {
                let candidate: RTCIceCandidateInit = serde_json::from_value(payload)
                    .map_err(|e| format!("ICE candidate invalido: {e}"))?;
                if !candidate.candidate.is_empty() {
                    peer.add_ice_candidate(candidate)
                        .await
                        .map_err(|e| format!("Falha ao adicionar ICE candidate: {e}"))?;
                }
                Ok(())
            }
            other => Err(format!("Tipo de sinal WebRTC nao suportado: {other}")),
        }
    }

    pub async fn stop(&self, app: &AppHandle, gamepad: &GamepadService) {
        let taken = {
            let mut guard = self.active.lock().await;
            guard.take()
        };

        if let Some(mut active) = taken {
            active.stop_flag.store(true, Ordering::Release);
            active.frame_slot.close();
            #[cfg(windows)]
            if let Some(mut vc) = active.video_capture.take() {
                vc.stop();
            }
            if let Some(handle) = active.encoder_thread.take() {
                let _ = handle.join();
            }
            #[cfg(windows)]
            if let Some(mut ac) = active.audio_capture.take() {
                ac.stop();
            }
            for task in active.tasks {
                task.abort();
            }
            let _ = active.peer.close().await;
            let _ = gamepad.release_all();

            emit_log(
                app,
                LogSource::Streaming,
                LogLevel::Info,
                "Streaming WebRTC encerrado e controles liberados.",
                None,
            );
        }

        let reset = StreamingStats::default();
        {
            let mut s = self.stats.lock().unwrap_or_else(|p| p.into_inner());
            *s = reset.clone();
        }
        emit_stream_stats(app, &reset);
    }
}
