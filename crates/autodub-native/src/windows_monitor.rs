use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use windows::core::{w, Interface, BOOL, BSTR, GUID, HSTRING};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HWND, LPARAM, RECT, TRUE,
};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::{
    eConsole, eRender, IAudioSessionControl, IAudioSessionControl2, IAudioSessionManager2,
    IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows::Win32::System::Threading::{
    CreateMutexW, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationCondition, IUIAutomationValuePattern, TreeScope_Descendants,
    UIA_AutomationIdPropertyId, UIA_ControlTypePropertyId, UIA_DocumentControlTypeId,
    UIA_EditControlTypeId, UIA_ValuePatternId,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_WRITE,
    REG_OPTION_NON_VOLATILE, REG_SZ,
};
use windows::Win32::UI::Shell::{
    IVirtualDesktopManager, SetCurrentProcessExplicitAppUserModelID, ShellExecuteW,
    VirtualDesktopManager,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowW, GetClassNameW, GetForegroundWindow, GetWindow, GetWindowLongW,
    GetWindowRect, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
    IsWindowVisible, SetForegroundWindow, ShowWindow, GWL_EXSTYLE, GW_HWNDPREV, SW_HIDE,
    SW_RESTORE, SW_SHOW, SW_SHOWNORMAL, WS_EX_TRANSPARENT,
};

use autodub_core::youtube::extract_video_id;

use crate::{DetectedBrowserMedia, VideoViewportRect};

const KNOWN_BROWSER_EXES: &[&str] = &[
    "msedge.exe",
    "msedgebeta.exe",
    "msedgecanary.exe",
    "msedgedev.exe",
    "chrome.exe",
    "chrome_beta.exe",
    "chromium.exe",
    "ungoogled-chromium.exe",
    "thorium.exe",
    "brave.exe",
    "opera.exe",
    "operagx.exe",
    "firefox.exe",
    "librewolf.exe",
    "waterfox.exe",
    "floorp.exe",
    "zen.exe",
    "vivaldi.exe",
    "arc.exe",
    "whale.exe",
    "browser.exe",
    "coccoc.exe",
    "yandex.exe",
    "maxthon.exe",
    "centbrowser.exe",
    "iridium.exe",
    "slimjet.exe",
    "palemoon.exe",
    "basilisk.exe",
    "seamonkey.exe",
    "tor.exe",
    "duckduckgo.exe",
];

const EXCLUDED_NON_BROWSER_EXES: &[&str] = &[
    "autodub.exe",
    "autodubtranslate.exe",
    "msedgewebview2.exe",
    "explorer.exe",
    "code.exe",
    "cursor.exe",
    "antigravity.exe",
    "devenv.exe",
    "discord.exe",
    "slack.exe",
    "teams.exe",
    "ms-teams.exe",
    "spotify.exe",
    "itunes.exe",
    "vlc.exe",
    "mpc-hc64.exe",
    "mpc-hc.exe",
    "potplayermini64.exe",
    "potplayermini.exe",
    "steamwebhelper.exe",
    "obs64.exe",
    "windowsterminal.exe",
    "powershell.exe",
    "cmd.exe",
    "notepad.exe",
    "notion.exe",
    "obsidian.exe",
];

fn is_excluded_non_browser_exe(exe: &str) -> bool {
    let lc = exe.trim().to_lowercase();
    EXCLUDED_NON_BROWSER_EXES.contains(&lc.as_str()) || lc.starts_with("autodub")
}

fn is_known_browser_exe(exe: &str) -> bool {
    let lc = exe.trim().to_lowercase();
    KNOWN_BROWSER_EXES.contains(&lc.as_str())
}

fn is_browser_window_candidate(exe: &str, class_name: &str, title: &str) -> bool {
    if title.trim().is_empty() || is_excluded_non_browser_exe(exe) {
        return false;
    }
    if is_known_browser_exe(exe) {
        return true;
    }
    if class_name.starts_with("Chrome_WidgetWin_") || class_name == "MozillaWindowClass" {
        return true;
    }
    title.to_lowercase().contains("youtube")
}

fn exe_stem(exe: &str) -> &str {
    exe.trim().strip_suffix(".exe").unwrap_or(exe.trim())
}

fn is_excluded_smtc_app(app: &str, title: &str) -> bool {
    let app_lc = app.to_lowercase();
    let title_lc = title.to_lowercase();
    if app_lc.contains("youtube") || title_lc.contains("youtube") {
        return app_lc.contains("autodub");
    }
    const EXCLUDED_APPS: &[&str] = &[
        "autodub",
        "spotify",
        "applemusic",
        "itunes",
        "foobar",
        "aimp",
        "musicbee",
        "winamp",
        "tidal",
        "deezer",
        "vlc",
        "potplayer",
        "mpc-hc",
        "kmplayer",
        "discord",
        "teams",
        "zoom",
    ];
    EXCLUDED_APPS.iter().any(|p| app_lc.contains(p))
}

fn is_smtc_session_candidate(
    app: &str,
    title: &str,
    duration_ms: u64,
    browser_exes: &[String],
    browser_titles: &[String],
    last_exe: Option<&str>,
) -> bool {
    if is_excluded_smtc_app(app, title) {
        return false;
    }
    let app_lc = app.to_lowercase();
    const KEYWORDS: &[&str] = &[
        "youtube",
        "edge",
        "chrome",
        "chromium",
        "firefox",
        "mozilla",
        "brave",
        "opera",
        "coccoc",
        "browser",
        "vivaldi",
        "arc",
        "whale",
        "yandex",
        "zen",
        "floorp",
        "waterfox",
        "librewolf",
        "thorium",
        "maxthon",
        "duckduckgo",
        "tor",
        "safari",
    ];
    if KEYWORDS.iter().any(|kw| app_lc.contains(kw)) {
        return true;
    }
    if browser_exes.iter().any(|exe| {
        let stem = exe_stem(exe).to_lowercase();
        stem.len() >= 3 && app_lc.contains(&stem)
    }) {
        return true;
    }
    if let Some(le) = last_exe {
        let stem = exe_stem(le).to_lowercase();
        if stem.len() >= 3 && app_lc.contains(&stem) {
            return true;
        }
    }
    let title_lc = title.trim().to_lowercase();
    if !title_lc.is_empty()
        && browser_titles
            .iter()
            .any(|wt| wt.to_lowercase().contains(&title_lc))
    {
        return true;
    }
    app_lc.is_empty() && duration_ms > 10_000
}

fn last_youtube_exe_lock() -> &'static Mutex<Option<String>> {
    static LOCK: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(None))
}

fn set_last_youtube_exe(exe: &str) {
    let trimmed = exe.trim().to_lowercase();
    if trimmed.is_empty() {
        return;
    }
    if let Ok(mut guard) = last_youtube_exe_lock().lock() {
        *guard = Some(trimmed);
    }
}

fn last_youtube_exe() -> Option<String> {
    last_youtube_exe_lock().lock().ok().and_then(|g| g.clone())
}

// Unique audio session grouping GUID so the headless Edge TTS worker never inherits or shares
// Windows Volume Mixer level with the user's YouTube browser sessions.
const WORKER_AUDIO_GROUP_GUID: GUID = GUID::from_u128(0xa7d0_b31e_8f2c_4e9a_9b6d_1234_5678_90ab);

static EXCLUDED_WORKER_ROOT_PID: AtomicU32 = AtomicU32::new(0);
static EXCLUDED_WORKER_JOB_HANDLE: AtomicIsize = AtomicIsize::new(0);
static LAST_YOUTUBE_HWND: AtomicIsize = AtomicIsize::new(0);

enum MonitorCmd {
    DetectFull(mpsc::SyncSender<DetectedBrowserMedia>),
    DetectFast(mpsc::SyncSender<DetectedBrowserMedia>),
    SetDucking(f32, mpsc::SyncSender<()>),
    RestoreWorkerVolume(mpsc::SyncSender<()>),
    SyncOverlayDesktop(isize, mpsc::SyncSender<()>),
}

struct PersistentComCaches {
    uia: Option<IUIAutomation>,
    smtc_mgr: Option<GlobalSystemMediaTransportControlsSessionManager>,
    vdm: Option<IVirtualDesktopManager>,
    cached_win_rect: Option<(isize, i32, i32, i32, i32)>,
    cached_video_rect: Option<VideoViewportRect>,
}

impl PersistentComCaches {
    fn new() -> Self {
        Self {
            uia: None,
            smtc_mgr: None,
            vdm: None,
            cached_win_rect: None,
            cached_video_rect: None,
        }
    }

    fn resolve_video_rect(&mut self, hwnd: HWND, force_uia: bool) -> Option<VideoViewportRect> {
        if hwnd.0.is_null() {
            self.cached_win_rect = None;
            self.cached_video_rect = None;
            return None;
        }
        if unsafe { IsIconic(hwnd).as_bool() } {
            return None;
        }
        let mut win_rect = RECT::default();
        if unsafe { GetWindowRect(hwnd, &mut win_rect) }.is_err() {
            return None;
        }
        if win_rect.right <= win_rect.left + 120 || win_rect.bottom <= win_rect.top + 120 {
            return None;
        }
        let key = (
            hwnd.0 as isize,
            win_rect.left,
            win_rect.top,
            win_rect.right,
            win_rect.bottom,
        );
        if !force_uia && self.cached_win_rect == Some(key) {
            return self.cached_video_rect.clone();
        }
        let uia = self.uia().cloned();
        let rect = read_video_rect_for_hwnd(uia.as_ref(), hwnd, &win_rect);
        self.cached_win_rect = Some(key);
        self.cached_video_rect = rect.clone();
        rect
    }

    fn uia(&mut self) -> Option<&IUIAutomation> {
        if self.uia.is_none() {
            self.uia = unsafe { CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_ALL) }.ok();
        }
        self.uia.as_ref()
    }

    fn is_hwnd_on_current_desktop(&mut self, hwnd: HWND) -> bool {
        if hwnd.0.is_null() {
            return true;
        }
        for attempt in 0..2 {
            if self.vdm.is_none() {
                self.vdm = unsafe {
                    CoCreateInstance::<_, IVirtualDesktopManager>(&VirtualDesktopManager, None, CLSCTX_ALL)
                }
                .ok();
            }
            let Some(ref vdm) = self.vdm else {
                return true;
            };
            match unsafe { vdm.IsWindowOnCurrentVirtualDesktop(hwnd) } {
                Ok(b) => return b.as_bool(),
                Err(_) => {
                    self.vdm = None;
                    if attempt == 1 {
                        return true;
                    }
                }
            }
        }
        true
    }

    fn sync_overlay_desktop(&mut self, overlay_hwnd: HWND) {
        if overlay_hwnd.0.is_null() {
            return;
        }
        let target_hwnd = HWND(LAST_YOUTUBE_HWND.load(Ordering::SeqCst) as *mut core::ffi::c_void);
        if target_hwnd.0.is_null() {
            return;
        }
        if self.vdm.is_none() {
            self.vdm = unsafe {
                CoCreateInstance::<_, IVirtualDesktopManager>(&VirtualDesktopManager, None, CLSCTX_ALL)
            }
            .ok();
        }
        let Some(ref vdm) = self.vdm else {
            return;
        };
        unsafe {
            if let (Ok(target_did), Ok(ov_did)) = (
                vdm.GetWindowDesktopId(target_hwnd),
                vdm.GetWindowDesktopId(overlay_hwnd),
            ) {
                if target_did != GUID::zeroed() && target_did != ov_did {
                    let _ = vdm.MoveWindowToDesktop(overlay_hwnd, &target_did);
                }
            }
        }
    }
}

fn monitor_tx() -> &'static mpsc::SyncSender<MonitorCmd> {
    static TX: OnceLock<mpsc::SyncSender<MonitorCmd>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel::<MonitorCmd>(16);
        let _ = std::thread::Builder::new()
            .name("autodub-win-monitor".into())
            .spawn(move || {
                // Keep ONE persistent MTA COM apartment alive on this dedicated thread so cached
                // UIA, SMTC SessionManager, and IVirtualDesktopManager objects are never orphaned.
                let _com = ComGuard::enter();
                let mut caches = PersistentComCaches::new();
                while let Ok(cmd) = rx.recv() {
                    match cmd {
                        MonitorCmd::DetectFull(reply) => {
                            let _ = reply.send(detect_browser_media_inner(&mut caches));
                        }
                        MonitorCmd::DetectFast(reply) => {
                            let _ = reply.send(detect_playback_fast_inner(&mut caches));
                        }
                        MonitorCmd::SetDucking(vol, reply) => {
                            let windows = list_browser_windows();
                            let pids: HashSet<u32> = windows.iter().map(|w| w.pid).collect();
                            let mut exes: HashSet<String> =
                                windows.into_iter().map(|w| w.exe).collect();
                            if let Some(le) = last_youtube_exe() {
                                exes.insert(le);
                            }
                            inspect_browser_audio_sessions(&pids, &exes, Some(vol));
                            let _ = reply.send(());
                        }
                        MonitorCmd::RestoreWorkerVolume(reply) => {
                            let empty_pids = HashSet::new();
                            let empty_exes = HashSet::new();
                            inspect_browser_audio_sessions(&empty_pids, &empty_exes, None);
                            let _ = reply.send(());
                        }
                        MonitorCmd::SyncOverlayDesktop(hwnd_raw, reply) => {
                            let ov_hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
                            caches.sync_overlay_desktop(ov_hwnd);
                            let _ = reply.send(());
                        }
                    }
                }
                // Drop COM interfaces before _com calls CoUninitialize().
                drop(caches);
            });
        tx
    })
}

/// Registers the headless Edge TTS worker PID so its process tree is never ducked or misread as YouTube audio.
pub fn set_excluded_worker_pid(pid: u32) {
    EXCLUDED_WORKER_ROOT_PID.store(pid, Ordering::SeqCst);
}

/// Owns a Windows Job Object configured with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`.
/// Dropping it terminates the headless Edge worker and all its child processes atomically.
pub struct WorkerJobGuard {
    job: HANDLE,
}

unsafe impl Send for WorkerJobGuard {}
unsafe impl Sync for WorkerJobGuard {}

impl Drop for WorkerJobGuard {
    fn drop(&mut self) {
        if !self.job.0.is_null() {
            let cur = EXCLUDED_WORKER_JOB_HANDLE.load(Ordering::SeqCst);
            if cur == (self.job.0 as isize) {
                EXCLUDED_WORKER_JOB_HANDLE.store(0, Ordering::SeqCst);
            }
            unsafe {
                let _ = TerminateJobObject(self.job, 1);
                let _ = CloseHandle(self.job);
            }
            self.job = HANDLE(std::ptr::null_mut());
        }
    }
}

/// Attaches a spawned worker process handle (`Child::as_raw_handle()`) to a kill-on-close Job Object.
pub fn attach_worker_to_kill_job(raw_process_handle: usize) -> Option<WorkerJobGuard> {
    if raw_process_handle == 0 {
        return None;
    }
    unsafe {
        let Ok(job) = CreateJobObjectW(None, None) else {
            return None;
        };
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let ok = SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const core::ffi::c_void,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
        .is_ok();
        if !ok {
            let _ = CloseHandle(job);
            return None;
        }
        let proc_handle = HANDLE(raw_process_handle as *mut core::ffi::c_void);
        if AssignProcessToJobObject(job, proc_handle).is_err() {
            let _ = CloseHandle(job);
            return None;
        }
        EXCLUDED_WORKER_JOB_HANDLE.store(job.0 as isize, Ordering::SeqCst);
        Some(WorkerJobGuard { job })
    }
}

/// Returns `true` if a given OS PID currently exists and is alive.
pub fn is_pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut code: u32 = 0;
        let alive = windows::Win32::System::Threading::GetExitCodeProcess(handle, &mut code)
            .is_ok()
            && code == 259; // STILL_ACTIVE
        let _ = CloseHandle(handle);
        alive
    }
}

fn is_pid_in_worker_job(pid: u32) -> bool {
    let job_raw = EXCLUDED_WORKER_JOB_HANDLE.load(Ordering::SeqCst);
    if job_raw == 0 || pid == 0 {
        return false;
    }
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut in_job = BOOL(0);
        let ok = IsProcessInJob(
            handle,
            Some(HANDLE(job_raw as *mut core::ffi::c_void)),
            &mut in_job,
        )
        .is_ok();
        let _ = CloseHandle(handle);
        ok && in_job.as_bool()
    }
}

fn excluded_process_tree() -> HashSet<u32> {
    let root = EXCLUDED_WORKER_ROOT_PID.load(Ordering::SeqCst);
    let mut tree = HashSet::new();
    if root == 0 {
        return tree;
    }
    tree.insert(root);
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return tree;
        };
        let mut pairs: Vec<(u32, u32)> = Vec::new();
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                pairs.push((entry.th32ProcessID, entry.th32ParentProcessID));
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);

        // Expand child tree (typically 2-3 hops max for Chromium GPU/AudioService/Renderer)
        let mut changed = true;
        while changed {
            changed = false;
            for &(pid, ppid) in &pairs {
                if tree.contains(&ppid) && tree.insert(pid) {
                    changed = true;
                }
            }
        }
    }
    tree
}

struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    fn enter() -> Self {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self {
            should_uninit: hr.is_ok(),
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe { CoUninitialize() };
        }
    }
}

fn process_exe_name(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = windows::Win32::Foundation::CloseHandle(handle);
        if !ok || len == 0 {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        Path::new(&full)
            .file_name()
            .and_then(|s| s.to_str())
            .map(|s| s.to_lowercase())
    }
}

fn window_title_of(hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len + 1) as usize];
        let copied = GetWindowTextW(hwnd, &mut buf);
        String::from_utf16_lossy(&buf[..copied.max(0) as usize])
    }
}

#[derive(Clone)]
struct BrowserWindow {
    hwnd: HWND,
    pid: u32,
    exe: String,
    title: String,
    is_foreground: bool,
}

unsafe extern "system" fn enum_browser_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if !IsWindowVisible(hwnd).as_bool() {
        return TRUE;
    }
    let title = window_title_of(hwnd);
    if title.is_empty() {
        return TRUE;
    }
    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == std::process::id() {
        return TRUE;
    }
    if let Some(exe) = process_exe_name(pid) {
        let class_name = window_class_name(hwnd);
        if is_browser_window_candidate(&exe, &class_name, &title) {
            let list = &mut *(lparam.0 as *mut Vec<BrowserWindow>);
            list.push(BrowserWindow {
                hwnd,
                pid,
                exe,
                title,
                is_foreground: false,
            });
        }
    }
    TRUE
}

fn list_browser_windows() -> Vec<BrowserWindow> {
    let fg = unsafe { GetForegroundWindow() };
    let excluded = excluded_process_tree();
    let mut windows: Vec<BrowserWindow> = Vec::new();
    unsafe {
        let _ = EnumWindows(
            Some(enum_browser_cb),
            LPARAM(&mut windows as *mut Vec<BrowserWindow> as isize),
        );
    }
    windows.retain(|w| !excluded.contains(&w.pid));
    for w in &mut windows {
        w.is_foreground = w.hwnd == fg;
    }
    // Prefer windows mentioning YouTube or currently foregrounded
    windows.sort_by_key(|w| {
        let yt_score = if w.title.to_lowercase().contains("youtube") {
            0
        } else {
            1
        };
        let fg_score = if w.is_foreground { 0 } else { 1 };
        (yt_score, fg_score)
    });
    windows
}

fn read_url_from_browser_hwnd(uia: &IUIAutomation, hwnd: HWND) -> Option<String> {
    unsafe {
        let root = uia.ElementFromHandle(hwnd).ok()?;

        // 1. Check RootWebArea Document (works for Edge/Chrome tabs AND YouTube PWA!)
        let doc_cond = uia
            .CreatePropertyCondition(
                UIA_ControlTypePropertyId,
                &VARIANT::from(UIA_DocumentControlTypeId.0),
            )
            .ok()?;
        let root_web_cond = uia
            .CreatePropertyCondition(UIA_AutomationIdPropertyId, &VARIANT::from("RootWebArea"))
            .ok()?;
        let and_cond: IUIAutomationCondition = uia.CreateAndCondition(&doc_cond, &root_web_cond).ok()?;
        if let Ok(elem) = root.FindFirst(TreeScope_Descendants, &and_cond) {
            if let Ok(vp) = elem.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) {
                if let Ok(val) = vp.CurrentValue() {
                    let s = val.to_string();
                    if s.contains("youtube.com") || s.contains("youtu.be") {
                        return Some(s);
                    }
                }
            }
        }

        // 2. Fallback: Check Edit controls (address bar on Chromium/Cốc Cốc/Firefox/etc.)
        let edit_cond = uia
            .CreatePropertyCondition(
                UIA_ControlTypePropertyId,
                &VARIANT::from(UIA_EditControlTypeId.0),
            )
            .ok()?;
        if let Ok(edits) = root.FindAll(TreeScope_Descendants, &edit_cond) {
            let count = edits.Length().unwrap_or(0).min(24);
            for i in 0..count {
                if let Ok(el) = edits.GetElement(i) {
                    if let Ok(vp) = el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) {
                        if let Ok(val) = vp.CurrentValue() {
                            let s = val.to_string();
                            if s.contains("youtube.com/") || s.contains("youtu.be/") {
                                return Some(s);
                            }
                        }
                    }
                }
            }
        }
    }
    None
}

fn read_video_rect_for_hwnd(
    uia: Option<&IUIAutomation>,
    hwnd: HWND,
    win_rect: &RECT,
) -> Option<VideoViewportRect> {
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let (mon, work) = unsafe {
        let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        if GetMonitorInfoW(hmon, &mut mi).as_bool() {
            (mi.rcMonitor, mi.rcWork)
        } else {
            (*win_rect, *win_rect)
        }
    };

    let win_fullscreen = win_rect.left <= mon.left + 2
        && win_rect.top <= mon.top + 2
        && win_rect.right >= mon.right - 2
        && win_rect.bottom >= mon.bottom - 2;

    if let Some(uia) = uia {
        unsafe {
            if let Ok(root) = uia.ElementFromHandle(hwnd) {
                if let Ok(cond) = uia.CreatePropertyCondition(
                    UIA_AutomationIdPropertyId,
                    &VARIANT::from("movie_player"),
                ) {
                    if let Ok(elem) = root.FindFirst(TreeScope_Descendants, &cond) {
                        if let Ok(pr) = elem.CurrentBoundingRectangle() {
                            if (pr.right - pr.left) >= 200 && (pr.bottom - pr.top) >= 120 {
                                let mon_w = (mon.right - mon.left).max(1);
                                let mon_h = (mon.bottom - mon.top).max(1);
                                let player_fullscreen =
                                    (pr.right - pr.left) >= (mon_w - 8)
                                        && (pr.bottom - pr.top) >= (mon_h - 8);
                                return Some(VideoViewportRect {
                                    left: pr.left,
                                    top: pr.top,
                                    right: pr.right,
                                    bottom: pr.bottom,
                                    monitor_left: mon.left,
                                    monitor_top: mon.top,
                                    monitor_right: mon.right,
                                    monitor_bottom: mon.bottom,
                                    work_left: work.left,
                                    work_top: work.top,
                                    work_right: work.right,
                                    work_bottom: work.bottom,
                                    is_fullscreen: win_fullscreen || player_fullscreen,
                                    from_player: true,
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    // Fallback to host browser window bounds when UIA movie_player is unavailable.
    Some(VideoViewportRect {
        left: win_rect.left.max(mon.left),
        top: win_rect.top.max(mon.top),
        right: win_rect.right.min(mon.right),
        bottom: win_rect.bottom.min(mon.bottom),
        monitor_left: mon.left,
        monitor_top: mon.top,
        monitor_right: mon.right,
        monitor_bottom: mon.bottom,
        work_left: work.left,
        work_top: work.top,
        work_right: work.right,
        work_bottom: work.bottom,
        is_fullscreen: win_fullscreen,
        from_player: false,
    })
}

fn window_cloaked(hwnd: HWND) -> bool {
    let mut cloaked: u32 = 0;
    unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32).cast(),
            std::mem::size_of::<u32>() as u32,
        )
    }
    .is_ok()
        && cloaked != 0
}

fn window_visual_rect(hwnd: HWND) -> Option<RECT> {
    let mut ext = RECT::default();
    if unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&mut ext as *mut RECT).cast(),
            std::mem::size_of::<RECT>() as u32,
        )
    }
    .is_ok()
    {
        return Some(ext);
    }
    let mut wr = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut wr) }.is_ok() {
        return Some(wr);
    }
    None
}

fn window_class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 96];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

/// Returns true when the visible video rect (l, t, r, b) is mostly covered or its subtitle
/// region is blocked by one or more overlapping windows above it in Z-order.
fn is_rect_occluded_by_windows(vis: (i32, i32, i32, i32), occluders: &[RECT]) -> bool {
    if occluders.is_empty() {
        return false;
    }
    let (vl, vt, vr, vb) = vis;
    let vw = (vr - vl).max(1);
    let vh = (vb - vt).max(1);
    let point_covered = |px: i32, py: i32| -> bool {
        occluders
            .iter()
            .any(|o| px >= o.left && px < o.right && py >= o.top && py < o.bottom)
    };

    let mut covered_total = 0u32;
    for row in [15, 40, 65, 85] {
        let py = vt + (vh * row) / 100;
        for col in [10, 30, 50, 70, 90] {
            let px = vl + (vw * col) / 100;
            if point_covered(px, py) {
                covered_total += 1;
            }
        }
    }
    if covered_total >= 10 {
        return true;
    }

    let sub_y = vt + (vh * 82) / 100;
    let mut covered_sub = 0u32;
    for col in [30, 50, 70] {
        let px = vl + (vw * col) / 100;
        if point_covered(px, sub_y) {
            covered_sub += 1;
        }
    }
    covered_sub >= 2
}

fn is_video_visible_and_unoccluded(
    caches: &mut PersistentComCaches,
    target_hwnd: HWND,
    rect: Option<&VideoViewportRect>,
) -> (bool, String) {
    if target_hwnd.0.is_null() {
        return (false, "null_hwnd".into());
    }
    unsafe {
        if !IsWindowVisible(target_hwnd).as_bool() {
            return (false, "win_hidden".into());
        }
        if IsIconic(target_hwnd).as_bool() {
            return (false, "minimized".into());
        }
    }
    if window_cloaked(target_hwnd) {
        return (false, "cloaked".into());
    }
    if !caches.is_hwnd_on_current_desktop(target_hwnd) {
        return (false, "other_desktop".into());
    }
    let Some(r) = rect else {
        return (false, "no_rect".into());
    };
    let (bl, bt, br, bb) = if r.is_fullscreen {
        (r.monitor_left, r.monitor_top, r.monitor_right, r.monitor_bottom)
    } else {
        (r.work_left, r.work_top, r.work_right, r.work_bottom)
    };
    let vis_l = r.left.max(bl);
    let vis_t = r.top.max(bt);
    let vis_r = r.right.min(br);
    let vis_b = r.bottom.min(bb);
    if (vis_r - vis_l) < 160 || (vis_b - vis_t) < 90 {
        return (false, format!("offscreen({},{},{},{})", vis_l, vis_t, vis_r, vis_b));
    }

    let my_pid = std::process::id();
    let mut occluders: Vec<(RECT, String)> = Vec::new();
    let mut cur = unsafe { GetWindow(target_hwnd, GW_HWNDPREV) };
    let mut steps = 0usize;
    while let Ok(w) = cur {
        if w.0.is_null() || steps >= 256 {
            break;
        }
        steps += 1;
        cur = unsafe { GetWindow(w, GW_HWNDPREV) };

        let visible = unsafe { IsWindowVisible(w).as_bool() && !IsIconic(w).as_bool() };
        if !visible || window_cloaked(w) || !caches.is_hwnd_on_current_desktop(w) {
            continue;
        }
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(w, Some(&mut pid)) };
        if pid == my_pid {
            continue;
        }
        let ex_style = unsafe { GetWindowLongW(w, GWL_EXSTYLE) };
        if (ex_style & (WS_EX_TRANSPARENT.0 as i32)) != 0 {
            continue;
        }
        let cls = window_class_name(w);
        if matches!(
            cls.as_str(),
            "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "Shell_InputSwitchTopLevelWindow"
                | "TaskListThumbnailWnd"
        ) {
            continue;
        }
        let Some(wr) = window_visual_rect(w) else {
            continue;
        };
        if (wr.right - wr.left) < 80 || (wr.bottom - wr.top) < 60 {
            continue;
        }
        if wr.right <= vis_l || wr.left >= vis_r || wr.bottom <= vis_t || wr.top >= vis_b {
            continue;
        }
        occluders.push((wr, cls));
    }

    let rects: Vec<RECT> = occluders.iter().map(|(r, _)| *r).collect();
    if is_rect_occluded_by_windows((vis_l, vis_t, vis_r, vis_b), &rects) {
        let names: Vec<&str> = occluders.iter().map(|(_, c)| c.as_str()).take(3).collect();
        (false, format!("occluded({})", names.join("+")))
    } else {
        (true, "ok".into())
    }
}

struct SmtcSnapshot {
    app: String,
    title: String,
    artist: String,
    is_playing: bool,
    position_ms: u64,
    duration_ms: u64,
}

fn now_filetime_100ns() -> i64 {
    let unix_100ns = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| (d.as_nanos() / 100) as i64)
        .unwrap_or(0);
    unix_100ns + 116_444_736_000_000_000
}

/// Maximum continuous elapsed time extrapolated from SMTC `LastUpdatedTime` (12 hours).
const MAX_SMTC_ELAPSED_100NS: i64 = 12 * 3600 * 10_000_000;

fn compute_smtc_position_ms(
    base_pos_100ns: i64,
    end_100ns: i64,
    last_updated: i64,
    now_100ns: i64,
    is_playing: bool,
    playback_rate: f64,
) -> (u64, u64) {
    let mut adj_100ns = base_pos_100ns.max(0);
    if is_playing && last_updated > 0 {
        let rate = if playback_rate.is_finite() {
            playback_rate.clamp(0.25, 4.0)
        } else {
            1.0
        };
        let raw_elapsed = (now_100ns - last_updated).clamp(0, MAX_SMTC_ELAPSED_100NS);
        let scaled_elapsed = ((raw_elapsed as f64) * rate) as i64;
        adj_100ns = adj_100ns.saturating_add(scaled_elapsed);
    }
    let mut position_ms = (adj_100ns / 10_000).max(0) as u64;
    let duration_ms = if end_100ns > 0 {
        let dur = (end_100ns / 10_000) as u64;
        if dur > 0 {
            position_ms = position_ms.min(dur);
        }
        dur
    } else {
        0
    };
    (position_ms, duration_ms)
}

fn read_smtc_browser_session(
    caches: &mut PersistentComCaches,
    browser_exes: &[String],
    browser_titles: &[String],
    last_exe: Option<&str>,
) -> Option<SmtcSnapshot> {
    let sessions = {
        let mut got = None;
        for _ in 0..2 {
            if caches.smtc_mgr.is_none() {
                if let Ok(op) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync() {
                    caches.smtc_mgr = op.join().ok();
                }
            }
            if let Some(ref mgr) = caches.smtc_mgr {
                if let Ok(s) = mgr.GetSessions() {
                    got = Some(s);
                    break;
                }
                caches.smtc_mgr = None;
            }
        }
        got?
    };
    let count = sessions.Size().unwrap_or(0);
    let mut best: Option<((u8, u8, u8, u8, u8, u8), SmtcSnapshot)> = None;

    for i in 0..count {
        let Ok(session) = sessions.GetAt(i) else {
            continue;
        };
        let app = session
            .SourceAppUserModelId()
            .map(|s| s.to_string().to_lowercase())
            .unwrap_or_default();

        let playback_info = session.GetPlaybackInfo().ok();
        let is_playing = playback_info
            .as_ref()
            .and_then(|p| p.PlaybackStatus().ok())
            .map(|st| st == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
            .unwrap_or(false);
        let playback_rate = playback_info
            .as_ref()
            .and_then(|p| p.PlaybackRate().ok())
            .and_then(|r| r.Value().ok())
            .unwrap_or(1.0);

        let (title, artist) = session
            .TryGetMediaPropertiesAsync()
            .ok()
            .and_then(|op| op.join().ok())
            .map(|props| {
                let t = props.Title().map(|v| v.to_string()).unwrap_or_default();
                let a = props
                    .Artist()
                    .map(|v| v.to_string())
                    .ok()
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| props.Subtitle().map(|v| v.to_string()).ok())
                    .unwrap_or_default();
                (t, a)
            })
            .unwrap_or_default();

        let (position_ms, duration_ms) = if let Ok(tl) = session.GetTimelineProperties() {
            let base_pos_100ns = tl.Position().map(|t| t.Duration).unwrap_or(0);
            let end_100ns = tl.EndTime().map(|t| t.Duration).unwrap_or(0);
            let last_updated = tl.LastUpdatedTime().map(|d| d.UniversalTime).unwrap_or(0);
            compute_smtc_position_ms(
                base_pos_100ns,
                end_100ns,
                last_updated,
                now_filetime_100ns(),
                is_playing,
                playback_rate,
            )
        } else {
            (0, 0)
        };

        if !is_smtc_session_candidate(
            &app,
            &title,
            duration_ms,
            browser_exes,
            browser_titles,
            last_exe,
        ) {
            continue;
        }

        let is_yt_app = app.contains("youtube");
        let title_lc = title.trim().to_lowercase();
        let matches_yt_win = !title_lc.is_empty()
            && browser_titles.iter().any(|wt| {
                let wtl = wt.to_lowercase();
                wtl.contains("youtube") && wtl.contains(&title_lc)
            });
        let matches_any_win = !title_lc.is_empty()
            && browser_titles
                .iter()
                .any(|wt| wt.to_lowercase().contains(&title_lc));
        let is_real_media = duration_ms > 10_000
            || (!title_lc.is_empty()
                && title_lc != "microsoft edge"
                && title_lc != "google chrome"
                && title_lc != "cốc cốc"
                && title_lc != "coc coc");
        let score = (
            u8::from(matches_yt_win && is_playing),
            u8::from(is_yt_app && is_playing),
            u8::from(is_playing && is_real_media),
            u8::from(matches_yt_win || matches_any_win || is_yt_app),
            u8::from(is_real_media),
            u8::from(is_playing),
        );
        let snap = SmtcSnapshot {
            app,
            title,
            artist,
            is_playing,
            position_ms,
            duration_ms,
        };
        if best.as_ref().is_none_or(|(b_score, _)| score > *b_score) {
            best = Some((score, snap));
        }
    }
    best.map(|(_, s)| s)
}

fn inspect_browser_audio_sessions(
    target_pids: &HashSet<u32>,
    target_exes: &HashSet<String>,
    set_volume: Option<f32>,
) -> (bool, f32) {
    let mut active = false;
    let mut max_peak = 0.0_f32;
    let excluded = excluded_process_tree();

    unsafe {
        let Ok(enumerator): windows::core::Result<IMMDeviceEnumerator> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return (false, 0.0);
        };
        let Ok(device) = enumerator.GetDefaultAudioEndpoint(eRender, eConsole) else {
            return (false, 0.0);
        };
        let Ok(mgr) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
            return (false, 0.0);
        };
        let Ok(session_enum) = mgr.GetSessionEnumerator() else {
            return (false, 0.0);
        };
        let count = session_enum.GetCount().unwrap_or(0);

        for i in 0..count {
            let Ok(ctrl) = session_enum.GetSession(i) else {
                continue;
            };
            let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
                continue;
            };
            let pid = ctrl2.GetProcessId().unwrap_or(0);
            if excluded.contains(&pid) || is_pid_in_worker_job(pid) {
                // Separate Windows Volume Mixer group from normal browser sessions and keep at 100%.
                if let Ok(sc) = ctrl.cast::<IAudioSessionControl>() {
                    let _ = sc.SetGroupingParam(&WORKER_AUDIO_GROUP_GUID, std::ptr::null());
                }
                if let Ok(simple_vol) = ctrl.cast::<ISimpleAudioVolume>() {
                    let _ = simple_vol.SetMasterVolume(1.0, std::ptr::null());
                    let _ = simple_vol.SetMute(false, std::ptr::null());
                }
                continue;
            }
            let is_browser = target_pids.contains(&pid)
                || process_exe_name(pid).is_some_and(|e| {
                    !is_excluded_non_browser_exe(&e)
                        && (target_exes.contains(&e) || is_known_browser_exe(&e))
                });
            if !is_browser {
                continue;
            }

            if let Some(vol) = set_volume {
                if let Ok(simple_vol) = ctrl.cast::<ISimpleAudioVolume>() {
                    let _ = simple_vol.SetMasterVolume(vol.clamp(0.05, 1.0), std::ptr::null());
                }
            }

            if let Ok(meter) = ctrl.cast::<IAudioMeterInformation>() {
                if let Ok(peak) = meter.GetPeakValue() {
                    if peak > max_peak {
                        max_peak = peak;
                    }
                    if peak > 0.0015 {
                        active = true;
                    }
                }
            }
        }
    }

    (active, max_peak)
}

fn detect_browser_media_inner(caches: &mut PersistentComCaches) -> DetectedBrowserMedia {
    let mut windows = list_browser_windows();
    let pids: HashSet<u32> = windows.iter().map(|w| w.pid).collect();
    let mut exes: HashSet<String> = windows.iter().map(|w| w.exe.clone()).collect();
    let last_exe = last_youtube_exe();
    if let Some(ref le) = last_exe {
        exes.insert(le.clone());
    }
    let (audio_active, audio_peak) = inspect_browser_audio_sessions(&pids, &exes, None);
    let browser_exes: Vec<String> = windows.iter().map(|w| w.exe.clone()).collect();
    let browser_titles: Vec<String> = windows.iter().map(|w| w.title.clone()).collect();
    let smtc = read_smtc_browser_session(
        caches,
        &browser_exes,
        &browser_titles,
        last_exe.as_deref(),
    );

    if let Some(ref s) = smtc {
        let smtc_title_lc = s.title.trim().to_lowercase();
        let smtc_is_yt_app = s.app.contains("youtube");
        windows.sort_by_key(|w| {
            let wt = w.title.to_lowercase();
            let smtc_match = if !smtc_title_lc.is_empty() && wt.contains(&smtc_title_lc) {
                0
            } else if smtc_is_yt_app && wt.contains("youtube") {
                0
            } else {
                1
            };
            let fg_score = if w.is_foreground { 0 } else { 1 };
            let yt_score = if wt.contains("youtube") { 0 } else { 1 };
            (smtc_match, fg_score, yt_score)
        });
    }

    let any_desktop = windows
        .iter()
        .any(|w| caches.is_hwnd_on_current_desktop(w.hwnd));

    let mut out = DetectedBrowserMedia {
        audio_active,
        audio_peak,
        on_current_desktop: any_desktop,
        ..Default::default()
    };

    if let Some(ref s) = smtc {
        out.detected = true;
        out.smtc_present = true;
        out.browser_name = s.app.clone();
        out.smtc_title = Some(s.title.clone());
        if !s.artist.trim().is_empty() {
            out.smtc_artist = Some(s.artist.clone());
        }
        out.is_playing = s.is_playing;
        out.position_ms = s.position_ms;
        out.duration_ms = s.duration_ms;
    }

    // If SMTC is actively playing a non-YouTube title inside a matching browser window,
    // don't accidentally fall through to a paused background YouTube tab.
    let active_non_yt_smtc = smtc.as_ref().is_some_and(|s| {
        s.is_playing
            && !s.app.contains("youtube")
            && !s.title.trim().is_empty()
            && windows
                .first()
                .is_some_and(|w| {
                    let wt = w.title.to_lowercase();
                    wt.contains(&s.title.trim().to_lowercase()) && !wt.contains("youtube")
                })
    });

    let mut matched_hwnd: Option<HWND> = None;
    let mut matched_exe: Option<String> = None;
    if !active_non_yt_smtc {
        if let Some(uia) = caches.uia().cloned() {
            for win in &windows {
                if let Some(url) = read_url_from_browser_hwnd(&uia, win.hwnd) {
                    let vid = extract_video_id(&url);
                    out.detected = true;
                    out.on_current_desktop = caches.is_hwnd_on_current_desktop(win.hwnd);
                    matched_hwnd = Some(win.hwnd);
                    matched_exe = Some(win.exe.clone());
                    if out.browser_name.is_empty()
                        || (win.exe == "browser.exe" && !out.browser_name.contains("coccoc"))
                    {
                        out.browser_name = win.exe.clone();
                    }
                    out.window_title = win.title.clone();
                    out.url = Some(url);
                    out.video_id = vid;
                    if out.video_id.is_some() {
                        break;
                    }
                }
            }
        }
    }

    if let Some(h) = matched_hwnd {
        LAST_YOUTUBE_HWND.store(h.0 as isize, Ordering::SeqCst);
        if let Some(ref exe) = matched_exe {
            set_last_youtube_exe(exe);
        }
        out.video_rect = caches.resolve_video_rect(h, true);
        let (vvis, vdbg) = is_video_visible_and_unoccluded(caches, h, out.video_rect.as_ref());
        out.video_visible = vvis;
        out.video_vis_debug = vdbg;
    } else if let Some(first_win) = windows.first() {
        out.on_current_desktop = caches.is_hwnd_on_current_desktop(first_win.hwnd);
        LAST_YOUTUBE_HWND.store(first_win.hwnd.0 as isize, Ordering::SeqCst);
        if first_win.title.to_lowercase().contains("youtube") {
            set_last_youtube_exe(&first_win.exe);
        }
        if out.window_title.is_empty() {
            out.window_title = first_win.title.clone();
        }
        if out.browser_name.is_empty() {
            out.browser_name = first_win.exe.clone();
        }
        if out.video_id.is_some() || first_win.title.to_lowercase().contains("youtube") {
            out.detected = true;
            out.video_rect = caches.resolve_video_rect(first_win.hwnd, true);
            let (vvis, vdbg) =
                is_video_visible_and_unoccluded(caches, first_win.hwnd, out.video_rect.as_ref());
            out.video_visible = vvis;
            out.video_vis_debug = vdbg;
        } else {
            out.video_vis_debug = "tab_not_yt".into();
        }
    } else {
        LAST_YOUTUBE_HWND.store(0, Ordering::SeqCst);
        caches.cached_win_rect = None;
        caches.cached_video_rect = None;
        out.video_vis_debug = "no_browser_win".into();
    }

    let _ = std::mem::size_of::<BSTR>();
    out
}

/// Automatically detects whether any browser window on Windows is open/playing YouTube.
pub fn detect_browser_media() -> DetectedBrowserMedia {
    let (reply_tx, reply_rx) = mpsc::sync_channel(1);
    if monitor_tx().try_send(MonitorCmd::DetectFull(reply_tx)).is_ok() {
        if let Ok(res) = reply_rx.recv_timeout(std::time::Duration::from_millis(1200)) {
            return res;
        }
    }
    DetectedBrowserMedia::default()
}

fn detect_playback_fast_inner(caches: &mut PersistentComCaches) -> DetectedBrowserMedia {
    let empty_pids = HashSet::new();
    let mut target_exes = HashSet::new();
    let last_exe = last_youtube_exe();
    if let Some(ref le) = last_exe {
        target_exes.insert(le.clone());
    }
    let (audio_active, audio_peak) = inspect_browser_audio_sessions(&empty_pids, &target_exes, None);

    let last_hwnd = HWND(LAST_YOUTUBE_HWND.load(Ordering::SeqCst) as *mut core::ffi::c_void);
    let win_title = if last_hwnd.0.is_null() {
        String::new()
    } else {
        window_title_of(last_hwnd)
    };
    let title_hints: Vec<String> = if win_title.is_empty() {
        Vec::new()
    } else {
        vec![win_title.clone()]
    };
    let exe_hints: Vec<String> = last_exe.iter().cloned().collect();
    let smtc = read_smtc_browser_session(caches, &exe_hints, &title_hints, last_exe.as_deref());

    let switched_tab = smtc.as_ref().is_some_and(|s| {
        let wt = win_title.to_lowercase();
        let st = s.title.trim().to_lowercase();
        !wt.is_empty() && !wt.contains("youtube") && (st.is_empty() || !wt.contains(&st))
    });
    let video_rect = if switched_tab {
        None
    } else {
        caches.resolve_video_rect(last_hwnd, false)
    };
    let (video_visible, video_vis_debug) = if switched_tab {
        (false, "switched_tab".into())
    } else {
        is_video_visible_and_unoccluded(caches, last_hwnd, video_rect.as_ref())
    };
    let mut out = DetectedBrowserMedia {
        audio_active,
        audio_peak,
        on_current_desktop: caches.is_hwnd_on_current_desktop(last_hwnd),
        video_visible,
        video_vis_debug,
        video_rect,
        ..Default::default()
    };

    if let Some(ref s) = smtc {
        out.detected = true;
        out.smtc_present = true;
        out.browser_name = s.app.clone();
        out.smtc_title = Some(s.title.clone());
        if !s.artist.trim().is_empty() {
            out.smtc_artist = Some(s.artist.clone());
        }
        out.is_playing = s.is_playing;
        out.position_ms = s.position_ms;
        out.duration_ms = s.duration_ms;
    }

    out
}

/// Fast (<2ms) SMTC + WASAPI playback check without running a UIAutomation tree walk.
pub fn detect_playback_fast() -> DetectedBrowserMedia {
    let (reply_tx, reply_rx) = mpsc::sync_channel(1);
    if monitor_tx().try_send(MonitorCmd::DetectFast(reply_tx)).is_ok() {
        if let Ok(res) = reply_rx.recv_timeout(std::time::Duration::from_millis(500)) {
            return res;
        }
    }
    DetectedBrowserMedia::default()
}

/// Moves the overlay HWND to the active YouTube browser window's Windows Virtual Desktop if different.
pub fn sync_overlay_to_active_browser_desktop(overlay_hwnd_raw: isize) {
    if overlay_hwnd_raw == 0 {
        return;
    }
    let (reply_tx, reply_rx) = mpsc::sync_channel(1);
    if monitor_tx()
        .try_send(MonitorCmd::SyncOverlayDesktop(overlay_hwnd_raw, reply_tx))
        .is_ok()
    {
        let _ = reply_rx.recv_timeout(std::time::Duration::from_millis(120));
    }
}

/// Smoothly sets volume on all active browser audio sessions (`0.05..=1.0`) for Per-App Audio Ducking.
pub fn set_browser_ducking(target_volume: f32) {
    let (reply_tx, reply_rx) = mpsc::sync_channel(1);
    if monitor_tx()
        .try_send(MonitorCmd::SetDucking(target_volume, reply_tx))
        .is_ok()
    {
        let _ = reply_rx.recv_timeout(std::time::Duration::from_millis(350));
    }
}

/// Isolates and pins the headless Edge TTS worker audio session at 100% (`1.0`).
pub fn restore_excluded_worker_volume() {
    let (reply_tx, reply_rx) = mpsc::sync_channel(1);
    if monitor_tx()
        .try_send(MonitorCmd::RestoreWorkerVolume(reply_tx))
        .is_ok()
    {
        let _ = reply_rx.recv_timeout(std::time::Duration::from_millis(350));
    }
}

pub struct SingleInstanceGuard {
    handle: HANDLE,
}

unsafe impl Send for SingleInstanceGuard {}
unsafe impl Sync for SingleInstanceGuard {}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if !self.handle.0.is_null() {
            unsafe {
                let _ = CloseHandle(self.handle);
            }
            self.handle = HANDLE(std::ptr::null_mut());
        }
    }
}

/// Acquires a per-session Windows named mutex so only a single app instance runs at a time.
/// If another instance is already running, optionally restores/focuses its window and returns `None`.
pub fn acquire_single_instance(
    mutex_name: &str,
    existing_window_title: Option<&str>,
) -> Option<SingleInstanceGuard> {
    unsafe {
        let Ok(handle) = CreateMutexW(None, false, &HSTRING::from(mutex_name)) else {
            return Some(SingleInstanceGuard {
                handle: HANDLE(std::ptr::null_mut()),
            });
        };
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(handle);
            if let Some(title) = existing_window_title {
                if let Ok(hwnd) = FindWindowW(None, &HSTRING::from(title)) {
                    if !hwnd.0.is_null() {
                        let _ = ShowWindow(hwnd, SW_SHOW);
                        let _ = ShowWindow(hwnd, SW_RESTORE);
                        let _ = SetForegroundWindow(hwnd);
                    }
                }
            }
            return None;
        }
        Some(SingleInstanceGuard { handle })
    }
}

/// Immediately hides a Win32 HWND via `ShowWindow(SW_HIDE)` even if framework visibility flags
/// drifted out of sync (for example, after an external single-instance `ShowWindow(SW_SHOW)`).
pub fn hide_window_native(hwnd_raw: isize) {
    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

/// Ensures a Win32 HWND is restored and foregrounded via Win32 `ShowWindow`.
pub fn show_window_native(hwnd_raw: isize) {
    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        } else {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        let _ = SetForegroundWindow(hwnd);
    }
}

/// Opens an HTTPS URL directly in the user's default web browser via Win32 `ShellExecuteW`
/// (avoids `explorer.exe` falling back to opening Documents on query-string URLs).
pub fn open_external_url(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://") && !trimmed.starts_with("http://") {
        return Err("Only http/https URLs are allowed".to_string());
    }
    let h = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(trimmed),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    if (h.0 as isize) <= 32 {
        return Err(format!("ShellExecuteW failed with code {}", h.0 as isize));
    }
    Ok(())
}

/// Returns the Windows user interface / locale tag (e.g. `"en-US"`, `"vi-VN"`, `"ja-JP"`).
pub fn detect_system_locale() -> String {
    use windows::Win32::Globalization::GetUserDefaultLocaleName;

    let mut buf = [0u16; 85];
    let len = unsafe { GetUserDefaultLocaleName(&mut buf) };
    if len > 1 {
        let s = String::from_utf16_lossy(&buf[..(len as usize - 1)]);
        let trimmed = s.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    "en-US".to_string()
}

fn escape_xml_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 16);
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn reg_write_hkcu_string(subkey: &str, name: &str, value: &str) -> Result<(), String> {
    let mut hkey = HKEY::default();
    let subkey_w = HSTRING::from(subkey);
    let rc = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            &subkey_w,
            Some(0),
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
    };
    if rc.is_err() {
        return Err(format!("RegCreateKeyExW failed: {:?}", rc));
    }
    let mut wide: Vec<u16> = value.encode_utf16().collect();
    wide.push(0);
    let bytes = unsafe {
        std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * std::mem::size_of::<u16>())
    };
    let name_w = HSTRING::from(name);
    let rc2 = unsafe { RegSetValueExW(hkey, &name_w, Some(0), REG_SZ, Some(bytes)) };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if rc2.is_err() {
        return Err(format!("RegSetValueExW failed: {:?}", rc2));
    }
    Ok(())
}

/// Registers an unpackaged Win32 AppUserModelId under HKCU and displays a native Windows Toast.
pub fn show_system_toast(
    app_id: &str,
    app_name: &str,
    icon_path: Option<&Path>,
    title: &str,
    body: &str,
) -> Result<(), String> {
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};

    static REGISTERED: OnceLock<()> = OnceLock::new();
    REGISTERED.get_or_init(|| {
        unsafe {
            let _ = SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(app_id));
        }
        let subkey = format!("Software\\Classes\\AppUserModelId\\{app_id}");
        let _ = reg_write_hkcu_string(&subkey, "DisplayName", app_name);
        if let Some(p) = icon_path {
            if p.exists() {
                let _ = reg_write_hkcu_string(&subkey, "IconUri", &p.to_string_lossy());
            }
        }
    });

    let icon_xml = icon_path
        .filter(|p| p.exists())
        .map(|p| {
            format!(
                "<image placement=\"appLogoOverride\" hint-crop=\"circle\" src=\"{}\"/>",
                escape_xml_text(&p.to_string_lossy())
            )
        })
        .unwrap_or_default();

    let xml_str = format!(
        "<toast><visual><binding template=\"ToastGeneric\">{icon_xml}<text>{}</text><text>{}</text></binding></visual></toast>",
        escape_xml_text(title),
        escape_xml_text(body),
    );

    let doc = XmlDocument::new().map_err(|e| format!("XmlDocument::new failed: {e}"))?;
    doc.LoadXml(&HSTRING::from(xml_str))
        .map_err(|e| format!("XmlDocument::LoadXml failed: {e}"))?;
    let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(app_id))
        .map_err(|e| format!("CreateToastNotifierWithId failed: {e}"))?;
    let toast = ToastNotification::CreateToastNotification(&doc)
        .map_err(|e| format!("CreateToastNotification failed: {e}"))?;
    notifier
        .Show(&toast)
        .map_err(|e| format!("Toast Show failed: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excluded_worker_tree_contains_root_when_set() {
        let prev = EXCLUDED_WORKER_ROOT_PID.load(Ordering::SeqCst);
        let me = std::process::id();
        set_excluded_worker_pid(me);
        let tree = excluded_process_tree();
        assert!(tree.contains(&me));
        set_excluded_worker_pid(prev);
    }

    #[test]
    fn smtc_position_advances_past_ten_minutes_uninterrupted() {
        let base_ts = 1_700_000_000_000_i64;
        // 30 minutes of continuous playback without SMTC re-emitting LastUpdatedTime
        let thirty_min = 1800_i64 * 10_000_000;
        let one_hour = 3600_i64 * 10_000_000;
        let (pos, dur) =
            compute_smtc_position_ms(0, one_hour, base_ts, base_ts + thirty_min, true, 1.0);
        assert_eq!(pos, 1_800_000);
        assert_eq!(dur, 3_600_000);

        // 1.5x playback speed over 20 minutes -> 30 minutes
        let twenty_min = 1200_i64 * 10_000_000;
        let (pos_fast, _) =
            compute_smtc_position_ms(0, one_hour, base_ts, base_ts + twenty_min, true, 1.5);
        assert_eq!(pos_fast, 1_800_000);

        // Caps at video duration
        let two_hours = 7200_i64 * 10_000_000;
        let (pos_cap, _) =
            compute_smtc_position_ms(0, one_hour, base_ts, base_ts + two_hours, true, 1.0);
        assert_eq!(pos_cap, 3_600_000);
    }

    #[test]
    fn rejects_non_http_external_urls() {
        assert!(open_external_url("javascript:alert(1)").is_err());
        assert!(open_external_url("C:\\Windows\\explorer.exe").is_err());
    }

    #[test]
    fn detects_window_occlusion_over_video_or_subtitle_band() {
        let vis = (100, 100, 1100, 700);
        // Empty or non-overlapping / tiny top-corner widget stays visible.
        assert!(!is_rect_occluded_by_windows(vis, &[]));
        assert!(!is_rect_occluded_by_windows(
            vis,
            &[RECT {
                left: 1120,
                top: 100,
                right: 1600,
                bottom: 700
            }]
        ));
        assert!(!is_rect_occluded_by_windows(
            vis,
            &[RECT {
                left: 100,
                top: 100,
                right: 320,
                bottom: 240
            }]
        ));

        // Window overlapping the lower subtitle area hides subtitles.
        assert!(is_rect_occluded_by_windows(
            vis,
            &[RECT {
                left: 350,
                top: 480,
                right: 950,
                bottom: 850
            }]
        ));

        // Maximized / large foreground app covering >=50% hides subtitles.
        assert!(is_rect_occluded_by_windows(
            vis,
            &[RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080
            }]
        ));
    }

    #[test]
    fn escapes_toast_xml_safely() {
        let escaped = escape_xml_text("Auto & Dub <\"v0.1\"> 'test'");
        assert_eq!(escaped, "Auto &amp; Dub &lt;&quot;v0.1&quot;&gt; &apos;test&apos;");
    }

    #[test]
    fn single_instance_mutex_blocks_second_acquire_until_dropped() {
        let name = format!("Local\\AutoDubTestSingleInstance_{}", std::process::id());
        let first = acquire_single_instance(&name, None);
        assert!(first.is_some());
        let second = acquire_single_instance(&name, None);
        assert!(second.is_none());
        drop(first);
        let third = acquire_single_instance(&name, None);
        assert!(third.is_some());
    }

    #[test]
    fn detects_coccoc_and_arbitrary_chromium_gecko_browsers() {
        // Cốc Cốc uses browser.exe and Chrome_WidgetWin_1
        assert!(is_browser_window_candidate(
            "browser.exe",
            "Chrome_WidgetWin_1",
            "Rust Tutorial - YouTube - Cốc Cốc"
        ));
        // Unknown / custom Chromium fork or Firefox fork matched by class or YouTube title
        assert!(is_browser_window_candidate(
            "myfork.exe",
            "Chrome_WidgetWin_1",
            "Any Page"
        ));
        assert!(is_browser_window_candidate(
            "zen.exe",
            "MozillaWindowClass",
            "Music Video - YouTube"
        ));
        assert!(is_browser_window_candidate(
            "customclient.exe",
            "CustomFrame",
            "Documentary - YouTube"
        ));
        // Non-browser apps & AutoDub itself are rejected even with Chrome_WidgetWin_1
        assert!(!is_browser_window_candidate(
            "code.exe",
            "Chrome_WidgetWin_1",
            "youtube.rs - Visual Studio Code"
        ));
        assert!(!is_browser_window_candidate(
            "spotify.exe",
            "Chrome_WidgetWin_0",
            "Spotify Free"
        ));
        assert!(!is_browser_window_candidate(
            "msedgewebview2.exe",
            "Chrome_WidgetWin_1",
            "Auto Dub Overlay"
        ));
    }

    #[test]
    fn matches_smtc_sessions_system_wide_while_filtering_audio_players() {
        let exes = vec!["browser.exe".to_string(), "vivaldi.exe".to_string()];
        let titles = vec!["Live Stream 2026 - YouTube - Cốc Cốc".to_string()];

        // Cốc Cốc SMTC AUMID or unknown AUMID matched by window title or exe stem
        assert!(is_smtc_session_candidate(
            "coccoc.browser",
            "Live Stream 2026",
            120_000,
            &exes,
            &titles,
            Some("browser.exe"),
        ));
        assert!(is_smtc_session_candidate(
            "custom.app.id",
            "Live Stream 2026",
            60_000,
            &exes,
            &titles,
            None,
        ));
        // Spotify / AutoDub excluded unless explicitly YouTube
        assert!(!is_smtc_session_candidate(
            "spotify.exe",
            "Some Track",
            200_000,
            &exes,
            &titles,
            None,
        ));
        assert!(!is_smtc_session_candidate(
            "one.d3s.autodub",
            "Vietnamese Narration",
            20_000,
            &exes,
            &titles,
            None,
        ));
    }

    #[test]
    fn native_window_hide_show_handles_null_hwnd_safely() {
        hide_window_native(0);
        show_window_native(0);
    }
}
