mod updater;

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State};

use autodub_core::{
    analytics::{send_ga4_event, SharedAnalytics},
    calibrate_video_speech_rate, clean_cue_text, merge_cues, next_playback_directive_fixed,
    normalize_lang_code, parse_caption_body, text_matches_language_script,
    youtube::{fetch_youtube_captions, resolve_video_id_by_metadata},
    DubCacheKey, FreeTranslator, LanguageInfo, MergedSegment, OriginalAudioDetection,
    TranslatorEngine, SUPPORTED_LANGUAGES,
};
use autodub_native::{
    acquire_single_instance, detect_browser_media, detect_playback_fast, detect_system_locale,
    hotkey::{
        GlobalHotkeyManager, HotkeyAction, DEFAULT_HOTKEY, DEFAULT_OPACITY_HOTKEY,
        DEFAULT_SUB_HOTKEY, DEFAULT_VOICE_HOTKEY, HOTKEY_PRESETS, OPACITY_HOTKEY_PRESETS,
        SUB_HOTKEY_PRESETS, VOICE_HOTKEY_PRESETS,
    },
    local_llm::LocalLlmManager,
    loopback_vad::{LoopbackFallbackMonitor, LoopbackUtterance},
    piper_tts::{ensure_piper_vi_installed, is_piper_vi_installed},
    set_browser_ducking, show_system_toast,
    stt_onnx::{ensure_stt_installed, is_stt_installed, stt_matches_target_lang, LocalSttEngine},
    tts_engine::{has_offline_voice_available, NativeTtsPlayer},
    DetectedBrowserMedia, LoopbackMonitorStatus, SingleInstanceGuard, VideoViewportRect,
};

const APP_AUMID: &str = "one.d3s.autodub";
const TRAY_ID: &str = "main-tray";

struct TrayLocalizedTexts {
    tooltip_init: &'static str,
    tooltip_ready: &'static str,
    toast_init_title: &'static str,
    toast_init_body: &'static str,
    toast_ready_title: &'static str,
    toast_ready_body: &'static str,
}

fn localized_tray_texts(ui_lang: &str) -> TrayLocalizedTexts {
    match ui_lang {
        "vi" => TrayLocalizedTexts {
            tooltip_init: "Auto Dub Translate — Đang khởi tạo & cài đặt mô hình...",
            tooltip_ready: "Auto Dub Translate — Đã sẵn sàng (Mở YouTube để trải nghiệm)",
            toast_init_title: "Auto Dub Translate",
            toast_init_body: "Đang chạy ngầm ở khay hệ thống & chuẩn bị mô hình...",
            toast_ready_title: "Auto Dub Translate",
            toast_ready_body: "Auto dub đã sẵn sàng, hãy mở youtube để trải nghiệm!",
        },
        "ja" => TrayLocalizedTexts {
            tooltip_init: "Auto Dub Translate — 初期化およびモデルを準備中...",
            tooltip_ready: "Auto Dub Translate — 準備完了 (YouTubeを開いて体験)",
            toast_init_title: "Auto Dub Translate",
            toast_init_body: "トレイで起動し、モデルと環境を準備しています...",
            toast_ready_title: "Auto Dub Translate",
            toast_ready_body: "Auto Dub の準備が整いました。YouTube を開いて体験してください！",
        },
        "ko" => TrayLocalizedTexts {
            tooltip_init: "Auto Dub Translate — 초기화 및 모델 설정 중...",
            tooltip_ready: "Auto Dub Translate — 준비 완료 (YouTube에서 바로 체험)",
            toast_init_title: "Auto Dub Translate",
            toast_init_body: "시스템 트레이에서 초기화 및 모델을 준비하고 있습니다...",
            toast_ready_title: "Auto Dub Translate",
            toast_ready_body: "Auto Dub이 준비되었습니다. YouTube를 열어 체험해 보세요!",
        },
        "zh-CN" => TrayLocalizedTexts {
            tooltip_init: "Auto Dub Translate — 正在初始化并准备模型...",
            tooltip_ready: "Auto Dub Translate — 已就绪（打开 YouTube 立即体验）",
            toast_init_title: "Auto Dub Translate",
            toast_init_body: "正在系统托盘后台初始化并配置模型...",
            toast_ready_title: "Auto Dub Translate",
            toast_ready_body: "Auto Dub 已就绪，打开 YouTube 立即体验！",
        },
        "zh-TW" => TrayLocalizedTexts {
            tooltip_init: "Auto Dub Translate — 正在初始化並準備模型...",
            tooltip_ready: "Auto Dub Translate — 已就緒（開啟 YouTube 立即體驗）",
            toast_init_title: "Auto Dub Translate",
            toast_init_body: "正在系統匣背景初始化並配置模型...",
            toast_ready_title: "Auto Dub Translate",
            toast_ready_body: "Auto Dub 已就緒，開啟 YouTube 立即體驗！",
        },
        "fr" => TrayLocalizedTexts {
            tooltip_init: "Auto Dub Translate — Initialisation et préparation des modèles...",
            tooltip_ready: "Auto Dub Translate — Prêt (ouvrez YouTube pour en profiter)",
            toast_init_title: "Auto Dub Translate",
            toast_init_body: "Démarrage dans la barre système et préparation des modèles...",
            toast_ready_title: "Auto Dub Translate",
            toast_ready_body: "Auto Dub est prêt — ouvrez YouTube pour en profiter !",
        },
        "de" => TrayLocalizedTexts {
            tooltip_init: "Auto Dub Translate — Initialisierung & Modelle werden vorbereitet...",
            tooltip_ready: "Auto Dub Translate — Bereit (YouTube öffnen zum Starten)",
            toast_init_title: "Auto Dub Translate",
            toast_init_body: "Start im Infobereich & Modelle werden eingerichtet...",
            toast_ready_title: "Auto Dub Translate",
            toast_ready_body: "Auto Dub ist bereit — öffnen Sie YouTube, um es zu erleben!",
        },
        "es" => TrayLocalizedTexts {
            tooltip_init: "Auto Dub Translate — Inicializando y preparando modelos...",
            tooltip_ready: "Auto Dub Translate — Listo (abre YouTube para disfrutarlo)",
            toast_init_title: "Auto Dub Translate",
            toast_init_body: "Iniciando en la bandeja del sistema y preparando modelos...",
            toast_ready_title: "Auto Dub Translate",
            toast_ready_body: "¡Auto Dub está listo! Abre YouTube para disfrutarlo.",
        },
        _ => TrayLocalizedTexts {
            tooltip_init: "Auto Dub Translate — Initializing & setting up models...",
            tooltip_ready: "Auto Dub Translate — Ready (Open YouTube to experience)",
            toast_init_title: "Auto Dub Translate",
            toast_init_body: "Running in the system tray & preparing models...",
            toast_ready_title: "Auto Dub Translate",
            toast_ready_body: "Auto Dub is ready — open YouTube to experience it!",
        },
    }
}

fn ensure_toast_icon_file() -> Option<PathBuf> {
    const ICON_BYTES: &[u8] = include_bytes!("../icons/128x128.png");
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join("AutoDubTranslate");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("app_icon.png");
    let up_to_date = std::fs::metadata(&path)
        .map(|m| m.len() == ICON_BYTES.len() as u64)
        .unwrap_or(false);
    if !up_to_date {
        let _ = std::fs::write(&path, ICON_BYTES);
    }
    Some(path)
}

fn send_tray_toast(title: &'static str, body: &'static str) {
    let icon_path = ensure_toast_icon_file();
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(err) = show_system_toast(APP_AUMID, "Auto Dub Translate", icon_path.as_deref(), title, body) {
            log_daemon_line(&format!("toast notification skipped: {err}"));
        }
    });
}

fn update_tray_tooltip(app: &AppHandle, text: &str) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_tooltip(Some(text));
    }
}

fn default_overlay_opacity() -> f32 {
    0.80
}

fn default_true() -> bool {
    true
}

fn default_ui_lang() -> String {
    "auto".to_string()
}

fn default_voice_hotkey() -> String {
    DEFAULT_VOICE_HOTKEY.to_string()
}

fn default_sub_hotkey() -> String {
    DEFAULT_SUB_HOTKEY.to_string()
}

fn default_opacity_hotkey() -> String {
    DEFAULT_OPACITY_HOTKEY.to_string()
}

pub fn resolve_ui_lang(pref: &str) -> String {
    const UI_LANGS: &[&str] = &[
        "en", "vi", "ja", "ko", "zh-CN", "zh-TW", "fr", "de", "es",
    ];
    let candidate = if pref.trim().is_empty() || pref.eq_ignore_ascii_case("auto") {
        normalize_lang_code(&detect_system_locale())
    } else {
        normalize_lang_code(pref)
    };
    if let Some(exact) = UI_LANGS.iter().find(|c| c.eq_ignore_ascii_case(&candidate)) {
        return (*exact).to_string();
    }
    let base = candidate.split('-').next().unwrap_or("en");
    if let Some(exact) = UI_LANGS.iter().find(|c| c.eq_ignore_ascii_case(base)) {
        return (*exact).to_string();
    }
    "en".to_string()
}

fn default_system_target_lang() -> String {
    let norm = normalize_lang_code(&detect_system_locale());
    if let Some(found) = SUPPORTED_LANGUAGES
        .iter()
        .find(|l| l.code.eq_ignore_ascii_case(&norm))
    {
        return found.code.to_string();
    }
    let base = norm.split('-').next().unwrap_or("en");
    if let Some(found) = SUPPORTED_LANGUAGES
        .iter()
        .find(|l| l.code.eq_ignore_ascii_case(base))
    {
        return found.code.to_string();
    }
    "en".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoMonitorConfig {
    pub auto_detect_enabled: bool,
    #[serde(default = "default_true")]
    pub voice_enabled: bool,
    pub show_subtitle_overlay: bool,
    #[serde(default = "default_overlay_opacity")]
    pub overlay_opacity: f32,
    pub loopback_fallback_enabled: bool,
    pub target_lang: String,
    pub speech_rate: f32,
    pub duck_volume: f32,
    pub hotkey: String,
    #[serde(default = "default_voice_hotkey")]
    pub hotkey_voice: String,
    #[serde(default = "default_sub_hotkey")]
    pub hotkey_sub: String,
    #[serde(default = "default_opacity_hotkey")]
    pub hotkey_opacity: String,
    pub voice_pref: String,
    #[serde(default = "default_ui_lang")]
    pub ui_lang: String,
}

impl Default for AutoMonitorConfig {
    fn default() -> Self {
        Self {
            auto_detect_enabled: true,
            voice_enabled: true,
            show_subtitle_overlay: true,
            overlay_opacity: default_overlay_opacity(),
            loopback_fallback_enabled: false,
            target_lang: default_system_target_lang(),
            speech_rate: 1.2,
            duck_volume: 0.2,
            hotkey: DEFAULT_HOTKEY.to_string(),
            hotkey_voice: DEFAULT_VOICE_HOTKEY.to_string(),
            hotkey_sub: DEFAULT_SUB_HOTKEY.to_string(),
            hotkey_opacity: DEFAULT_OPACITY_HOTKEY.to_string(),
            voice_pref: "auto".to_string(),
            ui_lang: default_ui_lang(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct PersistedSettings {
    config: AutoMonitorConfig,
    overlay_pos: Option<(i32, i32)>,
}

fn config_file_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("AutoDubTranslate").join("config.json")
}

fn load_persisted_settings() -> PersistedSettings {
    let path = config_file_path();
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return PersistedSettings::default();
    };
    let clean_raw = raw.trim_start_matches('\u{FEFF}');
    let Ok(mut parsed) = serde_json::from_str::<PersistedSettings>(clean_raw) else {
        return PersistedSettings::default();
    };
    parsed.config.overlay_opacity = parsed.config.overlay_opacity.clamp(0.0, 1.0);
    parsed.config.speech_rate = parsed.config.speech_rate.clamp(0.75, 2.0);
    parsed.config.duck_volume = parsed.config.duck_volume.clamp(0.05, 1.0);
    parsed.config.loopback_fallback_enabled = false;
    if parsed.config.hotkey.trim().is_empty() {
        parsed.config.hotkey = DEFAULT_HOTKEY.to_string();
    }
    if parsed.config.hotkey_voice.trim().is_empty() {
        parsed.config.hotkey_voice = DEFAULT_VOICE_HOTKEY.to_string();
    }
    if parsed.config.hotkey_sub.trim().is_empty() {
        parsed.config.hotkey_sub = DEFAULT_SUB_HOTKEY.to_string();
    }
    if parsed.config.hotkey_opacity.trim().is_empty() {
        parsed.config.hotkey_opacity = DEFAULT_OPACITY_HOTKEY.to_string();
    }
    if parsed.config.target_lang.trim().is_empty() {
        parsed.config.target_lang = default_system_target_lang();
    }
    if parsed.config.ui_lang.trim().is_empty() {
        parsed.config.ui_lang = default_ui_lang();
    }
    if parsed.config.voice_pref == "os_tts" && !has_offline_voice_available(&parsed.config.target_lang) {
        parsed.config.voice_pref = "auto".to_string();
    }
    parsed
}

fn save_persisted_settings(config: &AutoMonitorConfig, overlay_pos: Option<(i32, i32)>) {
    let path = config_file_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let payload = PersistedSettings {
        config: config.clone(),
        overlay_pos,
    };
    if let Ok(json) = serde_json::to_string_pretty(&payload) {
        let _ = std::fs::write(&path, json);
    }
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AutoDubStatusSnapshot {
    pub config: AutoMonitorConfig,
    pub browser: DetectedBrowserMedia,
    pub phase: String,
    pub active_video_id: Option<String>,
    pub active_title: String,
    pub source_lang: String,
    pub already_target_lang: bool,
    pub total_segments: usize,
    pub translated_segments: usize,
    pub current_segment: Option<MergedSegment>,
    pub loopback: LoopbackMonitorStatus,
    pub edge_neural_ready: bool,
    pub os_offline_available: bool,
    pub os_offline_downloading: bool,
    pub resolved_ui_lang: String,
    pub effective_speech_rate: f32,
    pub rate_locked: bool,
    pub calibrating: bool,
    pub calibration_remaining_secs: u8,
    pub calibration_progress: f32,
    pub calib_decision_visible: bool,
    pub overlay_stage: String,
    pub selected_voice_source: String,
    pub active_voice_label: String,
    pub hotkey_registered: bool,
    pub hotkey_voice_registered: bool,
    pub hotkey_sub_registered: bool,
    pub hotkey_opacity_registered: bool,
    pub hotkey_status: String,
    pub hotkey_presets: Vec<String>,
    pub hotkey_voice_presets: Vec<String>,
    pub hotkey_sub_presets: Vec<String>,
    pub hotkey_opacity_presets: Vec<String>,
    pub app_version: String,
    pub update_available: Option<updater::AvailableUpdate>,
    pub update_checking: bool,
    pub update_installing: bool,
    pub update_status: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadedDubSession {
    pub video_id: String,
    pub title: String,
    pub source_lang: String,
    pub target_lang: String,
    pub already_target_lang: bool,
    pub segments: Vec<MergedSegment>,
    pub audio_detection: Option<OriginalAudioDetection>,
    pub cache_key: DubCacheKey,
    pub engine_mode: &'static str,
}

struct ActiveVideoContext {
    video_id: String,
    title: String,
    source_lang: String,
    target_lang: String,
    already_target_lang: bool,
    segments: Vec<MergedSegment>,
    last_spoken_idx: Option<usize>,
    spoken_seg_end_ms: Option<u64>,
    calib_start_at: Option<Instant>,
    calib_anchor_ms: u64,
    calibrated_rate: f32,
    rate_locked: bool,
    calib_locked_at: Option<Instant>,
}

fn update_video_calibration(active: &mut ActiveVideoContext, pos_ms: u64, user_rate: f32) {
    if active.rate_locked {
        return;
    }
    let started = *active.calib_start_at.get_or_insert_with(|| {
        active.calib_anchor_ms = pos_ms;
        Instant::now()
    });
    active.calibrated_rate = calibrate_video_speech_rate(
        &active.segments,
        active.calib_anchor_ms,
        &active.target_lang,
        user_rate,
    );
    if started.elapsed() >= Duration::from_secs(30) {
        active.rate_locked = true;
        active.calib_locked_at = Some(Instant::now());
        log_daemon_line(&format!(
            "pace locked vid={} rate={:.2}x",
            active.video_id, active.calibrated_rate
        ));
    }
}

struct DaemonRuntime {
    config: AutoMonitorConfig,
    overlay_pos: Option<(i32, i32)>,
    last_auto_placement: Option<(i32, i32, i32, i32)>,
    last_auto_move_at: Option<Instant>,
    manual_overlay_offset: Option<(i32, i32)>,
    last_track_fullscreen: Option<bool>,
    last_track_vid: Option<String>,
    phase: String,
    browser: DetectedBrowserMedia,
    title_to_video_id: HashMap<String, String>,
    title_resolve_cooldown: HashMap<String, Instant>,
    resolving_title_key: Option<String>,
    active: Option<ActiveVideoContext>,
    loading_video_key: Option<String>,
    failed_video_cooldown: Option<(String, Instant)>,
    yt_missing_since: Option<Instant>,
    live_stt_segment: Option<MergedSegment>,
    live_stt_at: Option<Instant>,
    #[allow(dead_code)]
    live_stt_seq: u64,
    stt_downloading: bool,
    piper_downloading: bool,
    translating_window: bool,
    translating_window_at: Option<Instant>,
    error: Option<String>,
    is_speaking: bool,
    speaking_started_at: Option<Instant>,
    speak_seq: u64,
    update_available: Option<updater::AvailableUpdate>,
    update_checking: bool,
    update_installing: bool,
    update_status: Option<String>,
    last_smtc_pos_ms: u64,
    fallback_clock_ms: u64,
    last_tick: Instant,
}

impl DaemonRuntime {
    fn from_persisted(persisted: PersistedSettings) -> Self {
        Self {
            config: persisted.config,
            overlay_pos: persisted.overlay_pos,
            last_auto_placement: None,
            last_auto_move_at: None,
            manual_overlay_offset: None,
            last_track_fullscreen: None,
            last_track_vid: None,
            phase: "Đang quét YouTube trên trình duyệt...".into(),
            browser: DetectedBrowserMedia::default(),
            title_to_video_id: HashMap::new(),
            title_resolve_cooldown: HashMap::new(),
            resolving_title_key: None,
            active: None,
            loading_video_key: None,
            failed_video_cooldown: None,
            yt_missing_since: None,
            live_stt_segment: None,
            live_stt_at: None,
            live_stt_seq: 0,
            stt_downloading: false,
            piper_downloading: false,
            translating_window: false,
            translating_window_at: None,
            error: None,
            is_speaking: false,
            speaking_started_at: None,
            speak_seq: 0,
            update_available: None,
            update_checking: false,
            update_installing: false,
            update_status: None,
            last_smtc_pos_ms: 0,
            fallback_clock_ms: 0,
            last_tick: Instant::now(),
        }
    }
}

impl Default for DaemonRuntime {
    fn default() -> Self {
        Self::from_persisted(PersistedSettings::default())
    }
}

fn log_daemon_line(line: &str) {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join("AutoDubTranslate");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("daemon.log");
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.len() > 65_536 {
            let _ = std::fs::remove_file(&path);
        }
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        use std::io::Write;
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = writeln!(f, "[{secs}] {line}");
    }
}

#[derive(Clone)]
struct AppSharedState {
    runtime: Arc<Mutex<DaemonRuntime>>,
    translator: FreeTranslator,
    local_llm: LocalLlmManager,
    tts: NativeTtsPlayer,
    stt: LocalSttEngine,
    loopback: LoopbackFallbackMonitor,
    hotkey_mgr: Arc<Mutex<Option<GlobalHotkeyManager>>>,
    instance_guard: Arc<Mutex<Option<SingleInstanceGuard>>>,
    analytics: Arc<SharedAnalytics>,
}

impl AppSharedState {
    fn persist_now(&self) {
        if let Ok(rt) = self.runtime.lock() {
            save_persisted_settings(&rt.config, rt.overlay_pos);
            self.analytics.update_user_props(
                Some(&rt.config.target_lang),
                Some(&rt.config.voice_pref),
                None,
            );
        }
    }

    fn track_event(&self, event_name: &str, params: BTreeMap<String, serde_json::Value>) {
        let Some(cfg) = self.analytics.snapshot() else {
            return;
        };
        let name = event_name.to_string();
        tauri::async_runtime::spawn(async move {
            let _ = send_ga4_event(&cfg, &name, &params).await;
        });
    }

    fn snapshot(&self) -> AutoDubStatusSnapshot {
        let rt = self.runtime.lock().expect("runtime mutex poisoned");
        let (
            hotkey_registered,
            hotkey_voice_registered,
            hotkey_sub_registered,
            hotkey_opacity_registered,
            hotkey_status,
        ) = match self
            .hotkey_mgr
            .lock()
            .ok()
            .as_deref()
            .and_then(|g| g.as_ref())
        {
            Some(m) => {
                let st_main = m.status_for(HotkeyAction::Main);
                let st_voice = m.status_for(HotkeyAction::Voice);
                let st_sub = m.status_for(HotkeyAction::Sub);
                let st_op = m.status_for(HotkeyAction::OpacityUp).is_ok()
                    && m.status_for(HotkeyAction::OpacityDown).is_ok();
                let reg_main = st_main.is_ok();
                let reg_voice = st_voice.is_ok();
                let reg_sub = st_sub.is_ok();
                let msg = match st_main {
                    Ok(label) => format!("Sẵn sàng ({label})"),
                    Err(err) => err,
                };
                (reg_main, reg_voice, reg_sub, st_op, msg)
            }
            None => (false, false, false, false, "Chưa khởi tạo".into()),
        };

        let (active_video_id, active_title, source_lang, already_target_lang, total_segments, translated_segments, mut current_segment) =
            if let Some(ref a) = rt.active {
                let tr_count = a.segments.iter().filter(|s| s.text_translated.is_some()).count();
                let pos = effective_pos_ms(&rt);
                let cur = if a.already_target_lang {
                    None
                } else {
                    a.segments
                        .iter()
                        .find(|s| pos >= s.start_ms && pos <= s.end_ms + 350)
                        .cloned()
                        .or_else(|| {
                            // Bridge brief <= 2.5s gaps between sentences so subtitles never flicker out.
                            a.segments
                                .iter()
                                .rev()
                                .find(|s| pos > s.end_ms + 350 && pos <= s.end_ms + 2500)
                                .cloned()
                        })
                };
                (
                    Some(a.video_id.clone()),
                    a.title.clone(),
                    a.source_lang.clone(),
                    a.already_target_lang,
                    a.segments.len(),
                    tr_count,
                    cur,
                )
            } else {
                (None, String::new(), String::new(), false, 0, 0, None)
            };

        if current_segment.is_none() {
            if let (Some(ref seg), Some(at)) = (&rt.live_stt_segment, rt.live_stt_at) {
                if at.elapsed() < Duration::from_secs(7) {
                    current_segment = Some(seg.clone());
                }
            }
        }

        let os_offline_available = has_offline_voice_available(&rt.config.target_lang);
        let os_offline_downloading = rt.piper_downloading;
        let resolved_ui_lang = resolve_ui_lang(&rt.config.ui_lang);
        let (effective_speech_rate, rate_locked, calib_started, calib_locked_at) = rt
            .active
            .as_ref()
            .map(|a| (a.calibrated_rate, a.rate_locked, a.calib_start_at, a.calib_locked_at))
            .unwrap_or((rt.config.speech_rate, false, None, None));
        let is_translated_active = rt.config.auto_detect_enabled
            && rt.config.voice_enabled
            && rt.active.as_ref().is_some_and(|a| !a.already_target_lang);
        let voice_evaluating = self.tts.is_auto_evaluating(&rt.config.voice_pref);
        let calibrating = is_translated_active
            && calib_started.is_some()
            && (!rate_locked || voice_evaluating);
        let (calibration_remaining_secs, calibration_progress) = if calibrating {
            let elapsed_ms = calib_started
                .map(|t| t.elapsed().as_millis() as u64)
                .unwrap_or(0);
            let rem = ((30_000u64.saturating_sub(elapsed_ms) + 999) / 1000).clamp(1, 30) as u8;
            let prog = (elapsed_ms as f32 / 30_000.0).clamp(0.05, 0.98);
            (rem, prog)
        } else {
            (0, 1.0)
        };
        let calib_decision_visible = is_translated_active
            && !calibrating
            && calib_locked_at.is_some_and(|t| t.elapsed() < Duration::from_secs(5));
        let has_current_translated = current_segment
            .as_ref()
            .is_some_and(|s| s.text_translated.as_ref().is_some_and(|t| !t.is_empty()));
        let has_current_src = current_segment
            .as_ref()
            .is_some_and(|s| !s.text_src.trim().is_empty());
        let overlay_stage = if !rt.config.auto_detect_enabled || already_target_lang {
            ""
        } else if rt.failed_video_cooldown.is_none()
            && (rt.loading_video_key.is_some()
                || (rt.active.is_none()
                    && (rt.browser.video_id.is_some() || rt.browser.smtc_title.is_some())))
        {
            "loading_sub"
        } else if calibrating {
            "calibrating_voice"
        } else if is_translated_active && !rate_locked && calib_started.is_none() {
            "preparing_voice"
        } else if calib_decision_visible {
            "decided_voice"
        } else if has_current_translated {
            "sub_ready"
        } else if has_current_src {
            "translating_sub"
        } else if rt.active.as_ref().is_some_and(|a| !a.already_target_lang) {
            "sub_waiting"
        } else {
            ""
        }
        .to_string();
        let selected_voice_source = self
            .tts
            .selected_voice_summary(&rt.config.voice_pref, &rt.config.target_lang)
            .to_string();
        let active_voice_label = if !rt.config.voice_enabled {
            match resolved_ui_lang.as_str() {
                "vi" => "Chỉ xem sub · Tắt tiếng".to_string(),
                "ja" => "字幕のみ · 消音".to_string(),
                "ko" => "자막만 · 음성 끔".to_string(),
                "zh-CN" => "仅显示字幕 · 静音".to_string(),
                _ => "Sub Only · Muted".to_string(),
            }
        } else if rt.config.voice_pref == "os_tts" && os_offline_downloading {
            if resolved_ui_lang == "vi" {
                "Đang tải Piper AI...".to_string()
            } else {
                "Downloading Piper AI...".to_string()
            }
        } else if rt.config.voice_pref == "os_tts" && !os_offline_available {
            if resolved_ui_lang == "vi" {
                "Chưa cài Offline".to_string()
            } else {
                "Offline Not Installed".to_string()
            }
        } else {
            self.tts.active_voice_label(&rt.config.voice_pref).to_string()
        };

        AutoDubStatusSnapshot {
            config: rt.config.clone(),
            browser: rt.browser.clone(),
            phase: rt.phase.clone(),
            active_video_id,
            active_title,
            source_lang,
            already_target_lang,
            total_segments,
            translated_segments,
            current_segment,
            loopback: self.loopback.status(),
            edge_neural_ready: self.tts.edge_neural_ready(),
            os_offline_available,
            os_offline_downloading,
            resolved_ui_lang,
            effective_speech_rate,
            rate_locked,
            calibrating,
            calibration_remaining_secs,
            calibration_progress,
            calib_decision_visible,
            overlay_stage,
            selected_voice_source,
            active_voice_label,
            hotkey_registered,
            hotkey_voice_registered,
            hotkey_sub_registered,
            hotkey_opacity_registered,
            hotkey_status,
            hotkey_presets: HOTKEY_PRESETS.iter().map(|s| (*s).to_string()).collect(),
            hotkey_voice_presets: VOICE_HOTKEY_PRESETS.iter().map(|s| (*s).to_string()).collect(),
            hotkey_sub_presets: SUB_HOTKEY_PRESETS.iter().map(|s| (*s).to_string()).collect(),
            hotkey_opacity_presets: OPACITY_HOTKEY_PRESETS
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
            app_version: updater::current_app_version().to_string(),
            update_available: rt.update_available.clone(),
            update_checking: rt.update_checking,
            update_installing: rt.update_installing,
            update_status: rt.update_status.clone(),
            error: rt.error.clone(),
        }
    }
}

fn should_show_overlay(rt: &DaemonRuntime) -> bool {
    if !rt.config.auto_detect_enabled || !rt.config.show_subtitle_overlay {
        return false;
    }
    let playing_now = if rt.browser.smtc_present {
        rt.browser.is_playing || (rt.browser.audio_active && rt.browser.audio_peak > 0.003)
    } else {
        rt.browser.audio_active
    };
    let on_screen_playing =
        rt.browser.on_current_desktop && rt.browser.video_visible && playing_now;
    let has_yt_target = rt.active.is_some()
        || rt.loading_video_key.is_some()
        || rt.browser.video_id.is_some()
        || rt.browser.smtc_title.is_some();

    if has_yt_target && rt.failed_video_cooldown.is_none() {
        if rt.active.as_ref().is_some_and(|a| a.already_target_lang) {
            return false;
        }
        let pos = effective_pos_ms(rt);
        let has_sub_now = rt.active.as_ref().is_some_and(|a| {
            a.segments
                .iter()
                .any(|s| pos >= s.start_ms && pos <= s.end_ms + 2500)
        });
        let loading_or_starting = rt.loading_video_key.is_some() || rt.active.is_none();
        let pre_first_cue = rt.active.as_ref().is_some_and(|a| {
            a.segments
                .first()
                .is_some_and(|first| pos <= first.start_ms + 1500)
        });
        let awaiting_voice_ready = rt.config.voice_enabled
            && rt
                .active
                .as_ref()
                .is_some_and(|a| !a.already_target_lang && !a.rate_locked);
        let show_decision = rt.config.voice_enabled
            && rt.active.as_ref().is_some_and(|a| {
                !a.already_target_lang
                    && a.rate_locked
                    && a.calib_locked_at
                        .is_some_and(|t| t.elapsed() < Duration::from_secs(5))
            });
        return on_screen_playing
            && (loading_or_starting
                || pre_first_cue
                || has_sub_now
                || awaiting_voice_ready
                || show_decision);
    }
    if rt.config.loopback_fallback_enabled {
        let fresh_stt = rt
            .live_stt_at
            .is_some_and(|at| at.elapsed() < Duration::from_secs(7))
            && rt.live_stt_segment.is_some();
        return fresh_stt || rt.is_speaking;
    }
    false
}

fn compute_overlay_placement(
    rect: &VideoViewportRect,
    ov_height: i32,
    scale_factor: f64,
) -> (i32, i32, i32, i32) {
    let scale = scale_factor.clamp(1.0, 3.0);
    let s = |logical: f64| -> i32 { (logical * scale).round() as i32 };

    let height = ov_height.clamp(s(96.0), s(220.0));
    let vid_w = (rect.right - rect.left).max(240);

    if rect.is_fullscreen {
        let (ml, mt, mr, mb) = (
            rect.monitor_left,
            rect.monitor_top,
            rect.monitor_right,
            rect.monitor_bottom,
        );
        let pad_x = s(24.0);
        let edge = s(10.0);
        let max_w = ((mr - ml) - pad_x).min(vid_w - s(16.0)).max(s(280.0));
        let width = (vid_w - pad_x).clamp(s(320.0).min(max_w), s(700.0)).min(max_w);
        let center_x = rect.left + vid_w / 2;
        let x = (center_x - width / 2).clamp(ml + edge, (mr - width - edge).max(ml + edge));
        let fs_bar_margin = s(54.0);
        let y = (rect.bottom.min(mb) - height - fs_bar_margin)
            .clamp(mt + edge, (mb - height - s(12.0)).max(mt + edge));
        return (x, y, width, height);
    }

    let (wl, wt, wr, wb) = (rect.work_left, rect.work_top, rect.work_right, rect.work_bottom);
    let edge = s(8.0);
    let vis_left = rect.left.max(wl);
    let vis_right = rect.right.min(wr);
    let vis_top = rect.top.max(wt);
    let vis_bottom = rect.bottom.min(wb);
    let vis_w = (vis_right - vis_left).max(1);
    let vis_h = (vis_bottom - vis_top).max(1);

    let work_max_w = ((wr - wl) - edge * 2).max(s(240.0));
    let avail_w = (vis_w - edge * 2).max(s(220.0).min(vis_w));
    let target_w = s(680.0);
    let width = avail_w.min(target_w).min(work_max_w);

    let ideal_x = rect.left + vid_w / 2 - width / 2;
    let min_x = (vis_left + edge).min((wr - width - edge).max(wl + edge));
    let max_x = (vis_right - width - edge).max(min_x);
    let x = ideal_x
        .clamp(min_x, max_x)
        .clamp(wl + edge, (wr - width - edge).max(wl + edge));

    let min_inside_h = s(180.0).max(height + s(24.0));
    let y = if rect.bottom < wt + s(64.0) || rect.top > wb - s(64.0) || vis_h < min_inside_h {
        (wb - height - s(20.0)).max(wt + edge)
    } else {
        // Stay cleanly inside the bottom edge of the video, just above YouTube's control bar.
        let bar_margin = if rect.from_player { s(44.0) } else { s(52.0) };
        let max_y = (vis_bottom - height - edge).max(vis_top + edge);
        (vis_bottom - height - bar_margin).clamp(vis_top + edge, max_y)
    };
    (x, y, width, height)
}

fn sync_overlay_placement(app: &AppHandle, shared: &AppSharedState) {
    let Some(overlay) = app.get_webview_window("overlay") else {
        return;
    };
    let cur_size = overlay.outer_size().ok();
    let cur_pos = overlay.outer_position().ok();
    let scale = overlay.scale_factor().unwrap_or(1.0).clamp(1.0, 3.0);
    let default_h = (164.0 * scale).round() as i32;
    let base_h = cur_size
        .map(|s| s.height as i32)
        .unwrap_or(default_h)
        .clamp((116.0 * scale).round() as i32, (240.0 * scale).round() as i32);

    let desired = {
        let Ok(mut rt) = shared.runtime.lock() else {
            return;
        };
        let Some(rect) = rt.browser.video_rect.clone() else {
            return;
        };
        let active_vid = rt.active.as_ref().map(|a| a.video_id.clone());
        if rt.last_track_fullscreen != Some(rect.is_fullscreen) || rt.last_track_vid != active_vid {
            rt.last_track_fullscreen = Some(rect.is_fullscreen);
            rt.last_track_vid = active_vid;
            rt.manual_overlay_offset = None;
        }
        let (ax, ay, tw, th) = compute_overlay_placement(&rect, base_h, scale);
        let (tx, ty) = if let Some((dx, dy)) = rt.manual_overlay_offset {
            let (bl, bt, br, bb) = if rect.is_fullscreen {
                (rect.monitor_left, rect.monitor_top, rect.monitor_right, rect.monitor_bottom)
            } else {
                (rect.work_left, rect.work_top, rect.work_right, rect.work_bottom)
            };
            (
                (ax + dx).clamp(bl + 8, (br - tw - 8).max(bl + 8)),
                (ay + dy).clamp(bt + 8, (bb - th - 8).max(bt + 8)),
            )
        } else {
            (ax, ay)
        };
        rt.last_auto_placement = Some((tx, ty, tw, th));
        (tx, ty, tw, th)
    };

    let (tx, ty, tw, th) = desired;
    let need_resize = cur_size.is_none_or(|s| {
        ((s.width as i32) - tw).abs() > 16 || ((s.height as i32) - th).abs() > 8
    });
    let need_move = cur_pos.is_none_or(|p| (p.x - tx).abs() > 3 || (p.y - ty).abs() > 3);
    if need_resize || need_move {
        if let Ok(mut rt) = shared.runtime.lock() {
            rt.last_auto_move_at = Some(Instant::now());
        }
    }
    if need_resize {
        let _ = overlay.set_size(tauri::PhysicalSize::new(tw as u32, th as u32));
    }
    if need_move {
        let _ = overlay.set_position(tauri::PhysicalPosition::new(tx, ty));
    }
}

fn sync_overlay_visibility(app: &AppHandle, shared: &AppSharedState) {
    let show = shared
        .runtime
        .lock()
        .map(|rt| should_show_overlay(&rt))
        .unwrap_or(false);
    if show {
        sync_overlay_placement(app, shared);
    }
    if let Some(overlay) = app.get_webview_window("overlay") {
        if show {
            #[cfg(target_os = "windows")]
            if let Ok(hwnd) = overlay.hwnd() {
                autodub_native::sync_overlay_to_active_browser_desktop(hwnd.0 as isize);
            }
            let _ = overlay.show();
            let _ = overlay.set_always_on_top(true);
            let _ = app.emit("autodub-status", shared.snapshot());
        } else {
            let _ = overlay.hide();
        }
    }
}

fn toggle_auto_detect(app: &AppHandle, shared: &AppSharedState) {
    let enabled_now = {
        let mut rt = shared.runtime.lock().expect("runtime mutex poisoned");
        let next = !rt.config.auto_detect_enabled;
        rt.config.auto_detect_enabled = next;
        let hk = rt.config.hotkey.clone();
        if next {
            rt.phase = format!("Đã BẬT thuyết minh bằng phím tắt {hk} — đang đồng bộ...");
        } else {
            let cur_pos = effective_pos_ms(&rt);
            if let Some(ref mut a) = rt.active {
                a.last_spoken_idx = a.segments.iter().rposition(|s| s.end_ms < cur_pos);
            }
            rt.is_speaking = false;
            rt.phase = format!("Đã TẮT thuyết minh (nhấn {hk} để bật lại).");
        }
        next
    };

    if !enabled_now {
        shared.tts.stop();
        shared.loopback.set_tts_speaking(false);
        set_browser_ducking(1.0);
    }

    shared.persist_now();
    shared.track_event(
        "feature_used",
        BTreeMap::from([
            ("feature_name".to_string(), serde_json::json!("toggle_auto_detect")),
            ("enabled".to_string(), serde_json::json!(enabled_now)),
        ]),
    );
    sync_overlay_visibility(app, shared);
    let _ = app.emit("autodub-status", shared.snapshot());
}

fn toggle_voice_enabled(app: &AppHandle, shared: &AppSharedState) {
    let voice_now = {
        let mut rt = shared.runtime.lock().expect("runtime mutex poisoned");
        let next = !rt.config.voice_enabled;
        rt.config.voice_enabled = next;
        let cur_pos = effective_pos_ms(&rt);
        if next {
            if let Some(ref mut a) = rt.active {
                a.last_spoken_idx = a.segments.iter().rposition(|s| s.end_ms < cur_pos);
                a.spoken_seg_end_ms = None;
            }
            rt.error = None;
            rt.phase = "Đã bật giọng thuyết minh.".into();
        } else {
            rt.is_speaking = false;
            rt.phase = "Chỉ hiện phụ đề — giữ nguyên âm gốc video.".into();
        }
        next
    };

    if !voice_now {
        shared.tts.stop();
        shared.loopback.set_tts_speaking(false);
        set_browser_ducking(1.0);
    }

    shared.persist_now();
    shared.track_event(
        "feature_used",
        BTreeMap::from([
            ("feature_name".to_string(), serde_json::json!("toggle_voice")),
            ("enabled".to_string(), serde_json::json!(voice_now)),
        ]),
    );
    sync_overlay_visibility(app, shared);
    let _ = app.emit("autodub-status", shared.snapshot());
}

fn toggle_sub_overlay(app: &AppHandle, shared: &AppSharedState) {
    {
        let mut rt = shared.runtime.lock().expect("runtime mutex poisoned");
        rt.config.show_subtitle_overlay = !rt.config.show_subtitle_overlay;
    }
    shared.persist_now();
    shared.track_event(
        "feature_used",
        BTreeMap::from([("feature_name".to_string(), serde_json::json!("toggle_sub_overlay"))]),
    );
    sync_overlay_visibility(app, shared);
    let _ = app.emit("autodub-status", shared.snapshot());
}

fn step_overlay_opacity(current: f32, delta_sign: i32) -> f32 {
    let cur = (current.clamp(0.0, 1.0) * 100.0).round() as i32;
    let next = if delta_sign >= 0 {
        if cur % 10 == 0 {
            (cur + 10).min(100)
        } else {
            ((cur / 10) * 10 + 10).min(100)
        }
    } else if cur % 10 == 0 {
        (cur - 10).max(0)
    } else {
        ((cur / 10) * 10).max(0)
    };
    next as f32 / 100.0
}

fn adjust_overlay_opacity(app: &AppHandle, shared: &AppSharedState, delta_sign: i32) {
    {
        let mut rt = shared.runtime.lock().expect("runtime mutex poisoned");
        rt.config.overlay_opacity = step_overlay_opacity(rt.config.overlay_opacity, delta_sign);
    }
    shared.persist_now();
    let _ = app.emit("autodub-status", shared.snapshot());
}

fn effective_pos_ms(rt: &DaemonRuntime) -> u64 {
    if rt.browser.position_ms > 0 {
        rt.browser.position_ms
    } else {
        rt.fallback_clock_ms
    }
}

#[tauri::command]
fn get_supported_languages() -> Vec<LanguageInfo> {
    SUPPORTED_LANGUAGES.to_vec()
}

#[tauri::command]
fn get_auto_status(state: State<'_, AppSharedState>) -> AutoDubStatusSnapshot {
    state.snapshot()
}

fn spawn_piper_installer(app: AppHandle, shared: AppSharedState) {
    {
        let Ok(mut rt) = shared.runtime.lock() else { return };
        if rt.piper_downloading {
            return;
        }
        rt.piper_downloading = true;
        rt.error = None;
        rt.phase = "Đang tự cài Piper Offline TTS Tiếng Việt (~41 MB)...".into();
    }
    let _ = app.emit("autodub-status", shared.snapshot());

    tauri::async_runtime::spawn(async move {
        let app_cb = app.clone();
        let sh_cb = shared.clone();
        let res = ensure_piper_vi_installed(|msg| {
            if let Ok(mut rt) = sh_cb.runtime.lock() {
                rt.phase = msg.to_string();
            }
            let _ = app_cb.emit("autodub-status", sh_cb.snapshot());
        })
        .await;

        match res {
            Ok(()) => {
                let tts = shared.tts.clone();
                let _ = tokio::task::spawn_blocking(move || tts.warmup_piper()).await;
                if let Ok(mut rt) = shared.runtime.lock() {
                    rt.piper_downloading = false;
                    rt.error = None;
                    rt.phase = "Giọng Offline Piper AI (Tiếng Việt) đã sẵn sàng!".into();
                }
            }
            Err(err) => {
                if let Ok(mut rt) = shared.runtime.lock() {
                    rt.piper_downloading = false;
                    rt.error = Some(err.clone());
                    rt.phase = format!("Lỗi tải Offline TTS: {err}");
                }
            }
        }
        let _ = app.emit("autodub-status", shared.snapshot());
    });
}

fn spawn_stt_installer(app: AppHandle, shared: AppSharedState) {
    {
        let Ok(mut rt) = shared.runtime.lock() else { return };
        if rt.stt_downloading {
            return;
        }
        rt.stt_downloading = true;
        rt.phase = "Đang tải AI nghe giọng nói (~130 MB)...".into();
    }
    let _ = app.emit("autodub-status", shared.snapshot());

    tauri::async_runtime::spawn(async move {
        let app_cb = app.clone();
        let sh_cb = shared.clone();
        let res = ensure_stt_installed(|msg| {
            if let Ok(mut rt) = sh_cb.runtime.lock() {
                rt.phase = msg.to_string();
            }
            let _ = app_cb.emit("autodub-status", sh_cb.snapshot());
        })
        .await;

        match res {
            Ok(()) => {
                shared.loopback.refresh_stt_flag();
                let stt = shared.stt.clone();
                let _ = tokio::task::spawn_blocking(move || stt.ensure_loaded()).await;
                let should_start = shared
                    .runtime
                    .lock()
                    .map(|r| r.config.loopback_fallback_enabled)
                    .unwrap_or(false);
                if should_start {
                    let _ = shared.loopback.start();
                }
                if let Ok(mut rt) = shared.runtime.lock() {
                    rt.stt_downloading = false;
                    rt.error = None;
                    rt.phase = "AI nghe giọng nói (Whisper ONNX) đã sẵn sàng!".into();
                }
            }
            Err(err) => {
                if let Ok(mut rt) = shared.runtime.lock() {
                    rt.stt_downloading = false;
                    rt.error = Some(err.clone());
                    rt.phase = format!("Lỗi tải STT: {err}");
                }
            }
        }
        let _ = app.emit("autodub-status", shared.snapshot());
    });
}

fn apply_config_update(
    config: AutoMonitorConfig,
    app: &AppHandle,
    state: &AppSharedState,
) -> AutoDubStatusSnapshot {
    let mut should_reload = false;
    let mut should_install_piper = false;
    let mut should_warmup_piper = false;
    let mut rebind_hotkey: Option<String> = None;
    let mut rebind_voice_hotkey: Option<String> = None;
    let mut rebind_sub_hotkey: Option<String> = None;
    let mut rebind_opacity_hotkey: Option<String> = None;
    {
        let mut rt = state.runtime.lock().expect("runtime mutex poisoned");
        if rt.config.target_lang != config.target_lang {
            should_reload = true;
            rt.active = None;
            rt.loading_video_key = None;
            rt.failed_video_cooldown = None;
        }
        let voice_changed = rt.config.voice_pref != config.voice_pref;
        let rate_changed = (rt.config.speech_rate - config.speech_rate).abs() > 0.005;
        if voice_changed || rate_changed || (rt.config.voice_enabled && !config.voice_enabled) {
            state.tts.stop();
            state.tts.reset_auto_voice();
            if voice_changed || rate_changed {
                state.tts.clear_cache();
            }
            if rate_changed {
                if let Some(ref mut a) = rt.active {
                    a.calibrated_rate = config.speech_rate;
                    a.rate_locked = false;
                    a.calib_start_at = None;
                    a.calib_locked_at = None;
                }
            }
            if !config.voice_enabled {
                set_browser_ducking(1.0);
            }
            rt.is_speaking = false;
            rt.error = None;
        }
        if rt.config.hotkey != config.hotkey && !config.hotkey.trim().is_empty() {
            rebind_hotkey = Some(config.hotkey.clone());
        }
        if rt.config.hotkey_voice != config.hotkey_voice && !config.hotkey_voice.trim().is_empty() {
            rebind_voice_hotkey = Some(config.hotkey_voice.clone());
        }
        if rt.config.hotkey_sub != config.hotkey_sub && !config.hotkey_sub.trim().is_empty() {
            rebind_sub_hotkey = Some(config.hotkey_sub.clone());
        }
        if rt.config.hotkey_opacity != config.hotkey_opacity
            && !config.hotkey_opacity.trim().is_empty()
        {
            rebind_opacity_hotkey = Some(config.hotkey_opacity.clone());
        }
        if !config.auto_detect_enabled {
            state.tts.stop();
            state.loopback.set_tts_speaking(false);
            set_browser_ducking(1.0);
            rt.is_speaking = false;
            rt.live_stt_segment = None;
            rt.phase = format!("Đã tắt thuyết minh (nhấn {} để bật lại).", config.hotkey);
        } else if !config.voice_enabled {
            rt.error = None;
            rt.phase = "Chỉ hiện phụ đề — giữ nguyên âm gốc video.".into();
        } else if config.voice_pref == "os_tts" && !has_offline_voice_available(&config.target_lang) {
            if autodub_core::matches_language(&config.target_lang, "vi") && !is_piper_vi_installed() {
                should_install_piper = true;
            } else {
                rt.phase = format!(
                    "Windows chưa cài giọng Offline cho '{}'. Chọn Edge Neural / Google TTS hoặc cài gói ngôn ngữ trong Windows Settings.",
                    config.target_lang
                );
            }
        } else if config.voice_pref == "os_tts"
            && autodub_core::matches_language(&config.target_lang, "vi")
            && is_piper_vi_installed()
        {
            should_warmup_piper = true;
        } else if !rt.config.auto_detect_enabled {
            rt.phase = "Đã bật tự động phát hiện trình duyệt...".into();
        }
        rt.config = AutoMonitorConfig {
            overlay_opacity: config.overlay_opacity.clamp(0.0, 1.0),
            ..config.clone()
        };
    }

    if should_install_piper {
        spawn_piper_installer(app.clone(), state.clone());
    } else if should_warmup_piper {
        let tts = state.tts.clone();
        tauri::async_runtime::spawn(async move {
            let _ = tokio::task::spawn_blocking(move || tts.warmup_piper()).await;
        });
    }

    if let Ok(guard) = state.hotkey_mgr.lock() {
        if let Some(ref mgr) = *guard {
            if let Some(new_hk) = rebind_hotkey {
                let _ = mgr.rebind_action(HotkeyAction::Main, &new_hk);
            }
            if let Some(new_hk) = rebind_voice_hotkey {
                let _ = mgr.rebind_action(HotkeyAction::Voice, &new_hk);
            }
            if let Some(new_hk) = rebind_sub_hotkey {
                let _ = mgr.rebind_action(HotkeyAction::Sub, &new_hk);
            }
            if let Some(new_hk) = rebind_opacity_hotkey {
                let _ = mgr.rebind_action(HotkeyAction::OpacityUp, &new_hk);
            }
        }
    }

    if config.loopback_fallback_enabled {
        if !is_stt_installed() {
            spawn_stt_installer(app.clone(), state.clone());
        }
        let _ = state.loopback.start();
    } else {
        state.loopback.stop();
    }

    if should_reload {
        state.tts.stop();
        state.loopback.set_tts_speaking(false);
        set_browser_ducking(1.0);
    }

    state.persist_now();
    sync_overlay_visibility(app, state);
    let snap = state.snapshot();
    let _ = app.emit("autodub-status", snap.clone());
    snap
}

#[tauri::command]
fn update_auto_config(
    config: AutoMonitorConfig,
    app: AppHandle,
    state: State<'_, AppSharedState>,
) -> AutoDubStatusSnapshot {
    apply_config_update(config, &app, state.inner())
}

#[tauri::command]
fn set_overlay_quick_options(
    target_lang: Option<String>,
    voice_pref: Option<String>,
    voice_enabled: Option<bool>,
    app: AppHandle,
    state: State<'_, AppSharedState>,
) -> AutoDubStatusSnapshot {
    let mut cfg = state
        .runtime
        .lock()
        .expect("runtime mutex poisoned")
        .config
        .clone();
    if let Some(lang) = target_lang {
        if !lang.trim().is_empty() {
            cfg.target_lang = lang;
        }
    }
    if let Some(vp) = voice_pref {
        if !vp.trim().is_empty() {
            cfg.voice_pref = vp;
        }
    }
    if let Some(ve) = voice_enabled {
        cfg.voice_enabled = ve;
    }
    apply_config_update(cfg, &app, state.inner())
}

#[tauri::command]
fn set_overlay_visible(
    visible: bool,
    app: AppHandle,
    state: State<'_, AppSharedState>,
) -> AutoDubStatusSnapshot {
    if let Ok(mut rt) = state.runtime.lock() {
        rt.config.show_subtitle_overlay = visible;
    }
    state.persist_now();
    sync_overlay_visibility(&app, state.inner());
    let snap = state.snapshot();
    let _ = app.emit("autodub-status", snap.clone());
    snap
}

#[tauri::command]
fn set_overlay_opacity(
    opacity: f32,
    app: AppHandle,
    state: State<'_, AppSharedState>,
) -> AutoDubStatusSnapshot {
    if let Ok(mut rt) = state.runtime.lock() {
        rt.config.overlay_opacity = opacity.clamp(0.0, 1.0);
    }
    state.persist_now();
    let snap = state.snapshot();
    let _ = app.emit("autodub-status", snap.clone());
    snap
}

#[tauri::command]
fn stop_current_narration(state: State<'_, AppSharedState>) -> AutoDubStatusSnapshot {
    state.tts.stop();
    state.loopback.set_tts_speaking(false);
    if let Ok(mut rt) = state.runtime.lock() {
        rt.is_speaking = false;
    }
    state.snapshot()
}

#[tauri::command]
async fn activate_local_captions(
    raw_text: String,
    title: String,
    source_lang: String,
    target_lang: String,
    app: AppHandle,
    state: State<'_, AppSharedState>,
) -> Result<AutoDubStatusSnapshot, String> {
    let session = load_caption_text(raw_text, title, source_lang, target_lang).await?;
    {
        let mut rt = state.runtime.lock().expect("runtime mutex");
        rt.loading_video_key = None;
        rt.failed_video_cooldown = None;
        rt.fallback_clock_ms = 0;
        rt.error = None;
        rt.config.auto_detect_enabled = true;
        rt.phase = format!("Đang phát phụ đề file cục bộ ({} câu)", session.segments.len());
        let initial_rate = rt.config.speech_rate;
        rt.active = Some(ActiveVideoContext {
            video_id: format!("local:{}", session.title),
            title: session.title,
            source_lang: session.source_lang,
            target_lang: session.target_lang,
            already_target_lang: session.already_target_lang,
            segments: session.segments,
            last_spoken_idx: None,
            spoken_seg_end_ms: None,
            calib_start_at: None,
            calib_anchor_ms: 0,
            calibrated_rate: initial_rate,
            rate_locked: false,
            calib_locked_at: None,
        });
    }
    state.tts.stop();
    sync_overlay_visibility(&app, state.inner());
    let snap = state.snapshot();
    let _ = app.emit("autodub-status", snap.clone());
    Ok(snap)
}

#[tauri::command]
async fn load_caption_text(
    raw_text: String,
    title: String,
    source_lang: String,
    target_lang: String,
) -> Result<LoadedDubSession, String> {
    let cues = parse_caption_body(&raw_text).map_err(|e| e.to_string())?;
    if cues.is_empty() {
        return Err("File phụ đề rỗng hoặc sai định dạng.".into());
    }

    let sample_text: String = cues.iter().take(5).map(|c| c.text.as_str()).collect::<Vec<_>>().join(" ");
    let same_by_script = text_matches_language_script(&sample_text, &target_lang);
    let same_by_code = !source_lang.is_empty()
        && source_lang != "auto"
        && autodub_core::matches_language(&source_lang, &target_lang);
    let already_target = same_by_code || same_by_script;

    let mut segments = merge_cues(&cues, already_target);
    if !already_target {
        let translator = FreeTranslator::new();
        let src = if source_lang.is_empty() { "auto" } else { &source_lang };
        for chunk in segments.chunks_mut(12) {
            let inputs: Vec<String> = chunk.iter().map(|s| s.text_src.clone()).collect();
            let tr = translator.translate_batch(&inputs, src, &target_lang).await.map_err(|e| e.to_string())?;
            for (seg, text) in chunk.iter_mut().zip(tr.into_iter()) {
                seg.text_translated = Some(text);
            }
        }
    }

    let cache_key = DubCacheKey::new("local", &title, &target_lang, None);
    Ok(LoadedDubSession {
        video_id: "local".into(),
        title,
        source_lang: if source_lang.is_empty() { "auto".into() } else { source_lang },
        target_lang,
        already_target_lang: already_target,
        segments,
        audio_detection: None,
        cache_key,
        engine_mode: "free_standard",
    })
}

/// Builds `(start, end)` segment ranges prioritizing immediate playback (`6`, then `8` sentences)
/// followed by `12`-sentence batches outward from `anchor`.
fn build_streaming_ranges(total: usize, anchor: usize) -> Vec<(usize, usize)> {
    if total == 0 {
        return Vec::new();
    }
    let anchor = anchor.min(total);
    let mut ranges = Vec::new();
    let mut pos = anchor;

    for burst in [6_usize, 8_usize] {
        if pos < total {
            let end = (pos + burst).min(total);
            ranges.push((pos, end));
            pos = end;
        }
    }
    while pos < total {
        let end = (pos + 12).min(total);
        ranges.push((pos, end));
        pos = end;
    }

    let mut back = 0;
    while back < anchor {
        let end = (back + 12).min(anchor);
        ranges.push((back, end));
        back = end;
    }
    ranges
}

#[allow(clippy::too_many_arguments)]
async fn translate_and_publish_range(
    shared: &AppSharedState,
    translator: &FreeTranslator,
    video_id: &str,
    src_lang: &str,
    target_lang: &str,
    segments: &[MergedSegment],
    start: usize,
    end: usize,
    total: usize,
) {
    let inputs: Vec<String> = segments[start..end].iter().map(|s| s.text_src.clone()).collect();
    translate_and_publish_inputs(
        shared,
        translator,
        video_id,
        src_lang,
        target_lang,
        inputs,
        start,
        total,
    )
    .await;
}

#[allow(clippy::too_many_arguments)]
async fn translate_and_publish_inputs(
    shared: &AppSharedState,
    translator: &FreeTranslator,
    video_id: &str,
    src_lang: &str,
    target_lang: &str,
    inputs: Vec<String>,
    start: usize,
    total: usize,
) {
    let translated = match translator.translate_batch(&inputs, src_lang, target_lang).await {
        Ok(lines) => lines,
        Err(err) => {
            log_daemon_line(&format!("translate_batch err ({video_id} {start}): {err}"));
            if let Ok(mut rt) = shared.runtime.lock() {
                rt.error = Some(err.to_string());
            }
            return;
        }
    };

    let mut prefetch_pairs: Vec<(String, String, f32)> = Vec::new();
    let voice_pref_snap;
    {
        let mut rt = shared.runtime.lock().expect("runtime mutex");
        rt.error = None;
        let voice_on = rt.config.voice_enabled;
        voice_pref_snap = rt.config.voice_pref.clone();
        let base_rate = rt.config.speech_rate;
        let piper_busy = rt.piper_downloading;
        let is_speaking_now = rt.is_speaking;
        let pos_now = effective_pos_ms(&rt);
        if let Some(ref mut active) = rt.active {
            if active.video_id == video_id && active.target_lang == target_lang {
                for (i, tr) in translated.into_iter().enumerate() {
                    let seg_idx = start + i;
                    if let Some(seg) = active.segments.get_mut(seg_idx) {
                        let cleaned = clean_cue_text(&tr);
                        if !cleaned.is_empty() {
                            seg.text_translated = Some(cleaned);
                        }
                    }
                }
                if !active.rate_locked {
                    active.calibrated_rate = calibrate_video_speech_rate(
                        &active.segments,
                        active.calib_anchor_ms,
                        target_lang,
                        base_rate,
                    );
                }
                let locked_rate = active.calibrated_rate;
                for i in 0..4usize {
                    let seg_idx = start + i;
                    let Some(seg) = active.segments.get(seg_idx) else {
                        break;
                    };
                    let Some(ref tr) = seg.text_translated else {
                        continue;
                    };
                    let due_right_now = !is_speaking_now
                        && seg.start_ms <= pos_now + 900
                        && seg.end_ms + 300 >= pos_now;
                    if voice_on
                        && !tr.is_empty()
                        && !due_right_now
                        && !(voice_pref_snap == "os_tts" && piper_busy)
                    {
                        let key = format!("{video_id}:{target_lang}:{seg_idx}");
                        if shared.tts.try_mark_prefetch_inflight(&key) {
                            prefetch_pairs.push((key, tr.clone(), locked_rate));
                        }
                    }
                }
                let done_count = active
                    .segments
                    .iter()
                    .filter(|s| s.text_translated.is_some())
                    .count();
                rt.phase = if voice_on {
                    format!("Đang tự động thuyết minh ({done_count}/{total} câu đã dịch)")
                } else {
                    format!("Chỉ hiện phụ đề ({done_count}/{total} câu đã dịch)")
                };
            }
        }
    }

    if !prefetch_pairs.is_empty() {
        let tts = shared.tts.clone();
        let lang = target_lang.to_string();
        let vp = voice_pref_snap;
        tauri::async_runtime::spawn(async move {
            for (pf_key, pf_text, pf_rate) in prefetch_pairs {
                tts.prefetch_segment(pf_key, pf_text, lang.clone(), vp.clone(), pf_rate)
                    .await;
            }
        });
    }
}

fn media_looks_like_youtube(media: &DetectedBrowserMedia) -> bool {
    if media
        .url
        .as_deref()
        .is_some_and(|u| u.contains("youtube.com") || u.contains("youtu.be"))
    {
        return true;
    }
    if media.window_title.to_lowercase().contains("youtube") {
        return true;
    }
    media.browser_name.to_lowercase().contains("youtube")
}

fn clean_youtube_title_from_media(media: &DetectedBrowserMedia) -> Option<String> {
    if let Some(ref smtc) = media.smtc_title {
        let trimmed = smtc.trim();
        let lc = trimmed.to_lowercase();
        if !trimmed.is_empty()
            && lc != "youtube"
            && lc != "microsoft edge"
            && lc != "google chrome"
            && lc != "cốc cốc"
            && lc != "coc coc"
        {
            return Some(trimmed.to_string());
        }
    }
    let wt = media.window_title.trim();
    let wt_lc = wt.to_lowercase();
    if let Some(idx) = wt_lc.rfind(" - youtube") {
        let candidate = wt[..idx].trim();
        if !candidate.is_empty() {
            return Some(candidate.to_string());
        }
    }
    None
}

fn spawn_youtube_metadata_resolver(
    shared: AppSharedState,
    title: String,
    channel: String,
    duration_ms: u64,
) {
    let key = title.clone();
    tauri::async_runtime::spawn(async move {
        let res = resolve_video_id_by_metadata(&title, &channel, duration_ms).await;
        if let Ok(mut rt) = shared.runtime.lock() {
            if rt.resolving_title_key.as_deref() == Some(key.as_str()) {
                rt.resolving_title_key = None;
            }
            match res {
                Ok(Some(vid)) => {
                    log_daemon_line(&format!(
                        "resolved video_id={vid} via metadata title='{title}'"
                    ));
                    rt.title_to_video_id.insert(key.clone(), vid);
                    rt.title_resolve_cooldown.remove(&key);
                }
                _ => {
                    rt.title_resolve_cooldown.insert(key, Instant::now());
                }
            }
        }
    });
}

fn spawn_youtube_loader(shared: AppSharedState, video_id: String, target_lang: String) {
    let key = format!("{video_id}:{target_lang}");
    tauri::async_runtime::spawn(async move {
        let res = fetch_youtube_captions(&video_id, &target_lang).await;
        match res {
            Ok(fetched) => {
                let Ok(cues) = parse_caption_body(&fetched.raw_text) else {
                    if let Ok(mut rt) = shared.runtime.lock() {
                        rt.loading_video_key = None;
                        rt.error = Some("Không giải mã được phụ đề video này.".into());
                        rt.phase = "Lỗi đọc phụ đề — có thể bật Thu âm hệ thống (Dự phòng).".into();
                    }
                    return;
                };

                let sample: String = cues.iter().take(5).map(|c| c.text.as_str()).collect::<Vec<_>>().join(" ");
                let same_script = text_matches_language_script(&sample, &target_lang);
                let cap_same = !fetched.language_code.is_empty()
                    && autodub_core::matches_language(&fetched.language_code, &target_lang);
                let orig_same = !fetched.audio_detection.lang.is_empty()
                    && fetched.audio_detection.lang != "unknown"
                    && autodub_core::matches_language(&fetched.audio_detection.lang, &target_lang);
                let already_target =
                    fetched.already_target_lang || same_script || cap_same || orig_same;

                let segments = merge_cues(&cues, already_target);
                let total = segments.len();

                if already_target {
                    let mut rt = shared.runtime.lock().expect("runtime mutex");
                    if rt.loading_video_key.as_deref() == Some(&key) {
                        rt.loading_video_key = None;
                        rt.error = None;
                        rt.phase = format!(
                            "Video đã dùng đúng ngôn ngữ đích ({}) — tự động bỏ qua thuyết minh.",
                            target_lang
                        );
                        let base_rate = rt.config.speech_rate;
                        rt.active = Some(ActiveVideoContext {
                            video_id: fetched.video_id,
                            title: fetched.title,
                            source_lang: fetched.language_code,
                            target_lang,
                            already_target_lang: true,
                            segments,
                            last_spoken_idx: None,
                            spoken_seg_end_ms: None,
                            calib_start_at: None,
                            calib_anchor_ms: 0,
                            calibrated_rate: base_rate,
                            rate_locked: true,
                            calib_locked_at: None,
                        });
                    }
                    return;
                }

                // Publish segments immediately and clear loading_video_key so sliding window can track live seeks too!
                let (start_pos_ms, voice_pref_for_ga) = {
                    let mut rt = shared.runtime.lock().expect("runtime mutex");
                    if rt.loading_video_key.as_deref() != Some(&key) {
                        return;
                    }
                    rt.loading_video_key = None;
                    let pos = effective_pos_ms(&rt);
                    let base_rate = rt.config.speech_rate;
                    let vp = rt.config.voice_pref.clone();
                    rt.error = None;
                    rt.phase = format!("Đang dịch trực tiếp ({total} câu)...");
                    let init_rate = calibrate_video_speech_rate(&segments, pos, &target_lang, base_rate);
                    rt.active = Some(ActiveVideoContext {
                        video_id: fetched.video_id.clone(),
                        title: fetched.title.clone(),
                        source_lang: fetched.language_code.clone(),
                        target_lang: target_lang.clone(),
                        already_target_lang: false,
                        segments: segments.clone(),
                        last_spoken_idx: None,
                        spoken_seg_end_ms: None,
                        calib_start_at: None,
                        calib_anchor_ms: pos,
                        calibrated_rate: init_rate,
                        rate_locked: false,
                        calib_locked_at: None,
                    });
                    (pos, vp)
                };

                shared.track_event(
                    "dub_session_start",
                    BTreeMap::from([
                        ("source_lang".to_string(), serde_json::json!(fetched.language_code)),
                        ("target_lang".to_string(), serde_json::json!(target_lang)),
                        ("voice_engine".to_string(), serde_json::json!(voice_pref_for_ga)),
                        ("segment_count".to_string(), serde_json::json!(total)),
                    ]),
                );

                let anchor_idx = segments
                    .iter()
                    .position(|s| s.end_ms >= start_pos_ms)
                    .unwrap_or(0);

                // Translate ONLY immediate 2 sentences around anchor; sliding window handles all subsequent seeks & lookahead!
                for burst_range in build_streaming_ranges(total, anchor_idx).into_iter().take(1) {
                    let still_same = shared
                        .runtime
                        .lock()
                        .ok()
                        .and_then(|rt| rt.active.as_ref().map(|a| a.video_id == fetched.video_id && a.target_lang == target_lang))
                        .unwrap_or(false);
                    if !still_same {
                        break;
                    }
                    translate_and_publish_range(
                        &shared,
                        &shared.translator,
                        &fetched.video_id,
                        &fetched.language_code,
                        &target_lang,
                        &segments,
                        burst_range.0,
                        burst_range.1,
                        total,
                    )
                    .await;
                }

                if let Ok(mut rt) = shared.runtime.lock() {
                    if rt.loading_video_key.as_deref() == Some(&key) {
                        rt.loading_video_key = None;
                    }
                }
            }
            Err(err) => {
                log_daemon_line(&format!("caption load failed key={key}: {err}"));
                if let Ok(mut rt) = shared.runtime.lock() {
                    if rt.loading_video_key.as_deref() == Some(&key) {
                        rt.loading_video_key = None;
                        rt.failed_video_cooldown = Some((key.clone(), Instant::now()));
                        rt.error = Some(err.to_string());
                        rt.phase = "Video không có phụ đề — bạn có thể bật 'Thu âm hệ thống (Dự phòng)'.".into();
                    }
                }
            }
        }
    });
}

#[allow(dead_code)]
fn start_stt_loopback_worker(
    app: AppHandle,
    shared: AppSharedState,
    mut rx: tokio::sync::mpsc::UnboundedReceiver<LoopbackUtterance>,
) {
    tauri::async_runtime::spawn(async move {
        while let Some(mut utt) = rx.recv().await {
            // Coalesce backlog so live dubbing always tracks the newest spoken phrase.
            while let Ok(newer) = rx.try_recv() {
                utt = newer;
            }

            let (enabled, target_lang, rate, voice_pref, duck, skip_because_caption) = {
                let Ok(rt) = shared.runtime.lock() else { continue };
                let has_yt_caption = rt.active.is_some() && rt.failed_video_cooldown.is_none();
                (
                    rt.config.auto_detect_enabled && rt.config.loopback_fallback_enabled,
                    rt.config.target_lang.clone(),
                    rt.config.speech_rate,
                    rt.config.voice_pref.clone(),
                    rt.config.duck_volume,
                    has_yt_caption,
                )
            };

            if !enabled || skip_because_caption || !is_stt_installed() {
                continue;
            }

            let stt = shared.stt.clone();
            let samples = utt.samples_16k;
            let stt_res = tokio::task::spawn_blocking(move || stt.transcribe_16k(&samples)).await;
            let Ok(Ok(tr_speech)) = stt_res else {
                continue;
            };
            let src_text = tr_speech.text.trim().to_string();
            if src_text.is_empty() {
                continue;
            }

            if stt_matches_target_lang(&tr_speech.detected_lang, &target_lang)
                || text_matches_language_script(&src_text, &target_lang)
            {
                if let Ok(mut rt) = shared.runtime.lock() {
                    rt.phase = format!("Live STT: Cùng ngôn ngữ ({}) — bỏ qua.", target_lang);
                }
                continue;
            }

            let src_hint = if tr_speech.detected_lang.is_empty() {
                "auto"
            } else {
                tr_speech.detected_lang.as_str()
            };
            let Ok(mut translated_lines) = shared
                .translator
                .translate_batch(std::slice::from_ref(&src_text), src_hint, &target_lang)
                .await
            else {
                continue;
            };
            let tr_text = translated_lines.pop().unwrap_or_default();
            if tr_text.trim().is_empty() {
                continue;
            }

            let (my_seq, seg_id) = {
                let Ok(mut rt) = shared.runtime.lock() else { continue };
                if !rt.config.auto_detect_enabled || !rt.config.loopback_fallback_enabled {
                    continue;
                }
                rt.live_stt_seq = rt.live_stt_seq.wrapping_add(1);
                rt.speak_seq = rt.speak_seq.wrapping_add(1);
                rt.live_stt_at = Some(Instant::now());
                rt.live_stt_segment = Some(MergedSegment {
                    id: rt.live_stt_seq as usize,
                    start_ms: 0,
                    end_ms: utt.duration_ms.max(4000),
                    text_src: src_text.clone(),
                    text_translated: Some(tr_text.clone()),
                    speaker_id: None,
                });
                rt.is_speaking = true;
                rt.phase = format!("Live STT ({}ms): {}", tr_speech.inference_ms, tr_text);
                (rt.speak_seq, rt.live_stt_seq)
            };

            sync_overlay_visibility(&app, &shared);
            let _ = app.emit("autodub-status", shared.snapshot());

            shared.loopback.set_tts_speaking(true);
            set_browser_ducking(duck);
            let cache_key = format!("stt:{target_lang}:{seg_id}");
            let _ = shared
                .tts
                .speak_hybrid(&cache_key, &tr_text, &target_lang, &voice_pref, rate)
                .await;
            shared.loopback.set_tts_speaking(false);

            let is_latest = shared
                .runtime
                .lock()
                .map(|r| r.speak_seq == my_seq)
                .unwrap_or(false);
            if is_latest {
                set_browser_ducking(1.0);
                if let Ok(mut rt) = shared.runtime.lock() {
                    if rt.speak_seq == my_seq {
                        rt.is_speaking = false;
                    }
                }
            }
        }
    });
}

const AUTO_UPDATE_CHECK_INTERVAL: Duration = Duration::from_secs(20 * 60);

fn is_msix_packaged() -> bool {
    std::env::current_exe()
        .map(|p| p.to_string_lossy().to_ascii_lowercase().contains("\\windowsapps\\"))
        .unwrap_or(false)
}

fn can_apply_auto_update_now(rt: &DaemonRuntime) -> bool {
    !rt.browser.is_playing && !rt.is_speaking && !rt.update_installing
}

// Silent background update check (8s after launch, then every 20 minutes).
// Disabled inside Microsoft Store MSIX packages (Policy 10.2.1: Store manages MSIX updates).
fn spawn_auto_updater_loop(app_upd: AppHandle, shared_upd: AppSharedState) {
    if is_msix_packaged() {
        return;
    }
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(8)).await;
        loop {
            let already_installing = shared_upd
                .runtime
                .lock()
                .map(|rt| rt.update_installing)
                .unwrap_or(false);
            if !already_installing {
                let manifest_url = updater::default_update_manifest_url();
                match updater::check_for_update(&manifest_url).await {
                    Ok(Some(avail)) => {
                        log_daemon_line(&format!(
                            "auto-updater detected newer version v{}",
                            avail.version
                        ));
                        if let Ok(mut rt) = shared_upd.runtime.lock() {
                            rt.update_available = Some(avail.clone());
                            rt.update_status = Some("downloading".into());
                        }
                        let _ = app_upd.emit("autodub-status", shared_upd.snapshot());

                        match updater::download_verified_binary(&avail).await {
                            Ok(staged) => {
                                loop {
                                    let ready = shared_upd
                                        .runtime
                                        .lock()
                                        .map(|rt| can_apply_auto_update_now(&rt))
                                        .unwrap_or(false);
                                    if ready {
                                        break;
                                    }
                                    tokio::time::sleep(Duration::from_secs(15)).await;
                                }
                                if let Ok(mut rt) = shared_upd.runtime.lock() {
                                    rt.update_installing = true;
                                    rt.update_status = Some("restarting".into());
                                }
                                shared_upd.persist_now();
                                shared_upd.track_event(
                                    "feature_used",
                                    BTreeMap::from([(
                                        "feature_name".to_string(),
                                        serde_json::json!("auto_update_apply"),
                                    )]),
                                );
                                let _ = app_upd.emit("autodub-status", shared_upd.snapshot());
                                if let Err(err) = updater::spawn_windows_self_replace_and_restart(&staged) {
                                    log_daemon_line(&format!("auto-update apply failed: {err}"));
                                    if let Ok(mut rt) = shared_upd.runtime.lock() {
                                        rt.update_installing = false;
                                        rt.update_status = Some(format!("err:{err}"));
                                    }
                                } else {
                                    shared_upd.loopback.stop();
                                    shared_upd.local_llm.shutdown();
                                    shared_upd.tts.shutdown();
                                    set_browser_ducking(1.0);
                                    if let Ok(mut guard) = shared_upd.instance_guard.lock() {
                                        guard.take();
                                    }
                                    app_upd.exit(0);
                                    return;
                                }
                            }
                            Err(err) => {
                                log_daemon_line(&format!("auto-update download failed: {err}"));
                                if let Ok(mut rt) = shared_upd.runtime.lock() {
                                    rt.update_status = None;
                                }
                            }
                        }
                    }
                    Ok(None) => {}
                    Err(err) => {
                        log_daemon_line(&format!("auto-update check failed: {err}"));
                    }
                }
            }
            tokio::time::sleep(AUTO_UPDATE_CHECK_INTERVAL).await;
        }
    });
}

fn start_background_daemon(app: AppHandle, shared: AppSharedState) {
    tauri::async_runtime::spawn(async move {
        log_daemon_line("background daemon started (YouTube focus mode)");
        let (ui_lang_pref, target_lang_init, need_stt_init) = {
            let rt = shared.runtime.lock().expect("runtime mutex poisoned");
            (
                rt.config.ui_lang.clone(),
                rt.config.target_lang.clone(),
                rt.config.loopback_fallback_enabled && !is_stt_installed(),
            )
        };
        let ui_lang = resolve_ui_lang(&ui_lang_pref);
        let texts = localized_tray_texts(&ui_lang);
        update_tray_tooltip(&app, texts.tooltip_init);
        send_tray_toast(texts.toast_init_title, texts.toast_init_body);

        shared.tts.prewarm();

        let app_setup = app.clone();
        let sh_setup = shared.clone();
        let llm_mgr = shared.local_llm.clone();
        let tr_llm = shared.translator.clone();
        tauri::async_runtime::spawn(async move {
            if let Some(ep) = llm_mgr.ensure_ready().await {
                log_daemon_line(&format!("local LLM ready: {} ({})", ep.1, ep.0));
                tr_llm.set_local_llm(Some(ep));
            }
        });

        tauri::async_runtime::spawn(async move {
            let tr_fut = tokio::time::timeout(Duration::from_secs(4), sh_setup.translator.prewarm());
            let yt_fut = tokio::time::timeout(
                Duration::from_secs(4),
                autodub_core::youtube::prewarm_api_key(),
            );

            // Auto-install Vietnamese Piper AI model during initial setup when target is Vietnamese.
            let need_piper_vi = autodub_core::matches_language(&target_lang_init, "vi")
                && !is_piper_vi_installed();
            if need_piper_vi {
                if let Ok(mut rt) = sh_setup.runtime.lock() {
                    rt.piper_downloading = true;
                    rt.phase = "Đang cài đặt mô hình giọng AI (Piper ~41 MB)...".into();
                }
                let _ = app_setup.emit("autodub-status", sh_setup.snapshot());
                let app_cb = app_setup.clone();
                let sh_cb = sh_setup.clone();
                let res = ensure_piper_vi_installed(|msg| {
                    if let Ok(mut rt) = sh_cb.runtime.lock() {
                        rt.phase = msg.to_string();
                    }
                    let _ = app_cb.emit("autodub-status", sh_cb.snapshot());
                })
                .await;
                let tts = sh_setup.tts.clone();
                if res.is_ok() {
                    let _ = tokio::task::spawn_blocking(move || tts.warmup_piper()).await;
                }
                if let Ok(mut rt) = sh_setup.runtime.lock() {
                    rt.piper_downloading = false;
                }
            } else if autodub_core::matches_language(&target_lang_init, "vi")
                && is_piper_vi_installed()
            {
                let tts = sh_setup.tts.clone();
                let _ = tokio::task::spawn_blocking(move || tts.warmup_piper()).await;
            }

            if need_stt_init {
                spawn_stt_installer(app_setup.clone(), sh_setup.clone());
            }

            let _ = tokio::join!(tr_fut, yt_fut);

            if let Ok(mut rt) = sh_setup.runtime.lock() {
                if rt.active.is_none() && rt.loading_video_key.is_none() {
                    rt.phase = texts.toast_ready_body.into();
                }
            }
            update_tray_tooltip(&app_setup, texts.tooltip_ready);
            let _ = app_setup.emit("autodub-status", sh_setup.snapshot());
            send_tray_toast(texts.toast_ready_title, texts.toast_ready_body);
        });

        spawn_auto_updater_loop(app.clone(), shared.clone());

        let mut ticker = tokio::time::interval(Duration::from_millis(150));
        let mut last_emit = Instant::now();
        let mut tick_count: u64 = 0;
        let mut last_smtc_title: Option<String> = None;
        let mut last_overlay_shown: Option<bool> = None;
        let mut last_logged_summary = String::new();
        let mut last_duck_applied: f32 = -1.0;

        loop {
            ticker.tick().await;
            tick_count = tick_count.wrapping_add(1);

            let (prev_vid, prev_url, prev_win_title, has_active) = {
                let rt = shared.runtime.lock().expect("runtime mutex poisoned");
                (
                    rt.browser.video_id.clone(),
                    rt.browser.url.clone(),
                    rt.browser.window_title.clone(),
                    rt.active.is_some(),
                )
            };

            let run_full_uia = !has_active || (tick_count % 10 == 0);
            let mut media = if run_full_uia {
                tokio::task::spawn_blocking(detect_browser_media)
                    .await
                    .unwrap_or_default()
            } else {
                let mut fast = tokio::task::spawn_blocking(detect_playback_fast)
                    .await
                    .unwrap_or_default();
                if fast.smtc_title != last_smtc_title {
                    fast = tokio::task::spawn_blocking(detect_browser_media)
                        .await
                        .unwrap_or_default();
                } else {
                    if fast.video_id.is_none() {
                        fast.video_id = prev_vid;
                    }
                    if fast.url.is_none() {
                        fast.url = prev_url;
                    }
                    if fast.window_title.is_empty() {
                        fast.window_title = prev_win_title;
                    }
                }
                fast
            };
            last_smtc_title = media.smtc_title.clone();
            if media.video_id.is_none() && media.smtc_title.is_none() && !run_full_uia {
                media = tokio::task::spawn_blocking(detect_browser_media)
                    .await
                    .unwrap_or_default();
            }

            let mut spawn_load: Option<(String, String)> = None;
            let mut spawn_resolve: Option<(String, String, u64)> = None;
            let mut speak_job: Option<(u64, String, usize, String, f32, f32, u64)> = None;
            let mut prefetch_jobs: Vec<(String, String, String, String, f32)> = Vec::new();
            let mut window_translate: Option<(String, String, String, Vec<String>, usize, usize)> = None;
            let mut should_stop_tts = false;
            let mut clear_audio_cache = false;
            let mut desired_browser_vol: f32 = 1.0;

            {
                let mut rt = shared.runtime.lock().expect("runtime mutex poisoned");
                let elapsed_ms = rt.last_tick.elapsed().as_millis() as u64;
                rt.last_tick = Instant::now();

                if let (Some(ref vid), Some(ref title)) = (&media.video_id, &media.smtc_title) {
                    if !title.trim().is_empty() {
                        rt.title_to_video_id.insert(title.clone(), vid.clone());
                    }
                }
                if let (Some(ref vid), Some(win_t)) = (&media.video_id, clean_youtube_title_from_media(&media)) {
                    if !win_t.trim().is_empty() {
                        rt.title_to_video_id.insert(win_t, vid.clone());
                    }
                }

                let lookup_title = clean_youtube_title_from_media(&media);
                let resolved_vid = media.video_id.clone().or_else(|| {
                    media
                        .smtc_title
                        .as_ref()
                        .and_then(|t| rt.title_to_video_id.get(t).cloned())
                        .or_else(|| {
                            lookup_title
                                .as_ref()
                                .and_then(|t| rt.title_to_video_id.get(t).cloned())
                        })
                });

                // Authoritative Play vs Pause: combine SMTC PlaybackStatus with live browser WASAPI
                // waveform peak so pressing Play activates subtitles immediately even if SMTC lags.
                let playing_now = if media.smtc_present {
                    media.is_playing || (media.audio_active && media.audio_peak > 0.003)
                } else {
                    media.audio_active
                };
                if media.position_ms > 0 {
                    let jumped_back = rt.last_smtc_pos_ms > 0
                        && media.position_ms.saturating_add(1500) < rt.last_smtc_pos_ms;
                    let jumped_forward = rt.last_smtc_pos_ms > 0
                        && media.position_ms > rt.last_smtc_pos_ms.saturating_add(6500);
                    if jumped_back || jumped_forward {
                        let new_pos = media.position_ms;
                        if let Some(ref mut a) = rt.active {
                            a.last_spoken_idx = a.segments.iter().rposition(|s| s.end_ms < new_pos);
                        }
                        should_stop_tts = true;
                    }
                    rt.last_smtc_pos_ms = media.position_ms;
                    rt.fallback_clock_ms = media.position_ms;
                } else if playing_now {
                    rt.fallback_clock_ms = rt.fallback_clock_ms.saturating_add(elapsed_ms);
                }

                rt.browser = media.clone();

                if rt.config.auto_detect_enabled {
                    if let Some(vid) = resolved_vid {
                        rt.yt_missing_since = None;
                        let target_lang = rt.config.target_lang.clone();
                        let desired_key = format!("{vid}:{target_lang}");
                        let in_cooldown = rt.failed_video_cooldown.as_ref().is_some_and(|(k, at)| {
                            k == &desired_key && at.elapsed() < Duration::from_secs(20)
                        });
                        let need_load = rt
                            .active
                            .as_ref()
                            .is_none_or(|a| a.video_id != vid || a.target_lang != target_lang)
                            && rt.loading_video_key.as_deref() != Some(&desired_key)
                            && !in_cooldown;

                        if need_load {
                            rt.loading_video_key = Some(desired_key);
                            rt.failed_video_cooldown = None;
                            rt.active = None;
                            rt.error = None;
                            rt.fallback_clock_ms = media.position_ms;
                            rt.last_smtc_pos_ms = media.position_ms;
                            rt.phase = format!("Phát hiện YouTube ({vid}) trên {} — đang tải phụ đề...", media.browser_name);
                            should_stop_tts = true;
                            clear_audio_cache = true;
                            spawn_load = Some((vid, target_lang));
                        } else if !playing_now {
                            let cur_pos = effective_pos_ms(&rt);
                            if rt.is_speaking {
                                should_stop_tts = true;
                                if let Some(ref mut a) = rt.active {
                                    // Rewind index so resuming replays the interrupted sentence cleanly
                                    a.last_spoken_idx = a.segments.iter().rposition(|s| s.end_ms < cur_pos);
                                }
                            }
                            if rt.active.is_some() {
                                rt.phase = "YouTube đang tạm dừng — tự động ngắt thuyết minh...".into();
                            }
                        } else if !rt.is_speaking && rt.config.voice_enabled {
                            let pos_ms = effective_pos_ms(&rt);
                            let rate = rt.config.speech_rate;
                            let duck = rt.config.duck_volume;
                            let next_seq = rt.speak_seq.wrapping_add(1);
                            if let Some(ref mut active) = rt.active {
                                if !active.already_target_lang {
                                    update_video_calibration(active, pos_ms, rate);
                                    let locked_rate = active.calibrated_rate;
                                    if let Some(dir) = next_playback_directive_fixed(
                                        &active.segments,
                                        pos_ms,
                                        active.last_spoken_idx,
                                        locked_rate,
                                        duck,
                                    ) {
                                        if let Some(seg) = active.segments.get(dir.segment_index) {
                                            if let Some(ref translated) = seg.text_translated {
                                                let win_ms = seg
                                                    .end_ms
                                                    .saturating_sub(pos_ms.max(seg.start_ms))
                                                    .max(700);
                                                active.last_spoken_idx = Some(dir.segment_index);
                                                active.spoken_seg_end_ms = Some(seg.end_ms);
                                                speak_job = Some((
                                                    next_seq,
                                                    active.video_id.clone(),
                                                    dir.segment_index,
                                                    translated.clone(),
                                                    locked_rate,
                                                    duck,
                                                    win_ms,
                                                ));
                                            }
                                        }
                                    }
                                }
                            }
                            if speak_job.is_some() {
                                rt.speak_seq = next_seq;
                                rt.is_speaking = true;
                                rt.speaking_started_at = Some(Instant::now());
                            }
                        } else if rt.is_speaking && rt.config.voice_enabled && playing_now {
                            if rt
                                .speaking_started_at
                                .is_some_and(|t| t.elapsed() > Duration::from_secs(35))
                            {
                                rt.is_speaking = false;
                                rt.speaking_started_at = None;
                                should_stop_tts = true;
                            }
                            let pos_ms = effective_pos_ms(&rt);
                            let rate = rt.config.speech_rate;
                            if let Some(ref mut active) = rt.active {
                                // Keep updating speech rate smoothly during the 30s calibration window
                                // without ever cutting the currently spoken sentence mid-phrase.
                                update_video_calibration(active, pos_ms, rate);
                            }
                        }

                        // Fixed constant browser audio volume during playback (no distracting up/down pumping!)
                        if playing_now
                            && rt.config.voice_enabled
                            && rt.active.as_ref().is_some_and(|a| !a.already_target_lang)
                        {
                            desired_browser_vol = rt.config.duck_volume.clamp(0.05, 1.0);
                        }

                        // Sliding-window lookahead translation & TTS audio prefetch (works even while speaking!)
                        if playing_now {
                            let pos_ms = effective_pos_ms(&rt);
                            let is_loading_vid = rt.loading_video_key.is_some();
                            let is_translating_win = if rt.translating_window {
                                if rt
                                    .translating_window_at
                                    .is_some_and(|t| t.elapsed() > Duration::from_secs(25))
                                {
                                    rt.translating_window = false;
                                    rt.translating_window_at = None;
                                    false
                                } else {
                                    true
                                }
                            } else {
                                false
                            };
                            if let Some(ref active) = rt.active {
                                if !active.already_target_lang {
                                    let cur_idx = active
                                        .segments
                                        .iter()
                                        .position(|s| s.end_ms >= pos_ms)
                                        .unwrap_or_else(|| active.last_spoken_idx.map_or(0, |i| i + 1));

                                    let voice_pref_now = rt.config.voice_pref.clone();
                                    let locked_rate = active.calibrated_rate;
                                    if rt.config.voice_enabled
                                        && !(voice_pref_now == "os_tts" && rt.piper_downloading)
                                    {
                                        let next_start = active.last_spoken_idx.map_or(cur_idx, |i| i + 1);
                                        for seg in active.segments.iter().skip(next_start).take(4) {
                                            if let Some(ref tr_text) = seg.text_translated {
                                                let key = format!("{}:{}:{}", active.video_id, active.target_lang, seg.id);
                                                if shared.tts.try_mark_prefetch_inflight(&key) {
                                                    prefetch_jobs.push((
                                                        key,
                                                        tr_text.clone(),
                                                        active.target_lang.clone(),
                                                        voice_pref_now.clone(),
                                                        locked_rate,
                                                    ));
                                                }
                                            }
                                        }
                                    }

                                    if !is_loading_vid && !is_translating_win {
                                        let win_end = (cur_idx + 14).min(active.segments.len());
                                        if let Some(rel) = active.segments[cur_idx..win_end]
                                            .iter()
                                            .position(|s| s.text_translated.is_none())
                                        {
                                            let u_start = cur_idx + rel;
                                            let u_end = (u_start + 10).min(active.segments.len());
                                            let slice_inputs: Vec<String> = active.segments[u_start..u_end]
                                                .iter()
                                                .map(|s| s.text_src.clone())
                                                .collect();
                                            window_translate = Some((
                                                active.video_id.clone(),
                                                active.source_lang.clone(),
                                                active.target_lang.clone(),
                                                slice_inputs,
                                                u_start,
                                                active.segments.len(),
                                            ));
                                        }
                                    }
                                }
                            }
                            if window_translate.is_some() {
                                rt.translating_window = true;
                                rt.translating_window_at = Some(Instant::now());
                            }
                        }
                    } else {
                        let local_active = rt
                            .active
                            .as_ref()
                            .is_some_and(|a| a.video_id.starts_with("local:"));
                        if !local_active && (rt.active.is_some() || rt.loading_video_key.is_some()) {
                            let switched_non_yt = media.smtc_present
                                && media
                                    .smtc_title
                                    .as_ref()
                                    .is_some_and(|t| !t.trim().is_empty() && !rt.title_to_video_id.contains_key(t));
                            let missing_elapsed = rt
                                .yt_missing_since
                                .get_or_insert_with(Instant::now)
                                .elapsed();
                            if switched_non_yt || missing_elapsed >= Duration::from_millis(2500) {
                                rt.active = None;
                                rt.loading_video_key = None;
                                rt.failed_video_cooldown = None;
                                rt.translating_window = false;
                                rt.translating_window_at = None;
                                rt.error = None;
                                rt.yt_missing_since = None;
                                should_stop_tts = true;
                                clear_audio_cache = true;
                            }
                        } else {
                            rt.yt_missing_since = None;
                        }

                        if local_active && !rt.is_speaking {
                            let pos_ms = rt.fallback_clock_ms;
                            let duck = rt.config.duck_volume;
                            let next_seq = rt.speak_seq.wrapping_add(1);
                            if let Some(ref mut active) = rt.active {
                                if !active.already_target_lang {
                                    let locked_rate = active.calibrated_rate;
                                    if let Some(dir) = next_playback_directive_fixed(
                                        &active.segments,
                                        pos_ms,
                                        active.last_spoken_idx,
                                        locked_rate,
                                        duck,
                                    ) {
                                        if let Some(seg) = active.segments.get(dir.segment_index) {
                                            if let Some(ref translated) = seg.text_translated {
                                                let win_ms = seg
                                                    .end_ms
                                                    .saturating_sub(pos_ms.max(seg.start_ms))
                                                    .max(700);
                                                active.last_spoken_idx = Some(dir.segment_index);
                                                active.spoken_seg_end_ms = Some(seg.end_ms);
                                                speak_job = Some((
                                                    next_seq,
                                                    active.video_id.clone(),
                                                    dir.segment_index,
                                                    translated.clone(),
                                                    locked_rate,
                                                    duck,
                                                    win_ms,
                                                ));
                                            }
                                        }
                                    }
                                }
                            }
                            if speak_job.is_some() {
                                rt.speak_seq = next_seq;
                                rt.is_speaking = true;
                            }
                        } else if media.detected {
                            if media_looks_like_youtube(&media) {
                                if let Some(cand_title) = lookup_title.clone() {
                                    let in_cooldown = rt
                                        .title_resolve_cooldown
                                        .get(&cand_title)
                                        .is_some_and(|at| at.elapsed() < Duration::from_secs(15));
                                    if !in_cooldown
                                        && rt.resolving_title_key.as_deref() != Some(cand_title.as_str())
                                    {
                                        rt.resolving_title_key = Some(cand_title.clone());
                                        spawn_resolve = Some((
                                            cand_title,
                                            media.smtc_artist.clone().unwrap_or_default(),
                                            media.duration_ms,
                                        ));
                                    }
                                    rt.phase = format!(
                                        "Đang nhận diện YouTube trên {}...",
                                        media.browser_name
                                    );
                                } else {
                                    rt.phase = "Mở một video YouTube để tự thuyết minh.".into();
                                }
                            } else {
                                rt.phase = "Mở một video YouTube để tự thuyết minh.".into();
                            }
                        } else {
                            rt.phase = "Đang chờ bạn mở video YouTube...".into();
                        }
                    }
                }
            }

            if (desired_browser_vol - last_duck_applied).abs() > 0.01 {
                last_duck_applied = desired_browser_vol;
                let _ = tokio::task::spawn_blocking(move || {
                    set_browser_ducking(desired_browser_vol);
                })
                .await;
            }

            if should_stop_tts {
                shared.tts.stop();
                shared.loopback.set_tts_speaking(false);
                if let Ok(mut rt) = shared.runtime.lock() {
                    rt.is_speaking = false;
                    rt.speaking_started_at = None;
                }
            }

            if clear_audio_cache {
                shared.tts.clear_cache();
            }

            if !prefetch_jobs.is_empty() {
                let tts_pf = shared.tts.clone();
                tauri::async_runtime::spawn(async move {
                    for (pf_key, pf_text, pf_lang, pf_vp, pf_rate) in prefetch_jobs {
                        tts_pf
                            .prefetch_segment(pf_key, pf_text, pf_lang, pf_vp, pf_rate)
                            .await;
                    }
                });
            }

            if let Some((w_vid, w_src, w_tgt, w_inputs, w_start, w_total)) = window_translate {
                let sh = shared.clone();
                tauri::async_runtime::spawn(async move {
                    translate_and_publish_inputs(&sh, &sh.translator, &w_vid, &w_src, &w_tgt, w_inputs, w_start, w_total).await;
                    if let Ok(mut rt) = sh.runtime.lock() {
                        rt.translating_window = false;
                        rt.translating_window_at = None;
                    }
                });
            }

            if let Some((r_title, r_channel, r_dur)) = spawn_resolve {
                spawn_youtube_metadata_resolver(shared.clone(), r_title, r_channel, r_dur);
            }

            if let Some((vid, target_lang)) = spawn_load {
                spawn_youtube_loader(shared.clone(), vid, target_lang);
            }

            if let Some((my_seq, vid, idx, text, rate, _duck, _win_ms)) = speak_job {
                let shared_tts = shared.clone();
                let (target_lang, voice_pref, piper_busy) = shared
                    .runtime
                    .lock()
                    .map(|r| {
                        (
                            r.config.target_lang.clone(),
                            r.config.voice_pref.clone(),
                            r.piper_downloading,
                        )
                    })
                    .unwrap_or_else(|_| ("en".into(), "auto".into(), false));
                if !(voice_pref == "os_tts" && piper_busy) {
                    let cache_key = format!("{vid}:{target_lang}:{idx}");
                    tauri::async_runtime::spawn(async move {
                        shared_tts.loopback.set_tts_speaking(true);
                        let res = shared_tts
                            .tts
                            .speak_hybrid(
                                &cache_key,
                                &text,
                                &target_lang,
                                &voice_pref,
                                rate,
                            )
                            .await;
                        shared_tts.loopback.set_tts_speaking(false);
                        let is_latest = shared_tts
                            .runtime
                            .lock()
                            .map(|r| r.speak_seq == my_seq)
                            .unwrap_or(false);
                        if is_latest {
                            if let Ok(mut rt) = shared_tts.runtime.lock() {
                                if rt.speak_seq == my_seq {
                                    rt.is_speaking = false;
                                    rt.speaking_started_at = None;
                                }
                            }
                        }
                        if let Err(ref e) = res {
                            log_daemon_line(&format!("speak_hybrid err idx={idx}: {e}"));
                            if e.contains("Offline") {
                                if let Ok(mut rt) = shared_tts.runtime.lock() {
                                    if !rt.piper_downloading {
                                        rt.error = Some(e.clone());
                                    }
                                }
                            }
                        }
                    });
                } else if let Ok(mut rt) = shared_tts.runtime.lock() {
                    if rt.speak_seq == my_seq {
                        rt.is_speaking = false;
                    }
                }
            }

            sync_overlay_placement(&app, &shared);

            let overlay_should_show = shared
                .runtime
                .lock()
                .map(|rt| should_show_overlay(&rt))
                .unwrap_or(false);
            if last_overlay_shown != Some(overlay_should_show) {
                last_overlay_shown = Some(overlay_should_show);
                sync_overlay_visibility(&app, &shared);
            }

            if last_emit.elapsed() >= Duration::from_millis(250) {
                last_emit = Instant::now();
                let snap = shared.snapshot();
                let summary = format!(
                    "det={} play={} vid={:?} desktop={} vvis={}({}) stage={} ov={} phase={}",
                    snap.browser.detected,
                    if snap.browser.smtc_present { snap.browser.is_playing } else { snap.browser.audio_active },
                    snap.browser.video_id,
                    snap.browser.on_current_desktop,
                    snap.browser.video_visible,
                    snap.browser.video_vis_debug,
                    snap.overlay_stage,
                    overlay_should_show,
                    snap.phase
                );
                if summary != last_logged_summary {
                    last_logged_summary = summary.clone();
                    log_daemon_line(&summary);
                }
                let _ = app.emit("autodub-status", snap);
            }
        }
    });
}

#[tauri::command]
fn open_donate_url(amount_usd: Option<u32>, state: State<'_, AppSharedState>) -> Result<(), String> {
    let url = match amount_usd.filter(|&a| a > 0 && a <= 500) {
        Some(amt) => format!(
            "https://www.paypal.com/cgi-bin/webscr?cmd=_xclick&business=admin%40d3s.one&item_name=Support+Auto+Dub+Translate&no_shipping=1&currency_code=USD&amount={amt}"
        ),
        None => "https://www.paypal.com/cgi-bin/webscr?cmd=_xclick&business=admin%40d3s.one&item_name=Support+Auto+Dub+Translate&no_shipping=1&currency_code=USD".to_string(),
    };
    state.track_event(
        "donate_click",
        BTreeMap::from([
            ("platform".to_string(), serde_json::json!("windows")),
            ("amount_usd".to_string(), serde_json::json!(amount_usd.unwrap_or(0))),
        ]),
    );
    autodub_native::open_external_url(&url)
}

#[tauri::command]
fn get_diagnostics_text(state: State<'_, AppSharedState>) -> String {
    let (target_lang, voice_pref, ui_lang, rate, opacity, browser_name) = state
        .runtime
        .lock()
        .map(|rt| {
            (
                rt.config.target_lang.clone(),
                rt.config.voice_pref.clone(),
                rt.config.ui_lang.clone(),
                rt.config.speech_rate,
                rt.config.overlay_opacity,
                rt.browser.browser_name.clone(),
            )
        })
        .unwrap_or_else(|_| ("en".into(), "auto".into(), "auto".into(), 1.2, 0.8, String::new()));

    format!(
        "Auto Dub Translate v{} | OS: {} ({}) | UI: {} | Target: {} | Voice: {} | Rate: {:.2}x | Opacity: {}% | Browser: {}",
        updater::current_app_version(),
        std::env::consts::OS,
        std::env::consts::ARCH,
        ui_lang,
        target_lang,
        voice_pref,
        rate,
        (opacity * 100.0).round() as i32,
        if browser_name.is_empty() { "none" } else { &browser_name }
    )
}

fn percent_encode_query(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            b' ' => out.push_str("%20"),
            _ => {
                use std::fmt::Write;
                let _ = write!(&mut out, "%{b:02X}");
            }
        }
    }
    out
}

#[tauri::command]
fn open_support_url(kind: String, state: State<'_, AppSharedState>) -> Result<(), String> {
    let diag = get_diagnostics_text(state.clone());
    let url = match kind.as_str() {
        "discussions" => "https://github.com/vozinpro/autodub/discussions".to_string(),
        "issue" => {
            let title = percent_encode_query("[Windows] Feedback / Bug Report");
            let body = percent_encode_query(&format!(
                "### Environment\n`{diag}`\n\n### Description\n(Describe what happened or what feature you want)\n"
            ));
            format!("https://github.com/vozinpro/autodub/issues/new?title={title}&body={body}")
        }
        _ => "https://github.com/vozinpro/autodub".to_string(),
    };
    state.track_event(
        "feature_used",
        BTreeMap::from([("feature_name".to_string(), serde_json::json!(format!("support_{kind}")))]),
    );
    autodub_native::open_external_url(&url)
}

#[tauri::command]
fn reset_overlay_position(app: AppHandle, state: State<'_, AppSharedState>) {
    if let Ok(mut rt) = state.runtime.lock() {
        rt.manual_overlay_offset = None;
    }
    sync_overlay_placement(&app, state.inner());
}

#[tauri::command]
async fn check_app_update(
    app: AppHandle,
    state: State<'_, AppSharedState>,
) -> Result<AutoDubStatusSnapshot, String> {
    if is_msix_packaged() {
        let _ = autodub_native::open_external_url("https://apps.microsoft.com/detail/9MZK9ZTVM624");
        if let Ok(mut rt) = state.runtime.lock() {
            rt.update_checking = false;
            rt.update_available = None;
            rt.update_status = Some("latest".to_string());
        }
        let snap = state.snapshot();
        let _ = app.emit("autodub-status", snap.clone());
        return Ok(snap);
    }
    {
        let mut rt = state.runtime.lock().expect("runtime mutex poisoned");
        rt.update_checking = true;
        rt.update_status = None;
    }
    let _ = app.emit("autodub-status", state.snapshot());

    let manifest_url = updater::default_update_manifest_url();
    match updater::check_for_update(&manifest_url).await {
        Ok(Some(avail)) => {
            let mut rt = state.runtime.lock().expect("runtime mutex poisoned");
            rt.update_checking = false;
            rt.update_available = Some(avail);
            rt.update_status = None;
        }
        Ok(None) => {
            let mut rt = state.runtime.lock().expect("runtime mutex poisoned");
            rt.update_checking = false;
            rt.update_available = None;
            rt.update_status = Some("latest".to_string());
        }
        Err(err) => {
            let mut rt = state.runtime.lock().expect("runtime mutex poisoned");
            rt.update_checking = false;
            rt.update_status = Some(format!("err:{err}"));
        }
    }
    let snap = state.snapshot();
    let _ = app.emit("autodub-status", snap.clone());
    Ok(snap)
}

#[tauri::command]
async fn install_app_update(
    app: AppHandle,
    state: State<'_, AppSharedState>,
) -> Result<(), String> {
    let maybe_upd = state
        .runtime
        .lock()
        .ok()
        .and_then(|r| r.update_available.clone());
    let Some(avail) = maybe_upd else {
        return Err("No update available".into());
    };
    {
        let mut rt = state.runtime.lock().expect("runtime mutex poisoned");
        rt.update_installing = true;
        rt.update_status = None;
    }
    let _ = app.emit("autodub-status", state.snapshot());

    let staged = match updater::download_verified_binary(&avail).await {
        Ok(p) => p,
        Err(e) => {
            if let Ok(mut rt) = state.runtime.lock() {
                rt.update_installing = false;
                rt.update_status = Some(format!("err:{e}"));
            }
            let _ = app.emit("autodub-status", state.snapshot());
            return Err(e);
        }
    };

    if let Err(e) = updater::spawn_windows_self_replace_and_restart(&staged) {
        if let Ok(mut rt) = state.runtime.lock() {
            rt.update_installing = false;
            rt.update_status = Some(format!("err:{e}"));
        }
        let _ = app.emit("autodub-status", state.snapshot());
        return Err(e);
    }

    state.tts.shutdown();
    if let Ok(mut guard) = state.instance_guard.lock() {
        guard.take();
    }
    app.exit(0);
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let Some(instance_guard) = acquire_single_instance(
        "Local\\AutoDubTranslate_SingleInstance_v1",
        Some("Auto Dub Translate"),
    ) else {
        return;
    };

    let persisted = load_persisted_settings();
    let initial_ui_lang = resolve_ui_lang(&persisted.config.ui_lang);
    let analytics_dir = config_file_path()
        .parent()
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let (analytics_client, is_first_run) =
        SharedAnalytics::new(&analytics_dir, std::env::consts::OS, env!("CARGO_PKG_VERSION"));
    analytics_client.update_user_props(
        Some(&persisted.config.target_lang),
        Some(&persisted.config.voice_pref),
        Some("free"),
    );
    let init_target_lang = persisted.config.target_lang.clone();
    let init_voice_pref = persisted.config.voice_pref.clone();
    let launch_ui_lang = initial_ui_lang.clone();
    let shared = AppSharedState {
        runtime: Arc::new(Mutex::new(DaemonRuntime::from_persisted(persisted))),
        translator: FreeTranslator::new(),
        local_llm: LocalLlmManager::new(),
        tts: NativeTtsPlayer::new(),
        stt: LocalSttEngine::new(),
        loopback: LoopbackFallbackMonitor::new(),
        hotkey_mgr: Arc::new(Mutex::new(None)),
        instance_guard: Arc::new(Mutex::new(Some(instance_guard))),
        analytics: Arc::new(analytics_client),
    };

    let shared_setup = shared.clone();
    let shared_events = shared.clone();
    tauri::Builder::default()
        .manage(shared)
        .setup(move |app| {
            shared_setup.track_event(
                "app_launch",
                BTreeMap::from([
                    ("is_first_run".to_string(), serde_json::json!(is_first_run)),
                    ("ui_lang".to_string(), serde_json::json!(launch_ui_lang)),
                    ("target_lang".to_string(), serde_json::json!(init_target_lang)),
                    ("voice_engine".to_string(), serde_json::json!(init_voice_pref)),
                ]),
            );
            let (lbl_toggle, lbl_overlay, lbl_show, lbl_quit) = match initial_ui_lang.as_str() {
                "vi" => ("Bật / Tắt thuyết minh", "Ẩn / Hiện phụ đề nổi", "Mở bảng điều khiển", "Thoát hoàn toàn"),
                "ja" => ("吹き替え オン/オフ", "字幕オーバーレイ表示切替", "コントロールパネルを開く", "終了"),
                "ko" => ("더빙 켜기 / 끄기", "자막 오버레이 토글", "제어판 열기", "완전 종료"),
                "zh-CN" | "zh-TW" => ("开启 / 关闭配音", "显示 / 隐藏浮动字幕", "打开控制面板", "完全退出"),
                _ => ("Toggle Auto Dub", "Toggle Floating Subtitles", "Open Control Panel", "Quit Completely"),
            };
            let toggle_item = MenuItem::with_id(app, "toggle", lbl_toggle, true, None::<&str>)?;
            let overlay_item = MenuItem::with_id(app, "toggle_overlay", lbl_overlay, true, None::<&str>)?;
            let show_item = MenuItem::with_id(app, "show", lbl_show, true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", lbl_quit, true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&toggle_item, &overlay_item, &show_item, &quit_item])?;

            let app_hotkey = app.handle().clone();
            let shared_hotkey = shared_setup.clone();
            let (hk_main, hk_voice, hk_sub, hk_opacity) = shared_setup
                .runtime
                .lock()
                .map(|r| {
                    (
                        r.config.hotkey.clone(),
                        r.config.hotkey_voice.clone(),
                        r.config.hotkey_sub.clone(),
                        r.config.hotkey_opacity.clone(),
                    )
                })
                .unwrap_or_else(|_| {
                    (
                        DEFAULT_HOTKEY.to_string(),
                        DEFAULT_VOICE_HOTKEY.to_string(),
                        DEFAULT_SUB_HOTKEY.to_string(),
                        DEFAULT_OPACITY_HOTKEY.to_string(),
                    )
                });
            let mgr = GlobalHotkeyManager::start(
                &hk_main,
                &hk_voice,
                &hk_sub,
                &hk_opacity,
                move |act| match act {
                    HotkeyAction::Main => toggle_auto_detect(&app_hotkey, &shared_hotkey),
                    HotkeyAction::Voice => toggle_voice_enabled(&app_hotkey, &shared_hotkey),
                    HotkeyAction::Sub => toggle_sub_overlay(&app_hotkey, &shared_hotkey),
                    HotkeyAction::OpacityUp => adjust_overlay_opacity(&app_hotkey, &shared_hotkey, 1),
                    HotkeyAction::OpacityDown => {
                        adjust_overlay_opacity(&app_hotkey, &shared_hotkey, -1)
                    }
                },
            );
            if let Ok(mut guard) = shared_setup.hotkey_mgr.lock() {
                *guard = Some(mgr);
            }

            let shared_tray = shared_setup.clone();
            let shared_overlay_menu = shared_setup.clone();
            let init_tray_texts = localized_tray_texts(&initial_ui_lang);
            if let Some(icon) = app.default_window_icon().cloned() {
                let _ = TrayIconBuilder::with_id(TRAY_ID)
                    .icon(icon)
                    .menu(&menu)
                    .tooltip(init_tray_texts.tooltip_init)
                    .on_menu_event(move |app, event| match event.id.as_ref() {
                        "toggle" => {
                            toggle_auto_detect(app, &shared_tray);
                        }
                        "toggle_overlay" => {
                            if let Ok(mut rt) = shared_overlay_menu.runtime.lock() {
                                rt.config.show_subtitle_overlay = !rt.config.show_subtitle_overlay;
                            }
                            shared_overlay_menu.persist_now();
                            sync_overlay_visibility(app, &shared_overlay_menu);
                            let _ = app.emit("autodub-status", shared_overlay_menu.snapshot());
                        }
                        "show" => {
                            if let Some(win) = app.get_webview_window("main") {
                                let _ = win.unminimize();
                                let _ = win.show();
                                let _ = win.set_focus();
                                #[cfg(target_os = "windows")]
                                if let Ok(hwnd) = win.hwnd() {
                                    autodub_native::show_window_native(hwnd.0 as isize);
                                }
                            }
                        }
                        "quit" => {
                            shared_tray.persist_now();
                            shared_tray.loopback.stop();
                            shared_tray.local_llm.shutdown();
                            shared_tray.tts.shutdown();
                            set_browser_ducking(1.0);
                            if let Ok(mut guard) = shared_tray.instance_guard.lock() {
                                guard.take();
                            }
                            app.exit(0);
                        }
                        _ => {}
                    })
                    .on_tray_icon_event(|tray, event| {
                        if let TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        } = event
                        {
                            if let Some(win) = tray.app_handle().get_webview_window("main") {
                                let _ = win.unminimize();
                                let _ = win.show();
                                let _ = win.set_focus();
                                #[cfg(target_os = "windows")]
                                if let Ok(hwnd) = win.hwnd() {
                                    autodub_native::show_window_native(hwnd.0 as isize);
                                }
                            }
                        }
                    })
                    .build(app);
            }

            if let Some(overlay) = app.get_webview_window("overlay") {
                let saved_pos = shared_setup
                    .runtime
                    .lock()
                    .ok()
                    .and_then(|r| r.overlay_pos);
                if let Some((x, y)) = saved_pos {
                    let _ = overlay.set_position(tauri::PhysicalPosition::new(x, y));
                } else if let Ok(Some(mon)) = overlay.current_monitor() {
                    let mon_size = mon.size();
                    let ov_size = overlay
                        .outer_size()
                        .unwrap_or(tauri::PhysicalSize::new(820, 140));
                    let x = ((mon_size.width as i32) - (ov_size.width as i32)) / 2;
                    let y = (mon_size.height as i32) - (ov_size.height as i32) - 76;
                    let _ = overlay.set_position(tauri::PhysicalPosition::new(x.max(0), y.max(0)));
                }
            }

            if std::env::args().any(|a| a == "--show") {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.unminimize();
                    let _ = win.show();
                    let _ = win.set_focus();
                }
            }

            start_background_daemon(app.handle().clone(), shared_setup.clone());
            Ok(())
        })
        .on_window_event(move |window, event| {
            match event {
                tauri::WindowEvent::CloseRequested { api, .. } => {
                    if window.label() == "main" || window.label() == "overlay" {
                        api.prevent_close();
                        let _ = window.hide();
                        #[cfg(target_os = "windows")]
                        if let Ok(hwnd) = window.hwnd() {
                            autodub_native::hide_window_native(hwnd.0 as isize);
                        }
                    }
                }
                tauri::WindowEvent::Moved(pos) => {
                    if window.label() == "overlay" {
                        let visible = window.is_visible().unwrap_or(false);
                        if visible {
                            if let Ok(mut rt) = shared_events.runtime.lock() {
                                let recent_auto = rt
                                    .last_auto_move_at
                                    .is_some_and(|t| t.elapsed() < Duration::from_millis(700));
                                if recent_auto {
                                    // Ignore asynchronous WM_MOVE triggered by our own auto placement.
                                } else if let Some((ax, ay, _, _)) = rt.last_auto_placement {
                                    if (pos.x - ax).abs() > 10 || (pos.y - ay).abs() > 10 {
                                        let scale = window.scale_factor().unwrap_or(1.0).clamp(1.0, 3.0);
                                        let cur_h = window
                                            .outer_size()
                                            .map(|s| s.height as i32)
                                            .unwrap_or((140.0 * scale).round() as i32);
                                        let base = rt
                                            .browser
                                            .video_rect
                                            .as_ref()
                                            .map(|r| compute_overlay_placement(r, cur_h, scale))
                                            .map(|(bx, by, _, _)| (bx, by))
                                            .unwrap_or((ax, ay));
                                        rt.manual_overlay_offset =
                                            Some((pos.x - base.0, pos.y - base.1));
                                    }
                                } else {
                                    rt.overlay_pos = Some((pos.x, pos.y));
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_supported_languages,
            get_auto_status,
            update_auto_config,
            set_overlay_quick_options,
            set_overlay_visible,
            set_overlay_opacity,
            stop_current_narration,
            load_caption_text,
            activate_local_captions,
            open_donate_url,
            get_diagnostics_text,
            open_support_url,
            reset_overlay_position,
            check_app_update,
            install_app_update
        ])
        .run(tauri::generate_context!())
        .expect("error while running Auto Dub Translate");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_micro_burst_streaming_ranges() {
        let ranges = build_streaming_ranges(30, 5);
        assert_eq!(ranges[0], (5, 11));
        assert_eq!(ranges[1], (11, 19));
        assert_eq!(ranges[2], (19, 30));
        assert_eq!(ranges[3], (0, 5));
    }

    #[test]
    fn persisted_settings_roundtrips_cleanly() {
        let mut s = PersistedSettings::default();
        s.config.target_lang = "ja".into();
        s.config.overlay_opacity = 0.45;
        s.overlay_pos = Some((320, 880));
        let json = serde_json::to_string(&s).expect("serialize");
        let parsed: PersistedSettings = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(parsed.config.target_lang, "ja");
        assert!((parsed.config.overlay_opacity - 0.45).abs() < 0.001);
        assert_eq!(parsed.overlay_pos, Some((320, 880)));
    }

    #[test]
    fn resolves_ui_lang_from_explicit_or_system() {
        assert_eq!(resolve_ui_lang("vi"), "vi");
        assert_eq!(resolve_ui_lang("ja"), "ja");
        assert_eq!(resolve_ui_lang("pt-BR"), "en");
        let auto = resolve_ui_lang("auto");
        assert!(!auto.is_empty());
    }

    #[test]
    fn provides_localized_tray_ready_toast_and_80pct_default() {
        assert!((default_overlay_opacity() - 0.80).abs() < 0.001);
        let vi = localized_tray_texts("vi");
        assert_eq!(
            vi.toast_ready_body,
            "Auto dub đã sẵn sàng, hãy mở youtube để trải nghiệm!"
        );
        let en = localized_tray_texts("en");
        assert!(en.toast_ready_body.contains("YouTube"));
    }

    #[test]
    fn strips_utf8_bom_when_parsing_settings() {
        let bom_json = "\u{FEFF}{\"config\":{\"autoDetectEnabled\":true,\"voiceEnabled\":true,\"showSubtitleOverlay\":true,\"overlayOpacity\":1.0,\"loopbackFallbackEnabled\":false,\"targetLang\":\"vi\",\"speechRate\":1.2,\"duckVolume\":0.2,\"hotkey\":\"Alt+V\",\"voicePref\":\"os_tts\",\"uiLang\":\"auto\"},\"overlayPos\":null}";
        let parsed: PersistedSettings =
            serde_json::from_str(bom_json.trim_start_matches('\u{FEFF}')).expect("parse BOM JSON");
        assert_eq!(parsed.config.target_lang, "vi");
        assert_eq!(parsed.config.voice_pref, "os_tts");
        assert_eq!(parsed.config.hotkey_opacity, DEFAULT_OPACITY_HOTKEY);
        assert!((parsed.config.speech_rate - 1.2).abs() < 0.001);
    }

    #[test]
    fn steps_overlay_opacity_cleanly() {
        assert!((step_overlay_opacity(0.78, 1) - 0.80).abs() < 0.001);
        assert!((step_overlay_opacity(0.78, -1) - 0.70).abs() < 0.001);
        assert!((step_overlay_opacity(0.70, 1) - 0.80).abs() < 0.001);
        assert!((step_overlay_opacity(0.70, -1) - 0.60).abs() < 0.001);
        assert!((step_overlay_opacity(1.0, 1) - 1.0).abs() < 0.001);
        assert!((step_overlay_opacity(0.0, -1) - 0.0).abs() < 0.001);
    }

    #[test]
    fn places_overlay_inside_windowed_video_and_fullscreen() {
        let normal = VideoViewportRect {
            left: 24,
            top: 130,
            right: 1084,
            bottom: 726,
            monitor_left: 0,
            monitor_top: 0,
            monitor_right: 1920,
            monitor_bottom: 1200,
            work_left: 0,
            work_top: 0,
            work_right: 1920,
            work_bottom: 1152,
            is_fullscreen: false,
            from_player: true,
        };
        let (x, y, w, h) = compute_overlay_placement(&normal, 140, 1.0);
        assert_eq!(w, 680);
        assert_eq!(h, 140);
        assert_eq!(x, 554 - 340);
        // Inside bottom of video above YouTube's control bar (726 - 140 - 44 = 542).
        assert_eq!(y, 542);
        assert!(x >= normal.left && x + w <= normal.right);
        assert!(y >= normal.top && y + h <= normal.bottom);

        // Narrow side-by-side window must never spill horizontally outside the video.
        let narrow = VideoViewportRect {
            left: 960,
            top: 120,
            right: 1360,
            bottom: 520,
            ..normal.clone()
        };
        let (nx, ny, nw, nh) = compute_overlay_placement(&narrow, 140, 1.0);
        assert!(nx >= narrow.left && nx + nw <= narrow.right);
        assert!(ny >= narrow.top && ny + nh <= narrow.bottom);

        // 125% DPI fullscreen matches physical coordinates cleanly above controls.
        let fs = VideoViewportRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1200,
            is_fullscreen: true,
            ..normal.clone()
        };
        let (fx, fy, fw, fh) = compute_overlay_placement(&fs, 175, 1.25);
        assert_eq!(fw, 875);
        assert_eq!(fh, 175);
        assert_eq!(fx, 1920 / 2 - 875 / 2);
        assert_eq!(fy, 1200 - 175 - 68);
    }

    #[test]
    fn shows_overlay_immediately_while_fetching_sub_and_preparing_voice() {
        let mut rt = DaemonRuntime::from_persisted(PersistedSettings::default());
        rt.config.auto_detect_enabled = true;
        rt.config.show_subtitle_overlay = true;
        rt.browser.on_current_desktop = true;
        rt.browser.video_visible = true;
        rt.browser.smtc_present = true;
        rt.browser.is_playing = true;
        rt.loading_video_key = Some("abc123:vi".into());
        assert!(should_show_overlay(&rt));

        // Hidden when video itself is occluded or minimized.
        rt.browser.video_visible = false;
        assert!(!should_show_overlay(&rt));
    }

    #[test]
    fn auto_updater_waits_when_playing_or_speaking_and_checks_every_20_mins() {
        assert_eq!(AUTO_UPDATE_CHECK_INTERVAL, Duration::from_secs(1200));
        let mut rt = DaemonRuntime::from_persisted(PersistedSettings::default());
        assert!(can_apply_auto_update_now(&rt));
        rt.browser.is_playing = true;
        assert!(!can_apply_auto_update_now(&rt));
        rt.browser.is_playing = false;
        rt.is_speaking = true;
        assert!(!can_apply_auto_update_now(&rt));
        rt.is_speaking = false;
        rt.update_installing = true;
        assert!(!can_apply_auto_update_now(&rt));
    }

    #[test]
    fn extracts_youtube_title_for_metadata_resolution_fallback() {
        let mut media = DetectedBrowserMedia::default();
        media.detected = true;
        media.browser_name = "browser.exe".into();
        media.window_title = "How to Learn Rust in 10 Minutes - YouTube - Cốc Cốc".into();
        assert!(media_looks_like_youtube(&media));
        assert_eq!(
            clean_youtube_title_from_media(&media).as_deref(),
            Some("How to Learn Rust in 10 Minutes")
        );

        media.smtc_title = Some("How to Learn Rust in 10 Minutes".into());
        assert_eq!(
            clean_youtube_title_from_media(&media).as_deref(),
            Some("How to Learn Rust in 10 Minutes")
        );

        media.smtc_title = Some("Cốc Cốc".into());
        assert_eq!(
            clean_youtube_title_from_media(&media).as_deref(),
            Some("How to Learn Rust in 10 Minutes")
        );
    }
}
