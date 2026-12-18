use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use tokio::sync::mpsc;

use crate::stt_onnx::is_stt_installed;
use crate::LoopbackMonitorStatus;

const TARGET_SAMPLE_RATE: usize = 16_000;
const FRAME_SAMPLES: usize = 320; // 20ms at 16kHz
const PREROLL_FRAMES: usize = 12; // 240ms
const HANGOVER_FRAMES: usize = 26; // ~520ms trailing silence before flush
const MAX_UTTERANCE_SAMPLES: usize = TARGET_SAMPLE_RATE * 5; // 5s max chunk for fast streaming translation
const MIN_SPEECH_SAMPLES: usize = TARGET_SAMPLE_RATE * 45 / 100; // 450ms minimum speech

#[derive(Debug, Clone)]
pub struct LoopbackUtterance {
    pub samples_16k: Vec<f32>,
    pub duration_ms: u64,
}

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Converts interleaved multi-channel PCM at `src_rate` into mono 16kHz PCM in `[-1.0, 1.0]`.
pub fn downmix_and_resample_to_16k(
    interleaved: &[f32],
    channels: usize,
    src_rate: u32,
    phase_acc: &mut f64,
) -> Vec<f32> {
    let ch = channels.max(1);
    let total_frames = interleaved.len() / ch;
    if total_frames == 0 || src_rate == 0 {
        return Vec::new();
    }

    let mono: Vec<f32> = if ch == 1 {
        interleaved.to_vec()
    } else {
        interleaved
            .chunks_exact(ch)
            .map(|frame| frame.iter().sum::<f32>() / (ch as f32))
            .collect()
    };

    if src_rate as usize == TARGET_SAMPLE_RATE {
        return mono;
    }

    let step = (src_rate as f64) / (TARGET_SAMPLE_RATE as f64);
    let mut out = Vec::with_capacity(((mono.len() as f64) / step) as usize + 4);
    let mut pos = *phase_acc;
    while pos + 1.0 < mono.len() as f64 {
        let i = pos as usize;
        let frac = (pos - i as f64) as f32;
        let s = mono[i] * (1.0 - frac) + mono[i + 1] * frac;
        out.push(s);
        pos += step;
    }
    *phase_acc = pos - (mono.len() as f64 - 1.0).max(0.0);
    if *phase_acc < 0.0 {
        *phase_acc = 0.0;
    }
    out
}

/// Frame-level energy VAD that accumulates clean speech segments with pre-roll and hangover.
struct VadSegmenter {
    pending_16k: Vec<f32>,
    preroll: VecDeque<f32>,
    speech_buf: Vec<f32>,
    in_speech: bool,
    voiced_samples: usize,
    silence_frames: usize,
}

impl VadSegmenter {
    fn new() -> Self {
        Self {
            pending_16k: Vec::with_capacity(FRAME_SAMPLES * 4),
            preroll: VecDeque::with_capacity(PREROLL_FRAMES * FRAME_SAMPLES),
            speech_buf: Vec::with_capacity(MAX_UTTERANCE_SAMPLES),
            in_speech: false,
            voiced_samples: 0,
            silence_frames: 0,
        }
    }

    fn reset(&mut self) {
        self.pending_16k.clear();
        self.preroll.clear();
        self.speech_buf.clear();
        self.in_speech = false;
        self.voiced_samples = 0;
        self.silence_frames = 0;
    }

    fn push_16k(&mut self, samples: &[f32]) -> (f32, bool, Option<LoopbackUtterance>) {
        self.pending_16k.extend_from_slice(samples);
        let mut last_rms = 0.0_f32;
        let mut any_active = self.in_speech;
        let mut emitted: Option<LoopbackUtterance> = None;

        while self.pending_16k.len() >= FRAME_SAMPLES {
            let frame: Vec<f32> = self.pending_16k.drain(..FRAME_SAMPLES).collect();
            let sum_sq: f32 = frame.iter().map(|s| s * s).sum();
            let rms = (sum_sq / (FRAME_SAMPLES as f32)).sqrt();
            last_rms = rms;

            let threshold = if self.in_speech { 0.008 } else { 0.014 };
            let active = rms > threshold;
            if active {
                any_active = true;
            }

            if !self.in_speech {
                for &s in &frame {
                    if self.preroll.len() >= PREROLL_FRAMES * FRAME_SAMPLES {
                        self.preroll.pop_front();
                    }
                    self.preroll.push_back(s);
                }
                if active {
                    self.in_speech = true;
                    self.silence_frames = 0;
                    self.voiced_samples = FRAME_SAMPLES;
                    self.speech_buf.clear();
                    self.speech_buf.extend(self.preroll.iter().copied());
                }
            } else {
                self.speech_buf.extend_from_slice(&frame);
                if active {
                    self.silence_frames = 0;
                    self.voiced_samples += FRAME_SAMPLES;
                } else {
                    self.silence_frames += 1;
                }

                let should_flush = self.silence_frames >= HANGOVER_FRAMES
                    || self.speech_buf.len() >= MAX_UTTERANCE_SAMPLES;
                if should_flush {
                    if self.voiced_samples >= MIN_SPEECH_SAMPLES && emitted.is_none() {
                        let out = std::mem::take(&mut self.speech_buf);
                        let duration_ms = ((out.len() as u64) * 1000) / (TARGET_SAMPLE_RATE as u64);
                        emitted = Some(LoopbackUtterance {
                            samples_16k: out,
                            duration_ms,
                        });
                    } else {
                        self.speech_buf.clear();
                    }
                    self.in_speech = false;
                    self.voiced_samples = 0;
                    self.silence_frames = 0;
                    self.preroll.clear();
                }
            }
        }

        (last_rms, any_active, emitted)
    }
}

/// Real-time WASAPI Loopback audio capture + VAD utterance segmenter for non-caption videos,
/// Zoom/Teams/Meet calls, VLC, or YouTube videos without subtitles.
#[derive(Clone)]
pub struct LoopbackFallbackMonitor {
    running: Arc<AtomicBool>,
    tts_speaking: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    suppress_until_ms: Arc<AtomicU64>,
    status: Arc<Mutex<LoopbackMonitorStatus>>,
    utterance_tx: Arc<Mutex<Option<mpsc::UnboundedSender<LoopbackUtterance>>>>,
}

impl Default for LoopbackFallbackMonitor {
    fn default() -> Self {
        Self::new()
    }
}

impl LoopbackFallbackMonitor {
    pub fn new() -> Self {
        Self {
            running: Arc::new(AtomicBool::new(false)),
            tts_speaking: Arc::new(AtomicBool::new(false)),
            paused: Arc::new(AtomicBool::new(false)),
            suppress_until_ms: Arc::new(AtomicU64::new(0)),
            status: Arc::new(Mutex::new(LoopbackMonitorStatus {
                stt_installed: is_stt_installed(),
                note: "Sẵn sàng lắng nghe mọi video không có phụ đề / Zoom / VLC.".into(),
                ..Default::default()
            })),
            utterance_tx: Arc::new(Mutex::new(None)),
        }
    }

    pub fn set_utterance_sink(&self, tx: mpsc::UnboundedSender<LoopbackUtterance>) {
        if let Ok(mut guard) = self.utterance_tx.lock() {
            *guard = Some(tx);
        }
    }

    /// Marks when TTS audio is playing so loopback never feeds Auto Dub's own voice back into STT.
    pub fn set_tts_speaking(&self, speaking: bool) {
        let was = self.tts_speaking.swap(speaking, Ordering::SeqCst);
        if was && !speaking {
            // Brief acoustic tail suppression after TTS finishes to avoid self-echo
            self.suppress_until_ms
                .store(now_epoch_ms().saturating_add(380), Ordering::SeqCst);
        }
    }

    /// Pauses utterance capture (for example while YouTube Captions mode already handles the video).
    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::SeqCst);
    }

    pub fn refresh_stt_flag(&self) {
        if let Ok(mut st) = self.status.lock() {
            st.stt_installed = is_stt_installed();
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Relaxed)
    }

    pub fn status(&self) -> LoopbackMonitorStatus {
        self.status
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    #[cfg(target_os = "windows")]
    pub fn start(&self) -> Result<(), String> {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

        if self.running.swap(true, Ordering::SeqCst) {
            return Ok(());
        }

        let running_flag = Arc::clone(&self.running);
        let tts_flag = Arc::clone(&self.tts_speaking);
        let paused_flag = Arc::clone(&self.paused);
        let suppress_ms = Arc::clone(&self.suppress_until_ms);
        let status_ref = Arc::clone(&self.status);
        let sink_ref = Arc::clone(&self.utterance_tx);

        std::thread::Builder::new()
            .name("autodub-loopback-vad".into())
            .spawn(move || {
                let host = cpal::default_host();
                let Some(device) = host.default_output_device() else {
                    if let Ok(mut st) = status_ref.lock() {
                        st.running = false;
                        st.note = "Không tìm thấy thiết bị âm thanh đầu ra mặc định.".into();
                    }
                    running_flag.store(false, Ordering::SeqCst);
                    return;
                };
                let Ok(config) = device.default_output_config() else {
                    running_flag.store(false, Ordering::SeqCst);
                    return;
                };

                let channels = config.channels() as usize;
                let sample_rate = config.sample_rate().0;
                let vad = Arc::new(Mutex::new(VadSegmenter::new()));
                let phase_acc = Arc::new(Mutex::new(0.0_f64));
                let status_cb = Arc::clone(&status_ref);

                let stream_res = device.build_input_stream(
                    &config.into(),
                    move |data: &[f32], _| {
                        if data.is_empty() {
                            return;
                        }
                        if paused_flag.load(Ordering::Relaxed)
                            || tts_flag.load(Ordering::Relaxed)
                            || now_epoch_ms() < suppress_ms.load(Ordering::Relaxed)
                        {
                            if let Ok(mut seg) = vad.lock() {
                                seg.reset();
                            }
                            if let Ok(mut st) = status_cb.lock() {
                                st.running = true;
                                st.rms_level = 0.0;
                                st.speech_active = false;
                            }
                            return;
                        }

                        let samples_16k = {
                            let Ok(mut p) = phase_acc.lock() else { return };
                            downmix_and_resample_to_16k(data, channels, sample_rate, &mut p)
                        };
                        if samples_16k.is_empty() {
                            return;
                        }

                        let (rms, active, emitted) = {
                            let Ok(mut seg) = vad.lock() else { return };
                            seg.push_16k(&samples_16k)
                        };

                        if let Some(utterance) = emitted {
                            if let Ok(guard) = sink_ref.lock() {
                                if let Some(ref tx) = *guard {
                                    let _ = tx.send(utterance);
                                }
                            }
                            if let Ok(mut st) = status_cb.lock() {
                                st.captured_segments = st.captured_segments.saturating_add(1);
                            }
                        }

                        if let Ok(mut st) = status_cb.lock() {
                            st.running = true;
                            st.rms_level = rms;
                            st.speech_active = active;
                            st.stt_installed = is_stt_installed();
                            st.note = if active {
                                "Đang nghe & tách câu thoại trực tiếp...".into()
                            } else {
                                "Đang chờ âm thanh từ hệ thống...".into()
                            };
                        }
                    },
                    move |_| {},
                    None,
                );

                match stream_res {
                    Ok(stream) => {
                        let _ = stream.play();
                        while running_flag.load(Ordering::Relaxed) {
                            std::thread::sleep(std::time::Duration::from_millis(180));
                        }
                    }
                    Err(err) => {
                        if let Ok(mut st) = status_ref.lock() {
                            st.running = false;
                            st.note = format!("Lỗi mở WASAPI loopback: {err}");
                        }
                        running_flag.store(false, Ordering::SeqCst);
                    }
                }

                if let Ok(mut st) = status_ref.lock() {
                    st.running = false;
                    st.speech_active = false;
                    st.rms_level = 0.0;
                }
            })
            .ok();

        Ok(())
    }

    #[cfg(not(target_os = "windows"))]
    pub fn start(&self) -> Result<(), String> {
        Err("WASAPI loopback fallback is currently implemented for Windows.".into())
    }

    pub fn stop(&self) {
        self.running.store(false, Ordering::SeqCst);
        if let Ok(mut st) = self.status.lock() {
            st.running = false;
            st.speech_active = false;
            st.rms_level = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downmixes_stereo_48k_to_mono_16k() {
        // 48000 Hz stereo -> 480 frames (10ms) = 960 floats -> ~160 frames at 16kHz
        let mut stereo = Vec::with_capacity(960);
        for _ in 0..480 {
            stereo.push(0.5);
            stereo.push(-0.1);
        }
        let mut phase = 0.0;
        let out = downmix_and_resample_to_16k(&stereo, 2, 48_000, &mut phase);
        assert!(out.len() >= 155 && out.len() <= 165);
        assert!((out[10] - 0.2).abs() < 0.01);
    }

    #[test]
    fn vad_emits_utterance_after_trailing_silence() {
        let mut vad = VadSegmenter::new();
        // 0.7s of speech (amplitude 0.1) followed by 0.7s of silence
        let speech = vec![0.1_f32; 11_200];
        let silence = vec![0.0_f32; 11_200];
        let (_, _, first) = vad.push_16k(&speech);
        assert!(first.is_none());
        let (_, _, second) = vad.push_16k(&silence);
        let utt = second.expect("should emit utterance after trailing silence");
        assert!(utt.duration_ms >= 700);
    }
}
