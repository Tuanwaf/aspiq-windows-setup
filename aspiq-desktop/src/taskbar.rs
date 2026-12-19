// Keeps the Windows taskbar hidden for the YASB frame, and makes a lone press of the Windows key open the theme's
// launcher (Alt+Space) instead of the Start menu. Win+key shortcuts still work; Ctrl+Esc still opens Start.
// A port of taskbar-hider.ps1. The hook only looks at whether a key is the Windows key and whether another key was
// pressed while it was held. Nothing is logged or saved.

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{keybd_event, KEYEVENTF_KEYUP};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::util::wide;

pub const TIMER_HIDE: usize = 1;
pub const TIMER_ALT_SPACE: usize = 2;

const VK_LWIN: u32 = 0x5B;
const VK_RWIN: u32 = 0x5C;
const VK_MENU: u8 = 0x12;
const VK_SPACE: u8 = 0x20;
const VK_MASK: u8 = 0xE8; // unassigned

static HOOK: AtomicIsize = AtomicIsize::new(0);
static OWNER: AtomicIsize = AtomicIsize::new(0); // the tray window, which owns the timers
static WIN_DOWN: AtomicBool = AtomicBool::new(false);
static WIN_USED: AtomicBool = AtomicBool::new(false);
pub static ENABLED: AtomicBool = AtomicBool::new(false);

fn for_each_taskbar(mut f: impl FnMut(HWND)) {
    unsafe {
        let main_cls = wide("Shell_TrayWnd");
        let main = FindWindowW(main_cls.as_ptr(), std::ptr::null());
        if !main.is_null() {
            f(main);
        }
        let cls = wide("Shell_SecondaryTrayWnd");
        let mut other: HWND = std::ptr::null_mut();
        loop {
            other = FindWindowExW(std::ptr::null_mut(), other, cls.as_ptr(), std::ptr::null());
            if other.is_null() {
                break;
            }
            f(other);
        }
    }
}

pub fn hide_taskbars() {
    for_each_taskbar(|h| unsafe {
        if IsWindowVisible(h) != 0 {
            ShowWindow(h, SW_HIDE);
        }
    });
}

pub fn show_taskbars() {
    for_each_taskbar(|h| unsafe {
        ShowWindow(h, SW_SHOW);
    });
}

unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 {
        let k = &*(l as *const KBDLLHOOKSTRUCT);
        if k.flags & LLKHF_INJECTED == 0 {
            let msg = w as u32;
            let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
            let up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
            let is_win = k.vkCode == VK_LWIN || k.vkCode == VK_RWIN;
            if is_win && down && !WIN_DOWN.load(Ordering::Relaxed) {
                WIN_DOWN.store(true, Ordering::Relaxed);
                WIN_USED.store(false, Ordering::Relaxed);
            } else if !is_win && down && WIN_DOWN.load(Ordering::Relaxed) {
                WIN_USED.store(true, Ordering::Relaxed); // a Win+key shortcut: leave it to Windows
            } else if is_win && up && WIN_DOWN.load(Ordering::Relaxed) {
                WIN_DOWN.store(false, Ordering::Relaxed);
                if !WIN_USED.load(Ordering::Relaxed) {
                    // A lone Win press: a masking key stops Windows opening Start when Win is released, then the
                    // launcher's Alt+Space is sent once the Win release has gone through.
                    keybd_event(VK_MASK, 0, 0, 0);
                    keybd_event(VK_MASK, 0, KEYEVENTF_KEYUP, 0);
                    SetTimer(OWNER.load(Ordering::Relaxed) as HWND, TIMER_ALT_SPACE, 30, None);
                }
            }
        }
    }
    CallNextHookEx(HOOK.load(Ordering::Relaxed) as HHOOK, code, w, l)
}

/// Called from the tray window's WM_TIMER for TIMER_ALT_SPACE.
pub fn send_alt_space(owner: HWND) {
    unsafe {
        KillTimer(owner, TIMER_ALT_SPACE);
        keybd_event(VK_MENU, 0, 0, 0);
        keybd_event(VK_SPACE, 0, 0, 0);
        keybd_event(VK_SPACE, 0, KEYEVENTF_KEYUP, 0);
        keybd_event(VK_MENU, 0, KEYEVENTF_KEYUP, 0);
    }
}

/// Must run on the thread with the message loop (the tray window's).
pub fn enable(owner: HWND) {
    if ENABLED.swap(true, Ordering::Relaxed) {
        return;
    }
    OWNER.store(owner as isize, Ordering::Relaxed);
    unsafe {
        let h = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), GetModuleHandleW(std::ptr::null()), 0);
        HOOK.store(h as isize, Ordering::Relaxed);
        // Windows shows the taskbar again now and then (Explorer restarts, Start, fullscreen changes): hide it again
        SetTimer(owner, TIMER_HIDE, 400, None);
    }
    hide_taskbars();
}

pub fn disable(owner: HWND) {
    if !ENABLED.swap(false, Ordering::Relaxed) {
        return;
    }
    unsafe {
        KillTimer(owner, TIMER_HIDE);
        let h = HOOK.swap(0, Ordering::Relaxed);
        if h != 0 {
            UnhookWindowsHookEx(h as HHOOK);
        }
    }
    show_taskbars();
}
