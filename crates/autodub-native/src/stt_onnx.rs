use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::{Arc, Mutex};

use autodub_core::lang::matches_language;

const SHERPA_VERSION: &str = "v2.0.4";
const WHISPER_MODEL_DIR: &str = "sherpa-onnx-whisper-tiny";
const WHISPER_MODEL_URL: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-whisper-tiny.tar.bz2";

#[derive(Debug, Clone)]
pub struct SttTranscription {
    pub text: String,
    pub detected_lang: String,
    pub inference_ms: u64,
}

pub fn stt_base_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("AutoDubTranslate").join("stt")
}

fn runtime_folder_name() -> &'static str {
    #[cfg(target_arch = "aarch64")]
    {
        "sherpa-onnx-v2.0.4-win-arm64-shared-MT-MinSizeRel-no-tts"
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        "sherpa-onnx-v2.0.4-win-x64-shared-MT-MinSizeRel-no-tts"
    }
}

fn runtime_download_url() -> &'static str {
    #[cfg(target_arch = "aarch64")]
    {
        "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-win-arm64-shared-MT-MinSizeRel-no-tts.tar.bz2"
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-win-x64-shared-MT-MinSizeRel-no-tts.tar.bz2"
    }
}

pub fn runtime_lib_dir() -> PathBuf {
    stt_base_dir().join(runtime_folder_name()).join("lib")
}

pub fn whisper_model_dir() -> PathBuf {
    stt_base_dir().join(WHISPER_MODEL_DIR)
}

/// Checks whether the native `sherpa-onnx` C-API DLL and Whisper Tiny INT8 ONNX model exist on disk.
pub fn is_stt_installed() -> bool {
    let lib_dir = runtime_lib_dir();
    let mdl_dir = whisper_model_dir();
    lib_dir.join("sherpa-onnx-c-api.dll").exists()
        && lib_dir.join("onnxruntime.dll").exists()
        && mdl_dir.join("tiny-encoder.int8.onnx").exists()
        && mdl_dir.join("tiny-decoder.int8.onnx").exists()
        && mdl_dir.join("tiny-tokens.txt").exists()
}

/// Downloads & extracts the architecture-matched `sherpa-onnx` runtime and Whisper Tiny ONNX model if missing.
pub async fn ensure_stt_installed<F>(mut on_progress: F) -> Result<(), String>
where
    F: FnMut(&str) + Send,
{
    if is_stt_installed() {
        return Ok(());
    }

    let base = stt_base_dir();
    std::fs::create_dir_all(&base).map_err(|e| format!("Cannot create STT dir: {e}"))?;

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(240))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let lib_dir = runtime_lib_dir();
    if !lib_dir.join("sherpa-onnx-c-api.dll").exists() {
        on_progress(&format!("Đang tải runtime AI ({SHERPA_VERSION})..."));
        let arc_path = base.join("runtime.tar.bz2");
        download_to_file(&client, runtime_download_url(), &arc_path).await?;
        on_progress("Đang giải nén runtime AI...");
        extract_tar_bz2(&arc_path, &base)?;
        let _ = std::fs::remove_file(&arc_path);
    }

    let mdl_dir = whisper_model_dir();
    if !mdl_dir.join("tiny-decoder.int8.onnx").exists() {
        on_progress("Đang tải Whisper Tiny ONNX (~110 MB)...");
        let arc_path = base.join("whisper-tiny.tar.bz2");
        download_to_file(&client, WHISPER_MODEL_URL, &arc_path).await?;
        on_progress("Đang giải nén model Whisper...");
        extract_tar_bz2(&arc_path, &base)?;
        let _ = std::fs::remove_file(&arc_path);
    }

    if !is_stt_installed() {
        return Err("Cài đặt AI Offline chưa đầy đủ sau khi giải nén.".into());
    }
    Ok(())
}

pub(crate) async fn download_to_file(client: &reqwest::Client, url: &str, dest: &Path) -> Result<(), String> {
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Tải thất bại ({url}): {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {} khi tải {url}", resp.status()));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Lỗi đọc dữ liệu tải về: {e}"))?;
    std::fs::write(dest, &bytes).map_err(|e| format!("Lỗi ghi file {}: {e}", dest.display()))?;
    Ok(())
}

pub(crate) fn extract_tar_bz2(archive: &Path, dest_dir: &Path) -> Result<(), String> {
    let mut cmd = std::process::Command::new("tar");
    cmd.args(["-xjf"])
        .arg(archive)
        .arg("-C")
        .arg(dest_dir);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("Không chạy được lệnh tar: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("Giải nén tar thất bại: {stderr}"));
    }
    Ok(())
}

// ============================================================================
// Exact C-ABI bindings matching sherpa-onnx v2.0.4 c-api.h (lines 311–1620)
// ============================================================================

#[repr(C)]
struct SherpaOnnxFeatureConfig {
    sample_rate: i32,
    feature_dim: i32,
}

#[repr(C)]
struct SherpaOnnxOfflineTransducerModelConfig {
    encoder: *const c_char,
    decoder: *const c_char,
    joiner: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineParaformerModelConfig {
    model: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineNemoEncDecCtcModelConfig {
    model: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineWhisperModelConfig {
    encoder: *const c_char,
    decoder: *const c_char,
    language: *const c_char,
    task: *const c_char,
    tail_paddings: i32,
    enable_token_timestamps: i32,
    enable_segment_timestamps: i32,
}

#[repr(C)]
struct SherpaOnnxOfflineTdnnModelConfig {
    model: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineSenseVoiceModelConfig {
    model: *const c_char,
    language: *const c_char,
    use_itn: i32,
}

#[repr(C)]
struct SherpaOnnxOfflineMoonshineModelConfig {
    preprocessor: *const c_char,
    encoder: *const c_char,
    uncached_decoder: *const c_char,
    cached_decoder: *const c_char,
    merged_decoder: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineFireRedAsrModelConfig {
    encoder: *const c_char,
    decoder: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineDolphinModelConfig {
    model: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineZipformerCtcModelConfig {
    model: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineCanaryModelConfig {
    encoder: *const c_char,
    decoder: *const c_char,
    src_lang: *const c_char,
    tgt_lang: *const c_char,
    use_pnc: i32,
}

#[repr(C)]
struct SherpaOnnxOfflineWenetCtcModelConfig {
    model: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineOmnilingualAsrCtcModelConfig {
    model: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineMedAsrCtcModelConfig {
    model: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineFunASRNanoModelConfig {
    encoder_adaptor: *const c_char,
    llm: *const c_char,
    embedding: *const c_char,
    tokenizer: *const c_char,
    system_prompt: *const c_char,
    user_prompt: *const c_char,
    max_new_tokens: i32,
    temperature: f32,
    top_p: f32,
    seed: i32,
    language: *const c_char,
    itn: i32,
    hotwords: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineFireRedAsrCtcModelConfig {
    model: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineQwen3ASRModelConfig {
    conv_frontend: *const c_char,
    encoder: *const c_char,
    decoder: *const c_char,
    tokenizer: *const c_char,
    max_total_len: i32,
    max_new_tokens: i32,
    temperature: f32,
    top_p: f32,
    seed: i32,
    hotwords: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineCohereTranscribeModelConfig {
    encoder: *const c_char,
    decoder: *const c_char,
    language: *const c_char,
    use_punct: i32,
    use_itn: i32,
}

#[repr(C)]
struct SherpaOnnxOfflineW2vBertCtcModelConfig {
    model: *const c_char,
}

#[repr(C)]
struct SherpaOnnxKaldiModelConfig {
    model_dir: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineModelConfig {
    transducer: SherpaOnnxOfflineTransducerModelConfig,
    paraformer: SherpaOnnxOfflineParaformerModelConfig,
    nemo_ctc: SherpaOnnxOfflineNemoEncDecCtcModelConfig,
    whisper: SherpaOnnxOfflineWhisperModelConfig,
    tdnn: SherpaOnnxOfflineTdnnModelConfig,
    tokens: *const c_char,
    num_threads: i32,
    debug: i32,
    provider: *const c_char,
    model_type: *const c_char,
    modeling_unit: *const c_char,
    bpe_vocab: *const c_char,
    telespeech_ctc: *const c_char,
    sense_voice: SherpaOnnxOfflineSenseVoiceModelConfig,
    moonshine: SherpaOnnxOfflineMoonshineModelConfig,
    fire_red_asr: SherpaOnnxOfflineFireRedAsrModelConfig,
    dolphin: SherpaOnnxOfflineDolphinModelConfig,
    zipformer_ctc: SherpaOnnxOfflineZipformerCtcModelConfig,
    canary: SherpaOnnxOfflineCanaryModelConfig,
    wenet_ctc: SherpaOnnxOfflineWenetCtcModelConfig,
    omnilingual: SherpaOnnxOfflineOmnilingualAsrCtcModelConfig,
    medasr: SherpaOnnxOfflineMedAsrCtcModelConfig,
    funasr_nano: SherpaOnnxOfflineFunASRNanoModelConfig,
    fire_red_asr_ctc: SherpaOnnxOfflineFireRedAsrCtcModelConfig,
    qwen3_asr: SherpaOnnxOfflineQwen3ASRModelConfig,
    cohere_transcribe: SherpaOnnxOfflineCohereTranscribeModelConfig,
    w2v_bert_ctc: SherpaOnnxOfflineW2vBertCtcModelConfig,
    kaldi: SherpaOnnxKaldiModelConfig,
}

#[repr(C)]
struct SherpaOnnxOfflineLMConfig {
    model: *const c_char,
    scale: f32,
}

#[repr(C)]
struct SherpaOnnxHomophoneReplacerConfig {
    dict_dir: *const c_char,
    lexicon: *const c_char,
    rule_fsts: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineCtcFstDecoderConfig {
    graph: *const c_char,
    max_active: i32,
}

#[repr(C)]
struct SherpaOnnxOfflineRecognizerConfig {
    feat_config: SherpaOnnxFeatureConfig,
    model_config: SherpaOnnxOfflineModelConfig,
    lm_config: SherpaOnnxOfflineLMConfig,
    decoding_method: *const c_char,
    max_active_paths: i32,
    hotwords_file: *const c_char,
    hotwords_score: f32,
    rule_fsts: *const c_char,
    rule_fars: *const c_char,
    blank_penalty: f32,
    hr: SherpaOnnxHomophoneReplacerConfig,
    ctc_fst_decoder_config: SherpaOnnxOfflineCtcFstDecoderConfig,
}

#[repr(C)]
struct SherpaOnnxOfflineRecognizerResult {
    text: *const c_char,
    timestamps: *mut f32,
    count: i32,
    tokens: *const c_char,
    tokens_arr: *const *const c_char,
    json: *const c_char,
    lang: *const c_char,
    emotion: *const c_char,
    event: *const c_char,
    durations: *mut f32,
    ys_log_probs: *mut f32,
    segment_timestamps: *const f32,
    segment_durations: *const f32,
    segment_texts: *const c_char,
    segment_texts_arr: *const *const c_char,
    segment_count: i32,
}

enum SherpaOnnxOfflineRecognizer {}
enum SherpaOnnxOfflineStream {}

type FnCreateRecognizer =
    unsafe extern "C" fn(*const SherpaOnnxOfflineRecognizerConfig) -> *const SherpaOnnxOfflineRecognizer;
type FnDestroyRecognizer = unsafe extern "C" fn(*const SherpaOnnxOfflineRecognizer);
type FnCreateStream =
    unsafe extern "C" fn(*const SherpaOnnxOfflineRecognizer) -> *const SherpaOnnxOfflineStream;
type FnDestroyStream = unsafe extern "C" fn(*const SherpaOnnxOfflineStream);
type FnAcceptWaveform =
    unsafe extern "C" fn(*const SherpaOnnxOfflineStream, i32, *const f32, i32);
type FnDecodeStream =
    unsafe extern "C" fn(*const SherpaOnnxOfflineRecognizer, *const SherpaOnnxOfflineStream);
type FnGetResult =
    unsafe extern "C" fn(*const SherpaOnnxOfflineStream) -> *const SherpaOnnxOfflineRecognizerResult;
type FnDestroyResult = unsafe extern "C" fn(*const SherpaOnnxOfflineRecognizerResult);

struct LoadedRecognizer {
    _lib: libloading::Library,
    recognizer: *const SherpaOnnxOfflineRecognizer,
    fn_destroy_recognizer: FnDestroyRecognizer,
    fn_create_stream: FnCreateStream,
    fn_destroy_stream: FnDestroyStream,
    fn_accept_waveform: FnAcceptWaveform,
    fn_decode_stream: FnDecodeStream,
    fn_get_result: FnGetResult,
    fn_destroy_result: FnDestroyResult,
}

unsafe impl Send for LoadedRecognizer {}

impl Drop for LoadedRecognizer {
    fn drop(&mut self) {
        if !self.recognizer.is_null() {
            unsafe { (self.fn_destroy_recognizer)(self.recognizer) };
            self.recognizer = ptr::null();
        }
    }
}

impl LoadedRecognizer {
    fn load_from_disk() -> Result<Self, String> {
        if !is_stt_installed() {
            return Err("Chưa cài đặt Sherpa-ONNX / Whisper Tiny.".into());
        }

        let lib_dir = runtime_lib_dir();
        let dll_path = lib_dir.join("sherpa-onnx-c-api.dll");

        let lib = load_sherpa_library(&dll_path)?;

        unsafe {
            let fn_create: libloading::Symbol<FnCreateRecognizer> = lib
                .get(b"SherpaOnnxCreateOfflineRecognizer\0")
                .map_err(|e| format!("Thiếu symbol CreateOfflineRecognizer: {e}"))?;
            let fn_destroy_recognizer: FnDestroyRecognizer = *lib
                .get(b"SherpaOnnxDestroyOfflineRecognizer\0")
                .map_err(|e| format!("Thiếu symbol DestroyOfflineRecognizer: {e}"))?;
            let fn_create_stream: FnCreateStream = *lib
                .get(b"SherpaOnnxCreateOfflineStream\0")
                .map_err(|e| format!("Thiếu symbol CreateOfflineStream: {e}"))?;
            let fn_destroy_stream: FnDestroyStream = *lib
                .get(b"SherpaOnnxDestroyOfflineStream\0")
                .map_err(|e| format!("Thiếu symbol DestroyOfflineStream: {e}"))?;
            let fn_accept_waveform: FnAcceptWaveform = *lib
                .get(b"SherpaOnnxAcceptWaveformOffline\0")
                .map_err(|e| format!("Thiếu symbol AcceptWaveformOffline: {e}"))?;
            let fn_decode_stream: FnDecodeStream = *lib
                .get(b"SherpaOnnxDecodeOfflineStream\0")
                .map_err(|e| format!("Thiếu symbol DecodeOfflineStream: {e}"))?;
            let fn_get_result: FnGetResult = *lib
                .get(b"SherpaOnnxGetOfflineStreamResult\0")
                .map_err(|e| format!("Thiếu symbol GetOfflineStreamResult: {e}"))?;
            let fn_destroy_result: FnDestroyResult = *lib
                .get(b"SherpaOnnxDestroyOfflineRecognizerResult\0")
                .map_err(|e| format!("Thiếu symbol DestroyOfflineRecognizerResult: {e}"))?;

            let mdl_dir = whisper_model_dir();
            let c_encoder = path_cstring(&mdl_dir.join("tiny-encoder.int8.onnx"))?;
            let c_decoder = path_cstring(&mdl_dir.join("tiny-decoder.int8.onnx"))?;
            let c_tokens = path_cstring(&mdl_dir.join("tiny-tokens.txt"))?;
            let c_empty = CString::new("").unwrap();
            let c_task = CString::new("transcribe").unwrap();
            let c_provider = CString::new("cpu").unwrap();
            let c_decoding = CString::new("greedy_search").unwrap();

            let mut cfg: SherpaOnnxOfflineRecognizerConfig = std::mem::zeroed();
            cfg.feat_config.sample_rate = 16000;
            cfg.feat_config.feature_dim = 80;
            cfg.model_config.whisper.encoder = c_encoder.as_ptr();
            cfg.model_config.whisper.decoder = c_decoder.as_ptr();
            cfg.model_config.whisper.language = c_empty.as_ptr();
            cfg.model_config.whisper.task = c_task.as_ptr();
            cfg.model_config.whisper.tail_paddings = -1;
            cfg.model_config.tokens = c_tokens.as_ptr();
            cfg.model_config.num_threads = 4;
            cfg.model_config.provider = c_provider.as_ptr();
            cfg.decoding_method = c_decoding.as_ptr();
            cfg.max_active_paths = 4;

            let recognizer = fn_create(&cfg);
            if recognizer.is_null() {
                return Err("SherpaOnnxCreateOfflineRecognizer trả về NULL.".into());
            }

            Ok(Self {
                _lib: lib,
                recognizer,
                fn_destroy_recognizer,
                fn_create_stream,
                fn_destroy_stream,
                fn_accept_waveform,
                fn_decode_stream,
                fn_get_result,
                fn_destroy_result,
            })
        }
    }

    fn transcribe(&self, samples_16k: &[f32]) -> Result<SttTranscription, String> {
        if samples_16k.len() < 1600 {
            return Ok(SttTranscription {
                text: String::new(),
                detected_lang: String::new(),
                inference_ms: 0,
            });
        }
        let started = std::time::Instant::now();
        unsafe {
            let stream = (self.fn_create_stream)(self.recognizer);
            if stream.is_null() {
                return Err("Không tạo được OfflineStream".into());
            }

            (self.fn_accept_waveform)(
                stream,
                16000,
                samples_16k.as_ptr(),
                samples_16k.len() as i32,
            );
            (self.fn_decode_stream)(self.recognizer, stream);
            let res_ptr = (self.fn_get_result)(stream);

            let mut text = String::new();
            let mut lang = String::new();
            if !res_ptr.is_null() {
                let res = &*res_ptr;
                if !res.text.is_null() {
                    text = CStr::from_ptr(res.text).to_string_lossy().trim().to_string();
                }
                if !res.lang.is_null() {
                    lang = CStr::from_ptr(res.lang).to_string_lossy().trim().to_string();
                }
                (self.fn_destroy_result)(res_ptr);
            }
            (self.fn_destroy_stream)(stream);

            Ok(SttTranscription {
                text,
                detected_lang: lang,
                inference_ms: started.elapsed().as_millis() as u64,
            })
        }
    }
}

pub(crate) fn path_cstring(path: &Path) -> Result<CString, String> {
    let s = path.to_string_lossy();
    CString::new(s.as_ref()).map_err(|_| format!("Invalid C string path: {}", path.display()))
}

#[cfg(target_os = "windows")]
pub(crate) fn load_sherpa_library(dll_path: &Path) -> Result<libloading::Library, String> {
    // LOAD_WITH_ALTERED_SEARCH_PATH (0x8) resolves sibling onnxruntime.dll in lib_dir cleanly.
    const LOAD_WITH_ALTERED_SEARCH_PATH: u32 = 0x0000_0008;
    unsafe {
        libloading::os::windows::Library::load_with_flags(dll_path, LOAD_WITH_ALTERED_SEARCH_PATH)
            .map(Into::into)
            .map_err(|e| format!("Không nạp được {}: {e}", dll_path.display()))
    }
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn load_sherpa_library(dll_path: &Path) -> Result<libloading::Library, String> {
    unsafe {
        libloading::Library::new(dll_path)
            .map_err(|e| format!("Cannot load {}: {e}", dll_path.display()))
    }
}

/// Persistent thread-safe local Whisper Tiny ONNX recognizer backed by `sherpa-onnx-c-api.dll`.
#[derive(Clone, Default)]
pub struct LocalSttEngine {
    inner: Arc<Mutex<Option<LoadedRecognizer>>>,
}

impl LocalSttEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_loaded(&self) -> bool {
        self.inner.lock().map(|g| g.is_some()).unwrap_or(false)
    }

    pub fn ensure_loaded(&self) -> Result<(), String> {
        let mut guard = self.inner.lock().map_err(|_| "STT mutex poisoned".to_string())?;
        if guard.is_some() {
            return Ok(());
        }
        let loaded = LoadedRecognizer::load_from_disk()?;
        *guard = Some(loaded);
        Ok(())
    }

    pub fn unload(&self) {
        if let Ok(mut guard) = self.inner.lock() {
            *guard = None;
        }
    }

    pub fn transcribe_16k(&self, samples_16k: &[f32]) -> Result<SttTranscription, String> {
        self.ensure_loaded()?;
        let guard = self.inner.lock().map_err(|_| "STT mutex poisoned".to_string())?;
        let Some(ref engine) = *guard else {
            return Err("STT chưa sẵn sàng".into());
        };
        let mut res = engine.transcribe(samples_16k)?;
        if is_noise_or_hallucination(&res.text) {
            res.text.clear();
        }
        Ok(res)
    }
}

/// Filters common Whisper hallucinations emitted on silence, background noise, or non-speech audio.
pub fn is_noise_or_hallucination(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return true;
    }
    let alpha_count = trimmed.chars().filter(|c| c.is_alphanumeric()).count();
    if alpha_count < 2 {
        return true;
    }
    let lower = trimmed.to_lowercase();
    if (lower.starts_with('[') && lower.ends_with(']'))
        || (lower.starts_with('(') && lower.ends_with(')'))
        || (lower.starts_with('*') && lower.ends_with('*'))
    {
        return true;
    }
    let norm = lower.trim_matches(|c: char| !c.is_alphanumeric() && !c.is_whitespace());
    matches!(
        norm,
        "thank you"
            | "thank you very much"
            | "thanks for watching"
            | "thank you for watching"
            | "please subscribe"
            | "subtitles by the amara org community"
            | "amara org"
            | "you"
            | "bye"
            | "music"
            | "applause"
            | "silence"
            | "cảm ơn các bạn đã theo dõi"
            | "hẹn gặp lại các bạn trong những video tiếp theo"
    )
}

/// Returns true when Whisper's detected speech language already matches the user's target language.
pub fn stt_matches_target_lang(detected: &str, target: &str) -> bool {
    !detected.is_empty() && matches_language(detected, target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_whisper_hallucinations() {
        assert!(is_noise_or_hallucination(""));
        assert!(is_noise_or_hallucination("[BLANK_AUDIO]"));
        assert!(is_noise_or_hallucination("(music)"));
        assert!(is_noise_or_hallucination("Thanks for watching."));
        assert!(is_noise_or_hallucination("♪ ♪"));
        assert!(!is_noise_or_hallucination("Hello everyone, welcome back."));
        assert!(!is_noise_or_hallucination("Xin chào các bạn"));
    }

    #[test]
    fn transcribes_sample_wav_if_installed() {
        let wav_path = whisper_model_dir().join("test_wavs").join("0.wav");
        if !is_stt_installed() || !wav_path.exists() {
            return;
        }
        let reader = std::fs::read(&wav_path).expect("read sample wav");
        // Parse standard 16-bit PCM WAV after 44-byte header (or 'data' chunk)
        let data_pos = reader
            .windows(4)
            .position(|w| w == b"data")
            .map(|i| i + 8)
            .unwrap_or(44);
        let samples: Vec<f32> = reader[data_pos..]
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0)
            .collect();

        let engine = LocalSttEngine::new();
        let res = engine.transcribe_16k(&samples).expect("transcribe");
        assert!(
            res.text.to_lowercase().contains("yellow lamps"),
            "unexpected STT text: {:?}",
            res
        );
        assert_eq!(res.detected_lang, "en");
    }
}
