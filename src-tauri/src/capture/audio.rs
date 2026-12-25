use std::collections::VecDeque;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::thread::{self, JoinHandle};

use opus_pure::{Application, OpusEncoder};
use tokio::sync::mpsc;
use wasapi::{initialize_mta, DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat};

const SAMPLE_RATE: usize = 48_000;
const CHANNELS: usize = 2;
const OPUS_FRAME_SAMPLES: usize = 960; // 20ms at 48kHz
const FLOATS_PER_FRAME: usize = OPUS_FRAME_SAMPLES * CHANNELS;
const BYTES_PER_FRAME: usize = FLOATS_PER_FRAME * 4;

pub struct AudioCaptureHandle {
    stop_flag: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl AudioCaptureHandle {
    pub fn start(tx: mpsc::Sender<Vec<u8>>) -> Result<Self, String> {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop_flag);

        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();

        let thread = thread::Builder::new()
            .name("colink-wasapi-audio".into())
            .spawn(move || {
                let init_result = run_loopback_capture(thread_stop, tx, ready_tx);
                let _ = init_result;
            })
            .map_err(|e| format!("Falha ao iniciar thread de audio: {e}"))?;

        match ready_rx.recv_timeout(std::time::Duration::from_secs(3)) {
            Ok(Ok(())) => Ok(Self {
                stop_flag,
                thread: Some(thread),
            }),
            Ok(Err(err)) => {
                stop_flag.store(true, Ordering::Release);
                let _ = thread.join();
                Err(err)
            }
            Err(_) => {
                stop_flag.store(true, Ordering::Release);
                let _ = thread.join();
                Err("Timeout ao inicializar captura de audio WASAPI.".into())
            }
        }
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for AudioCaptureHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run_loopback_capture(
    stop_flag: Arc<AtomicBool>,
    tx: mpsc::Sender<Vec<u8>>,
    ready_tx: std::sync::mpsc::Sender<Result<(), String>>,
) -> Result<(), String> {
    let _ = initialize_mta();

    let setup = (|| -> Result<_, String> {
        let enumerator =
            DeviceEnumerator::new().map_err(|e| format!("WASAPI DeviceEnumerator: {e}"))?;
        let device = enumerator
            .get_default_device(Direction::Render)
            .map_err(|e| format!("Nenhum dispositivo de saida de audio padrao: {e}"))?;

        let mut audio_client = device
            .get_iaudioclient()
            .map_err(|e| format!("WASAPI IAudioClient: {e}"))?;

        let desired_format = WaveFormat::new(32, 32, SampleType::Float, SAMPLE_RATE, CHANNELS, None);
        let (_def_time, min_time) = audio_client
            .get_device_period()
            .map_err(|e| format!("WASAPI period: {e}"))?;

        let mode = StreamMode::EventsShared {
            autoconvert: true,
            buffer_duration_hns: min_time,
        };

        audio_client
            .initialize_client(&desired_format, Direction::Capture, mode, None)
            .map_err(|e| format!("WASAPI loopback init: {e}"))?;

        let h_event = audio_client
            .set_get_eventhandle()
            .map_err(|e| format!("WASAPI event handle: {e}"))?;
        let capture_client = audio_client
            .get_audiocaptureclient()
            .map_err(|e| format!("WASAPI capture client: {e}"))?;

        let mut encoder = OpusEncoder::new(SAMPLE_RATE as i32, CHANNELS, Application::Audio)
            .map_err(|e| format!("OpusEncoder init: {e}"))?;
        encoder.bitrate_bps = 96_000;
        encoder.complexity = 5;

        audio_client
            .start_stream()
            .map_err(|e| format!("WASAPI start_stream: {e}"))?;

        Ok((audio_client, h_event, capture_client, encoder))
    })();

    let (audio_client, h_event, capture_client, mut encoder) = match setup {
        Ok(parts) => {
            let _ = ready_tx.send(Ok(()));
            parts
        }
        Err(err) => {
            let _ = ready_tx.send(Err(err.clone()));
            return Err(err);
        }
    };

    let mut byte_queue: VecDeque<u8> = VecDeque::with_capacity(BYTES_PER_FRAME * 8);
    let mut pcm = vec![0.0f32; FLOATS_PER_FRAME];
    let mut packet_buf = vec![0u8; 4000];

    while !stop_flag.load(Ordering::Acquire) {
        let _ = h_event.wait_for_event(100);
        if stop_flag.load(Ordering::Acquire) {
            break;
        }

        if capture_client
            .read_from_device_to_deque(&mut byte_queue)
            .is_err()
        {
            continue;
        }

        while byte_queue.len() >= BYTES_PER_FRAME {
            for sample in pcm.iter_mut() {
                let b0 = byte_queue.pop_front().unwrap_or(0);
                let b1 = byte_queue.pop_front().unwrap_or(0);
                let b2 = byte_queue.pop_front().unwrap_or(0);
                let b3 = byte_queue.pop_front().unwrap_or(0);
                *sample = f32::from_le_bytes([b0, b1, b2, b3]);
            }

            if let Ok(len) = encoder.encode(&pcm, OPUS_FRAME_SAMPLES, &mut packet_buf)
                && len > 0
            {
                let _ = tx.try_send(packet_buf[..len].to_vec());
            }
        }
    }

    let _ = audio_client.stop_stream();
    Ok(())
}
