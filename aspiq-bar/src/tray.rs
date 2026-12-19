// The notification area, the way YASB's legacy systray mode gets it: a top-most window of class Shell_TrayWnd that
// Shell_NotifyIcon finds before Explorer's. It reads every icon message (WM_COPYDATA, dwData 1) and hands every
// WM_COPYDATA on to Explorer's own tray unchanged, returning Explorer's answer, so Explorer (and anything hooked
// into it) sees the same traffic. Apps re-send their icons when "TaskbarCreated" is broadcast.

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use windows::core::{w, GUID, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone)]
pub struct Icon {
    pub id: u32,
    pub hwnd: isize,
    pub uid: u32,
    pub guid: Option<GUID>,
    pub callback: u32,
    pub version: u32,
    pub tip: String,
    pub hidden: bool,
    pub image: Option<IWICBitmapSource>,
    pub pid: u32,
    pub exe: String,
    /// What its pinned state and order are saved under: the GUID, else the program's path
    pub state_key: String,
}

impl Icon {
    pub fn shown(&self) -> bool {
        // Windows' own volume, network and battery icons (the status pill shows those)
        const OWN: [u128; 3] = [0x7820ae73_23e3_4229_82c1_e41cb67d5b9c, 0x7820ae74_23e3_4229_82c1_e41cb67d5b9c, 0x7820ae75_23e3_4229_82c1_e41cb67d5b9c];
        if self.guid.is_some_and(|g| OWN.contains(&g.to_u128())) {
            return false;
        }
        !self.hidden && self.image.is_some()
    }
}

thread_local! {
    static ICONS: RefCell<Vec<Icon>> = const { RefCell::new(Vec::new()) };
    static NEXT: Cell<u32> = const { Cell::new(1) };
    static WIC: RefCell<Option<IWICImagingFactory>> = const { RefCell::new(None) };
    static WINDOW: Cell<isize> = const { Cell::new(0) };
    static CREATED_MSG: Cell<u32> = const { Cell::new(0) };
    static MENU: RefCell<Option<MenuWatch>> = const { RefCell::new(None) };
    static REFRESH_AT: Cell<Option<Instant>> = const { Cell::new(None) };
    static CHANGED: Cell<bool> = const { Cell::new(false) };
}

struct MenuWatch {
    pid: u32,
    started: Instant,
    seen: Option<Instant>,
}

pub fn icons() -> Vec<Icon> {
    ICONS.with(|i| i.borrow().clone())
}

pub fn running() -> bool {
    WINDOW.with(|w| w.get()) != 0
}

/// True once after the icons changed.
pub fn changed() -> bool {
    CHANGED.with(|c| c.replace(false))
}

/// Starts capturing on this (UI) thread; `refresh_after` asks apps to re-send their icons after that long.
pub fn start(wic: IWICImagingFactory, refresh_after: Option<Duration>) {
    if running() {
        return;
    }
    WIC.with(|w| *w.borrow_mut() = Some(wic));
    unsafe {
        let inst = GetModuleHandleW(None).unwrap_or_default();
        let wc = WNDCLASSW { lpfnWndProc: Some(proc_), hInstance: inst.into(), lpszClassName: w!("Shell_TrayWnd"), ..Default::default() };
        RegisterClassW(&wc);
        let Ok(h) = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST, w!("Shell_TrayWnd"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, inst, None) else {
            return;
        };
        let _ = SetPropW(h, w!("TaskbandHWND"), HANDLE(h.0));
        WINDOW.with(|w| w.set(h.0 as isize));
        CREATED_MSG.with(|m| m.set(RegisterWindowMessageW(w!("TaskbarCreated"))));
        let _ = SetTimer(h, 1, 1000, None);
    }
    if let Some(d) = refresh_after {
        REFRESH_AT.with(|r| r.set(Some(Instant::now() + d)));
    }
}

/// Asks every app to add its icons again.
pub fn refresh() {
    unsafe {
        let m = CREATED_MSG.with(|m| m.get());
        if m != 0 {
            let _ = SendNotifyMessageW(HWND_BROADCAST, m, WPARAM(0), LPARAM(0));
        }
    }
}

fn explorer_tray() -> Option<HWND> {
    let ours = WINDOW.with(|w| w.get());
    unsafe {
        let mut after = HWND::default();
        loop {
            let h = FindWindowExW(None, after, w!("Shell_TrayWnd"), PCWSTR::null()).ok()?;
            if h.0 as isize != ours {
                return Some(h);
            }
            after = h;
        }
    }
}

fn utf16z(b: &[u8], off: usize, chars: usize) -> String {
    let end = (off + chars * 2).min(b.len());
    if off >= end {
        return String::new();
    }
    let v: Vec<u16> = b[off..end].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&c| c != 0).collect();
    String::from_utf16_lossy(&v)
}

fn u32_at(b: &[u8], off: usize) -> Option<u32> {
    b.get(off..off + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn icon_image(hicon: u32) -> Option<IWICBitmapSource> {
    if hicon == 0 {
        return None;
    }
    WIC.with(|w| {
        let w = w.borrow();
        let wic = w.as_ref()?;
        unsafe {
            let h = HICON(hicon as i32 as isize as *mut _);
            let b = wic.CreateBitmapFromHICON(h).ok()?;
            let conv = wic.CreateFormatConverter().ok()?;
            conv.Initialize(&b, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut).ok()?;
            let copy = wic.CreateBitmapFromSource(&conv, WICBitmapCacheOnLoad).ok()?;
            windows::core::Interface::cast(&copy).ok()
        }
    })
}

/// One Shell_NotifyIcon message (SHELLTRAYDATA with a 32-bit NOTIFYICONDATAW).
fn handle(b: &[u8]) {
    const NIF_MESSAGE: u32 = 1;
    const NIF_ICON: u32 = 2;
    const NIF_TIP: u32 = 4;
    const NIF_STATE: u32 = 8;
    const NIF_GUID: u32 = 0x20;
    let (Some(sig), Some(msg)) = (u32_at(b, 0), u32_at(b, 4)) else { return };
    if sig != 0x3475_3423 {
        return;
    }
    let n = 8;
    let hwnd = u32_at(b, n + 4).unwrap_or(0) as i32 as isize;
    let uid = u32_at(b, n + 8).unwrap_or(0);
    let flags = u32_at(b, n + 12).unwrap_or(0);
    let guid = if flags & NIF_GUID != 0 {
        b.get(n + 936..n + 952).map(|g| GUID::from_u128(u128::from_be_bytes(guid_bytes(g))))
    } else {
        None
    };
    let same = |i: &Icon| match guid {
        Some(g) => i.guid == Some(g),
        None => i.hwnd == hwnd && i.uid == uid,
    };
    ICONS.with(|icons| {
        let mut icons = icons.borrow_mut();
        match msg {
            // NIM_DELETE
            2 => icons.retain(|i| !same(i)),
            // NIM_ADD, NIM_MODIFY, NIM_SETVERSION
            0 | 1 | 4 => {
                let pos = icons.iter().position(same);
                if pos.is_none() && msg != 0 && msg != 1 {
                    return;
                }
                let i = match pos {
                    Some(p) => p,
                    None => {
                        let mut pid = 0;
                        unsafe { GetWindowThreadProcessId(HWND(hwnd as *mut _), Some(&mut pid)) };
                        let exe = unsafe { crate::win::window_exe(hwnd) }.unwrap_or_default();
                        let id = NEXT.with(|c| {
                            let v = c.get();
                            c.set(v + 1);
                            v
                        });
                        let state_key = match guid {
                            Some(g) => format!("{g:?}"),
                            None => exe.to_lowercase(),
                        };
                        icons.push(Icon { id, hwnd, uid, guid, callback: 0, version: 0, tip: String::new(), hidden: false, image: None, pid, exe, state_key });
                        icons.len() - 1
                    }
                };
                let ic = &mut icons[i];
                if msg == 4 {
                    ic.version = u32_at(b, n + 800).unwrap_or(0);
                }
                if flags & NIF_MESSAGE != 0 {
                    ic.callback = u32_at(b, n + 16).unwrap_or(0);
                }
                if flags & NIF_ICON != 0 {
                    ic.image = icon_image(u32_at(b, n + 20).unwrap_or(0));
                }
                if flags & NIF_TIP != 0 {
                    ic.tip = utf16z(b, n + 24, 128);
                }
                if flags & NIF_STATE != 0 {
                    let (state, mask) = (u32_at(b, n + 280).unwrap_or(0), u32_at(b, n + 284).unwrap_or(0));
                    if mask & 1 != 0 {
                        ic.hidden = state & 1 != 0;
                    }
                }
                // hWnd and uID may be (re)stated by GUID icons
                if guid.is_some() && hwnd != 0 {
                    ic.hwnd = hwnd;
                    ic.uid = uid;
                }
            }
            _ => return,
        }
        CHANGED.with(|c| c.set(true));
    });
    crate::host::notify();
}

/// GUID bytes in memory (little-endian fields) to the big-endian u128 GUID::from_u128 takes.
fn guid_bytes(g: &[u8]) -> [u8; 16] {
    let mut o = [0u8; 16];
    o[0..4].copy_from_slice(&[g[3], g[2], g[1], g[0]]);
    o[4..6].copy_from_slice(&[g[5], g[4]]);
    o[6..8].copy_from_slice(&[g[7], g[6]]);
    o[8..16].copy_from_slice(&g[8..16]);
    o
}

unsafe extern "system" fn proc_(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_COPYDATA => {
            let cds = &*(lp.0 as *const COPYDATASTRUCT);
            if cds.dwData == 1 && !cds.lpData.is_null() {
                let b = std::slice::from_raw_parts(cds.lpData as *const u8, cds.cbData as usize);
                handle(b);
            }
            // Explorer answers, as if it had been asked
            if let Some(ex) = explorer_tray() {
                let mut r = 0usize;
                if SendMessageTimeoutW(ex, WM_COPYDATA, wp, lp, SMTO_ABORTIFHUNG, 2000, Some(&mut r)).0 != 0 {
                    return LRESULT(r as isize);
                }
            }
            LRESULT(0)
        }
        WM_TIMER => {
            // icons of windows that are gone
            let before = ICONS.with(|i| i.borrow().len());
            ICONS.with(|i| i.borrow_mut().retain(|ic| IsWindow(HWND(ic.hwnd as *mut _)).as_bool()));
            if ICONS.with(|i| i.borrow().len()) != before {
                CHANGED.with(|c| c.set(true));
                crate::host::notify();
            }
            if REFRESH_AT.with(|r| r.get()).is_some_and(|t| Instant::now() >= t) {
                REFRESH_AT.with(|r| r.set(None));
                refresh();
            }
            LRESULT(0)
        }
        _ => {
            if msg != 0 && msg == CREATED_MSG.with(|m| m.get()) {
                // Explorer restarted: stay in front of its new tray
                let _ = SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                return LRESULT(0);
            }
            DefWindowProcW(h, msg, wp, lp)
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Click {
    Left,
    Right,
    Middle,
}

/// Sends an icon's app the click the Windows tray would.
pub fn click(id: u32, button: Click) {
    let Some(ic) = icons().into_iter().find(|i| i.id == id) else { return };
    const NIN_SELECT: u32 = WM_USER;
    unsafe {
        let _ = AllowSetForegroundWindow(ic.pid);
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let h = HWND(ic.hwnd as *mut _);
        let send = |m: u32| {
            let (w, l) = if ic.version >= 4 {
                ((((p.y as u16 as u32) << 16) | p.x as u16 as u32) as usize, (((ic.uid & 0xFFFF) << 16) | (m & 0xFFFF)) as isize)
            } else {
                (ic.uid as usize, m as isize)
            };
            let _ = SendNotifyMessageW(h, ic.callback, WPARAM(w), LPARAM(l));
        };
        let seq: &[u32] = match button {
            Click::Left if ic.version >= 4 => &[WM_LBUTTONDOWN, WM_LBUTTONUP, NIN_SELECT],
            Click::Left => &[WM_LBUTTONDOWN, WM_LBUTTONUP],
            Click::Right if ic.version >= 4 => &[WM_RBUTTONDOWN, WM_RBUTTONUP, WM_CONTEXTMENU],
            Click::Right => &[WM_RBUTTONDOWN, WM_RBUTTONUP],
            Click::Middle => &[WM_MBUTTONDOWN, WM_MBUTTONUP],
        };
        for &m in seq {
            send(m);
        }
    }
    MENU.with(|m| *m.borrow_mut() = Some(MenuWatch { pid: ic.pid, started: Instant::now(), seen: None }));
}

/// An app's menu, opened from one of its icons, is showing.
/// Watching for an app's menu ends after a minute whatever happens.
fn now_ok(started: Instant) -> bool {
    started.elapsed() < Duration::from_secs(60)
}

pub fn menu_open() -> bool {
    MENU.with(|m| {
        let mut m = m.borrow_mut();
        let Some(w) = m.as_mut() else { return false };
        let showing = unsafe {
            let popup = FindWindowW(w!("#32768"), PCWSTR::null()).map(|h| IsWindowVisible(h).as_bool()).unwrap_or(false);
            let fg = GetForegroundWindow();
            let mut pid = 0;
            GetWindowThreadProcessId(fg, Some(&mut pid));
            let style = GetWindowLongPtrW(fg, GWL_STYLE) as u32;
            // an app's own menu window: a small borderless popup. Not a main window drawn without a frame (Discord,
            // Spotify): those are big and resizable, and would keep the panel open as long as they're in front.
            let mut rc = RECT::default();
            let _ = GetWindowRect(fg, &mut rc);
            // (visible and sized: after a menu closes, apps leave an invisible 0x0 helper window in front, e.g.
            // aspiq-desktop's tray window, which would otherwise count as the menu until something else is clicked)
            let (mw, mh) = (rc.right - rc.left, rc.bottom - rc.top);
            let small = IsWindowVisible(fg).as_bool() && mw > 0 && mh > 0 && mw < 700 && mh < 900;
            let own_menu = pid == w.pid && style & WS_POPUP.0 != 0 && style & WS_CAPTION.0 != WS_CAPTION.0 && style & WS_THICKFRAME.0 == 0 && small;
            (popup || own_menu) && now_ok(w.started)
        };
        let now = Instant::now();
        if showing {
            w.seen = Some(now);
            return true;
        }
        let keep = match w.seen {
            Some(t) => now.duration_since(t) < Duration::from_millis(300),
            None => now.duration_since(w.started) < Duration::from_millis(1500),
        };
        if !keep {
            *m = None;
        }
        keep
    })
}

pub fn watching_menu() -> bool {
    MENU.with(|m| m.borrow().is_some())
}
