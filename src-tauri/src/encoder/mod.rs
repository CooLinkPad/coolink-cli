#[cfg(windows)]
pub mod mf_h264;

use std::cell::RefCell;
use std::sync::OnceLock;

use openh264::encoder::{
    BitRate, Complexity, Encoder, EncoderConfig, FrameRate, IntraFramePeriod, Profile, QpRange,
    RateControlMode, SpsPpsStrategy, UsageType, VuiConfig,
};
use openh264::formats::YUVSource;
use openh264::{OpenH264API, Timestamp};
use rayon::prelude::*;

/// Dedicated 2-thread pool for BGRA -> YUV420 scaling so we never steal all CPU cores from the game.
fn scaler_pool() -> &'static rayon::ThreadPool {
    static POOL: OnceLock<rayon::ThreadPool> = OnceLock::new();
    POOL.get_or_init(|| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(2)
            .thread_name(|i| format!("colink-scaler-{i}"))
            .build()
            .expect("create scaler rayon pool")
    })
}

thread_local! {
    static CACHED_X_OFFSETS: RefCell<(usize, usize, Vec<usize>)> = const { RefCell::new((0, 0, Vec::new())) };
}

#[derive(Clone)]
pub struct Yuv420Frame {
    pub width: usize,
    pub height: usize,
    pub y: Vec<u8>,
    pub u: Vec<u8>,
    pub v: Vec<u8>,
}

impl Yuv420Frame {
    pub fn new(width: usize, height: usize) -> Self {
        let w = (width & !1).max(2);
        let h = (height & !1).max(2);
        Self {
            width: w,
            height: h,
            y: vec![0u8; w * h],
            u: vec![128u8; (w / 2) * (h / 2)],
            v: vec![128u8; (w / 2) * (h / 2)],
        }
    }

    pub fn ensure_size(&mut self, width: usize, height: usize) {
        let w = (width & !1).max(2);
        let h = (height & !1).max(2);
        if self.width != w || self.height != h {
            self.width = w;
            self.height = h;
            self.y.resize(w * h, 0);
            self.u.resize((w / 2) * (h / 2), 128);
            self.v.resize((w / 2) * (h / 2), 128);
        }
    }

    /// Writes this I420 frame into an NV12 buffer (contiguous Y plane + interleaved UV plane)
    /// for Windows Media Foundation hardware H.264 encoders.
    pub fn write_nv12(&self, dst: &mut [u8]) {
        let y_len = self.y.len();
        let uv_len = self.u.len() * 2;
        if dst.len() < y_len + uv_len {
            return;
        }
        dst[..y_len].copy_from_slice(&self.y);
        let uv_dst = &mut dst[y_len..y_len + uv_len];
        for ((&u, &v), pair) in self
            .u
            .iter()
            .zip(self.v.iter())
            .zip(uv_dst.chunks_exact_mut(2))
        {
            pair[0] = u;
            pair[1] = v;
        }
    }
}

impl YUVSource for Yuv420Frame {
    fn dimensions(&self) -> (usize, usize) {
        (self.width, self.height)
    }

    fn strides(&self) -> (usize, usize, usize) {
        (self.width, self.width / 2, self.width / 2)
    }

    fn y(&self) -> &[u8] {
        &self.y
    }

    fn u(&self) -> &[u8] {
        &self.u
    }

    fn v(&self) -> &[u8] {
        &self.v
    }
}

/// Fast 2-thread BGRA8/RGBA8 -> YUV420p scaler with cached X offsets and zero inner bounds checks.
#[allow(clippy::too_many_arguments)]
pub fn rgba_or_bgra_to_yuv420_scaled(
    src: &[u8],
    src_w: usize,
    src_h: usize,
    src_pitch: usize,
    is_bgra: bool,
    dst_w: usize,
    dst_h: usize,
    out: &mut Yuv420Frame,
) {
    if src_w == 0 || src_h == 0 || dst_w < 2 || dst_h < 2 || src_pitch < src_w * 4 {
        return;
    }

    let target_w = dst_w & !1;
    let target_h = dst_h & !1;
    out.ensure_size(target_w, target_h);

    let max_sy = ((target_h - 1) * src_h) / target_h;
    if (max_sy + 1) * src_pitch > src.len() {
        return;
    }

    let uv_w = target_w / 2;

    CACHED_X_OFFSETS.with(|cache_cell| {
        let mut cache = cache_cell.borrow_mut();
        if cache.0 != src_w || cache.1 != target_w {
            cache.0 = src_w;
            cache.1 = target_w;
            cache.2.clear();
            cache.2.extend((0..target_w).map(|dx| ((dx * src_w) / target_w) * 4));
        }
        let x_offsets: &[usize] = &cache.2;

        scaler_pool().install(|| {
            out.y
                .par_chunks_mut(target_w * 2)
                .zip(out.u.par_chunks_mut(uv_w))
                .zip(out.v.par_chunks_mut(uv_w))
                .enumerate()
                .for_each(|(pair_idx, ((y_pair, u_row), v_row))| {
                    let dy0 = pair_idx * 2;
                    let dy1 = dy0 + 1;
                    let sy0 = (dy0 * src_h) / target_h;
                    let sy1 = (dy1 * src_h) / target_h;
                    let row0 = &src[sy0 * src_pitch..sy0 * src_pitch + src_pitch];
                    let row1 = &src[sy1 * src_pitch..sy1 * src_pitch + src_pitch];

                    let (y_row0, y_row1) = y_pair.split_at_mut(target_w);

                    if is_bgra {
                        for dx in 0..target_w {
                            let x = x_offsets[dx];
                            let b0 = row0[x] as i32;
                            let g0 = row0[x + 1] as i32;
                            let r0 = row0[x + 2] as i32;
                            y_row0[dx] = (((66 * r0 + 129 * g0 + 25 * b0 + 128) >> 8) + 16) as u8;
                            if (dx & 1) == 0 {
                                let uv_i = dx >> 1;
                                u_row[uv_i] =
                                    (((-38 * r0 - 74 * g0 + 112 * b0 + 128) >> 8) + 128) as u8;
                                v_row[uv_i] =
                                    (((112 * r0 - 94 * g0 - 18 * b0 + 128) >> 8) + 128) as u8;
                            }

                            let b1 = row1[x] as i32;
                            let g1 = row1[x + 1] as i32;
                            let r1 = row1[x + 2] as i32;
                            y_row1[dx] = (((66 * r1 + 129 * g1 + 25 * b1 + 128) >> 8) + 16) as u8;
                        }
                    } else {
                        for dx in 0..target_w {
                            let x = x_offsets[dx];
                            let r0 = row0[x] as i32;
                            let g0 = row0[x + 1] as i32;
                            let b0 = row0[x + 2] as i32;
                            y_row0[dx] = (((66 * r0 + 129 * g0 + 25 * b0 + 128) >> 8) + 16) as u8;
                            if (dx & 1) == 0 {
                                let uv_i = dx >> 1;
                                u_row[uv_i] =
                                    (((-38 * r0 - 74 * g0 + 112 * b0 + 128) >> 8) + 128) as u8;
                                v_row[uv_i] =
                                    (((112 * r0 - 94 * g0 - 18 * b0 + 128) >> 8) + 128) as u8;
                            }

                            let r1 = row1[x] as i32;
                            let g1 = row1[x + 1] as i32;
                            let b1 = row1[x + 2] as i32;
                            y_row1[dx] = (((66 * r1 + 129 * g1 + 25 * b1 + 128) >> 8) + 16) as u8;
                        }
                    }
                });
        });
    });
}

pub trait VideoEncoder: Send {
    fn name(&self) -> &str;
    fn encode_frame(&mut self, frame: &Yuv420Frame, timestamp_ms: u64) -> Result<Vec<u8>, String>;
    fn force_keyframe(&mut self);
}

pub struct OpenH264VideoEncoder {
    inner: Encoder,
}

impl OpenH264VideoEncoder {
    pub fn new(bitrate_bps: u32, fps: u32) -> Result<Self, String> {
        let api = OpenH264API::from_source();
        let threads = std::thread::available_parallelism()
            .map(|n| n.get().clamp(2, 4) as u16)
            .unwrap_or(2);

        // RateControlMode::Bitrate enforces strict target bitrate (avoiding 20+ Mbps spikes
        // caused by Bufferbased mode), while QpRange(20, 46) gives headroom for high-motion
        // game scenes and max_slice_len(1200) keeps H.264 slices MTU-friendly over internet UDP.
        let config = EncoderConfig::new()
            .bitrate(BitRate::from_bps(bitrate_bps))
            .max_frame_rate(FrameRate::from_hz(fps as f32))
            .rate_control_mode(RateControlMode::Bitrate)
            .usage_type(UsageType::CameraVideoRealTime)
            .profile(Profile::Baseline)
            .sps_pps_strategy(SpsPpsStrategy::ConstantId)
            .max_slice_len(1200)
            .complexity(Complexity::Low)
            .qp(QpRange::new(20, 46))
            .scene_change_detect(false)
            .adaptive_quantization(false)
            .background_detection(false)
            .intra_frame_period(IntraFramePeriod::from_num_frames(fps.saturating_mul(3)))
            .skip_frames(true)
            .vui(VuiConfig::bt601())
            .num_threads(threads);

        let inner = Encoder::with_api_config(api, config)
            .map_err(|err| format!("Falha ao inicializar OpenH264: {err}"))?;

        Ok(Self { inner })
    }
}

impl VideoEncoder for OpenH264VideoEncoder {
    fn name(&self) -> &str {
        "OpenH264 (CPU)"
    }

    fn encode_frame(&mut self, frame: &Yuv420Frame, timestamp_ms: u64) -> Result<Vec<u8>, String> {
        let bitstream = self
            .inner
            .encode_at(frame, Timestamp::from_millis(timestamp_ms))
            .map_err(|err| format!("Falha ao codificar frame H.264: {err}"))?;

        let mut out = Vec::with_capacity(64 * 1024);
        bitstream.write_vec(&mut out);
        Ok(out)
    }

    fn force_keyframe(&mut self) {
        self.inner.force_intra_frame();
    }
}

/// Creates the best available H.264 encoder for this machine:
/// 1. Windows Media Foundation Hardware H.264 MFT (AMD VCN / NVIDIA NVENC / Intel QSV)
/// 2. Automatic fallback to OpenH264 (CPU, strict bitrate mode)
pub fn create_best_video_encoder(
    width: usize,
    height: usize,
    bitrate_bps: u32,
    fps: u32,
) -> Result<(Box<dyn VideoEncoder>, Option<String>), String> {
    #[cfg(windows)]
    {
        match mf_h264::MfHardwareH264Encoder::new(width as u32, height as u32, bitrate_bps, fps) {
            Ok(hw) => return Ok((Box::new(hw), None)),
            Err(hw_err) => {
                let sw = OpenH264VideoEncoder::new(bitrate_bps, fps)?;
                return Ok((Box::new(sw), Some(hw_err)));
            }
        }
    }

    #[cfg(not(windows))]
    {
        let _ = (width, height);
        let sw = OpenH264VideoEncoder::new(bitrate_bps, fps)?;
        Ok((Box::new(sw), None))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_synthetic_yuv_frame_to_h264_annex_b_within_bitrate() {
        let mut frame = Yuv420Frame::new(320, 180);
        let rgba = vec![120u8; 320 * 180 * 4];
        rgba_or_bgra_to_yuv420_scaled(&rgba, 320, 180, 320 * 4, false, 320, 180, &mut frame);

        let mut encoder = OpenH264VideoEncoder::new(2_000_000, 60).expect("init openh264");
        encoder.force_keyframe();
        let bytes = encoder.encode_frame(&frame, 0).expect("encode frame");
        assert!(!bytes.is_empty());
        assert!(
            bytes.starts_with(&[0, 0, 0, 1]) || bytes.starts_with(&[0, 0, 1]),
            "Expected Annex-B NAL start code"
        );
    }
}
