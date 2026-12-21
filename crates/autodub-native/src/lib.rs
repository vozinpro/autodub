pub mod edge_neural_tts;
pub mod hotkey;
pub mod local_llm;
pub mod loopback_vad;
pub mod piper_tts;
pub mod stt_onnx;
pub mod tts_engine;
#[cfg(target_os = "windows")]
pub mod windows_monitor;

use serde::{Deserialize, Serialize};

/// Screen coordinates of the active YouTube player viewport and its host monitor.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct VideoViewportRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub monitor_left: i32,
    pub monitor_top: i32,
    pub monitor_right: i32,
    pub monitor_bottom: i32,
    pub work_left: i32,
    pub work_top: i32,
    pub work_right: i32,
    pub work_bottom: i32,
    pub is_fullscreen: bool,
    pub from_player: bool,
}

/// Snapshot of browser / YouTube state detected automatically from the OS without extensions.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DetectedBrowserMedia {
    pub detected: bool,
    pub browser_name: String,
    pub window_title: String,
    pub url: Option<String>,
    pub video_id: Option<String>,
    pub smtc_present: bool,
    pub smtc_title: Option<String>,
    #[serde(default)]
    pub smtc_artist: Option<String>,
    pub is_playing: bool,
    pub audio_active: bool,
    pub audio_peak: f32,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub on_current_desktop: bool,
    #[serde(default)]
    pub video_visible: bool,
    #[serde(default)]
    pub video_vis_debug: String,
    #[serde(default)]
    pub video_rect: Option<VideoViewportRect>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LoopbackMonitorStatus {
    pub running: bool,
    pub rms_level: f32,
    pub speech_active: bool,
    pub captured_segments: u64,
    pub stt_installed: bool,
    pub note: String,
}

#[cfg(target_os = "windows")]
pub use windows_monitor::{
    acquire_single_instance, attach_worker_to_kill_job, detect_browser_media, detect_playback_fast,
    detect_system_locale, hide_window_native, is_pid_alive, open_external_url,
    restore_excluded_worker_volume, set_browser_ducking, set_excluded_worker_pid,
    show_system_toast, show_window_native, sync_overlay_to_active_browser_desktop,
    SingleInstanceGuard, WorkerJobGuard,
};

#[cfg(not(target_os = "windows"))]
pub fn detect_browser_media() -> DetectedBrowserMedia {
    DetectedBrowserMedia::default()
}

#[cfg(not(target_os = "windows"))]
pub fn detect_playback_fast() -> DetectedBrowserMedia {
    DetectedBrowserMedia::default()
}

#[cfg(not(target_os = "windows"))]
pub fn set_browser_ducking(_target_volume: f32) {}

#[cfg(not(target_os = "windows"))]
pub fn restore_excluded_worker_volume() {}

#[cfg(not(target_os = "windows"))]
pub fn detect_system_locale() -> String {
    "en-US".to_string()
}

#[cfg(not(target_os = "windows"))]
pub fn set_excluded_worker_pid(_pid: u32) {}

#[cfg(not(target_os = "windows"))]
pub fn open_external_url(_url: &str) -> Result<(), String> {
    Err("Unsupported platform".to_string())
}

#[cfg(not(target_os = "windows"))]
pub fn show_system_toast(
    _app_id: &str,
    _app_name: &str,
    _icon_path: Option<&std::path::Path>,
    _title: &str,
    _body: &str,
) -> Result<(), String> {
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn sync_overlay_to_active_browser_desktop(_overlay_hwnd_raw: isize) {}

#[cfg(not(target_os = "windows"))]
pub fn hide_window_native(_hwnd_raw: isize) {}

#[cfg(not(target_os = "windows"))]
pub fn show_window_native(_hwnd_raw: isize) {}

#[cfg(not(target_os = "windows"))]
pub struct SingleInstanceGuard;

#[cfg(not(target_os = "windows"))]
pub fn acquire_single_instance(
    _mutex_name: &str,
    _existing_window_title: Option<&str>,
) -> Option<SingleInstanceGuard> {
    Some(SingleInstanceGuard)
}

#[cfg(not(target_os = "windows"))]
pub struct WorkerJobGuard;

#[cfg(not(target_os = "windows"))]
pub fn attach_worker_to_kill_job(_raw_process_handle: usize) -> Option<WorkerJobGuard> {
    None
}

#[cfg(not(target_os = "windows"))]
pub fn is_pid_alive(_pid: u32) -> bool {
    false
}
