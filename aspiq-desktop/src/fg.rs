// Foreground (focus) permission helpers for launching komorebi.
//
// komorebi exits at once with "failed call to AllowSetForegroundWindow" when it may not take focus. At logon something
// sets the session's foreground lock timeout to 2147483647 (never expires). So: set it to 0, and take focus with an
// invisible 1x1 tool window, then let any process take focus. Nothing is drawn and no input is faked.

use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::util::{process_name, wide};

static mut LAST_SET: bool = true;

pub fn set_lock_timeout(ms: u32) {
    unsafe {
        LAST_SET = SystemParametersInfoW(SPI_SETFOREGROUNDLOCKTIMEOUT, 0, ms as usize as *mut _, SPIF_SENDCHANGE) != 0;
    }
}

/// Foreground window, lock timeout and user idle time, for the log.
pub fn describe() -> String {
    unsafe {
        let mut timeout: u32 = 0;
        SystemParametersInfoW(SPI_GETFOREGROUNDLOCKTIMEOUT, 0, &mut timeout as *mut u32 as *mut _, 0);
        let mut li = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        GetLastInputInfo(&mut li);
        let idle = GetTickCount().wrapping_sub(li.dwTime) / 1000;
        let fg = GetForegroundWindow();
        let owner = if fg.is_null() {
            "none".to_string()
        } else {
            let mut pid = 0u32;
            GetWindowThreadProcessId(fg, &mut pid);
            format!("{} {}", process_name(pid), pid)
        };
        format!(
            "foreground {}, lock timeout {}{}, idle {} s",
            owner,
            timeout,
            if LAST_SET { "" } else { " (set to 0 failed)" },
            idle
        )
    }
}

pub struct Holder {
    pub got: bool,
    hwnd: isize,
}

impl Drop for Holder {
    fn drop(&mut self) {
        if self.hwnd != 0 {
            unsafe { PostMessageW(self.hwnd as HWND, WM_CLOSE, 0, 0) };
        }
    }
}

unsafe extern "system" fn holder_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_DESTROY {
        PostQuitMessage(0);
        return 0;
    }
    DefWindowProcW(h, msg, w, l)
}

/// Takes focus with an invisible window on its own thread, then allows any process to take focus.
pub fn take_foreground() -> Holder {
    let (tx, rx) = mpsc::channel::<(isize, bool)>();
    thread::spawn(move || unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let cls = wide("AspiqDesktopFocus");
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(holder_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: inst,
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: cls.as_ptr(),
        };
        RegisterClassW(&wc); // fails harmlessly when already registered
        let me = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            cls.as_ptr(),
            cls.as_ptr(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            inst,
            std::ptr::null(),
        );
        if me.is_null() {
            let _ = tx.send((0, false));
            return;
        }
        SetLayeredWindowAttributes(me, 0, 0, LWA_ALPHA); // fully transparent: never visible
        ShowWindow(me, SW_SHOWNOACTIVATE);
        let fg = GetForegroundWindow();
        let mut pid = 0u32;
        let fg_thread = if fg.is_null() { 0 } else { GetWindowThreadProcessId(fg, &mut pid) };
        let my_thread = GetCurrentThreadId();
        let attached = fg_thread != 0 && fg_thread != my_thread && AttachThreadInput(my_thread, fg_thread, 1) != 0;
        BringWindowToTop(me);
        SetForegroundWindow(me);
        if attached {
            AttachThreadInput(my_thread, fg_thread, 0);
        }
        let got = GetForegroundWindow() == me;
        AllowSetForegroundWindow(u32::MAX); // ASFW_ANY
        let _ = tx.send((me as isize, got));
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            if msg.message == WM_CLOSE && msg.hwnd == me {
                DestroyWindow(me);
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
    match rx.recv_timeout(Duration::from_secs(5)) {
        Ok((hwnd, got)) => Holder { got, hwnd },
        Err(_) => Holder { got: false, hwnd: 0 },
    }
}
