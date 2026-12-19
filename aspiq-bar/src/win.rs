// Windows helpers shared by widgets: window icons (cached as device-independent bitmaps), bringing a window to the
// front, running commands hidden.

use std::cell::RefCell;
use std::collections::HashMap;
use std::os::windows::process::CommandExt;

use windows::core::PWSTR;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::ExtractIconExW;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Starts a program without a console window and without waiting.
pub fn spawn(exe: &str, args: &[&str]) {
    let _ = std::process::Command::new(exe).args(args).creation_flags(CREATE_NO_WINDOW).spawn();
}

thread_local! {
    static ICONS: RefCell<HashMap<isize, Option<IWICBitmapSource>>> = RefCell::new(HashMap::new());
}

fn hwnd(h: isize) -> HWND {
    HWND(h as *mut _)
}

unsafe fn window_hicon(h: HWND) -> Option<HICON> {
    for kind in [ICON_SMALL2, ICON_SMALL, ICON_BIG] {
        let mut out = 0usize;
        let ok = SendMessageTimeoutW(h, WM_GETICON, WPARAM(kind as usize), LPARAM(0), SMTO_ABORTIFHUNG | SMTO_BLOCK, 100, Some(&mut out));
        if ok.0 != 0 && out != 0 {
            return Some(HICON(out as *mut _));
        }
    }
    for idx in [GCLP_HICONSM, GCLP_HICON] {
        let v = GetClassLongPtrW(h, idx);
        if v != 0 {
            return Some(HICON(v as *mut _));
        }
    }
    None
}

/// The full path of the window's program.
pub unsafe fn window_exe(h: isize) -> Option<String> {
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd(h), Some(&mut pid));
    let proc_ = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(proc_, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
    let _ = CloseHandle(proc_);
    ok.then(|| String::from_utf16_lossy(&buf[..len as usize]))
}

unsafe fn exe_hicon(path: &str) -> Option<HICON> {
    let w: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
    let mut small = HICON::default();
    let mut large = HICON::default();
    let n = ExtractIconExW(windows::core::PCWSTR(w.as_ptr()), 0, Some(&mut large), Some(&mut small), 1);
    if n == 0 {
        return None;
    }
    if !large.is_invalid() {
        let _ = DestroyIcon(small);
        Some(large)
    } else {
        Some(small)
    }
}

/// The window's icon as a bitmap any render target can draw, cached per window.
pub fn icon(wic: &IWICImagingFactory, h: isize) -> Option<IWICBitmapSource> {
    if let Some(c) = ICONS.with(|m| m.borrow().get(&h).cloned()) {
        return c;
    }
    let bmp = unsafe {
        let hw = hwnd(h);
        let (hicon, owned) = match window_hicon(hw) {
            Some(i) => (Some(i), false),
            None => (window_exe(h).and_then(|p| exe_hicon(&p)), true),
        };
        hicon.and_then(|i| {
            let b = wic.CreateBitmapFromHICON(i).ok();
            if owned {
                let _ = DestroyIcon(i);
            }
            // Direct2D wants premultiplied alpha; icons come as straight BGRA
            b.and_then(|b| {
                let conv = wic.CreateFormatConverter().ok()?;
                conv.Initialize(&b, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut)
                    .ok()?;
                // keep a decoded copy, so the icon handle may go
                let copy = wic.CreateBitmapFromSource(&conv, WICBitmapCacheOnLoad).ok()?;
                windows::core::Interface::cast::<IWICBitmapSource>(&copy).ok()
            })
        })
    };
    ICONS.with(|m| m.borrow_mut().insert(h, bmp.clone()));
    bmp
}

/// Brings a window to the front as YASB does: restore if minimised, borrow the foreground thread's input.
pub fn focus(h: isize) {
    unsafe {
        let w = hwnd(h);
        if IsIconic(w).as_bool() {
            let _ = ShowWindowAsync(w, SW_RESTORE);
        }
        let fg = GetForegroundWindow();
        let fg_thread = GetWindowThreadProcessId(fg, None);
        let me = GetCurrentThreadId();
        let attached = fg_thread != 0 && fg_thread != me && AttachThreadInput(me, fg_thread, true).as_bool();
        let _ = SetForegroundWindow(w);
        let _ = BringWindowToTop(w);
        if attached {
            let _ = AttachThreadInput(me, fg_thread, false);
        }
    }
}

/// The clipboard's text, if any.
pub fn clipboard() -> Option<String> {
    use windows::Win32::System::DataExchange::*;
    use windows::Win32::System::Memory::*;
    unsafe {
        OpenClipboard(None).ok()?;
        let out = (|| {
            let h = GetClipboardData(13 /* CF_UNICODETEXT */).ok()?;
            let g = HGLOBAL(h.0);
            let p = GlobalLock(g) as *const u16;
            if p.is_null() {
                return None;
            }
            let mut n = 0;
            while *p.add(n) != 0 {
                n += 1;
            }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
            let _ = GlobalUnlock(g);
            Some(s)
        })();
        let _ = CloseClipboard();
        out
    }
}

pub fn set_clipboard(s: &str) {
    use windows::Win32::System::DataExchange::*;
    use windows::Win32::System::Memory::*;
    unsafe {
        if OpenClipboard(None).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        let w: Vec<u16> = s.encode_utf16().chain(Some(0)).collect();
        if let Ok(g) = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2) {
            let p = GlobalLock(g) as *mut u16;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len());
                let _ = GlobalUnlock(g);
                let _ = SetClipboardData(13, HANDLE(g.0));
            }
        }
        let _ = CloseClipboard();
    }
}
