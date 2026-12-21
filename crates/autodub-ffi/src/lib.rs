use std::collections::BTreeMap;
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::path::PathBuf;
use std::sync::OnceLock;

use autodub_core::{
    analytics::{parse_params_json, send_ga4_event, SharedAnalytics},
    calibrate_video_speech_rate, clean_cue_text, merge_cues, next_playback_directive_fixed,
    parse_caption_body, text_matches_language_script,
    youtube::{extract_video_id, fetch_youtube_captions, resolve_video_id_by_metadata},
    DubCacheKey, FreeTranslator, MergedSegment, OriginalAudioDetection, TranslatorEngine,
    SUPPORTED_LANGUAGES,
};
use serde::Serialize;

static TOKIO_RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
static TRANSLATOR: OnceLock<FreeTranslator> = OnceLock::new();
static ANALYTICS: OnceLock<SharedAnalytics> = OnceLock::new();

fn rt() -> &'static tokio::runtime::Runtime {
    TOKIO_RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("tokio FFI runtime init")
    })
}

fn translator() -> &'static FreeTranslator {
    TRANSLATOR.get_or_init(FreeTranslator::new)
}

unsafe fn cstr_to_string(ptr: *const c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    CStr::from_ptr(ptr).to_string_lossy().into_owned()
}

fn to_c_ptr(s: &str) -> *mut c_char {
    let clean = s.replace('\0', "");
    CString::new(clean)
        .unwrap_or_else(|_| CString::new("").unwrap())
        .into_raw()
}

fn err_json(msg: &str) -> *mut c_char {
    #[derive(Serialize)]
    struct ErrResp<'a> {
        ok: bool,
        error: &'a str,
    }
    let json = serde_json::to_string(&ErrResp {
        ok: false,
        error: msg,
    })
    .unwrap_or_else(|_| "{\"ok\":false,\"error\":\"json\"}".to_string());
    to_c_ptr(&json)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FfiSession {
    video_id: String,
    title: String,
    source_lang: String,
    target_lang: String,
    already_target_lang: bool,
    segments: Vec<MergedSegment>,
    audio_detection: Option<OriginalAudioDetection>,
    cache_key: DubCacheKey,
    initial_rate: f32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SessionResp {
    ok: bool,
    session: FfiSession,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TranslateResp {
    ok: bool,
    lines: Vec<String>,
}

/// Frees any string returned by `autodub_*` FFI calls. Safe to call with NULL.
#[no_mangle]
pub unsafe extern "C" fn autodub_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        drop(CString::from_raw(ptr));
    }
}

/// Returns crate semantic version string. Caller must free with `autodub_free_string`.
#[no_mangle]
pub extern "C" fn autodub_version() -> *mut c_char {
    to_c_ptr(env!("CARGO_PKG_VERSION"))
}

/// Returns JSON array of supported dub languages. Caller must free with `autodub_free_string`.
#[no_mangle]
pub extern "C" fn autodub_supported_languages_json() -> *mut c_char {
    let json = serde_json::to_string(SUPPORTED_LANGUAGES).unwrap_or_else(|_| "[]".to_string());
    to_c_ptr(&json)
}

/// Extracts YouTube video ID from any YouTube URL/share link, or returns empty string if invalid.
/// Caller must free with `autodub_free_string`.
#[no_mangle]
pub unsafe extern "C" fn autodub_extract_video_id(url: *const c_char) -> *mut c_char {
    let input = cstr_to_string(url);
    to_c_ptr(extract_video_id(&input).as_deref().unwrap_or(""))
}

/// Resolves a YouTube video ID automatically from media metadata (title + channel + duration).
/// Returns video ID or empty string `""` if no confident match was found. Caller must free.
#[no_mangle]
pub unsafe extern "C" fn autodub_resolve_video_id_by_metadata(
    title: *const c_char,
    channel: *const c_char,
    duration_ms: u64,
) -> *mut c_char {
    let t = cstr_to_string(title);
    let ch = cstr_to_string(channel);
    match rt().block_on(resolve_video_id_by_metadata(&t, &ch, duration_ms)) {
        Ok(Some(vid)) => to_c_ptr(&vid),
        _ => to_c_ptr(""),
    }
}

/// Fetches YouTube captions, detects same-language audio/captions, merges cues, and returns JSON.
/// Caller must free with `autodub_free_string`.
#[no_mangle]
pub unsafe extern "C" fn autodub_load_video_session_json(
    video_id_or_url: *const c_char,
    target_lang: *const c_char,
    base_rate: f32,
) -> *mut c_char {
    let raw = cstr_to_string(video_id_or_url);
    let vid = extract_video_id(&raw).unwrap_or(raw);
    let target = cstr_to_string(target_lang);
    let target = if target.trim().is_empty() {
        "en".to_string()
    } else {
        target
    };
    let rate = if base_rate.is_finite() {
        base_rate.clamp(0.75, 2.0)
    } else {
        1.2
    };

    let fetched = match rt().block_on(fetch_youtube_captions(&vid, &target)) {
        Ok(f) => f,
        Err(e) => return err_json(&e.to_string()),
    };

    let cues = match parse_caption_body(&fetched.raw_text) {
        Ok(c) => c,
        Err(e) => return err_json(&e.to_string()),
    };

    let sample: String = cues
        .iter()
        .take(5)
        .map(|c| c.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let same_script = text_matches_language_script(&sample, &target);
    let cap_same = !fetched.language_code.is_empty()
        && autodub_core::matches_language(&fetched.language_code, &target);
    let orig_same = !fetched.audio_detection.lang.is_empty()
        && fetched.audio_detection.lang != "unknown"
        && autodub_core::matches_language(&fetched.audio_detection.lang, &target);
    let already_target = fetched.already_target_lang || same_script || cap_same || orig_same;

    let segments = merge_cues(&cues, already_target);
    let cache_key = DubCacheKey::new("youtube", &fetched.video_id, &target, Some("native"));

    let resp = SessionResp {
        ok: true,
        session: FfiSession {
            video_id: fetched.video_id,
            title: fetched.title,
            source_lang: fetched.language_code,
            target_lang: target,
            already_target_lang: already_target,
            segments,
            audio_detection: Some(fetched.audio_detection),
            cache_key,
            initial_rate: rate,
        },
    };
    match serde_json::to_string(&resp) {
        Ok(j) => to_c_ptr(&j),
        Err(e) => err_json(&e.to_string()),
    }
}

/// Translates a JSON string array `["hello", ...]` from `src_lang` to `target_lang`.
/// Returns `{ "ok": true, "lines": [...] }`. Caller must free with `autodub_free_string`.
#[no_mangle]
pub unsafe extern "C" fn autodub_translate_batch_json(
    inputs_json: *const c_char,
    src_lang: *const c_char,
    target_lang: *const c_char,
) -> *mut c_char {
    let raw_inputs = cstr_to_string(inputs_json);
    let inputs: Vec<String> = match serde_json::from_str(&raw_inputs) {
        Ok(v) => v,
        Err(e) => return err_json(&format!("Invalid inputs JSON: {e}")),
    };
    let src = cstr_to_string(src_lang);
    let tgt = cstr_to_string(target_lang);
    let src_ref = if src.trim().is_empty() { "auto" } else { src.as_str() };
    let tgt_ref = if tgt.trim().is_empty() { "en" } else { tgt.as_str() };

    match rt().block_on(translator().translate_batch(&inputs, src_ref, tgt_ref)) {
        Ok(lines) => {
            let cleaned: Vec<String> = lines.into_iter().map(|l| clean_cue_text(&l)).collect();
            let json = serde_json::to_string(&TranslateResp { ok: true, lines: cleaned })
                .unwrap_or_else(|_| "{\"ok\":false,\"error\":\"serialize\"}".to_string());
            to_c_ptr(&json)
        }
        Err(e) => err_json(&e.to_string()),
    }
}

/// Calculates a steady per-video dubbing speech rate over the first 30s of translated segments.
#[no_mangle]
pub unsafe extern "C" fn autodub_calibrate_rate(
    segments_json: *const c_char,
    anchor_ms: u64,
    target_lang: *const c_char,
    base_rate: f32,
) -> f32 {
    let raw = cstr_to_string(segments_json);
    let Ok(segments) = serde_json::from_str::<Vec<MergedSegment>>(&raw) else {
        return base_rate.clamp(0.75, 1.8);
    };
    let lang = cstr_to_string(target_lang);
    calibrate_video_speech_rate(&segments, anchor_ms, &lang, base_rate)
}

/// Returns JSON `PlaybackDirective` for the current position, or empty string `""` if none due.
/// Pass `last_spoken_idx < 0` if nothing has been spoken yet. Caller must free with `autodub_free_string`.
#[no_mangle]
pub unsafe extern "C" fn autodub_next_directive_json(
    segments_json: *const c_char,
    pos_ms: u64,
    last_spoken_idx: i64,
    fixed_rate: f32,
    duck_volume: f32,
) -> *mut c_char {
    let raw = cstr_to_string(segments_json);
    let Ok(segments) = serde_json::from_str::<Vec<MergedSegment>>(&raw) else {
        return to_c_ptr("");
    };
    let last_idx = if last_spoken_idx >= 0 {
        Some(last_spoken_idx as usize)
    } else {
        None
    };
    match next_playback_directive_fixed(&segments, pos_ms, last_idx, fixed_rate, duck_volume) {
        Some(dir) => to_c_ptr(&serde_json::to_string(&dir).unwrap_or_default()),
        None => to_c_ptr(""),
    }
}

/// Initializes persistent anonymous GA4 analytics inside `storage_dir`, updates user props,
/// emits `app_launch`, and returns the persistent `client_id`. Caller must free with `autodub_free_string`.
#[no_mangle]
pub unsafe extern "C" fn autodub_analytics_init(
    storage_dir: *const c_char,
    platform: *const c_char,
    app_version: *const c_char,
    target_lang: *const c_char,
    voice_engine: *const c_char,
) -> *mut c_char {
    let dir_str = cstr_to_string(storage_dir);
    let dir = if dir_str.trim().is_empty() {
        std::env::temp_dir().join("AutoDubTranslate")
    } else {
        PathBuf::from(dir_str)
    };
    let plat = cstr_to_string(platform);
    let ver = cstr_to_string(app_version);
    let lang = cstr_to_string(target_lang);
    let voice = cstr_to_string(voice_engine);

    let mut is_first_run = false;
    let analytics = ANALYTICS.get_or_init(|| {
        let (a, first) = SharedAnalytics::new(
            &dir,
            if plat.trim().is_empty() { "mobile" } else { plat.trim() },
            if ver.trim().is_empty() { env!("CARGO_PKG_VERSION") } else { ver.trim() },
        );
        is_first_run = first;
        a
    });
    analytics.update_user_props(
        Some(lang.as_str()),
        Some(voice.as_str()),
        None,
    );

    if let Some(cfg) = analytics.snapshot() {
        let mut params = BTreeMap::new();
        params.insert("is_first_run".into(), serde_json::json!(is_first_run));
        rt().spawn(async move {
            let _ = send_ga4_event(&cfg, "app_launch", &params).await;
        });
    }

    to_c_ptr(&analytics.client_id())
}

/// Updates analytics user properties (`target_lang`, `voice_engine`, `plan_tier`). Pass "" to keep unchanged.
#[no_mangle]
pub unsafe extern "C" fn autodub_analytics_set_user_props(
    target_lang: *const c_char,
    voice_engine: *const c_char,
    plan_tier: *const c_char,
) {
    if let Some(analytics) = ANALYTICS.get() {
        let lang = cstr_to_string(target_lang);
        let voice = cstr_to_string(voice_engine);
        let plan = cstr_to_string(plan_tier);
        analytics.update_user_props(Some(&lang), Some(&voice), Some(&plan));
    }
}

/// Fires a non-blocking GA4 analytics event (`event_name` + optional JSON object `params_json`).
#[no_mangle]
pub unsafe extern "C" fn autodub_analytics_track(
    event_name: *const c_char,
    params_json: *const c_char,
) {
    let Some(analytics) = ANALYTICS.get() else {
        return;
    };
    let name = cstr_to_string(event_name);
    if name.trim().is_empty() {
        return;
    }
    let params = parse_params_json(&cstr_to_string(params_json));
    if let Some(cfg) = analytics.snapshot() {
        rt().spawn(async move {
            let _ = send_ga4_event(&cfg, &name, &params).await;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffi_extract_and_directive_roundtrip() {
        unsafe {
            let url = CString::new("https://youtu.be/dQw4w9WgXcQ?t=12").unwrap();
            let vid_ptr = autodub_extract_video_id(url.as_ptr());
            let vid = CStr::from_ptr(vid_ptr).to_string_lossy().into_owned();
            assert_eq!(vid, "dQw4w9WgXcQ");
            autodub_free_string(vid_ptr);

            let segs = vec![MergedSegment {
                id: 0,
                start_ms: 1000,
                end_ms: 4000,
                text_src: "Hello world".into(),
                text_translated: Some("Xin chào thế giới".into()),
                speaker_id: None,
            }];
            let segs_c = CString::new(serde_json::to_string(&segs).unwrap()).unwrap();
            let dir_ptr = autodub_next_directive_json(segs_c.as_ptr(), 1200, -1, 1.2, 0.2);
            let dir_str = CStr::from_ptr(dir_ptr).to_string_lossy().into_owned();
            assert!(dir_str.contains("\"segmentIndex\":0"));
            assert!(dir_str.contains("\"speechRate\":"));
            autodub_free_string(dir_ptr);

            // Also verify Kotlin-shaped JSON (omitting optional speakerId) deserializes cleanly.
            let kotlin_json = CString::new(r#"[{"id":0,"startMs":1000,"endMs":4000,"textSrc":"Hello","textTranslated":"Xin chào"}]"#).unwrap();
            let dir_ptr2 = autodub_next_directive_json(kotlin_json.as_ptr(), 1200, -1, 1.2, 0.2);
            let dir_str2 = CStr::from_ptr(dir_ptr2).to_string_lossy().into_owned();
            assert!(dir_str2.contains("\"segmentIndex\":0"));
            autodub_free_string(dir_ptr2);
        }
    }
}
