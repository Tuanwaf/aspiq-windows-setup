// aspiq-desktop: one tray app that starts and looks after the tiling desktop.
//
//   aspiq-desktop.exe              run (one copy at a time); started at login from the HKCU Run key
//   aspiq-desktop.exe --dry-run    check and log only: starts, stops and hides nothing (to try it next to the old tools)
//   aspiq-desktop.exe --no-taskbar don't hide the taskbar / take over the Windows key
//   aspiq-desktop.exe --no-slide   don't start workspace-slide
//   aspiq-desktop.exe --restart    restart everything (komorebi, whkd, the bar): asks the running copy, or starts one
//                                  (the "Aspiq Restart" shortcut; Ctrl+Alt+Shift+R does the same)
//
// Log: %LOCALAPPDATA%\AspiqDesktop\aspiq-desktop.log. Quitting leaves komorebi, whkd and YASB running and shows the
// taskbar again.

#![windows_subsystem = "windows"]

mod fg;
mod slide;
mod supervisor;
mod taskbar;
mod util;

use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Shell::{
    ShellExecuteW, Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use util::*;

const WM_TRAY: u32 = WM_APP + 1;

const ID_STATUS: usize = 1;
const ID_RESTART_ALL: usize = 10;
const ID_RESTART_BAR: usize = 11;
const ID_START: usize = 12;
const ID_STOP: usize = 13;
const ID_SLIDE: usize = 20;
const ID_INSTANT: usize = 21;
const ID_TASKBAR: usize = 30;
const ID_PAUSE: usize = 31;
const ID_LOG: usize = 40;
const ID_LOG_DIR: usize = 41;
const ID_BAR_ASPIQ: usize = 50;
const ID_BAR_YASB: usize = 51;
const ID_QUIT: usize = 99;

/// Sent by `aspiq-desktop.exe --restart` to the running copy (and by the recovery hotkey): restart everything.
const WM_RESTART_ALL: u32 = WM_APP + 2;
const HOTKEY_RESTART: i32 = 1;

static mut TASKBAR_CREATED: u32 = 0;
static mut ICON: HICON = std::ptr::null_mut();
static WANT_TASKBAR: AtomicBool = AtomicBool::new(true);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |a: &str| args.iter().any(|x| x.eq_ignore_ascii_case(a));
    let dry = has("--dry-run");
    supervisor::DRY_RUN.store(dry, Ordering::Relaxed);
    WANT_TASKBAR.store(!dry && !has("--no-taskbar"), Ordering::Relaxed);
    let want_slide = !dry && !has("--no-slide");

    unsafe {
        let name = wide(if dry { "Local\\AspiqDesktopDryRun" } else { "Local\\AspiqDesktop" });
        let _mutex = CreateMutexW(std::ptr::null(), 1, name.as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // already running: --restart (the "Aspiq Restart" shortcut) asks that copy to restart everything
            if has("--restart") {
                let w = FindWindowW(wide("AspiqDesktopTray").as_ptr(), std::ptr::null());
                if !w.is_null() {
                    PostMessageW(w, WM_RESTART_ALL, 0, 0);
                }
            }
            return;
        }
        trim_log();
        log(format!("aspiq-desktop {} started{}", env!("CARGO_PKG_VERSION"), if dry { " (dry run)" } else { "" }));

        let hwnd = create_window();
        if hwnd.is_null() {
            log("could not create the tray window");
            return;
        }
        add_icon(hwnd, NIM_ADD);
        // Ctrl+Alt+Shift+R: restart everything, even with no bar to click
        if RegisterHotKey(hwnd, HOTKEY_RESTART, MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT, b'R' as u32) == 0 {
            log("could not register Ctrl+Alt+Shift+R");
        }
        if WANT_TASKBAR.load(Ordering::Relaxed) {
            taskbar::enable(hwnd);
        }

        thread::spawn(|| {
            supervisor::start_all();
            supervisor::watch();
        });
        if want_slide {
            thread::spawn(slide::keep_running);
        }

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        taskbar::disable(hwnd);
        add_icon(hwnd, NIM_DELETE);
        log("aspiq-desktop quit");
    }
}

unsafe fn create_window() -> HWND {
    let inst = GetModuleHandleW(std::ptr::null());
    let cls = wide("AspiqDesktopTray");
    let wc = WNDCLASSW {
        style: 0,
        lpfnWndProc: Some(wndproc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: inst,
        hIcon: std::ptr::null_mut(),
        hCursor: std::ptr::null_mut(),
        hbrBackground: std::ptr::null_mut(),
        lpszMenuName: std::ptr::null(),
        lpszClassName: cls.as_ptr(),
    };
    RegisterClassW(&wc);
    TASKBAR_CREATED = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
    // The icon file next to the exe, else the standard application icon
    let ico = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("aspiq-desktop.ico")));
    if let Some(p) = ico.filter(|p| p.exists()) {
        ICON = LoadImageW(
            std::ptr::null_mut(),
            wide(&p.to_string_lossy()).as_ptr(),
            IMAGE_ICON,
            0,
            0,
            LR_LOADFROMFILE | LR_DEFAULTSIZE,
        ) as HICON;
    }
    if ICON.is_null() {
        ICON = LoadIconW(std::ptr::null_mut(), IDI_APPLICATION);
    }
    // A hidden top-level window (not message-only, so it gets TaskbarCreated when Explorer restarts)
    CreateWindowExW(
        WS_EX_TOOLWINDOW,
        cls.as_ptr(),
        wide("Aspiq Desktop").as_ptr(),
        WS_POPUP,
        0,
        0,
        0,
        0,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        inst,
        std::ptr::null(),
    )
}

unsafe fn add_icon(hwnd: HWND, op: u32) {
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.uCallbackMessage = WM_TRAY;
    nid.hIcon = ICON;
    let tip = if supervisor::DRY_RUN.load(Ordering::Relaxed) { "Aspiq Desktop (dry run)" } else { "Aspiq Desktop" };
    for (i, c) in tip.encode_utf16().take(127).enumerate() {
        nid.szTip[i] = c;
    }
    Shell_NotifyIconW(op, &nid);
}

unsafe fn append(menu: HMENU, id: usize, text: &str, checked: bool, enabled: bool) {
    let mut flags = MF_STRING;
    if checked {
        flags |= MF_CHECKED;
    }
    if !enabled {
        flags |= MF_GRAYED;
    }
    AppendMenuW(menu, flags, id, wide(text).as_ptr());
}

unsafe fn show_menu(hwnd: HWND) {
    let menu = CreatePopupMenu();
    let dry = supervisor::DRY_RUN.load(Ordering::Relaxed);
    let style = slide::style();
    append(menu, ID_STATUS, &supervisor::status_line(), false, false);
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    append(menu, ID_RESTART_ALL, "Restart everything\tCtrl+Alt+Shift+R", false, true);
    append(menu, ID_RESTART_BAR, "Restart the bar", false, true);
    append(menu, ID_START, "Start tiling", false, !is_running("komorebi"));
    append(menu, ID_STOP, "Stop tiling", false, is_running("komorebi") || is_running("whkd") || is_running("yasb") || is_running("aspiq-bar"));
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    let aspiq = supervisor::use_aspiq_bar();
    append(menu, ID_BAR_ASPIQ, "Bar: Aspiq (native)", aspiq, supervisor::aspiq_bar_exe().exists());
    append(menu, ID_BAR_YASB, "Bar: YASB", !aspiq, true);
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    append(menu, ID_SLIDE, "Workspace switch: Hyprland slide", style != "instant", true);
    append(menu, ID_INSTANT, "Workspace switch: instant", style == "instant", true);
    append(menu, ID_TASKBAR, "Hide the Windows taskbar", taskbar::ENABLED.load(Ordering::Relaxed), !dry);
    append(menu, ID_PAUSE, "Pause automatic restarts", supervisor::PAUSED.load(Ordering::Relaxed), true);
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    append(menu, ID_LOG, "Open the log", false, true);
    append(menu, ID_LOG_DIR, "Open the komorebi log folder", false, true);
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    append(menu, ID_QUIT, "Quit Aspiq Desktop", false, true);

    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    SetForegroundWindow(hwnd); // so the menu closes when clicking elsewhere
    let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, pt.x, pt.y, 0, hwnd, std::ptr::null());
    PostMessageW(hwnd, WM_NULL, 0, 0);
    DestroyMenu(menu);
    command(hwnd, cmd as usize);
}

/// Runs a start/stop action on its own thread, holding the supervisor's lock so the checks wait for it.
fn in_background(name: &'static str, f: fn()) {
    thread::spawn(move || {
        let _op = supervisor::OP.lock().unwrap_or_else(|e| e.into_inner());
        log(format!("menu: {}", name));
        f();
    });
}

fn open(path: &std::path::Path) {
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            wide("open").as_ptr(),
            wide(&path.to_string_lossy()).as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
    }
}

unsafe fn command(hwnd: HWND, id: usize) {
    match id {
        ID_RESTART_ALL => in_background("restart everything", supervisor::restart_all),
        ID_RESTART_BAR => in_background("restart the bar", supervisor::restart_bar),
        ID_BAR_ASPIQ | ID_BAR_YASB => {
            let aspiq = id == ID_BAR_ASPIQ;
            if aspiq != supervisor::use_aspiq_bar() {
                supervisor::set_bar_choice(aspiq);
                in_background("switch the bar", || {
                    // end the other bar, start the chosen one
                    if supervisor::use_aspiq_bar() {
                        supervisor::start_aspiq_bar();
                    } else {
                        for e in kill_all("aspiq-bar") {
                            log(e);
                        }
                        sleep_ms(1500);
                        supervisor::start_yasb();
                    }
                });
            }
        }
        ID_START => {
            // start_all takes the lock itself
            thread::spawn(|| {
                log("menu: start tiling");
                supervisor::start_all();
            });
        }
        ID_STOP => in_background("stop tiling", supervisor::stop_all),
        ID_SLIDE => slide::set_style("slide"),
        ID_INSTANT => slide::set_style("instant"),
        ID_TASKBAR => {
            if taskbar::ENABLED.load(Ordering::Relaxed) {
                taskbar::disable(hwnd);
            } else {
                taskbar::enable(hwnd);
            }
        }
        ID_PAUSE => {
            let now = !supervisor::PAUSED.load(Ordering::Relaxed);
            supervisor::PAUSED.store(now, Ordering::Relaxed);
            log(if now { "automatic restarts paused" } else { "automatic restarts resumed" });
        }
        ID_LOG => open(&log_path()),
        ID_LOG_DIR => open(&local_app_data().join("KomorebiControl")),
        ID_QUIT => {
            DestroyWindow(hwnd);
        }
        _ => {}
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_TRAY => {
            let ev = (l & 0xFFFF) as u32;
            if ev == WM_RBUTTONUP || ev == WM_LBUTTONUP || ev == WM_CONTEXTMENU {
                show_menu(hwnd);
            }
            0
        }
        WM_TIMER => {
            match w {
                taskbar::TIMER_HIDE => taskbar::hide_taskbars(),
                taskbar::TIMER_ALT_SPACE => taskbar::send_alt_space(hwnd),
                _ => {}
            }
            0
        }
        WM_RESTART_ALL => {
            in_background("restart everything (shortcut)", supervisor::restart_all);
            0
        }
        WM_HOTKEY if w as i32 == HOTKEY_RESTART => {
            in_background("restart everything (Ctrl+Alt+Shift+R)", supervisor::restart_all);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        WM_ENDSESSION => {
            // Signing out or shutting down: put the taskbar back for the next session
            taskbar::disable(hwnd);
            0
        }
        _ => {
            if msg == TASKBAR_CREATED && TASKBAR_CREATED != 0 {
                add_icon(hwnd, NIM_ADD); // Explorer restarted: the icon is gone
                return 0;
            }
            let _ = NIM_MODIFY;
            DefWindowProcW(hwnd, msg, w, l)
        }
    }
}
