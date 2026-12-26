//! Windows Media Foundation Hardware H.264 encoder (AMD VCN / NVIDIA NVENC / Intel QSV).
//!
//! All `unsafe` Win32/COM calls are strictly isolated inside this module and cleaned up via `Drop`.

use std::ptr;

use windows::core::{Interface, GUID, PWSTR};
use windows::Win32::Media::MediaFoundation::{
    eAVEncCommonRateControlMode_CBR, eAVEncH264VProfile_Main, ICodecAPI, IMFActivate,
    IMFAttributes, IMFMediaBuffer, IMFMediaEventGenerator, IMFMediaType, IMFSample, IMFShutdown,
    IMFTransform, MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS, MFCreateMediaType, MFCreateMemoryBuffer, MFCreateSample,
    MFShutdown, MFStartup, MFTEnumEx, MFVideoFormat_H264, MFVideoFormat_NV12,
    MFVideoInterlace_Progressive, CODECAPI_AVEncCommonMaxBitRate, CODECAPI_AVEncCommonMeanBitRate,
    CODECAPI_AVEncCommonRateControlMode, CODECAPI_AVEncMPVDefaultBPictureCount,
    CODECAPI_AVEncMPVGOPSize, CODECAPI_AVEncVideoForceKeyFrame, CODECAPI_AVLowLatencyMode,
    MFMediaType_Video, MFSTARTUP_LITE, MFT_CATEGORY_VIDEO_ENCODER, MFT_ENUM_FLAG_ASYNCMFT,
    MFT_ENUM_FLAG_HARDWARE, MFT_ENUM_FLAG_SORTANDFILTER, MFT_FRIENDLY_NAME_Attribute,
    MFT_MESSAGE_COMMAND_FLUSH, MFT_MESSAGE_NOTIFY_BEGIN_STREAMING,
    MFT_MESSAGE_NOTIFY_END_OF_STREAM, MFT_MESSAGE_NOTIFY_START_OF_STREAM, MFT_OUTPUT_DATA_BUFFER,
    MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES, MFT_OUTPUT_STREAM_PROVIDES_SAMPLES,
    MFT_REGISTER_TYPE_INFO, MF_E_TRANSFORM_NEED_MORE_INPUT, MF_E_TRANSFORM_STREAM_CHANGE,
    MF_MT_AVG_BITRATE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE,
    MF_MT_MPEG2_PROFILE, MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE, MF_TRANSFORM_ASYNC,
    MF_TRANSFORM_ASYNC_UNLOCK, MF_VERSION, METransformHaveOutput, METransformNeedInput,
};
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_MULTITHREADED};
use windows::Win32::System::Variant::VARIANT;

use super::{VideoEncoder, Yuv420Frame};

#[inline]
fn pack_u32_pair(high: u32, low: u32) -> u64 {
    ((high as u64) << 32) | (low as u64)
}

unsafe fn set_codec_bool(codec: &ICodecAPI, key: &GUID, value: bool) {
    let v = VARIANT::from(value);
    let _ = unsafe { codec.SetValue(key, &v) };
}

unsafe fn set_codec_u32(codec: &ICodecAPI, key: &GUID, value: u32) {
    let v = VARIANT::from(value);
    let _ = unsafe { codec.SetValue(key, &v) };
}

unsafe fn read_friendly_name(attrs: &IMFAttributes) -> String {
    let mut ptr_str = PWSTR::null();
    let mut len: u32 = 0;
    if unsafe {
        attrs
            .GetAllocatedString(&MFT_FRIENDLY_NAME_Attribute, &mut ptr_str, &mut len)
            .is_ok()
    } && !ptr_str.is_null()
    {
        let name = unsafe { ptr_str.to_string() }.unwrap_or_default();
        unsafe { CoTaskMemFree(Some(ptr_str.0 as *const _)) };
        if !name.trim().is_empty() {
            return name.trim().to_string();
        }
    }
    "GPU H.264 (Media Foundation)".into()
}

pub struct MfHardwareH264Encoder {
    name: String,
    width: u32,
    height: u32,
    transform: Option<IMFTransform>,
    codec_api: Option<ICodecAPI>,
    event_gen: Option<IMFMediaEventGenerator>,
    is_async: bool,
    need_input_credits: u32,
    mft_provides_output_samples: bool,
    output_buffer_size: u32,
    pending_keyframe: bool,
    cached_sps_pps: Vec<u8>,
    frame_duration_hns: i64,
    com_initialized: bool,
    mf_started: bool,
}

// SAFETY: MfHardwareH264Encoder is initialized with COINIT_MULTITHREADED and owned exclusively
// by the single dedicated `colink-video-encoder` OS thread after creation.
unsafe impl Send for MfHardwareH264Encoder {}

impl MfHardwareH264Encoder {
    pub fn new(width: u32, height: u32, bitrate_bps: u32, fps: u32) -> Result<Self, String> {
        let w = (width & !1).max(2);
        let h = (height & !1).max(2);
        let safe_fps = fps.clamp(15, 120);

        // SAFETY: Initialize COM MTA + Media Foundation on this thread; cleaned up in Drop.
        unsafe {
            let com_hr = CoInitializeEx(None, COINIT_MULTITHREADED);
            let com_initialized = com_hr.is_ok();

            if let Err(e) = MFStartup(MF_VERSION, MFSTARTUP_LITE) {
                if com_initialized {
                    CoUninitialize();
                }
                return Err(format!("MFStartup falhou: {e}"));
            }

            match Self::init_hardware_mft(w, h, bitrate_bps, safe_fps, com_initialized) {
                Ok(enc) => Ok(enc),
                Err(err) => {
                    let _ = MFShutdown();
                    if com_initialized {
                        CoUninitialize();
                    }
                    Err(err)
                }
            }
        }
    }

    unsafe fn init_hardware_mft(
        width: u32,
        height: u32,
        bitrate_bps: u32,
        fps: u32,
        com_initialized: bool,
    ) -> Result<Self, String> {
        let out_info = MFT_REGISTER_TYPE_INFO {
            guidMajorType: MFMediaType_Video,
            guidSubtype: MFVideoFormat_H264,
        };

        let mut raw_activates: *mut Option<IMFActivate> = ptr::null_mut();
        let mut count: u32 = 0;

        unsafe {
            MFTEnumEx(
                MFT_CATEGORY_VIDEO_ENCODER,
                MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_ASYNCMFT | MFT_ENUM_FLAG_SORTANDFILTER,
                None,
                Some(&out_info),
                &mut raw_activates,
                &mut count,
            )
        }
        .map_err(|e| format!("MFTEnumEx falhou: {e}"))?;

        if count == 0 || raw_activates.is_null() {
            return Err("Nenhum encoder H.264 por hardware (GPU) encontrado via Media Foundation.".into());
        }

        // Take ownership of all returned IMFActivate pointers and free the COM array
        let activates: Vec<IMFActivate> = unsafe {
            let slice = std::slice::from_raw_parts_mut(raw_activates, count as usize);
            let mut list = Vec::with_capacity(count as usize);
            for slot in slice.iter_mut() {
                if let Some(act) = slot.take() {
                    list.push(act);
                }
            }
            CoTaskMemFree(Some(raw_activates as *const _));
            list
        };

        let mut last_err = "Falha ao ativar encoder GPU H.264".to_string();

        for activate in activates {
            let friendly = unsafe {
                activate
                    .cast::<IMFAttributes>()
                    .map(|a| read_friendly_name(&a))
                    .unwrap_or_else(|_| "GPU H.264 (Media Foundation)".into())
            };

            match unsafe {
                Self::try_activate_mft(
                    &activate,
                    &friendly,
                    width,
                    height,
                    bitrate_bps,
                    fps,
                    com_initialized,
                )
            } {
                Ok(enc) => return Ok(enc),
                Err(e) => {
                    last_err = format!("{friendly}: {e}");
                }
            }
        }

        Err(last_err)
    }

    unsafe fn try_activate_mft(
        activate: &IMFActivate,
        friendly_name: &str,
        width: u32,
        height: u32,
        bitrate_bps: u32,
        fps: u32,
        com_initialized: bool,
    ) -> Result<Self, String> {
        let transform: IMFTransform = unsafe { activate.ActivateObject() }
            .map_err(|e| format!("ActivateObject falhou: {e}"))?;

        // Detect and unlock Async Hardware MFTs (AMD VCN / NVIDIA NVENC / Intel QSV are usually async)
        let mut is_async = false;
        if let Ok(attrs) = unsafe { transform.GetAttributes() } {
            if unsafe { attrs.GetUINT32(&MF_TRANSFORM_ASYNC).unwrap_or(0) } != 0 {
                is_async = true;
                unsafe { attrs.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1) }
                    .map_err(|e| format!("Falha ao desbloquear MFT assincrono: {e}"))?;
            }
        }

        let event_gen = if is_async {
            Some(
                transform
                    .cast::<IMFMediaEventGenerator>()
                    .map_err(|e| format!("MFT assincrono sem IMFMediaEventGenerator: {e}"))?,
            )
        } else {
            None
        };

        let codec_api = transform.cast::<ICodecAPI>().ok();

        // Configure low-latency CBR before negotiating media types
        if let Some(ref codec) = codec_api {
            unsafe {
                set_codec_bool(codec, &CODECAPI_AVLowLatencyMode, true);
                set_codec_u32(
                    codec,
                    &CODECAPI_AVEncCommonRateControlMode,
                    eAVEncCommonRateControlMode_CBR.0 as u32,
                );
                set_codec_u32(codec, &CODECAPI_AVEncCommonMeanBitRate, bitrate_bps);
                set_codec_u32(
                    codec,
                    &CODECAPI_AVEncCommonMaxBitRate,
                    bitrate_bps.saturating_add(bitrate_bps / 4),
                );
                set_codec_u32(codec, &CODECAPI_AVEncMPVDefaultBPictureCount, 0);
                set_codec_u32(codec, &CODECAPI_AVEncMPVGOPSize, fps.saturating_mul(3));
            }
        }

        // Output type: H.264 Annex-B
        let out_type: IMFMediaType =
            unsafe { MFCreateMediaType() }.map_err(|e| format!("MFCreateMediaType out: {e}"))?;
        unsafe {
            out_type
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .map_err(|e| format!("out major: {e}"))?;
            out_type
                .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)
                .map_err(|e| format!("out subtype: {e}"))?;
            out_type
                .SetUINT32(&MF_MT_AVG_BITRATE, bitrate_bps)
                .map_err(|e| format!("out bitrate: {e}"))?;
            out_type
                .SetUINT64(&MF_MT_FRAME_SIZE, pack_u32_pair(width, height))
                .map_err(|e| format!("out size: {e}"))?;
            out_type
                .SetUINT64(&MF_MT_FRAME_RATE, pack_u32_pair(fps, 1))
                .map_err(|e| format!("out fps: {e}"))?;
            out_type
                .SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
                .map_err(|e| format!("out interlace: {e}"))?;
            let _ = out_type.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_u32_pair(1, 1));
            let _ = out_type.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_Main.0 as u32);
            transform
                .SetOutputType(0, &out_type, 0)
                .map_err(|e| format!("SetOutputType(H264): {e}"))?;
        }

        // Input type: NV12
        let in_type: IMFMediaType =
            unsafe { MFCreateMediaType() }.map_err(|e| format!("MFCreateMediaType in: {e}"))?;
        unsafe {
            in_type
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .map_err(|e| format!("in major: {e}"))?;
            in_type
                .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)
                .map_err(|e| format!("in subtype: {e}"))?;
            in_type
                .SetUINT64(&MF_MT_FRAME_SIZE, pack_u32_pair(width, height))
                .map_err(|e| format!("in size: {e}"))?;
            in_type
                .SetUINT64(&MF_MT_FRAME_RATE, pack_u32_pair(fps, 1))
                .map_err(|e| format!("in fps: {e}"))?;
            in_type
                .SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
                .map_err(|e| format!("in interlace: {e}"))?;
            let _ = in_type.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_u32_pair(1, 1));
            transform
                .SetInputType(0, &in_type, 0)
                .map_err(|e| format!("SetInputType(NV12): {e}"))?;
        }

        // Re-apply low-latency bitrate after media types (some AMD/Intel MFTs reset defaults on SetInputType)
        if let Some(ref codec) = codec_api {
            unsafe {
                set_codec_bool(codec, &CODECAPI_AVLowLatencyMode, true);
                set_codec_u32(
                    codec,
                    &CODECAPI_AVEncCommonRateControlMode,
                    eAVEncCommonRateControlMode_CBR.0 as u32,
                );
                set_codec_u32(codec, &CODECAPI_AVEncCommonMeanBitRate, bitrate_bps);
                set_codec_u32(codec, &CODECAPI_AVEncMPVDefaultBPictureCount, 0);
                set_codec_u32(codec, &CODECAPI_AVEncMPVGOPSize, fps.saturating_mul(3));
            }
        }

        let out_stream_info = unsafe { transform.GetOutputStreamInfo(0) }
            .map_err(|e| format!("GetOutputStreamInfo: {e}"))?;
        let provides_flags = (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0
            | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0) as u32;
        let mft_provides_output_samples = (out_stream_info.dwFlags & provides_flags) != 0;
        let output_buffer_size = out_stream_info.cbSize.max(512 * 1024);

        unsafe {
            transform
                .ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)
                .map_err(|e| format!("BEGIN_STREAMING: {e}"))?;
            transform
                .ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)
                .map_err(|e| format!("START_OF_STREAM: {e}"))?;
        }

        let frame_duration_hns = 10_000_000i64 / (fps as i64);

        Ok(Self {
            name: format!("{friendly_name} (GPU)"),
            width,
            height,
            transform: Some(transform),
            codec_api,
            event_gen,
            is_async,
            need_input_credits: 0,
            mft_provides_output_samples,
            output_buffer_size,
            pending_keyframe: true,
            cached_sps_pps: Vec::new(),
            frame_duration_hns,
            com_initialized,
            mf_started: true,
        })
    }

    unsafe fn build_input_sample(
        &self,
        frame: &Yuv420Frame,
        timestamp_ms: u64,
    ) -> Result<IMFSample, String> {
        let nv12_size = (self.width as usize) * (self.height as usize) * 3 / 2;
        let buffer: IMFMediaBuffer = unsafe { MFCreateMemoryBuffer(nv12_size as u32) }
            .map_err(|e| format!("MFCreateMemoryBuffer: {e}"))?;

        let mut raw_ptr: *mut u8 = ptr::null_mut();
        let mut max_len: u32 = 0;
        unsafe { buffer.Lock(&mut raw_ptr, Some(&mut max_len), None) }
            .map_err(|e| format!("Buffer Lock: {e}"))?;

        if raw_ptr.is_null() || (max_len as usize) < nv12_size {
            let _ = unsafe { buffer.Unlock() };
            return Err("Buffer NV12 menor que o esperado".into());
        }

        let dst_slice = unsafe { std::slice::from_raw_parts_mut(raw_ptr, nv12_size) };
        frame.write_nv12(dst_slice);

        unsafe {
            buffer.Unlock().map_err(|e| format!("Buffer Unlock: {e}"))?;
            buffer
                .SetCurrentLength(nv12_size as u32)
                .map_err(|e| format!("SetCurrentLength: {e}"))?;
        }

        let sample: IMFSample =
            unsafe { MFCreateSample() }.map_err(|e| format!("MFCreateSample: {e}"))?;
        unsafe {
            sample
                .AddBuffer(&buffer)
                .map_err(|e| format!("AddBuffer: {e}"))?;
            sample
                .SetSampleTime((timestamp_ms as i64).saturating_mul(10_000))
                .map_err(|e| format!("SetSampleTime: {e}"))?;
            sample
                .SetSampleDuration(self.frame_duration_hns)
                .map_err(|e| format!("SetSampleDuration: {e}"))?;
        }

        Ok(sample)
    }

    unsafe fn drain_one_output(&mut self) -> Result<Option<Vec<u8>>, String> {
        let transform = self
            .transform
            .as_ref()
            .ok_or_else(|| "Transform MFT ja encerrado".to_string())?
            .clone();

        let sample_opt = if self.mft_provides_output_samples {
            None
        } else {
            let sample =
                unsafe { MFCreateSample() }.map_err(|e| format!("MFCreateSample out: {e}"))?;
            let buf = unsafe { MFCreateMemoryBuffer(self.output_buffer_size) }
                .map_err(|e| format!("MFCreateMemoryBuffer out: {e}"))?;
            unsafe {
                sample
                    .AddBuffer(&buf)
                    .map_err(|e| format!("AddBuffer out: {e}"))?;
            }
            Some(sample)
        };

        let mut out_buf = MFT_OUTPUT_DATA_BUFFER {
            dwStreamID: 0,
            pSample: std::mem::ManuallyDrop::new(sample_opt),
            dwStatus: 0,
            pEvents: std::mem::ManuallyDrop::new(None),
        };
        let mut status: u32 = 0;

        let res = unsafe {
            transform.ProcessOutput(0, std::slice::from_mut(&mut out_buf), &mut status)
        };

        // Ensure ManuallyDrop fields are properly dropped after ProcessOutput
        let returned_sample = unsafe { std::mem::ManuallyDrop::take(&mut out_buf.pSample) };
        let _returned_events = unsafe { std::mem::ManuallyDrop::take(&mut out_buf.pEvents) };

        match res {
            Ok(()) => {
                let Some(sample) = returned_sample else {
                    return Ok(None);
                };
                let contiguous = unsafe { sample.ConvertToContiguousBuffer() }
                    .map_err(|e| format!("ConvertToContiguousBuffer: {e}"))?;
                let mut ptr_data: *mut u8 = ptr::null_mut();
                let mut cur_len: u32 = 0;
                unsafe { contiguous.Lock(&mut ptr_data, None, Some(&mut cur_len)) }
                    .map_err(|e| format!("Out buffer Lock: {e}"))?;
                let bytes = if !ptr_data.is_null() && cur_len > 0 {
                    unsafe { std::slice::from_raw_parts(ptr_data, cur_len as usize) }.to_vec()
                } else {
                    Vec::new()
                };
                let _ = unsafe { contiguous.Unlock() };
                Ok(Some(self.ensure_sps_pps_on_idr(bytes)))
            }
            Err(err) if err.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => Ok(None),
            Err(err) if err.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                if let Ok(new_out) = unsafe { transform.GetOutputAvailableType(0, 0) } {
                    let _ = unsafe { transform.SetOutputType(0, &new_out, 0) };
                }
                if let Ok(info) = unsafe { transform.GetOutputStreamInfo(0) } {
                    self.output_buffer_size = info.cbSize.max(512 * 1024);
                }
                Ok(None)
            }
            Err(err) => Err(format!("ProcessOutput falhou: {err}")),
        }
    }

    /// Extracts SPS/PPS NAL units when present and prepends them before IDR frames if the GPU MFT
    /// ever emits a bare IDR without parameter sets (WebRTC browsers require SPS+PPS before IDR).
    fn ensure_sps_pps_on_idr(&mut self, bytes: Vec<u8>) -> Vec<u8> {
        if bytes.is_empty() {
            return bytes;
        }
        let mut has_sps = false;
        let mut has_idr = false;
        let mut sps_pps_buf = Vec::new();

        let mut i = 0;
        let len = bytes.len();
        let mut nal_starts = Vec::new();
        while i + 3 < len {
            if bytes[i] == 0 && bytes[i + 1] == 0 {
                if bytes[i + 2] == 1 {
                    nal_starts.push((i, i + 3));
                    i += 3;
                    continue;
                } else if i + 3 < len && bytes[i + 2] == 0 && bytes[i + 3] == 1 {
                    nal_starts.push((i, i + 4));
                    i += 4;
                    continue;
                }
            }
            i += 1;
        }

        for idx in 0..nal_starts.len() {
            let (start_code_pos, header_pos) = nal_starts[idx];
            let end_pos = if idx + 1 < nal_starts.len() {
                nal_starts[idx + 1].0
            } else {
                len
            };
            if header_pos < end_pos {
                let nal_type = bytes[header_pos] & 0x1F;
                if nal_type == 7 {
                    has_sps = true;
                    sps_pps_buf.extend_from_slice(&bytes[start_code_pos..end_pos]);
                } else if nal_type == 8 {
                    sps_pps_buf.extend_from_slice(&bytes[start_code_pos..end_pos]);
                } else if nal_type == 5 {
                    has_idr = true;
                }
            }
        }

        if has_sps && !sps_pps_buf.is_empty() {
            self.cached_sps_pps = sps_pps_buf;
        }

        if has_idr && !has_sps && !self.cached_sps_pps.is_empty() {
            let mut combined = Vec::with_capacity(self.cached_sps_pps.len() + bytes.len());
            combined.extend_from_slice(&self.cached_sps_pps);
            combined.extend_from_slice(&bytes);
            return combined;
        }

        bytes
    }

    unsafe fn encode_async(
        &mut self,
        sample: &IMFSample,
    ) -> Result<Vec<u8>, String> {
        let event_gen = self
            .event_gen
            .as_ref()
            .ok_or_else(|| "IMFMediaEventGenerator ausente".to_string())?
            .clone();

        let mut fed = false;
        let mut output_bytes = Vec::new();

        let transform = self
            .transform
            .as_ref()
            .ok_or_else(|| "Transform MFT ja encerrado".to_string())?
            .clone();

        // If a previous warmup call already received an extra METransformNeedInput, use that credit now
        if self.need_input_credits > 0 {
            self.need_input_credits -= 1;
            if self.pending_keyframe {
                self.pending_keyframe = false;
                if let Some(ref codec) = self.codec_api {
                    unsafe { set_codec_u32(codec, &CODECAPI_AVEncVideoForceKeyFrame, 1) };
                }
            }
            unsafe { transform.ProcessInput(0, sample, 0) }
                .map_err(|e| format!("ProcessInput async falhou: {e}"))?;
            fed = true;
        }

        // Bound event iterations so a misbehaving driver can never stall the encoder thread forever
        for _ in 0..16 {
            let event = unsafe { event_gen.GetEvent(MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS(0)) }
                .map_err(|e| format!("GetEvent falhou: {e}"))?;
            let event_type = unsafe { event.GetType() }
                .map_err(|e| format!("GetType falhou: {e}"))?;

            if event_type == METransformNeedInput.0 as u32 {
                if !fed {
                    if self.pending_keyframe {
                        self.pending_keyframe = false;
                        if let Some(ref codec) = self.codec_api {
                            unsafe { set_codec_u32(codec, &CODECAPI_AVEncVideoForceKeyFrame, 1) };
                        }
                    }
                    unsafe { transform.ProcessInput(0, sample, 0) }
                        .map_err(|e| format!("ProcessInput async falhou: {e}"))?;
                    fed = true;
                } else {
                    // Save credit for the next encode_frame call so we never lose a NeedInput event
                    self.need_input_credits += 1;
                    break;
                }
            } else if event_type == METransformHaveOutput.0 as u32 {
                if let Some(chunk) = unsafe { self.drain_one_output()? } {
                    output_bytes.extend_from_slice(&chunk);
                }
                if fed && !output_bytes.is_empty() {
                    break;
                }
            }
        }

        Ok(output_bytes)
    }

    unsafe fn encode_sync(&mut self, sample: &IMFSample) -> Result<Vec<u8>, String> {
        let transform = self
            .transform
            .as_ref()
            .ok_or_else(|| "Transform MFT ja encerrado".to_string())?
            .clone();

        if self.pending_keyframe {
            self.pending_keyframe = false;
            if let Some(ref codec) = self.codec_api {
                unsafe { set_codec_u32(codec, &CODECAPI_AVEncVideoForceKeyFrame, 1) };
            }
        }

        unsafe { transform.ProcessInput(0, sample, 0) }
            .map_err(|e| format!("ProcessInput sync falhou: {e}"))?;

        let mut output_bytes = Vec::new();
        while let Some(chunk) = unsafe { self.drain_one_output()? } {
            output_bytes.extend_from_slice(&chunk);
        }
        Ok(output_bytes)
    }
}

impl VideoEncoder for MfHardwareH264Encoder {
    fn name(&self) -> &str {
        &self.name
    }

    fn encode_frame(&mut self, frame: &Yuv420Frame, timestamp_ms: u64) -> Result<Vec<u8>, String> {
        if frame.width as u32 != self.width || frame.height as u32 != self.height {
            return Err(format!(
                "Dimensao do frame ({}x{}) difere do encoder GPU ({}x{})",
                frame.width, frame.height, self.width, self.height
            ));
        }

        unsafe {
            let sample = self.build_input_sample(frame, timestamp_ms)?;
            if self.is_async {
                self.encode_async(&sample)
            } else {
                self.encode_sync(&sample)
            }
        }
    }

    fn force_keyframe(&mut self) {
        self.pending_keyframe = true;
    }
}

impl Drop for MfHardwareH264Encoder {
    fn drop(&mut self) {
        unsafe {
            // Release ALL COM/MFT interfaces BEFORE calling MFShutdown / CoUninitialize!
            drop(self.event_gen.take());
            drop(self.codec_api.take());
            if let Some(transform) = self.transform.take() {
                let _ = transform.ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0);
                let _ = transform.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0);
                if let Ok(shutdown) = transform.cast::<IMFShutdown>() {
                    let _ = shutdown.Shutdown();
                }
                drop(transform);
            }
            if self.mf_started {
                let _ = MFShutdown();
            }
            if self.com_initialized {
                CoUninitialize();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn encodes_720p_stream_on_gpu_or_reports_clean_error() {
        let width = 1280usize;
        let height = 720usize;
        let fps = 60u32;
        let bitrate_bps = 4_000_000u32;

        let mut encoder = match MfHardwareH264Encoder::new(width as u32, height as u32, bitrate_bps, fps) {
            Ok(enc) => enc,
            Err(err) => {
                eprintln!("MF HW encoder unavailable on this host (expected on headless CI): {err}");
                return;
            }
        };

        eprintln!("Active GPU H.264 encoder: {}", encoder.name());
        let mut frame = Yuv420Frame::new(width, height);
        let mut total_bytes = 0usize;
        let mut frames_produced = 0usize;

        let started = Instant::now();
        for i in 0..60u64 {
            // Moving pattern so the encoder produces real non-trivial motion vectors
            let fill = ((i * 7) % 200 + 20) as u8;
            frame.y.fill(fill);
            if i == 30 {
                encoder.force_keyframe();
            }
            let bytes = encoder
                .encode_frame(&frame, i * 16)
                .expect("GPU encode_frame");
            if !bytes.is_empty() {
                assert!(
                    bytes.starts_with(&[0, 0, 0, 1]) || bytes.starts_with(&[0, 0, 1]),
                    "Expected Annex-B NAL start code from GPU MFT"
                );
                total_bytes += bytes.len();
                frames_produced += 1;
            }
        }
        let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
        let kbps = (total_bytes as f64 * 8.0) / 1000.0;
        eprintln!(
            "GPU encoded {frames_produced}/60 frames of 720p in {elapsed_ms:.1} ms ({:.2} ms/frame), ~{kbps:.0} kbps",
            elapsed_ms / 60.0
        );
        assert!(frames_produced >= 50, "Expected GPU MFT to emit frames immediately");
        assert!(kbps < 9000.0, "Bitrate control should stay near 4 Mbps, got {kbps:.0} kbps");
    }
}
