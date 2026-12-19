// The foreground window, as YASB's ActiveWindowTracker sees it: WinEvent hooks for foreground and title changes
// (out of context, on the UI thread), ignoring the shell's own windows and our own. Keeps the last valid window when
// an ignored one takes focus.

use std::cell::RefCell;

use windows::Win32::Foundation::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Default, Debug)]
pub struct Window {
    pub hwnd: isize,
    pub title: String,
    pub class: String,
    pub exe_path: String,
    /// File description of the program, else its file name without .exe
    pub app_name: String,
}

thread_local! {
    static CURRENT: RefCell<Option<Window>> = const { RefCell::new(None) };
}

pub fn current() -> Option<Window> {
    CURRENT.with(|c| c.borrow().clone())
}

unsafe fn text(h: HWND) -> String {
    let mut buf = [0u16; 512];
    let n = GetWindowTextW(h, &mut buf);
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

unsafe fn class(h: HWND) -> String {
    let mut buf = [0u16; 256];
    let n = GetClassNameW(h, &mut buf);
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// FileDescription from the exe's version resource.
pub fn file_description(path: &str) -> Option<String> {
    use windows::Win32::Storage::FileSystem::*;
    unsafe {
        let w: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
        let p = windows::core::PCWSTR(w.as_ptr());
        let size = GetFileVersionInfoSizeW(p, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(p, 0, size, data.as_mut_ptr() as *mut _).ok()?;
        // the first translation
        let mut ptr = std::ptr::null_mut();
        let mut len = 0u32;
        let q: Vec<u16> = "\\VarFileInfo\\Translation".encode_utf16().chain(Some(0)).collect();
        if !VerQueryValueW(data.as_ptr() as *const _, windows::core::PCWSTR(q.as_ptr()), &mut ptr, &mut len).as_bool() || len < 4 {
            return None;
        }
        let lang = *(ptr as *const u16);
        let cp = *(ptr as *const u16).add(1);
        let key = format!("\\StringFileInfo\\{lang:04x}{cp:04x}\\FileDescription");
        let q: Vec<u16> = key.encode_utf16().chain(Some(0)).collect();
        if !VerQueryValueW(data.as_ptr() as *const _, windows::core::PCWSTR(q.as_ptr()), &mut ptr, &mut len).as_bool() || len == 0 {
            return None;
        }
        let s = std::slice::from_raw_parts(ptr as *const u16, len as usize);
        let s = String::from_utf16_lossy(s).trim_end_matches('\0').trim().to_string();
        (!s.is_empty()).then_some(s)
    }
}

const IGNORED_TITLES: [&str; 6] = ["", "FolderView", "Program Manager", "Search", "Start", "OperationStatusWindow"];
const IGNORED_CLASSES: [&str; 5] = ["WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "TopLevelWindowForOverflowXamlIsland", "Windows.UI.Core.CoreWindow"];
const IGNORED_EXES: [&str; 4] = ["searchhost.exe", "komorebi.exe", "yasb.exe", "flow.launcher.exe"];

unsafe fn read(h: HWND) -> Option<Window> {
    if h.0.is_null() || !IsWindowVisible(h).as_bool() {
        return None;
    }
    let mut pid = 0;
    GetWindowThreadProcessId(h, Some(&mut pid));
    if pid == std::process::id() {
        return None;
    }
    let title = text(h);
    let class = class(h);
    if IGNORED_TITLES.contains(&title.as_str()) || IGNORED_CLASSES.contains(&class.as_str()) {
        return None;
    }
    // the same window again: only its title can have changed
    if let Some(mut same) = current().filter(|w| w.hwnd == h.0 as isize) {
        same.title = title;
        return Some(same);
    }
    let exe_path = crate::win::window_exe(h.0 as isize).unwrap_or_default();
    let exe = exe_path.rsplit('\\').next().unwrap_or("").to_lowercase();
    if IGNORED_EXES.contains(&exe.as_str()) {
        return None;
    }
    let app_name = crate::apps::window_app_id(h.0 as isize)
        .strip_prefix("aumid:")
        .and_then(crate::apps::aumid_name)
        .or_else(|| file_description(&exe_path))
        .unwrap_or_else(|| {
        let n = exe_path.rsplit('\\').next().unwrap_or("");
        n.strip_suffix(".exe").or(n.strip_suffix(".EXE")).unwrap_or(n).to_string()
    });
    Some(Window { hwnd: h.0 as isize, title, class, exe_path, app_name })
}

/// Re-reads the foreground window; returns true when what is shown changed.
pub fn refresh() -> bool {
    let w = unsafe { read(GetForegroundWindow()) };
    CURRENT.with(|c| {
        let mut c = c.borrow_mut();
        match w {
            Some(w) => {
                let changed = c.as_ref().map(|o| (o.hwnd, &o.title)) != Some((w.hwnd, &w.title));
                *c = Some(w);
                changed
            }
            None => {
                // the last valid window stays, unless it's gone
                if let Some(o) = c.as_ref() {
                    if !unsafe { IsWindow(HWND(o.hwnd as *mut _)) }.as_bool() {
                        *c = None;
                        return true;
                    }
                }
                false
            }
        }
    })
}

unsafe extern "system" fn on_event(_: HWINEVENTHOOK, event: u32, h: HWND, id_object: i32, _: i32, _: u32, _: u32) {
    if event == EVENT_OBJECT_DESTROY {
        // only our window going away matters
        let ours = current().is_some_and(|w| w.hwnd == h.0 as isize);
        if id_object != OBJID_WINDOW.0 || !ours {
            return;
        }
    }
    if event == EVENT_OBJECT_NAMECHANGE {
        // only the foreground window's own title
        if id_object != OBJID_WINDOW.0 || h != GetForegroundWindow() {
            return;
        }
    }
    if refresh() {
        crate::host::notify();
    }
}

/// Installs the hooks on this (UI) thread. Must be called from a thread with a message loop.
pub fn follow() {
    unsafe {
        refresh();
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(on_event), 0, 0, flags);
        SetWinEventHook(EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MINIMIZEEND, None, Some(on_event), 0, 0, flags);
        SetWinEventHook(EVENT_OBJECT_DESTROY, EVENT_OBJECT_DESTROY, None, Some(on_event), 0, 0, flags);
        SetWinEventHook(EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE, None, Some(on_event), 0, 0, flags);
    }
}

/// YASB's close_application: SC_CLOSE to the root owner, WM_CLOSE if it hangs.
pub fn close(hwnd: isize) {
    unsafe {
        let root = GetAncestor(HWND(hwnd as *mut _), GA_ROOTOWNER);
        let target = if root.0.is_null() { HWND(hwnd as *mut _) } else { root };
        let mut out = 0usize;
        let ok = SendMessageTimeoutW(target, WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0), SMTO_ABORTIFHUNG, 2000, Some(&mut out));
        if ok.0 == 0 {
            let _ = PostMessageW(target, WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}
