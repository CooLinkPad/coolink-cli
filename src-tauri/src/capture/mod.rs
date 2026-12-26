#[cfg(windows)]
pub mod audio;

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Condvar, Mutex,
};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::encoder::{rgba_or_bgra_to_yuv420_scaled, Yuv420Frame};

#[cfg(windows)]
use windows_capture::{
    capture::{CaptureControl, Context, GraphicsCaptureApiHandler},
    frame::Frame,
    graphics_capture_api::InternalCaptureControl,
    monitor::Monitor,
    settings::{
        ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
        MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
    },
    window::Window,
};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureTarget {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub process_name: Option<String>,
    pub width: u32,
    pub height: u32,
    pub is_primary: bool,
}

#[cfg(windows)]
pub fn enumerate_capture_targets() -> Vec<CaptureTarget> {
    let mut targets = Vec::new();
    let primary_handle = Monitor::primary().ok().map(|m| m.as_raw_hmonitor() as usize);

    if let Ok(monitors) = Monitor::enumerate() {
        for (idx, monitor) in monitors.into_iter().enumerate() {
            let width = monitor.width().unwrap_or(0);
            let height = monitor.height().unwrap_or(0);
            if width == 0 || height == 0 {
                continue;
            }
            let name = monitor
                .name()
                .ok()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("Monitor {}", idx + 1));
            let is_primary = primary_handle == Some(monitor.as_raw_hmonitor() as usize);
            targets.push(CaptureTarget {
                id: format!("monitor:{}", idx + 1),
                kind: "monitor".into(),
                title: if is_primary {
                    format!("{name} (Principal — {width}x{height})")
                } else {
                    format!("{name} ({width}x{height})")
                },
                process_name: None,
                width,
                height,
                is_primary,
            });
        }
    }

    if let Ok(windows) = Window::enumerate() {
        for win in windows {
            let Ok(title) = win.title() else {
                continue;
            };
            let trimmed = title.trim();
            if trimmed.is_empty() || trimmed.contains("CoLink — Host Desktop") {
                continue;
            }
            let w = win.width().unwrap_or(0);
            let h = win.height().unwrap_or(0);
            if w < 200 || h < 150 {
                continue;
            }
            let hwnd = win.as_raw_hwnd() as usize;
            let process_name = win.process_name().ok();
            targets.push(CaptureTarget {
                id: format!("window:{hwnd}"),
                kind: "window".into(),
                title: trimmed.to_string(),
                process_name,
                width: w as u32,
                height: h as u32,
                is_primary: false,
            });
        }
    }

    targets
}

#[cfg(not(windows))]
pub fn enumerate_capture_targets() -> Vec<CaptureTarget> {
    Vec::new()
}

struct FrameSlotInner {
    frame: Option<Arc<Yuv420Frame>>,
    version: u64,
    closed: bool,
}

/// Condvar-backed latest-frame-wins handoff between WGC capture thread and video encoder thread.
/// Eliminates polling jitter and clones only an `Arc` pointer instead of 1.4 MB per frame.
pub struct LatestFrameSlot {
    inner: Mutex<FrameSlotInner>,
    ready: Condvar,
}

impl Default for LatestFrameSlot {
    fn default() -> Self {
        Self {
            inner: Mutex::new(FrameSlotInner {
                frame: None,
                version: 0,
                closed: false,
            }),
            ready: Condvar::new(),
        }
    }
}

impl LatestFrameSlot {
    pub fn publish(&self, frame: Arc<Yuv420Frame>) {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.frame = Some(frame);
        guard.version = guard.version.wrapping_add(1);
        self.ready.notify_one();
    }

    pub fn close(&self) {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.closed = true;
        self.ready.notify_all();
    }

    /// Waits for a newer frame than `last_version`, or returns the latest frame on timeout
    /// so static screens still send periodic keep-alive/keyframe updates.
    pub fn wait_next(
        &self,
        last_version: u64,
        timeout: Duration,
    ) -> Option<(Arc<Yuv420Frame>, u64, bool)> {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        if guard.closed {
            return None;
        }

        if guard.version == last_version {
            let (next_guard, _) = self
                .ready
                .wait_timeout(guard, timeout)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard = next_guard;
        }

        if guard.closed {
            return None;
        }

        let is_new = guard.version != last_version;
        guard
            .frame
            .as_ref()
            .map(|f| (Arc::clone(f), guard.version, is_new))
    }
}

#[cfg(windows)]
struct WgcFlags {
    dst_w: usize,
    dst_h: usize,
    min_frame_interval: Duration,
    slot: Arc<LatestFrameSlot>,
    stop_flag: Arc<AtomicBool>,
}

#[cfg(windows)]
struct WgcCaptureHandler {
    dst_w: usize,
    dst_h: usize,
    min_frame_interval: Duration,
    last_converted: Option<Instant>,
    slot: Arc<LatestFrameSlot>,
    stop_flag: Arc<AtomicBool>,
    // Ping-pong reusable buffers so zero heap allocations occur after warmup
    buffers: [Arc<Yuv420Frame>; 2],
    next_buf: usize,
}

#[cfg(windows)]
impl GraphicsCaptureApiHandler for WgcCaptureHandler {
    type Flags = WgcFlags;
    type Error = Box<dyn std::error::Error + Send + Sync>;

    fn new(ctx: Context<Self::Flags>) -> Result<Self, Self::Error> {
        let flags = ctx.flags;
        Ok(Self {
            dst_w: flags.dst_w,
            dst_h: flags.dst_h,
            min_frame_interval: flags.min_frame_interval,
            last_converted: None,
            slot: flags.slot,
            stop_flag: flags.stop_flag,
            buffers: [
                Arc::new(Yuv420Frame::new(flags.dst_w, flags.dst_h)),
                Arc::new(Yuv420Frame::new(flags.dst_w, flags.dst_h)),
            ],
            next_buf: 0,
        })
    }

    fn on_frame_arrived(
        &mut self,
        frame: &mut Frame,
        capture_control: InternalCaptureControl,
    ) -> Result<(), Self::Error> {
        if self.stop_flag.load(Ordering::Acquire) {
            capture_control.stop();
            return Ok(());
        }

        if let Some(prev) = self.last_converted
            && prev.elapsed() < self.min_frame_interval
        {
            return Ok(());
        }
        self.last_converted = Some(Instant::now());

        let src_w = frame.width() as usize;
        let src_h = frame.height() as usize;
        if src_w < 2 || src_h < 2 {
            return Ok(());
        }

        let mut buffer = frame.buffer()?;
        let row_pitch = buffer.row_pitch() as usize;
        let is_bgra = buffer.color_format() == ColorFormat::Bgra8;
        let raw = buffer.as_raw_buffer();

        let slot_idx = self.next_buf;
        self.next_buf ^= 1;

        let target_yuv = Arc::make_mut(&mut self.buffers[slot_idx]);
        rgba_or_bgra_to_yuv420_scaled(
            raw,
            src_w,
            src_h,
            row_pitch,
            is_bgra,
            self.dst_w,
            self.dst_h,
            target_yuv,
        );

        self.slot.publish(Arc::clone(&self.buffers[slot_idx]));
        Ok(())
    }

    fn on_closed(&mut self) -> Result<(), Self::Error> {
        self.stop_flag.store(true, Ordering::Release);
        self.slot.close();
        Ok(())
    }
}

#[cfg(windows)]
pub struct VideoCaptureHandle {
    stop_flag: Arc<AtomicBool>,
    slot: Arc<LatestFrameSlot>,
    control: Option<CaptureControl<WgcCaptureHandler, Box<dyn std::error::Error + Send + Sync>>>,
    pub target_title: String,
}

#[cfg(windows)]
impl VideoCaptureHandle {
    pub fn start(
        target_id: &str,
        dst_w: usize,
        dst_h: usize,
        fps: u32,
        capture_cursor: bool,
        slot: Arc<LatestFrameSlot>,
    ) -> Result<Self, String> {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let cursor = if capture_cursor {
            CursorCaptureSettings::WithCursor
        } else {
            CursorCaptureSettings::WithoutCursor
        };
        // Slightly faster than exact 1/fps so VSync jitter never causes us to skip a beat
        let min_frame_interval = Duration::from_micros(900_000 / (fps.max(15) as u64));
        let flags = WgcFlags {
            dst_w,
            dst_h,
            min_frame_interval,
            slot: Arc::clone(&slot),
            stop_flag: Arc::clone(&stop_flag),
        };

        if let Some(hwnd_str) = target_id.strip_prefix("window:") {
            let hwnd_val = hwnd_str
                .parse::<usize>()
                .map_err(|_| format!("ID de janela invalido: {target_id}"))?;
            let window = Window::from_raw_hwnd(hwnd_val as *mut std::ffi::c_void);
            if !window.is_valid() {
                return Err("A janela selecionada nao esta mais disponivel ou visivel.".into());
            }
            let title = window
                .title()
                .ok()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "Janela selecionada".into());
            let settings = Settings::new(
                window,
                cursor,
                DrawBorderSettings::Default,
                SecondaryWindowSettings::Default,
                MinimumUpdateIntervalSettings::Default,
                DirtyRegionSettings::Default,
                ColorFormat::Bgra8,
                flags,
            );
            let control = WgcCaptureHandler::start_free_threaded(settings)
                .map_err(|err| format!("Falha ao iniciar captura da janela: {err}"))?;
            return Ok(Self {
                stop_flag,
                slot,
                control: Some(control),
                target_title: title,
            });
        }

        let monitor = if let Some(idx_str) = target_id.strip_prefix("monitor:") {
            let idx = idx_str.parse::<usize>().unwrap_or(1).max(1);
            Monitor::from_index(idx)
                .or_else(|_| Monitor::primary())
                .map_err(|err| format!("Monitor nao encontrado: {err}"))?
        } else {
            Monitor::primary().map_err(|err| format!("Monitor principal nao encontrado: {err}"))?
        };

        let title = monitor
            .name()
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Monitor Principal".into());

        let settings = Settings::new(
            monitor,
            cursor,
            DrawBorderSettings::Default,
            SecondaryWindowSettings::Default,
            MinimumUpdateIntervalSettings::Default,
            DirtyRegionSettings::Default,
            ColorFormat::Bgra8,
            flags,
        );
        let control = WgcCaptureHandler::start_free_threaded(settings)
            .map_err(|err| format!("Falha ao iniciar captura do monitor: {err}"))?;

        Ok(Self {
            stop_flag,
            slot,
            control: Some(control),
            target_title: title,
        })
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
        self.slot.close();
        if let Some(control) = self.control.take() {
            let _ = control.stop();
        }
    }
}

#[cfg(windows)]
impl Drop for VideoCaptureHandle {
    fn drop(&mut self) {
        self.stop();
    }
}
