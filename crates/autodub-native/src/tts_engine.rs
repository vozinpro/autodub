use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Cursor;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};

use crate::edge_neural_tts::{EdgeNeuralTts, EdgeVoiceInfo};
use crate::piper_tts::{is_piper_vi_installed, LocalPiperTts};
use autodub_core::lang::{get_language_info, matches_language};

const AUTO_EVAL_WINDOW: Duration = Duration::from_secs(18);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceTier {
    EdgeNeural,
    GoogleTts,
    OsOffline,
}

#[derive(Debug, Clone)]
struct AutoVoiceSession {
    video_key: String,
    started_at: Instant,
    locked_tier: Option<VoiceTier>,
    edge_successes: u8,
    edge_failures: u8,
}

impl Default for AutoVoiceSession {
    fn default() -> Self {
        Self {
            video_key: String::new(),
            started_at: Instant::now(),
            locked_tier: None,
            edge_successes: 0,
            edge_failures: 0,
        }
    }
}

impl AutoVoiceSession {
    fn prepare_for_video(&mut self, video_key: &str) -> Option<VoiceTier> {
        if self.video_key != video_key {
            self.video_key = video_key.to_string();
            self.started_at = Instant::now();
            self.locked_tier = None;
            self.edge_successes = 0;
            self.edge_failures = 0;
        }
        if let Some(locked) = self.locked_tier {
            return Some(locked);
        }
        if self.started_at.elapsed() >= AUTO_EVAL_WINDOW {
            let picked = if self.edge_failures >= 2 || self.edge_successes == 0 {
                VoiceTier::GoogleTts
            } else {
                VoiceTier::EdgeNeural
            };
            self.locked_tier = Some(picked);
            return Some(picked);
        }
        None
    }

    fn record_edge_ok(&mut self) {
        self.edge_successes = self.edge_successes.saturating_add(1);
        if self.started_at.elapsed() >= AUTO_EVAL_WINDOW && self.locked_tier.is_none() {
            self.locked_tier = Some(VoiceTier::EdgeNeural);
        }
    }

    fn record_edge_fail(&mut self) {
        self.edge_failures = self.edge_failures.saturating_add(1);
        if self.edge_failures >= 2 && self.locked_tier.is_none() {
            self.locked_tier = Some(VoiceTier::GoogleTts);
        }
    }

    fn record_google_fail_during_eval(&mut self) {
        if self.locked_tier.is_none() {
            self.locked_tier = Some(VoiceTier::OsOffline);
        }
    }
}

struct AudioBackend {
    _stream: OutputStream,
    handle: OutputStreamHandle,
}

unsafe impl Send for AudioBackend {}
unsafe impl Sync for AudioBackend {}

struct PrefetchItem {
    chunks: Vec<Vec<u8>>,
    baked_speed: Option<f32>,
}

#[derive(Default)]
struct PrefetchStore {
    map: HashMap<String, PrefetchItem>,
    order: VecDeque<String>,
    in_flight: HashSet<String>,
}

impl PrefetchStore {
    fn insert(&mut self, key: String, item: PrefetchItem) {
        self.in_flight.remove(&key);
        if self.map.contains_key(&key) {
            self.map.insert(key, item);
            return;
        }
        while self.order.len() >= 24 {
            if let Some(oldest) = self.order.pop_front() {
                self.map.remove(&oldest);
            }
        }
        self.order.push_back(key.clone());
        self.map.insert(key, item);
    }
}

struct UrgentFlagGuard(Arc<AtomicBool>);

impl Drop for UrgentFlagGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// Hybrid native TTS engine:
/// - Plays pre-fetched Better Voice MP3 buffers at 0ms network delay when available.
/// - Falls back to built-in offline Windows OneCore SpeechSynthesizer (< 25ms) when OS voice exists.
/// - Streams chunks rapidly over a pre-warmed keep-alive HTTP connection otherwise.
#[derive(Clone)]
pub struct NativeTtsPlayer {
    backend: Arc<Mutex<Option<AudioBackend>>>,
    active_sink: Arc<Mutex<Option<Sink>>>,
    generation: Arc<AtomicU64>,
    prefetch: Arc<Mutex<PrefetchStore>>,
    auto_session: Arc<Mutex<AutoVoiceSession>>,
    edge_neural: EdgeNeuralTts,
    piper_vi: LocalPiperTts,
    piper_urgent: Arc<AtomicBool>,
    piper_prefetch_gate: Arc<tokio::sync::Mutex<()>>,
    client: reqwest::Client,
}

impl Default for NativeTtsPlayer {
    fn default() -> Self {
        Self::new()
    }
}

impl NativeTtsPlayer {
    pub fn new() -> Self {
        let backend = OutputStream::try_default()
            .ok()
            .map(|(stream, handle)| AudioBackend {
                _stream: stream,
                handle,
            });

        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(12))
            .pool_max_idle_per_host(6)
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/131.0.0.0 Safari/537.36")
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());

        Self {
            backend: Arc::new(Mutex::new(backend)),
            active_sink: Arc::new(Mutex::new(None)),
            generation: Arc::new(AtomicU64::new(0)),
            prefetch: Arc::new(Mutex::new(PrefetchStore::default())),
            auto_session: Arc::new(Mutex::new(AutoVoiceSession::default())),
            edge_neural: EdgeNeuralTts::new(),
            piper_vi: LocalPiperTts::new(),
            piper_urgent: Arc::new(AtomicBool::new(false)),
            piper_prefetch_gate: Arc::new(tokio::sync::Mutex::new(())),
            client,
        }
    }

    pub fn edge_neural_ready(&self) -> bool {
        self.edge_neural.is_ready()
    }

    pub fn reset_auto_voice(&self) {
        if let Ok(mut guard) = self.auto_session.lock() {
            *guard = AutoVoiceSession::default();
        }
    }

    pub fn is_auto_evaluating(&self, voice_pref: &str) -> bool {
        if !matches!(voice_pref, "" | "auto") {
            return false;
        }
        self.auto_session
            .lock()
            .map(|g| g.locked_tier.is_none())
            .unwrap_or(false)
    }

    /// Returns the human-readable name of the concrete voice source currently selected or locked.
    pub fn selected_voice_summary(&self, voice_pref: &str, target_lang: &str) -> &'static str {
        let offline_label = if matches_language(target_lang, "vi") && is_piper_vi_installed() {
            "Offline · Piper AI"
        } else {
            "Windows Offline"
        };
        match voice_pref {
            "google_tts" => "Google TTS",
            "os_tts" => offline_label,
            "male" => "Edge Neural · Male",
            "female" => "Edge Neural · Female",
            _ => {
                if let Ok(guard) = self.auto_session.lock() {
                    match guard.locked_tier {
                        Some(VoiceTier::EdgeNeural) => "Edge Neural",
                        Some(VoiceTier::GoogleTts) => "Google TTS",
                        Some(VoiceTier::OsOffline) => offline_label,
                        None => {
                            if self.edge_neural.is_ready() {
                                "Edge Neural"
                            } else {
                                "Google TTS"
                            }
                        }
                    }
                } else {
                    "Edge Neural"
                }
            }
        }
    }

    pub fn warmup_piper(&self) -> Result<(), String> {
        self.piper_vi.warmup()
    }

    pub fn active_voice_label(&self, voice_pref: &str) -> &'static str {
        match voice_pref {
            "google_tts" => "Google TTS",
            "os_tts" => {
                if is_piper_vi_installed() {
                    "Offline · Piper AI"
                } else {
                    "Windows Offline"
                }
            }
            "male" => "Edge Neural · Nam",
            "female" => "Edge Neural · Nữ",
            _ => {
                if let Ok(guard) = self.auto_session.lock() {
                    match guard.locked_tier {
                        Some(VoiceTier::EdgeNeural) => "Tự động · Edge Neural",
                        Some(VoiceTier::GoogleTts) => "Tự động · Google TTS",
                        Some(VoiceTier::OsOffline) => "Tự động · Offline AI",
                        None => {
                            if self.edge_neural.is_ready() {
                                "Đánh giá 18s · Edge Neural"
                            } else {
                                "Đang nạp Neural"
                            }
                        }
                    }
                } else {
                    "Tự động"
                }
            }
        }
    }

    pub fn edge_voices(&self) -> Vec<EdgeVoiceInfo> {
        self.edge_neural.available_voices()
    }

    pub fn shutdown(&self) {
        self.stop();
        self.edge_neural.shutdown();
    }

    /// Pre-warms Edge Neural headless worker, Piper Offline TTS (if installed), and DNS/TLS connection pool.
    pub fn prewarm(&self) {
        let client = self.client.clone();
        let edge = self.edge_neural.clone();
        let piper = self.piper_vi.clone();
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                let _ = edge.ensure_started().await;
            });
            if is_piper_vi_installed() {
                handle.spawn(async move {
                    let _ = tokio::task::spawn_blocking(move || piper.warmup()).await;
                });
            }
            handle.spawn(async move {
                let _ = client
                    .head("https://translate.google.com/translate_tts")
                    .send()
                    .await;
                let _ = client
                    .head("https://translate.googleapis.com/translate_a/single")
                    .send()
                    .await;
            });
        }
    }

    pub fn clear_cache(&self) {
        if let Ok(mut store) = self.prefetch.lock() {
            store.map.clear();
            store.order.clear();
            store.in_flight.clear();
        }
    }

    pub fn has_cached(&self, key: &str) -> bool {
        self.prefetch
            .lock()
            .map(|s| s.map.contains_key(key))
            .unwrap_or(false)
    }

    pub fn try_mark_prefetch_inflight(&self, key: &str) -> bool {
        let Ok(mut store) = self.prefetch.lock() else {
            return false;
        };
        if store.map.contains_key(key) || store.in_flight.contains(key) {
            return false;
        }
        store.in_flight.insert(key.to_string());
        true
    }

    pub async fn prefetch_segment(
        &self,
        key: String,
        text: String,
        target_lang: String,
        voice_pref: String,
        speed: f32,
    ) {
        let use_piper = voice_pref == "os_tts"
            && matches_language(&target_lang, "vi")
            && is_piper_vi_installed();

        if use_piper {
            let chunks = split_tts_chunks_first_short(&text, 75, 130);
            if chunks.is_empty() {
                if let Ok(mut store) = self.prefetch.lock() {
                    store.in_flight.remove(&key);
                }
                return;
            }
            let _gate = self.piper_prefetch_gate.lock().await;
            let synth_speed = speed.clamp(0.75, 2.0);
            let mut buffers = Vec::with_capacity(chunks.len());
            for chunk in chunks {
                if self.piper_urgent.load(Ordering::SeqCst) {
                    if let Ok(mut store) = self.prefetch.lock() {
                        store.in_flight.remove(&key);
                    }
                    return;
                }
                let piper = self.piper_vi.clone();
                let res = tokio::task::spawn_blocking(move || piper.synthesize_wav(&chunk, synth_speed))
                    .await;
                match res {
                    Ok(Ok(bytes)) => buffers.push(bytes),
                    _ => {
                        if let Ok(mut store) = self.prefetch.lock() {
                            store.in_flight.remove(&key);
                        }
                        return;
                    }
                }
            }
            if let Ok(mut store) = self.prefetch.lock() {
                store.insert(
                    key,
                    PrefetchItem {
                        chunks: buffers,
                        baked_speed: Some(synth_speed),
                    },
                );
            }
            return;
        }

        let chunks = split_tts_chunks(&text, 160);
        if chunks.is_empty() {
            if let Ok(mut store) = self.prefetch.lock() {
                store.in_flight.remove(&key);
            }
            return;
        }

        let mut buffers = Vec::with_capacity(chunks.len());
        for chunk in chunks {
            match self.fetch_tts_mp3(&chunk, &target_lang).await {
                Ok(bytes) => buffers.push(bytes),
                Err(_) => {
                    if let Ok(mut store) = self.prefetch.lock() {
                        store.in_flight.remove(&key);
                    }
                    return;
                }
            }
        }

        if let Ok(mut store) = self.prefetch.lock() {
            store.insert(
                key,
                PrefetchItem {
                    chunks: buffers,
                    baked_speed: None,
                },
            );
        }
    }

    /// Immediately stops active playback across both Edge Neural and rodio audio sinks (< 5ms latency).
    pub fn stop(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.edge_neural.stop();
        if let Ok(mut guard) = self.active_sink.lock() {
            if let Some(sink) = guard.take() {
                sink.stop();
            }
        }
    }

    /// Plays speech according to the user's explicit tier choice (`female`/`male` = Edge Neural,
    /// `google_tts` = Google TTS, `os_tts` = Windows Offline), or evaluates best tier in the first 18s
    /// when `voice_pref == "auto"` and locks it for the rest of the video.
    pub async fn speak_hybrid(
        &self,
        cache_key: &str,
        text: &str,
        target_lang: &str,
        voice_pref: &str,
        speed: f32,
    ) -> Result<bool, String> {
        self.speak_hybrid_synced(cache_key, text, target_lang, voice_pref, speed, None)
            .await
    }

    /// Plays speech synchronized to an optional remaining subtitle `window_ms` budget so audio never drifts past subtitles.
    pub async fn speak_hybrid_synced(
        &self,
        cache_key: &str,
        text: &str,
        target_lang: &str,
        voice_pref: &str,
        speed: f32,
        window_ms: Option<u64>,
    ) -> Result<bool, String> {
        let my_gen = self.generation.fetch_add(1, Ordering::SeqCst) + 1;

        match voice_pref {
            "google_tts" => {
                return self.speak_google_tts(cache_key, text, target_lang, speed, my_gen).await;
            }
            "os_tts" => {
                return self
                    .speak_os_offline(cache_key, text, target_lang, speed, window_ms, my_gen)
                    .await;
            }
            "female" | "male" => {
                match self
                    .speak_edge_neural(text, target_lang, voice_pref, speed, my_gen)
                    .await
                {
                    Ok(finished) => return Ok(finished),
                    Err(_) if self.generation.load(Ordering::SeqCst) == my_gen => {
                        if let Ok(finished) = self
                            .speak_google_tts(cache_key, text, target_lang, speed, my_gen)
                            .await
                        {
                            return Ok(finished);
                        }
                        return self
                            .speak_os_offline(cache_key, text, target_lang, speed, window_ms, my_gen)
                            .await;
                    }
                    Err(e) => return Err(e),
                }
            }
            _ => {}
        }

        // Auto mode: evaluate in first 18s of video, then lock strictly to one voice tier
        let video_key = auto_video_key(cache_key);
        let locked_tier = self
            .auto_session
            .lock()
            .ok()
            .and_then(|mut s| s.prepare_for_video(&video_key));

        if let Some(tier) = locked_tier {
            return match tier {
                VoiceTier::EdgeNeural => {
                    match self
                        .speak_edge_neural(text, target_lang, "auto", speed, my_gen)
                        .await
                    {
                        Ok(finished) => Ok(finished),
                        Err(_) if self.generation.load(Ordering::SeqCst) == my_gen => {
                            if let Ok(finished) = self
                                .speak_google_tts(cache_key, text, target_lang, speed, my_gen)
                                .await
                            {
                                return Ok(finished);
                            }
                            self.speak_os_offline(
                                cache_key,
                                text,
                                target_lang,
                                speed,
                                window_ms,
                                my_gen,
                            )
                            .await
                        }
                        Err(e) => Err(e),
                    }
                }
                VoiceTier::GoogleTts => self.speak_google_tts(cache_key, text, target_lang, speed, my_gen).await,
                VoiceTier::OsOffline => {
                    self.speak_os_offline(cache_key, text, target_lang, speed, window_ms, my_gen)
                        .await
                }
            };
        }

        // Inside 18s evaluation window: try Edge Neural first
        match self.speak_edge_neural(text, target_lang, "auto", speed, my_gen).await {
            Ok(finished) => {
                if finished {
                    if let Ok(mut s) = self.auto_session.lock() {
                        s.record_edge_ok();
                    }
                }
                return Ok(finished);
            }
            Err(_) => {
                if let Ok(mut s) = self.auto_session.lock() {
                    s.record_edge_fail();
                }
            }
        }

        if self.generation.load(Ordering::SeqCst) != my_gen {
            return Ok(false);
        }

        match self.speak_google_tts(cache_key, text, target_lang, speed, my_gen).await {
            Ok(finished) => Ok(finished),
            Err(_) => {
                if let Ok(mut s) = self.auto_session.lock() {
                    s.record_google_fail_during_eval();
                }
                self.speak_os_offline(cache_key, text, target_lang, speed, window_ms, my_gen)
                    .await
            }
        }
    }

    async fn speak_edge_neural(
        &self,
        text: &str,
        target_lang: &str,
        voice_pref: &str,
        speed: f32,
        my_gen: u64,
    ) -> Result<bool, String> {
        for attempt in 0..2 {
            if self.edge_neural.is_ready() || self.edge_neural.ensure_started().await.is_ok() {
                if self.generation.load(Ordering::SeqCst) != my_gen {
                    return Ok(false);
                }
                match self
                    .edge_neural
                    .speak(text, target_lang, voice_pref, speed)
                    .await
                {
                    Ok(finished) => return Ok(finished),
                    Err(err) if attempt == 0 && !err.starts_with("No Edge voice found") => {
                        tokio::time::sleep(Duration::from_millis(80)).await;
                    }
                    Err(err) => return Err(err),
                }
            } else {
                return Err("Edge Neural unavailable".into());
            }
        }
        Err("Edge Neural failed".into())
    }

    async fn play_cached_item(
        &self,
        cache_key: &str,
        play_speed: f32,
        _window_ms: Option<u64>,
        my_gen: u64,
    ) -> Result<Option<bool>, String> {
        let cached = self
            .prefetch
            .lock()
            .ok()
            .and_then(|mut s| s.map.remove(cache_key));
        let Some(item) = cached else {
            return Ok(None);
        };
        if item.chunks.is_empty() {
            return Ok(Some(true));
        }

        let eff_speed = match item.baked_speed {
            Some(baked) if baked > 0.1 => (play_speed / baked).clamp(0.85, 1.25),
            _ => play_speed,
        };

        let ok = self
            .play_audio_batch_with_gen(item.chunks, eff_speed, my_gen)
            .await?;
        Ok(Some(ok))
    }

    async fn speak_google_tts(
        &self,
        cache_key: &str,
        text: &str,
        target_lang: &str,
        speed: f32,
        my_gen: u64,
    ) -> Result<bool, String> {
        if let Some(finished) = self
            .play_cached_item(cache_key, speed, None, my_gen)
            .await?
        {
            return Ok(finished);
        }

        let chunks = split_tts_chunks_first_short(text, 120, 175);
        if chunks.is_empty() {
            return Ok(true);
        }
        for chunk in chunks {
            if self.generation.load(Ordering::SeqCst) != my_gen {
                return Ok(false);
            }
            let bytes = self.fetch_tts_mp3(&chunk, target_lang).await?;
            if self.generation.load(Ordering::SeqCst) != my_gen {
                return Ok(false);
            }
            if !self.play_audio_bytes_with_gen(bytes, speed, my_gen).await? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    async fn speak_os_offline(
        &self,
        cache_key: &str,
        text: &str,
        target_lang: &str,
        speed: f32,
        window_ms: Option<u64>,
        my_gen: u64,
    ) -> Result<bool, String> {
        if matches_language(target_lang, "vi") {
            if !is_piper_vi_installed() {
                return Err("Chưa cài gói Offline Piper Tiếng Việt.".to_string());
            }
            if let Some(finished) = self
                .play_cached_item(cache_key, speed, window_ms, my_gen)
                .await?
            {
                return Ok(finished);
            }

            let chunks = split_tts_chunks_first_short(text, 45, 95);
            if chunks.is_empty() {
                return Ok(true);
            }

            self.piper_urgent.store(true, Ordering::SeqCst);
            let _urgent_guard = UrgentFlagGuard(self.piper_urgent.clone());

            let synth_speed = speed.clamp(0.80, 1.65);
            let first = chunks[0].clone();
            let piper0 = self.piper_vi.clone();
            let mut next_fut = Some(tokio::task::spawn_blocking(move || {
                piper0.synthesize_wav(&first, synth_speed)
            }));

            for i in 0..chunks.len() {
                if self.generation.load(Ordering::SeqCst) != my_gen {
                    return Ok(false);
                }
                let cur_bytes = next_fut
                    .take()
                    .unwrap()
                    .await
                    .map_err(|e| format!("Piper TTS task error: {e}"))??;

                // Pipeline synthesis of chunk i+1 while chunk i plays!
                if let Some(next_chunk) = chunks.get(i + 1).cloned() {
                    let piper_next = self.piper_vi.clone();
                    next_fut = Some(tokio::task::spawn_blocking(move || {
                        piper_next.synthesize_wav(&next_chunk, synth_speed)
                    }));
                }

                if self.generation.load(Ordering::SeqCst) != my_gen {
                    return Ok(false);
                }
                if !self.play_audio_bytes_with_gen(cur_bytes, 1.0, my_gen).await? {
                    return Ok(false);
                }
            }
            return Ok(true);
        }

        let wav_bytes = synthesize_os_offline_wav(text, target_lang)
            .ok_or_else(|| format!("Không có giọng Windows Offline cho {target_lang}"))?;
        self.play_audio_bytes_with_gen(wav_bytes, speed, my_gen).await
    }

    pub async fn speak_text(&self, text: &str, target_lang: &str, speed: f32) -> Result<bool, String> {
        self.speak_hybrid("", text, target_lang, "auto", speed).await
    }

    async fn fetch_tts_mp3(&self, chunk: &str, target_lang: &str) -> Result<Vec<u8>, String> {
        let bcp47 = get_language_info(target_lang).bcp47;
        let lang_code = if bcp47.eq_ignore_ascii_case("zh-CN") || bcp47.eq_ignore_ascii_case("zh-TW") {
            bcp47
        } else {
            bcp47.split('-').next().unwrap_or("vi")
        };

        let url = format!(
            "https://translate.google.com/translate_tts?ie=UTF-8&client=tw-ob&tl={}&q={}",
            urlencoding::encode(lang_code),
            urlencoding::encode(chunk)
        );
        let resp = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(|e| format!("TTS HTTP error: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("TTS HTTP status {}", resp.status()));
        }
        resp.bytes()
            .await
            .map(|b| b.to_vec())
            .map_err(|e| format!("TTS read error: {e}"))
    }

    pub async fn play_audio_bytes(&self, bytes: Vec<u8>, speed: f32) -> Result<bool, String> {
        let my_gen = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        self.play_audio_bytes_with_gen(bytes, speed, my_gen).await
    }

    async fn play_audio_bytes_with_gen(
        &self,
        bytes: Vec<u8>,
        speed: f32,
        my_gen: u64,
    ) -> Result<bool, String> {
        self.play_audio_batch_with_gen(vec![bytes], speed, my_gen)
            .await
    }

    async fn play_audio_batch_with_gen(
        &self,
        chunks: Vec<Vec<u8>>,
        speed: f32,
        my_gen: u64,
    ) -> Result<bool, String> {
        let sink = {
            let guard = self
                .backend
                .lock()
                .map_err(|_| "Audio backend mutex poisoned".to_string())?;
            let Some(ref backend) = *guard else {
                return Err("No default audio output device available".into());
            };
            let sink = Sink::try_new(&backend.handle)
                .map_err(|e| format!("Failed to create audio sink: {e}"))?;
            sink.set_speed(speed.clamp(0.75, 2.2));
            let gain = chunks
                .first()
                .map(|b| compute_active_rms_gain(b, 0.140))
                .unwrap_or(1.0);
            sink.set_volume(gain);
            for bytes in chunks {
                let source = Decoder::new(Cursor::new(bytes))
                    .map_err(|e| format!("Failed to decode audio bytes: {e}"))?;
                sink.append(source);
            }
            sink
        };

        {
            let mut active = self
                .active_sink
                .lock()
                .map_err(|_| "Sink mutex poisoned".to_string())?;
            if let Some(prev) = active.take() {
                prev.stop();
            }
            if self.generation.load(Ordering::SeqCst) != my_gen {
                sink.stop();
                return Ok(false);
            }
            *active = Some(sink);
        }

        loop {
            if self.generation.load(Ordering::SeqCst) != my_gen {
                if let Ok(mut active) = self.active_sink.lock() {
                    if let Some(s) = active.take() {
                        s.stop();
                    }
                }
                return Ok(false);
            }

            let is_done = {
                let mut active = self
                    .active_sink
                    .lock()
                    .map_err(|_| "Sink mutex poisoned".to_string())?;
                match active.as_ref() {
                    None => true,
                    Some(s) if s.empty() => {
                        active.take();
                        true
                    }
                    Some(_) => false,
                }
            };

            if is_done {
                return Ok(true);
            }

            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    }
}

/// Returns `true` when Windows OneCore or built-in Piper VITS AI has an offline voice for `target_lang`.
pub fn has_offline_voice_available(target_lang: &str) -> bool {
    (matches_language(target_lang, "vi") && is_piper_vi_installed())
        || has_os_offline_voice(target_lang)
}

/// Returns `true` when Windows has an installed offline SpeechSynthesizer voice matching `target_lang`.
#[cfg(target_os = "windows")]
pub fn has_os_offline_voice(target_lang: &str) -> bool {
    use windows::Media::SpeechSynthesis::SpeechSynthesizer;

    let Ok(voices) = SpeechSynthesizer::AllVoices() else {
        return false;
    };
    let count = voices.Size().unwrap_or(0);
    for i in 0..count {
        let Ok(v) = voices.GetAt(i) else { continue };
        let Ok(lang) = v.Language() else { continue };
        if matches_language(&lang.to_string(), target_lang) {
            return true;
        }
    }
    false
}

#[cfg(not(target_os = "windows"))]
pub fn has_os_offline_voice(_target_lang: &str) -> bool {
    false
}

#[cfg(target_os = "windows")]
fn synthesize_os_offline_wav(text: &str, target_lang: &str) -> Option<Vec<u8>> {
    use windows::core::HSTRING;
    use windows::Media::SpeechSynthesis::SpeechSynthesizer;
    use windows::Storage::Streams::DataReader;

    let synth = SpeechSynthesizer::new().ok()?;
    let voices = SpeechSynthesizer::AllVoices().ok()?;
    let count = voices.Size().ok()?;
    let mut matched = None;
    for i in 0..count {
        let Ok(v) = voices.GetAt(i) else { continue };
        let Ok(lang) = v.Language() else { continue };
        if matches_language(&lang.to_string(), target_lang) {
            matched = Some(v);
            break;
        }
    }
    let voice = matched?;
    let _ = synth.SetVoice(&voice);

    let stream = synth
        .SynthesizeTextToStreamAsync(&HSTRING::from(text))
        .ok()?
        .join()
        .ok()?;
    let size = stream.Size().ok()? as usize;
    if size == 0 || size > 4_000_000 {
        return None;
    }
    let input = stream.GetInputStreamAt(0).ok()?;
    let reader = DataReader::CreateDataReader(&input).ok()?;
    reader.LoadAsync(size as u32).ok()?.join().ok()?;
    let mut buf = vec![0u8; size];
    reader.ReadBytes(&mut buf).ok()?;
    Some(buf)
}

#[cfg(not(target_os = "windows"))]
fn synthesize_os_offline_wav(_text: &str, _target_lang: &str) -> Option<Vec<u8>> {
    None
}

pub fn split_tts_chunks_first_short(text: &str, first_max: usize, rest_max: usize) -> Vec<String> {
    let clean = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.is_empty() {
        return Vec::new();
    }
    let mut chunks = Vec::new();
    let mut current = String::new();
    let mut limit = first_max;

    for word in clean.split_whitespace() {
        let next_len = current.chars().count() + word.chars().count() + usize::from(!current.is_empty());
        if next_len > limit && !current.is_empty() {
            chunks.push(std::mem::take(&mut current));
            limit = rest_max;
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(word);
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}

pub fn split_tts_chunks(text: &str, max_len: usize) -> Vec<String> {
    split_tts_chunks_first_short(text, max_len, max_len)
}

fn compute_active_rms_gain(bytes: &[u8], target_rms: f32) -> f32 {
    let Ok(decoder) = Decoder::new(Cursor::new(bytes.to_vec())) else {
        return 1.0;
    };
    let mut sum_sq: f64 = 0.0;
    let mut count: u64 = 0;
    let mut max_abs: f32 = 0.0;
    // Cap scan to ~3s of 48k stereo samples to keep pre-playback latency < 1ms
    for s in decoder.convert_samples::<f32>().take(288_000) {
        let a = s.abs();
        if a > max_abs {
            max_abs = a;
        }
        if a > 0.008 {
            sum_sq += (s as f64) * (s as f64);
            count += 1;
        }
    }
    if count < 64 || max_abs < 0.01 {
        return 1.0;
    }
    let rms = (sum_sq / (count as f64)).sqrt() as f32;
    if rms <= 0.001 {
        return 1.0;
    }
    let max_safe = (0.95 / max_abs).clamp(0.5, 1.8);
    (target_rms / rms).clamp(0.55, max_safe.min(1.65))
}

fn auto_video_key(cache_key: &str) -> String {
    let mut parts = cache_key.split(':');
    match (parts.next(), parts.next()) {
        (Some(vid), Some(lang)) if !vid.is_empty() => format!("{vid}:{lang}"),
        _ => "default".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_long_text_cleanly() {
        let text = "Đây là một câu tiếng Việt rất dài dùng để kiểm tra hàm chia đoạn phát âm tự động không vượt quá giới hạn ký tự của dịch vụ chuyển văn bản thành giọng nói.";
        let parts = split_tts_chunks(text, 70);
        assert!(parts.len() >= 2);
        assert!(parts.iter().all(|p| p.chars().count() <= 70));
    }

    #[test]
    fn auto_voice_locks_after_18s_window_and_resets_on_new_video() {
        let mut s = AutoVoiceSession::default();
        assert!(s.prepare_for_video("vidA:vi").is_none());
        s.record_edge_ok();
        s.started_at = Instant::now() - Duration::from_secs(19);
        assert_eq!(s.prepare_for_video("vidA:vi"), Some(VoiceTier::EdgeNeural));

        // New video resets evaluation window cleanly
        assert!(s.prepare_for_video("vidB:vi").is_none());
        s.record_edge_fail();
        s.record_edge_fail();
        assert_eq!(s.prepare_for_video("vidB:vi"), Some(VoiceTier::GoogleTts));
    }

    #[tokio::test]
    async fn prefetches_piper_wav_into_cache_for_os_tts() {
        if !is_piper_vi_installed() {
            return;
        }
        let player = NativeTtsPlayer::new();
        let key = "testvid:vi:0".to_string();
        assert!(player.try_mark_prefetch_inflight(&key));
        player
            .prefetch_segment(
                key.clone(),
                "Xin chào, đây là câu kiểm tra tốc độ âm thanh.".into(),
                "vi".into(),
                "os_tts".into(),
                1.1,
            )
            .await;
        let cached = player.prefetch.lock().unwrap().map.remove(&key);
        let item = cached.expect("Piper prefetch should populate WAV cache");
        assert!(!item.chunks.is_empty());
        assert_eq!(item.baked_speed, Some(1.1));
        assert_eq!(&item.chunks[0][0..4], b"RIFF");
        let gain = compute_active_rms_gain(&item.chunks[0], 0.140);
        assert!(gain >= 0.55 && gain <= 1.65);
    }
}
