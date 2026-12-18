use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;

#[cfg(target_os = "windows")]
use windows::Win32::Foundation::{LPARAM, WPARAM};
#[cfg(target_os = "windows")]
use windows::Win32::System::Threading::GetCurrentThreadId;
#[cfg(target_os = "windows")]
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS,
};
#[cfg(target_os = "windows")]
use windows::Win32::UI::WindowsAndMessaging::{
    GetMessageW, PeekMessageW, PostThreadMessageW, MSG, PM_NOREMOVE, WM_APP, WM_HOTKEY,
};

pub const DEFAULT_HOTKEY: &str = "Alt+V";
pub const DEFAULT_VOICE_HOTKEY: &str = "Alt+M";
pub const DEFAULT_SUB_HOTKEY: &str = "Alt+S";
pub const DEFAULT_OPACITY_HOTKEY: &str = "Alt++/-";

pub const HOTKEY_PRESETS: &[&str] = &[
    "Alt+V",
    "Ctrl+Alt+D",
    "Alt+Shift+D",
    "Ctrl+Shift+D",
    "F9",
    "F8",
];

pub const VOICE_HOTKEY_PRESETS: &[&str] = &[
    "Alt+M",
    "Alt+A",
    "Ctrl+Alt+M",
    "Alt+Shift+M",
    "Ctrl+Shift+M",
    "F7",
];

pub const SUB_HOTKEY_PRESETS: &[&str] = &[
    "Alt+S",
    "Ctrl+Alt+S",
    "Alt+Shift+S",
    "Ctrl+Shift+S",
    "F10",
    "F6",
];

pub const OPACITY_HOTKEY_PRESETS: &[&str] = &[
    "Alt++/-",
    "Ctrl+Alt++/-",
    "Alt+Shift++/-",
    "Ctrl+Shift++/-",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyAction {
    Main = 1,
    Voice = 2,
    Sub = 3,
    OpacityUp = 4,
    OpacityDown = 5,
}

impl HotkeyAction {
    fn from_id(id: usize) -> Option<Self> {
        match id {
            1 => Some(Self::Main),
            2 => Some(Self::Voice),
            3 => Some(Self::Sub),
            4 | 6 | 8 => Some(Self::OpacityUp),
            5 | 7 => Some(Self::OpacityDown),
            _ => None,
        }
    }

    fn idx(self) -> usize {
        (self as usize) - 1
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotkeySpec {
    pub label: String,
    pub modifiers: u32,
    pub vk: u32,
}

/// Parses a human-friendly preset such as `"Alt+V"`, `"Alt+M"`, `"Alt+S"`, or `"F10"` into Win32 `(modifiers, vk)`.
pub fn parse_hotkey_preset(spec: &str) -> Option<HotkeySpec> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return None;
    }

    // MOD_ALT=1, MOD_CONTROL=2, MOD_SHIFT=4, MOD_NOREPEAT=16384
    const ALT: u32 = 1;
    const CTRL: u32 = 2;
    const SHIFT: u32 = 4;
    const NOREPEAT: u32 = 16384;

    let parts: Vec<String> = trimmed
        .split('+')
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| !s.is_empty())
        .collect();
    if parts.is_empty() {
        return None;
    }

    let mut mods: u32 = NOREPEAT;
    let key_part = parts.last()?.as_str();
    for m in &parts[..parts.len() - 1] {
        match m.as_str() {
            "ALT" => mods |= ALT,
            "CTRL" | "CONTROL" => mods |= CTRL,
            "SHIFT" => mods |= SHIFT,
            _ => return None,
        }
    }

    let vk: u32 = match key_part {
        "F6" => 0x75,
        "F7" => 0x76,
        "F8" => 0x77,
        "F9" => 0x78,
        "F10" => 0x79,
        s if s.len() == 1 => {
            let ch = s.chars().next()?;
            if ch.is_ascii_uppercase() || ch.is_ascii_digit() {
                ch as u32
            } else {
                return None;
            }
        }
        _ => return None,
    };

    Some(HotkeySpec {
        label: trimmed.to_string(),
        modifiers: mods,
        vk,
    })
}

/// Parses an opacity +/- modifier preset such as `"Alt++/-"`, `"Ctrl+Alt++/-"`, or `"Alt+Shift"`.
/// Returns Win32 `MOD_* | MOD_NOREPEAT` bitmask if at least one modifier key is present.
pub fn parse_opacity_modifier(spec: &str) -> Option<u32> {
    const ALT: u32 = 1;
    const CTRL: u32 = 2;
    const SHIFT: u32 = 4;
    const NOREPEAT: u32 = 16384;

    let upper = spec.trim().to_ascii_uppercase();
    let base = upper
        .trim_end_matches("+/-")
        .trim_end_matches('±')
        .trim_end_matches('+')
        .trim();
    if base.is_empty() {
        return None;
    }

    let mut mods: u32 = NOREPEAT;
    for part in base.split('+').map(|s| s.trim()).filter(|s| !s.is_empty()) {
        match part {
            "ALT" => mods |= ALT,
            "CTRL" | "CONTROL" => mods |= CTRL,
            "SHIFT" => mods |= SHIFT,
            _ => return None,
        }
    }
    if (mods & (ALT | CTRL | SHIFT)) == 0 {
        return None;
    }
    Some(mods)
}

#[derive(Clone)]
pub struct GlobalHotkeyManager {
    #[cfg(target_os = "windows")]
    thread_id: u32,
    statuses: Arc<Mutex<[Result<String, String>; 5]>>,
}

#[cfg(target_os = "windows")]
unsafe fn register_opacity_hotkeys(mods: u32) -> (Result<String, String>, Result<String, String>) {
    const VK_ADD: u32 = 0x6B;
    const VK_SUBTRACT: u32 = 0x6D;
    const VK_OEM_PLUS: u32 = 0xBB;
    const VK_OEM_MINUS: u32 = 0xBD;
    const MOD_SHIFT_BIT: u32 = 4;

    for id in 4..=8 {
        let _ = UnregisterHotKey(None, id);
    }

    let label = format_opacity_spec(mods);
    let r_plus = RegisterHotKey(None, 4, HOT_KEY_MODIFIERS(mods), VK_OEM_PLUS);
    let r_add = RegisterHotKey(None, 6, HOT_KEY_MODIFIERS(mods), VK_ADD);
    if (mods & MOD_SHIFT_BIT) == 0 {
        let _ = RegisterHotKey(None, 8, HOT_KEY_MODIFIERS(mods | MOD_SHIFT_BIT), VK_OEM_PLUS);
    }
    let up_status = if r_plus.is_ok() || r_add.is_ok() {
        Ok(format!("{label}(+)"))
    } else {
        Err(format!("Failed hotkey {label}(+)"))
    };

    let r_minus = RegisterHotKey(None, 5, HOT_KEY_MODIFIERS(mods), VK_OEM_MINUS);
    let r_sub = RegisterHotKey(None, 7, HOT_KEY_MODIFIERS(mods), VK_SUBTRACT);
    let down_status = if r_minus.is_ok() || r_sub.is_ok() {
        Ok(format!("{label}(-)"))
    } else {
        Err(format!("Failed hotkey {label}(-)"))
    };

    (up_status, down_status)
}

impl GlobalHotkeyManager {
    #[cfg(target_os = "windows")]
    pub fn start<F>(
        main_hotkey: &str,
        voice_hotkey: &str,
        sub_hotkey: &str,
        opacity_hotkey: &str,
        on_action: F,
    ) -> Self
    where
        F: Fn(HotkeyAction) + Send + Sync + 'static,
    {
        let statuses = Arc::new(Mutex::new([
            Err("Initializing...".to_string()),
            Err("Initializing...".to_string()),
            Err("Initializing...".to_string()),
            Err("Initializing...".to_string()),
            Err("Initializing...".to_string()),
        ]));
        let statuses_bg = Arc::clone(&statuses);

        let main_spec = parse_hotkey_preset(main_hotkey)
            .unwrap_or_else(|| parse_hotkey_preset(DEFAULT_HOTKEY).expect("valid default hotkey"));
        let voice_spec = parse_hotkey_preset(voice_hotkey)
            .unwrap_or_else(|| parse_hotkey_preset(DEFAULT_VOICE_HOTKEY).expect("valid voice hotkey"));
        let sub_spec = parse_hotkey_preset(sub_hotkey)
            .unwrap_or_else(|| parse_hotkey_preset(DEFAULT_SUB_HOTKEY).expect("valid sub hotkey"));
        let opacity_mods = parse_opacity_modifier(opacity_hotkey)
            .unwrap_or_else(|| parse_opacity_modifier(DEFAULT_OPACITY_HOTKEY).expect("valid opacity hotkey"));

        let (tid_tx, tid_rx) = mpsc::channel::<u32>();
        let callback = Arc::new(on_action);

        thread::spawn(move || unsafe {
            let tid = GetCurrentThreadId();
            let mut msg = MSG::default();
            let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
            let _ = tid_tx.send(tid);

            let initial_specs = [
                (HotkeyAction::Main, main_spec),
                (HotkeyAction::Voice, voice_spec),
                (HotkeyAction::Sub, sub_spec),
            ];

            for (act, spec) in initial_specs {
                let res = RegisterHotKey(
                    None,
                    act as i32,
                    HOT_KEY_MODIFIERS(spec.modifiers),
                    spec.vk,
                );
                if let Ok(mut st) = statuses_bg.lock() {
                    st[act.idx()] = res
                        .map(|_| spec.label)
                        .map_err(|e| format!("Failed hotkey {}: {e}", format_spec(spec.modifiers, spec.vk)));
                }
            }

            let (up_st, down_st) = register_opacity_hotkeys(opacity_mods);
            if let Ok(mut st) = statuses_bg.lock() {
                st[HotkeyAction::OpacityUp.idx()] = up_st;
                st[HotkeyAction::OpacityDown.idx()] = down_st;
            }

            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                if msg.message == WM_HOTKEY {
                    if let Some(act) = HotkeyAction::from_id(msg.wParam.0) {
                        callback(act);
                    }
                } else if msg.message >= WM_APP + 1 && msg.message <= WM_APP + 3 {
                    if let Some(act) = HotkeyAction::from_id((msg.message - WM_APP) as usize) {
                        let hk_id = act as i32;
                        let _ = UnregisterHotKey(None, hk_id);
                        let new_mods = msg.wParam.0 as u32;
                        let new_vk = msg.lParam.0 as u32;
                        let res = RegisterHotKey(
                            None,
                            hk_id,
                            HOT_KEY_MODIFIERS(new_mods),
                            new_vk,
                        );
                        if let Ok(mut st) = statuses_bg.lock() {
                            st[act.idx()] = match res {
                                Ok(()) => Ok(format_spec(new_mods, new_vk)),
                                Err(e) => Err(format!("Failed hotkey: {e}")),
                            };
                        }
                    }
                } else if msg.message == WM_APP + 4 {
                    let new_mods = msg.wParam.0 as u32;
                    let (up_st, down_st) = register_opacity_hotkeys(new_mods);
                    if let Ok(mut st) = statuses_bg.lock() {
                        st[HotkeyAction::OpacityUp.idx()] = up_st;
                        st[HotkeyAction::OpacityDown.idx()] = down_st;
                    }
                }
            }

            for id in 1..=8 {
                let _ = UnregisterHotKey(None, id);
            }
        });

        let thread_id = tid_rx.recv().unwrap_or(0);
        Self {
            thread_id,
            statuses,
        }
    }

    #[cfg(not(target_os = "windows"))]
    pub fn start<F>(
        main_hotkey: &str,
        voice_hotkey: &str,
        sub_hotkey: &str,
        opacity_hotkey: &str,
        _on_action: F,
    ) -> Self
    where
        F: Fn(HotkeyAction) + Send + Sync + 'static,
    {
        Self {
            statuses: Arc::new(Mutex::new([
                Ok(main_hotkey.to_string()),
                Ok(voice_hotkey.to_string()),
                Ok(sub_hotkey.to_string()),
                Ok(opacity_hotkey.to_string()),
                Ok(opacity_hotkey.to_string()),
            ])),
        }
    }

    pub fn rebind_action(&self, action: HotkeyAction, spec_str: &str) -> Result<String, String> {
        if matches!(action, HotkeyAction::OpacityUp | HotkeyAction::OpacityDown) {
            let Some(mods) = parse_opacity_modifier(spec_str) else {
                return Err(format!("Invalid opacity hotkey: {spec_str}"));
            };
            #[cfg(target_os = "windows")]
            if self.thread_id != 0 {
                unsafe {
                    let _ = PostThreadMessageW(
                        self.thread_id,
                        WM_APP + 4,
                        WPARAM(mods as usize),
                        LPARAM(0),
                    );
                }
                thread::sleep(std::time::Duration::from_millis(35));
                return self.status_for(HotkeyAction::OpacityUp);
            }
            return Ok(spec_str.to_string());
        }

        let Some(spec) = parse_hotkey_preset(spec_str) else {
            return Err(format!("Invalid hotkey: {spec_str}"));
        };
        #[cfg(target_os = "windows")]
        if self.thread_id != 0 {
            let msg_id = WM_APP + (action as u32);
            unsafe {
                let _ = PostThreadMessageW(
                    self.thread_id,
                    msg_id,
                    WPARAM(spec.modifiers as usize),
                    LPARAM(spec.vk as isize),
                );
            }
            thread::sleep(std::time::Duration::from_millis(35));
            return self.status_for(action);
        }
        Ok(spec.label)
    }

    pub fn rebind(&self, spec_str: &str) -> Result<String, String> {
        self.rebind_action(HotkeyAction::Main, spec_str)
    }

    pub fn status_for(&self, action: HotkeyAction) -> Result<String, String> {
        self.statuses
            .lock()
            .map(|g| g[action.idx()].clone())
            .unwrap_or_else(|_| Err("Hotkey mutex error".into()))
    }

    pub fn current_status(&self) -> Result<String, String> {
        self.status_for(HotkeyAction::Main)
    }
}

#[cfg(target_os = "windows")]
fn format_opacity_spec(mods: u32) -> String {
    let mut parts = Vec::new();
    if (mods & 2) != 0 {
        parts.push("Ctrl");
    }
    if (mods & 1) != 0 {
        parts.push("Alt");
    }
    if (mods & 4) != 0 {
        parts.push("Shift");
    }
    format!("{}++/-", parts.join("+"))
}

#[cfg(target_os = "windows")]
fn format_spec(mods: u32, vk: u32) -> String {
    let mut parts = Vec::new();
    if (mods & 2) != 0 {
        parts.push("Ctrl".to_string());
    }
    if (mods & 1) != 0 {
        parts.push("Alt".to_string());
    }
    if (mods & 4) != 0 {
        parts.push("Shift".to_string());
    }
    let key = match vk {
        0x75 => "F6".to_string(),
        0x76 => "F7".to_string(),
        0x77 => "F8".to_string(),
        0x78 => "F9".to_string(),
        0x79 => "F10".to_string(),
        v if (0x30..=0x5A).contains(&v) => {
            char::from_u32(v).map(|c| c.to_string()).unwrap_or_default()
        }
        _ => format!("0x{vk:X}"),
    };
    parts.push(key);
    parts.join("+")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_hotkey_presets() {
        let alt_v = parse_hotkey_preset("Alt+V").unwrap();
        assert_eq!(alt_v.modifiers, 1 | 16384);
        assert_eq!(alt_v.vk, b'V' as u32);

        let alt_m = parse_hotkey_preset("Alt+M").unwrap();
        assert_eq!(alt_m.modifiers, 1 | 16384);
        assert_eq!(alt_m.vk, b'M' as u32);

        let alt_s = parse_hotkey_preset("Alt+S").unwrap();
        assert_eq!(alt_s.modifiers, 1 | 16384);
        assert_eq!(alt_s.vk, b'S' as u32);

        let f10 = parse_hotkey_preset("F10").unwrap();
        assert_eq!(f10.modifiers, 16384);
        assert_eq!(f10.vk, 0x79);

        assert!(parse_hotkey_preset("InvalidKeyName").is_none());
        assert_eq!(HotkeyAction::from_id(1), Some(HotkeyAction::Main));
        assert_eq!(HotkeyAction::from_id(2), Some(HotkeyAction::Voice));
        assert_eq!(HotkeyAction::from_id(3), Some(HotkeyAction::Sub));
        assert_eq!(HotkeyAction::from_id(4), Some(HotkeyAction::OpacityUp));
        assert_eq!(HotkeyAction::from_id(6), Some(HotkeyAction::OpacityUp));
        assert_eq!(HotkeyAction::from_id(8), Some(HotkeyAction::OpacityUp));
        assert_eq!(HotkeyAction::from_id(5), Some(HotkeyAction::OpacityDown));
        assert_eq!(HotkeyAction::from_id(7), Some(HotkeyAction::OpacityDown));

        assert_eq!(parse_opacity_modifier("Alt++/-"), Some(1 | 16384));
        assert_eq!(parse_opacity_modifier("Ctrl+Alt++/-"), Some(2 | 1 | 16384));
        assert_eq!(parse_opacity_modifier("Alt+Shift++/-"), Some(1 | 4 | 16384));
        assert_eq!(parse_opacity_modifier("Ctrl+Shift++/-"), Some(2 | 4 | 16384));
        assert!(parse_opacity_modifier("+/-").is_none());
    }
}
