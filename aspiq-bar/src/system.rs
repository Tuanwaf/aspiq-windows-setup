// Small system switches the utilities drawer uses: Windows' dark mode, keep awake, power modes, the record shortcut,
// and the theme's settings (shared with YASB's welcome guide).

use std::sync::mpsc;
use std::sync::Mutex;

use windows::core::{w, GUID, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Power::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const PERSONALIZE: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");

fn reg_dword(key: HKEY, path: PCWSTR, name: PCWSTR) -> Option<u32> {
    let mut v = 0u32;
    let mut size = 4u32;
    unsafe { RegGetValueW(key, path, name, RRF_RT_REG_DWORD, None, Some(&mut v as *mut u32 as *mut _), Some(&mut size)).ok().ok()? };
    Some(v)
}

/// Apps use the dark theme.
pub fn dark() -> bool {
    reg_dword(HKEY_CURRENT_USER, PERSONALIZE, w!("AppsUseLightTheme")) == Some(0)
}

pub fn set_dark(dark: bool) {
    let v: u32 = if dark { 0 } else { 1 };
    unsafe {
        for name in [w!("AppsUseLightTheme"), w!("SystemUsesLightTheme")] {
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, PERSONALIZE, name, REG_DWORD.0, Some(&v as *const u32 as *const _), 4);
        }
        let _ = SendNotifyMessageW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(w!("ImmersiveColorSet").as_ptr() as isize));
    }
}

static AWAKE: Mutex<Option<mpsc::Sender<()>>> = Mutex::new(None);

pub fn awake() -> bool {
    AWAKE.lock().unwrap().is_some()
}

/// Keeps the PC and display awake (per thread state, so one thread holds it) until switched off or the app quits.
pub fn set_awake(on: bool) {
    let mut a = AWAKE.lock().unwrap();
    if on == a.is_some() {
        return;
    }
    if on {
        let (tx, rx) = mpsc::channel::<()>();
        std::thread::spawn(move || unsafe {
            SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED);
            let _ = rx.recv();
            SetThreadExecutionState(ES_CONTINUOUS);
        });
        *a = Some(tx);
    } else if let Some(tx) = a.take() {
        let _ = tx.send(());
    }
}

/// Power modes (the overlay schemes of the Balanced plan).
pub const MODES: [(&str, &str, GUID); 3] = [
    ("efficiency", "Efficiency", GUID::from_u128(0x961cc777_2547_4f9d_8174_7d86181b8a7a)),
    ("balanced", "Balanced", GUID::zeroed()),
    ("performance", "Performance", GUID::from_u128(0xded574b5_45a0_4f42_8737_46345c09c238)),
];

type GetMode = unsafe extern "system" fn(*mut GUID) -> u32;
type SetMode = unsafe extern "system" fn(*const GUID) -> u32;

fn powrprof(name: windows::core::PCSTR) -> Option<unsafe extern "system" fn() -> isize> {
    unsafe {
        let m = LoadLibraryW(w!("powrprof.dll")).ok()?;
        GetProcAddress(m, name)
    }
}

/// The AC power mode's id, if this PC's plan has power modes.
pub fn power_mode() -> Option<&'static str> {
    unsafe {
        // the modes exist only on the Balanced personality
        let mut scheme: *mut GUID = std::ptr::null_mut();
        if PowerGetActiveScheme(None, &mut scheme).is_err() || scheme.is_null() {
            return None;
        }
        let mut personality = 0u32;
        let r = PowerReadACValueIndex(None, Some(scheme), Some(&GUID::from_u128(0xfea3413e_7e05_4911_9a71_700331f1c294)), Some(&GUID::from_u128(0x245d8541_3943_4422_b025_13a784f679b7)), &mut personality);
        let _ = windows::Win32::Foundation::LocalFree(HLOCAL(scheme as *mut _));
        if r.0 != 0 || personality != 2 {
            return None;
        }
        let f: GetMode = std::mem::transmute(powrprof(windows::core::s!("PowerGetUserConfiguredACPowerMode"))?);
        let mut g = GUID::zeroed();
        if f(&mut g) != 0 {
            return None;
        }
        MODES.iter().find(|m| m.2 == g).map(|m| m.0)
    }
}

pub fn set_power_mode(id: &str) {
    let Some(m) = MODES.iter().find(|m| m.0 == id) else { return };
    unsafe {
        if let Some(f) = powrprof(windows::core::s!("PowerSetUserConfiguredACPowerMode")) {
            let f: SetMode = std::mem::transmute(f);
            f(&m.2);
        }
    }
}

/// The theme's settings (FrameWelcome's settings.json, shared with YASB).
pub fn settings() -> serde_json::Value {
    let p = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join(r"YASB\data\ashbornxs.yasbelestia\FrameWelcome\settings.json");
    std::fs::read_to_string(p).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(serde_json::Value::Null)
}

/// Presses the recorder's start/stop shortcut: Alt+F9 (NVIDIA), else Win+Alt+R (Game Bar).
pub fn press_record(recorder: &str) {
    let keys: &[u16] = if recorder == "nvidia" { &[0x12, 0x78] } else { &[0x5B, 0x12, 0x52] };
    let input = |vk: u16, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, ..Default::default() } },
    };
    let down: Vec<INPUT> = keys.iter().map(|&k| input(k, false)).collect();
    let up: Vec<INPUT> = keys.iter().rev().map(|&k| input(k, true)).collect();
    std::thread::spawn(move || unsafe {
        SendInput(&down, std::mem::size_of::<INPUT>() as i32);
        std::thread::sleep(std::time::Duration::from_millis(60));
        SendInput(&up, std::mem::size_of::<INPUT>() as i32);
    });
}
