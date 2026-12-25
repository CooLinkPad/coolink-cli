use openh264::encoder::{
    BitRate, Complexity, Encoder, EncoderConfig, FrameRate, IntraFramePeriod, RateControlMode,
    UsageType,
};
use openh264::formats::YUVSource;
use openh264::OpenH264API;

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
        let w = width & !1;
        let h = height & !1;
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

/// Converts and scales an RGBA8 or BGRA8 buffer into an even-dimensioned YUV420p frame.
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

    let uv_w = target_w / 2;

    for dy in 0..target_h {
        let sy = (dy * src_h) / target_h;
        let row_offset = sy * src_pitch;
        let y_row = dy * target_w;
        let sample_uv = (dy & 1) == 0;
        let uv_row = (dy / 2) * uv_w;

        for dx in 0..target_w {
            let sx = (dx * src_w) / target_w;
            let px = row_offset + sx * 4;
            if px + 2 >= src.len() {
                continue;
            }

            let (r, g, b) = if is_bgra {
                (src[px + 2] as i32, src[px + 1] as i32, src[px] as i32)
            } else {
                (src[px] as i32, src[px + 1] as i32, src[px + 2] as i32)
            };

            let y_val = ((66 * r + 129 * g + 25 * b + 128) >> 8) + 16;
            out.y[y_row + dx] = y_val.clamp(0, 255) as u8;

            if sample_uv && (dx & 1) == 0 {
                let u_val = ((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128;
                let v_val = ((112 * r - 94 * g - 18 * b + 128) >> 8) + 128;
                let uv_idx = uv_row + (dx / 2);
                out.u[uv_idx] = u_val.clamp(0, 255) as u8;
                out.v[uv_idx] = v_val.clamp(0, 255) as u8;
            }
        }
    }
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
        let config = EncoderConfig::new()
            .bitrate(BitRate::from_bps(bitrate_bps))
            .max_frame_rate(FrameRate::from_hz(fps as f32))
            .rate_control_mode(RateControlMode::Bitrate)
            .usage_type(UsageType::ScreenContentRealTime)
            .complexity(Complexity::Low)
            .adaptive_quantization(false)
            .background_detection(false)
            .intra_frame_period(IntraFramePeriod::from_num_frames(fps.saturating_mul(2)))
            .skip_frames(true)
            .num_threads(0);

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

        let mut encoder = OpenH264VideoEncoder::new(1_000_000, 30).expect("init openh264");
        encoder.force_keyframe();
        let bytes = encoder.encode_frame(&frame).expect("encode frame");
        assert!(!bytes.is_empty());
        assert!(
            bytes.starts_with(&[0, 0, 0, 1]) || bytes.starts_with(&[0, 0, 1]),
            "Expected Annex-B NAL start code"
        );
    }
}
