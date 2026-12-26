use openh264::encoder::{
    BitRate, Complexity, Encoder, EncoderConfig, FrameRate, IntraFramePeriod, QpRange,
    RateControlMode, UsageType, VuiConfig,
};
use openh264::formats::YUVSource;
use openh264::OpenH264API;
use rayon::prelude::*;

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

/// Fast multi-threaded BGRA8/RGBA8 -> YUV420p scaler using precomputed X offsets
/// (zero integer division in the inner pixel loop).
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
    if src_w == 0 || src_h == 0 || dst_w < 2 || dst_h < 2 {
        return;
    }

    let target_w = dst_w & !1;
    let target_h = dst_h & !1;
    out.ensure_size(target_w, target_h);

    let x_offsets: Vec<usize> = (0..target_w)
        .map(|dx| ((dx * src_w) / target_w) * 4)
        .collect();

    let uv_w = target_w / 2;
    let src_len = src.len();

    // Process 2 luma rows + 1 chroma row in parallel across CPU cores.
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
            let row0_base = sy0 * src_pitch;
            let row1_base = sy1 * src_pitch;

            let (y_row0, y_row1) = y_pair.split_at_mut(target_w);

            if is_bgra {
                for dx in 0..target_w {
                    let px0 = row0_base + x_offsets[dx];
                    if px0 + 2 < src_len {
                        let b = src[px0] as i32;
                        let g = src[px0 + 1] as i32;
                        let r = src[px0 + 2] as i32;
                        y_row0[dx] = (((66 * r + 129 * g + 25 * b + 128) >> 8) + 16) as u8;
                        if (dx & 1) == 0 {
                            let uv_i = dx >> 1;
                            u_row[uv_i] = (((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128) as u8;
                            v_row[uv_i] = (((112 * r - 94 * g - 18 * b + 128) >> 8) + 128) as u8;
                        }
                    }

                    let px1 = row1_base + x_offsets[dx];
                    if px1 + 2 < src_len {
                        let b = src[px1] as i32;
                        let g = src[px1 + 1] as i32;
                        let r = src[px1 + 2] as i32;
                        y_row1[dx] = (((66 * r + 129 * g + 25 * b + 128) >> 8) + 16) as u8;
                    }
                }
            } else {
                for dx in 0..target_w {
                    let px0 = row0_base + x_offsets[dx];
                    if px0 + 2 < src_len {
                        let r = src[px0] as i32;
                        let g = src[px0 + 1] as i32;
                        let b = src[px0 + 2] as i32;
                        y_row0[dx] = (((66 * r + 129 * g + 25 * b + 128) >> 8) + 16) as u8;
                        if (dx & 1) == 0 {
                            let uv_i = dx >> 1;
                            u_row[uv_i] = (((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128) as u8;
                            v_row[uv_i] = (((112 * r - 94 * g - 18 * b + 128) >> 8) + 128) as u8;
                        }
                    }

                    let px1 = row1_base + x_offsets[dx];
                    if px1 + 2 < src_len {
                        let r = src[px1] as i32;
                        let g = src[px1 + 1] as i32;
                        let b = src[px1 + 2] as i32;
                        y_row1[dx] = (((66 * r + 129 * g + 25 * b + 128) >> 8) + 16) as u8;
                    }
                }
            }
        });
}

pub trait VideoEncoder: Send {
    fn encode_frame(&mut self, frame: &Yuv420Frame) -> Result<Vec<u8>, String>;
    fn force_keyframe(&mut self);
}

pub struct OpenH264VideoEncoder {
    inner: Encoder,
    scratch: Vec<u8>,
}

impl OpenH264VideoEncoder {
    pub fn new(bitrate_bps: u32, fps: u32) -> Result<Self, String> {
        let api = OpenH264API::from_source();
        let threads = std::thread::available_parallelism()
            .map(|n| n.get().clamp(2, 4) as u16)
            .unwrap_or(2);

        // CameraVideoRealTime + Complexity::Low + skip_frames(false) + Bufferbased
        // avoids heavy screen-content hashing and prevents OpenH264 from dropping game frames.
        let config = EncoderConfig::new()
            .bitrate(BitRate::from_bps(bitrate_bps))
            .max_frame_rate(FrameRate::from_hz(fps as f32))
            .rate_control_mode(RateControlMode::Bufferbased)
            .usage_type(UsageType::CameraVideoRealTime)
            .complexity(Complexity::Low)
            .qp(QpRange::new(18, 38))
            .scene_change_detect(false)
            .adaptive_quantization(false)
            .background_detection(false)
            .intra_frame_period(IntraFramePeriod::from_num_frames(fps.saturating_mul(3)))
            .skip_frames(false)
            .vui(VuiConfig::bt601())
            .num_threads(threads);

        let inner = Encoder::with_api_config(api, config)
            .map_err(|err| format!("Falha ao inicializar OpenH264: {err}"))?;

        Ok(Self {
            inner,
            scratch: Vec::with_capacity(256 * 1024),
        })
    }
}

impl VideoEncoder for OpenH264VideoEncoder {
    fn encode_frame(&mut self, frame: &Yuv420Frame) -> Result<Vec<u8>, String> {
        let bitstream = self
            .inner
            .encode(frame)
            .map_err(|err| format!("Falha ao codificar frame H.264: {err}"))?;

        self.scratch.clear();
        bitstream.write_vec(&mut self.scratch);
        Ok(self.scratch.clone())
    }

    fn force_keyframe(&mut self) {
        self.inner.force_intra_frame();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_synthetic_yuv_frame_to_h264_annex_b() {
        let mut frame = Yuv420Frame::new(320, 180);
        let rgba = vec![120u8; 320 * 180 * 4];
        rgba_or_bgra_to_yuv420_scaled(&rgba, 320, 180, 320 * 4, false, 320, 180, &mut frame);

        let mut encoder = OpenH264VideoEncoder::new(4_000_000, 60).expect("init openh264");
        encoder.force_keyframe();
        let bytes = encoder.encode_frame(&frame).expect("encode frame");
        assert!(!bytes.is_empty());
        assert!(
            bytes.starts_with(&[0, 0, 0, 1]) || bytes.starts_with(&[0, 0, 1]),
            "Expected Annex-B NAL start code"
        );
    }
}
