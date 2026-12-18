use std::ffi::{c_void, CString};
use std::os::raw::c_char;
use std::path::PathBuf;
use std::ptr;
use std::sync::{Arc, Mutex, OnceLock};

use tokio::sync::Mutex as AsyncMutex;

use crate::stt_onnx::{download_to_file, extract_tar_bz2, load_sherpa_library, path_cstring};

const PIPER_SHERPA_VERSION: &str = "v1.13.8";
const PIPER_VI_MODEL_DIR: &str = "vits-piper-vi_VN-vais1000-medium-int8";
const PIPER_VI_MODEL_FILE: &str = "vi_VN-vais1000-medium.onnx";
const PIPER_VI_MODEL_URL: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/vits-piper-vi_VN-vais1000-medium-int8.tar.bz2";

static PIPER_INSTALL_LOCK: OnceLock<AsyncMutex<()>> = OnceLock::new();

pub fn piper_base_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("AutoDubTranslate").join("tts")
}

fn piper_runtime_folder() -> &'static str {
    #[cfg(target_arch = "aarch64")]
    {
        "sherpa-onnx-v1.13.8-win-arm64-shared-MT-MinSizeRel"
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        "sherpa-onnx-v1.13.8-win-x64-shared-MT-MinSizeRel"
    }
}

fn piper_runtime_download_url() -> &'static str {
    #[cfg(target_arch = "aarch64")]
    {
        "https://github.com/k2-fsa/sherpa-onnx/releases/download/v1.13.8/sherpa-onnx-v1.13.8-win-arm64-shared-MT-MinSizeRel.tar.bz2"
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        "https://github.com/k2-fsa/sherpa-onnx/releases/download/v1.13.8/sherpa-onnx-v1.13.8-win-x64-shared-MT-MinSizeRel.tar.bz2"
    }
}

pub fn piper_runtime_lib_dir() -> PathBuf {
    piper_base_dir().join(piper_runtime_folder()).join("lib")
}

pub fn piper_vi_model_dir() -> PathBuf {
    piper_base_dir().join(PIPER_VI_MODEL_DIR)
}

/// Checks whether the native Piper VITS Vietnamese offline TTS runtime + model exist on disk.
pub fn is_piper_vi_installed() -> bool {
    let lib_dir = piper_runtime_lib_dir();
    let mdl_dir = piper_vi_model_dir();
    lib_dir.join("sherpa-onnx-c-api.dll").exists()
        && lib_dir.join("onnxruntime.dll").exists()
        && mdl_dir.join(PIPER_VI_MODEL_FILE).exists()
        && mdl_dir.join("tokens.txt").exists()
        && mdl_dir.join("espeak-ng-data").join("vi_dict").exists()
}

/// Downloads & extracts the `sherpa-onnx` v1.13.8 runtime (with built-in espeak-ng) and Piper Vietnamese VITS INT8 model (~41 MB total).
pub async fn ensure_piper_vi_installed<F>(mut on_progress: F) -> Result<(), String>
where
    F: FnMut(&str) + Send,
{
    let lock = PIPER_INSTALL_LOCK.get_or_init(|| AsyncMutex::new(()));
    let _guard = lock.lock().await;

    if is_piper_vi_installed() {
        return Ok(());
    }

    let base = piper_base_dir();
    std::fs::create_dir_all(&base).map_err(|e| format!("Không tạo được thư mục TTS: {e}"))?;

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(240))
        .build()
        .map_err(|e| format!("Lỗi HTTP client: {e}"))?;

    let lib_dir = piper_runtime_lib_dir();
    if !lib_dir.join("sherpa-onnx-c-api.dll").exists() || !lib_dir.join("onnxruntime.dll").exists()
    {
        on_progress(&format!(
            "Đang tải Piper Offline TTS runtime ({PIPER_SHERPA_VERSION}, ~20 MB)..."
        ));
        let arc_path = base.join("piper-runtime.tar.bz2");
        download_to_file(&client, piper_runtime_download_url(), &arc_path).await?;
        on_progress("Đang giải nén Piper TTS runtime...");
        extract_tar_bz2(&arc_path, &base)?;
        let _ = std::fs::remove_file(&arc_path);
    }

    let mdl_dir = piper_vi_model_dir();
    if !mdl_dir.join(PIPER_VI_MODEL_FILE).exists()
        || !mdl_dir.join("espeak-ng-data").join("vi_dict").exists()
    {
        on_progress("Đang tải giọng Piper Tiếng Việt (VITS INT8, ~21 MB)...");
        let arc_path = base.join("piper-vi.tar.bz2");
        download_to_file(&client, PIPER_VI_MODEL_URL, &arc_path).await?;
        on_progress("Đang giải nén giọng Piper Tiếng Việt...");
        extract_tar_bz2(&arc_path, &base)?;
        let _ = std::fs::remove_file(&arc_path);
    }

    if !is_piper_vi_installed() {
        return Err("Cài đặt Piper Tiếng Việt Offline chưa hoàn tất sau khi giải nén.".into());
    }
    Ok(())
}

// ============================================================================
// Exact C-ABI bindings matching sherpa-onnx v1.13.8 c-api.h (lines 2257-2790)
// ============================================================================

#[repr(C)]
struct SherpaOnnxOfflineTtsVitsModelConfig {
    model: *const c_char,
    lexicon: *const c_char,
    tokens: *const c_char,
    data_dir: *const c_char,
    noise_scale: f32,
    noise_scale_w: f32,
    length_scale: f32,
    dict_dir: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineTtsMatchaModelConfig {
    acoustic_model: *const c_char,
    vocoder: *const c_char,
    lexicon: *const c_char,
    tokens: *const c_char,
    data_dir: *const c_char,
    noise_scale: f32,
    length_scale: f32,
    dict_dir: *const c_char,
}

impl Default for SherpaOnnxOfflineTtsMatchaModelConfig {
    fn default() -> Self {
        Self {
            acoustic_model: ptr::null(),
            vocoder: ptr::null(),
            lexicon: ptr::null(),
            tokens: ptr::null(),
            data_dir: ptr::null(),
            noise_scale: 0.0,
            length_scale: 0.0,
            dict_dir: ptr::null(),
        }
    }
}

#[repr(C)]
struct SherpaOnnxOfflineTtsKokoroModelConfig {
    model: *const c_char,
    voices: *const c_char,
    tokens: *const c_char,
    data_dir: *const c_char,
    length_scale: f32,
    dict_dir: *const c_char,
    lexicon: *const c_char,
    lang: *const c_char,
}

impl Default for SherpaOnnxOfflineTtsKokoroModelConfig {
    fn default() -> Self {
        Self {
            model: ptr::null(),
            voices: ptr::null(),
            tokens: ptr::null(),
            data_dir: ptr::null(),
            length_scale: 0.0,
            dict_dir: ptr::null(),
            lexicon: ptr::null(),
            lang: ptr::null(),
        }
    }
}

#[repr(C)]
struct SherpaOnnxOfflineTtsKittenModelConfig {
    model: *const c_char,
    voices: *const c_char,
    tokens: *const c_char,
    data_dir: *const c_char,
    length_scale: f32,
}

impl Default for SherpaOnnxOfflineTtsKittenModelConfig {
    fn default() -> Self {
        Self {
            model: ptr::null(),
            voices: ptr::null(),
            tokens: ptr::null(),
            data_dir: ptr::null(),
            length_scale: 0.0,
        }
    }
}

#[repr(C)]
struct SherpaOnnxOfflineTtsZipvoiceModelConfig {
    tokens: *const c_char,
    encoder: *const c_char,
    decoder: *const c_char,
    vocoder: *const c_char,
    data_dir: *const c_char,
    lexicon: *const c_char,
    feat_scale: f32,
    t_shift: f32,
    target_rms: f32,
    guidance_scale: f32,
}

impl Default for SherpaOnnxOfflineTtsZipvoiceModelConfig {
    fn default() -> Self {
        Self {
            tokens: ptr::null(),
            encoder: ptr::null(),
            decoder: ptr::null(),
            vocoder: ptr::null(),
            data_dir: ptr::null(),
            lexicon: ptr::null(),
            feat_scale: 0.0,
            t_shift: 0.0,
            target_rms: 0.0,
            guidance_scale: 0.0,
        }
    }
}

#[repr(C)]
struct SherpaOnnxOfflineTtsPocketModelConfig {
    lm_flow: *const c_char,
    lm_main: *const c_char,
    encoder: *const c_char,
    decoder: *const c_char,
    text_conditioner: *const c_char,
    vocab_json: *const c_char,
    token_scores_json: *const c_char,
    voice_embedding_cache_capacity: i32,
}

impl Default for SherpaOnnxOfflineTtsPocketModelConfig {
    fn default() -> Self {
        Self {
            lm_flow: ptr::null(),
            lm_main: ptr::null(),
            encoder: ptr::null(),
            decoder: ptr::null(),
            text_conditioner: ptr::null(),
            vocab_json: ptr::null(),
            token_scores_json: ptr::null(),
            voice_embedding_cache_capacity: 0,
        }
    }
}

#[repr(C)]
struct SherpaOnnxOfflineTtsSupertonicModelConfig {
    duration_predictor: *const c_char,
    text_encoder: *const c_char,
    vector_estimator: *const c_char,
    vocoder: *const c_char,
    tts_json: *const c_char,
    unicode_indexer: *const c_char,
    voice_style: *const c_char,
}

impl Default for SherpaOnnxOfflineTtsSupertonicModelConfig {
    fn default() -> Self {
        Self {
            duration_predictor: ptr::null(),
            text_encoder: ptr::null(),
            vector_estimator: ptr::null(),
            vocoder: ptr::null(),
            tts_json: ptr::null(),
            unicode_indexer: ptr::null(),
            voice_style: ptr::null(),
        }
    }
}

#[repr(C)]
struct SherpaOnnxOfflineTtsModelConfig {
    vits: SherpaOnnxOfflineTtsVitsModelConfig,
    num_threads: i32,
    debug: i32,
    provider: *const c_char,
    matcha: SherpaOnnxOfflineTtsMatchaModelConfig,
    kokoro: SherpaOnnxOfflineTtsKokoroModelConfig,
    kitten: SherpaOnnxOfflineTtsKittenModelConfig,
    zipvoice: SherpaOnnxOfflineTtsZipvoiceModelConfig,
    pocket: SherpaOnnxOfflineTtsPocketModelConfig,
    supertonic: SherpaOnnxOfflineTtsSupertonicModelConfig,
}

#[repr(C)]
struct SherpaOnnxOfflineTtsConfig {
    model: SherpaOnnxOfflineTtsModelConfig,
    rule_fsts: *const c_char,
    max_num_sentences: i32,
    rule_fars: *const c_char,
    silence_scale: f32,
}

#[repr(C)]
struct SherpaOnnxGeneratedAudio {
    samples: *const f32,
    n: i32,
    sample_rate: i32,
}

#[repr(C)]
struct SherpaOnnxGenerationConfig {
    silence_scale: f32,
    speed: f32,
    sid: i32,
    reference_audio: *const f32,
    reference_audio_len: i32,
    reference_sample_rate: i32,
    reference_text: *const c_char,
    num_steps: i32,
    extra: *const c_char,
}

enum SherpaOnnxOfflineTts {}

type FnCreateOfflineTts =
    unsafe extern "C" fn(*const SherpaOnnxOfflineTtsConfig) -> *const SherpaOnnxOfflineTts;
type FnDestroyOfflineTts = unsafe extern "C" fn(*const SherpaOnnxOfflineTts);
type FnGenerateWithConfig = unsafe extern "C" fn(
    *const SherpaOnnxOfflineTts,
    *const c_char,
    *const SherpaOnnxGenerationConfig,
    *const c_void,
    *mut c_void,
) -> *const SherpaOnnxGeneratedAudio;
type FnDestroyGeneratedAudio = unsafe extern "C" fn(*const SherpaOnnxGeneratedAudio);

struct LoadedPiperTts {
    _lib: libloading::Library,
    tts: *const SherpaOnnxOfflineTts,
    fn_destroy_tts: FnDestroyOfflineTts,
    fn_generate: FnGenerateWithConfig,
    fn_destroy_audio: FnDestroyGeneratedAudio,
}

// Raw FFI handle stays strictly behind Arc<Mutex<Option<LoadedPiperTts>>>.
unsafe impl Send for LoadedPiperTts {}

impl Drop for LoadedPiperTts {
    fn drop(&mut self) {
        if !self.tts.is_null() {
            unsafe { (self.fn_destroy_tts)(self.tts) };
            self.tts = ptr::null();
        }
    }
}

impl LoadedPiperTts {
    fn load() -> Result<Self, String> {
        if !is_piper_vi_installed() {
            return Err("Piper Tiếng Việt Offline chưa được cài đặt.".into());
        }

        let dll_path = piper_runtime_lib_dir().join("sherpa-onnx-c-api.dll");
        let lib = load_sherpa_library(&dll_path)?;

        let mdl_dir = piper_vi_model_dir();
        let c_model = path_cstring(&mdl_dir.join(PIPER_VI_MODEL_FILE))?;
        let c_tokens = path_cstring(&mdl_dir.join("tokens.txt"))?;
        let c_data_dir = path_cstring(&mdl_dir.join("espeak-ng-data"))?;
        let c_empty = CString::new("").unwrap();
        let c_provider = CString::new("cpu").unwrap();

        unsafe {
            let fn_create: FnCreateOfflineTts = *lib
                .get::<FnCreateOfflineTts>(b"SherpaOnnxCreateOfflineTts\0")
                .map_err(|e| format!("Thiếu symbol SherpaOnnxCreateOfflineTts: {e}"))?;
            let fn_destroy_tts: FnDestroyOfflineTts = *lib
                .get::<FnDestroyOfflineTts>(b"SherpaOnnxDestroyOfflineTts\0")
                .map_err(|e| format!("Thiếu symbol SherpaOnnxDestroyOfflineTts: {e}"))?;
            let fn_generate: FnGenerateWithConfig = *lib
                .get::<FnGenerateWithConfig>(b"SherpaOnnxOfflineTtsGenerateWithConfig\0")
                .map_err(|e| format!("Thiếu symbol SherpaOnnxOfflineTtsGenerateWithConfig: {e}"))?;
            let fn_destroy_audio: FnDestroyGeneratedAudio = *lib
                .get::<FnDestroyGeneratedAudio>(b"SherpaOnnxDestroyOfflineTtsGeneratedAudio\0")
                .map_err(|e| {
                    format!("Thiếu symbol SherpaOnnxDestroyOfflineTtsGeneratedAudio: {e}")
                })?;

            let threads = std::thread::available_parallelism()
                .map(|n| (n.get() as i32).clamp(2, 4))
                .unwrap_or(2);

            let cfg = SherpaOnnxOfflineTtsConfig {
                model: SherpaOnnxOfflineTtsModelConfig {
                    vits: SherpaOnnxOfflineTtsVitsModelConfig {
                        model: c_model.as_ptr(),
                        lexicon: c_empty.as_ptr(),
                        tokens: c_tokens.as_ptr(),
                        data_dir: c_data_dir.as_ptr(),
                        noise_scale: 0.667,
                        noise_scale_w: 0.8,
                        length_scale: 1.0,
                        dict_dir: c_empty.as_ptr(),
                    },
                    num_threads: threads,
                    debug: 0,
                    provider: c_provider.as_ptr(),
                    matcha: Default::default(),
                    kokoro: Default::default(),
                    kitten: Default::default(),
                    zipvoice: Default::default(),
                    pocket: Default::default(),
                    supertonic: Default::default(),
                },
                rule_fsts: c_empty.as_ptr(),
                max_num_sentences: 1,
                rule_fars: c_empty.as_ptr(),
                silence_scale: 0.06,
            };

            let tts = fn_create(&cfg);
            if tts.is_null() {
                return Err("SherpaOnnxCreateOfflineTts trả về NULL.".into());
            }

            Ok(Self {
                _lib: lib,
                tts,
                fn_destroy_tts,
                fn_generate,
                fn_destroy_audio,
            })
        }
    }

    fn synthesize_wav(&self, text: &str, speed: f32) -> Result<Vec<u8>, String> {
        let clean = text.trim();
        if clean.is_empty() {
            return Err("Empty TTS text".into());
        }
        let c_text =
            CString::new(clean).map_err(|_| "Văn bản chứa ký tự NUL không hợp lệ".to_string())?;
        let c_empty = CString::new("").unwrap();

        let gen_cfg = SherpaOnnxGenerationConfig {
            silence_scale: 0.06,
            speed: speed.clamp(0.5, 2.0),
            sid: 0,
            reference_audio: ptr::null(),
            reference_audio_len: 0,
            reference_sample_rate: 0,
            reference_text: c_empty.as_ptr(),
            num_steps: 0,
            extra: c_empty.as_ptr(),
        };

        unsafe {
            let audio_ptr =
                (self.fn_generate)(self.tts, c_text.as_ptr(), &gen_cfg, ptr::null(), ptr::null_mut());
            if audio_ptr.is_null() {
                return Err("Piper TTS không tạo được âm thanh.".into());
            }

            let wav = {
                let audio = &*audio_ptr;
                if audio.samples.is_null() || audio.n <= 0 || audio.sample_rate <= 0 {
                    Vec::new()
                } else {
                    let slice = std::slice::from_raw_parts(audio.samples, audio.n as usize);
                    pcm_f32_to_wav_bytes(slice, audio.sample_rate as u32)
                }
            };
            (self.fn_destroy_audio)(audio_ptr);

            if wav.is_empty() {
                return Err("Piper TTS trả về buffer âm thanh rỗng.".into());
            }
            Ok(wav)
        }
    }
}

/// Persistent thread-safe Vietnamese Piper VITS Offline TTS engine.
#[derive(Clone, Default)]
pub struct LocalPiperTts {
    inner: Arc<Mutex<Option<LoadedPiperTts>>>,
}

impl LocalPiperTts {
    pub fn new() -> Self {
        Self::default()
    }

    /// Ensures the DLL and model are loaded into memory.
    pub fn warmup(&self) -> Result<(), String> {
        let mut guard = self.inner.lock().map_err(|_| "Piper mutex poisoned")?;
        if guard.is_none() {
            *guard = Some(LoadedPiperTts::load()?);
        }
        Ok(())
    }

    /// Synthesizes UTF-8 Vietnamese text into standard 16-bit mono PCM WAV bytes.
    pub fn synthesize_wav(&self, text: &str, speed: f32) -> Result<Vec<u8>, String> {
        let mut guard = self.inner.lock().map_err(|_| "Piper mutex poisoned")?;
        if guard.is_none() {
            *guard = Some(LoadedPiperTts::load()?);
        }
        let engine = guard
            .as_ref()
            .ok_or_else(|| "Piper engine unavailable".to_string())?;
        engine.synthesize_wav(text, speed)
    }

    pub fn unload(&self) {
        if let Ok(mut guard) = self.inner.lock() {
            *guard = None;
        }
    }
}

/// Computes the playback duration in milliseconds of a standard PCM WAV buffer (`1.0x`).
pub fn wav_duration_ms(wav: &[u8]) -> u64 {
    if wav.len() <= 44 || &wav[0..4] != b"RIFF" {
        return 0;
    }
    let sample_rate = u32::from_le_bytes(wav[24..28].try_into().unwrap_or([0; 4])) as u64;
    let block_align = u16::from_le_bytes(wav[32..34].try_into().unwrap_or([2, 0])) as u64;
    if sample_rate == 0 || block_align == 0 {
        return 0;
    }
    let payload_bytes = (wav.len() - 44) as u64;
    payload_bytes.saturating_mul(1000) / (sample_rate.saturating_mul(block_align))
}

/// Encodes mono floating-point PCM samples in `[-1.0, 1.0]` as a 16-bit RIFF WAVE byte buffer.
pub fn pcm_f32_to_wav_bytes(samples: &[f32], sample_rate: u32) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let riff_chunk_size = 36u32.saturating_add(data_bytes);
    let byte_rate = sample_rate.saturating_mul(2);

    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_chunk_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM fmt chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // AudioFormat = 1 (PCM)
    out.extend_from_slice(&1u16.to_le_bytes()); // NumChannels = 1
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes()); // BlockAlign
    out.extend_from_slice(&16u16.to_le_bytes()); // BitsPerSample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());

    for &s in samples {
        let clamped = s.clamp(-1.0, 1.0);
        let q = (clamped * 32767.0).round() as i16;
        out.extend_from_slice(&q.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_header_encodes_pcm_correctly() {
        let wav = pcm_f32_to_wav_bytes(&[0.0, 0.5, -0.5, 1.2, -1.2], 22050);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(wav.len(), 44 + 10);
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 22050);
        assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()), 10);
    }

    #[test]
    fn synthesizes_vietnamese_wav_if_installed() {
        if !is_piper_vi_installed() {
            return;
        }
        let piper = LocalPiperTts::new();
        let wav = piper
            .synthesize_wav("Xin chào các bạn, hôm nay chúng ta xem video công nghệ.", 1.0)
            .expect("Piper should synthesize Vietnamese WAV");
        let dur1_ms = wav_duration_ms(&wav);
        let wav2 = piper
            .synthesize_wav("Xin chào các bạn, hôm nay chúng ta xem video công nghệ.", 1.35)
            .expect("Piper 1.35x");
        let dur2_ms = wav_duration_ms(&wav2);
        assert!(wav.len() > 20_000, "unexpected short WAV: {} bytes", wav.len());
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 22050);
        assert!(dur1_ms > 1000);
        assert!(dur2_ms < dur1_ms, "speed=1.35 must shorten audio ({dur2_ms} < {dur1_ms})");
    }
}
