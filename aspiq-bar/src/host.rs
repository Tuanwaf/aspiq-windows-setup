// Where the scene is shown:
//   live     one layered, per-pixel-alpha window per surface, the frame's edges docked as app bars
//   preview  one ordinary window showing the whole screen scaled down, with the wallpaper behind; the pointer works
//   shot     one PNG of the whole screen, optionally after replaying pointer input (no real input is sent)

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::{Duration, Instant};

use windows::core::{w, Result, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_UNKNOWN};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::gfx::*;
use crate::scene::{Button, Edge, Input, Scene, Surface};

pub const WM_STATE: u32 = WM_APP + 1;
const WM_APPBAR: u32 = WM_APP + 2;
const WM_MOUSELEAVE: u32 = 0x02A3;
const TIMER_SECOND: usize = 1;
const TIMER_FRAME: usize = 2;

/// The host window that gets WM_STATE from the data threads.
pub static NOTIFY: AtomicIsize = AtomicIsize::new(0);

pub fn notify() {
    let h = NOTIFY.load(Ordering::Relaxed);
    if h != 0 {
        unsafe {
            let _ = PostMessageW(HWND(h as *mut _), WM_STATE, WPARAM(0), LPARAM(0));
        }
    }
}

fn wheel_delta(w: WPARAM) -> f32 {
    ((w.0 >> 16) & 0xffff) as u16 as i16 as f32
}

fn lparam_xy(l: LPARAM) -> (f32, f32) {
    ((l.0 & 0xffff) as u16 as i16 as f32, ((l.0 >> 16) & 0xffff) as u16 as i16 as f32)
}

// ---------------------------------------------------------------- shot

/// Renders the scene at full size into a PNG. `script` replays input first: "move x,y; wait ms; down x,y; up x,y;
/// wheel x,y,delta; key vk; hotkey id", separated by ';'.
pub unsafe fn shot(scene: &mut Scene, out: &str, script: &str) -> Result<()> {
    let g = scene.w.g.clone();
    let sc = scene.screen();
    let bitmap = g.wic.CreateBitmap(sc.w as u32, sc.h as u32, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad)?;
    let props = D2D1_RENDER_TARGET_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
        dpiX: 96.0,
        dpiY: 96.0,
        ..Default::default()
    };
    let rt = g.d2d.CreateWicBitmapRenderTarget(&bitmap, &props)?;
    let rt: ID2D1RenderTarget = windows::core::Interface::cast(&rt)?;
    // drawing as the live bar does during waits (some state, like tooltips' areas, is learnt while drawing)
    let mut last_draw = Instant::now();
    let mut draw_now = |scene: &mut Scene| {
        rt.BeginDraw();
        if let Ok(c) = Ctx::new(&g, &rt, translate(-sc.x, -sc.y)) {
            scene.draw(&c, None, None);
        }
        let _ = rt.EndDraw(None, None);
    };
    for cmd in script.split(';').map(str::trim).filter(|c| !c.is_empty()) {
        let (verb, rest) = cmd.split_once(' ').unwrap_or((cmd, ""));
        let n: Vec<f32> = rest.split(',').filter_map(|v| v.trim().parse().ok()).collect();
        let at = |i: usize| n.get(i).copied().unwrap_or(0.0);
        match verb {
            "move" => scene.input(Input::Move(at(0), at(1))),
            "leave" => scene.input(Input::Leave),
            "down" => scene.input(Input::Down(at(0), at(1), Button::Left)),
            "up" => scene.input(Input::Up(at(0), at(1), Button::Left)),
            "click" => {
                scene.input(Input::Down(at(0), at(1), Button::Left));
                scene.input(Input::Up(at(0), at(1), Button::Left));
            }
            "rclick" => {
                scene.input(Input::Down(at(0), at(1), Button::Right));
                scene.input(Input::Up(at(0), at(1), Button::Right));
            }
            "wheel" => scene.input(Input::Wheel(at(0), at(1), at(2))),
            "key" => {
                scene.input(Input::Key { vk: at(0) as u32, down: true });
                scene.input(Input::Key { vk: at(0) as u32, down: false });
            }
            "type" => rest.chars().for_each(|ch| scene.input(Input::Char(ch))),
            "hotkey" => scene.input(Input::Hotkey(at(0) as u32)),
            "wait" => {
                let end = Instant::now() + Duration::from_millis(at(0) as u64);
                while Instant::now() < end {
                    scene.tick();
                    // keep answering window messages (the tray window, apps calling it)
                    unsafe {
                        let mut m = windows::Win32::UI::WindowsAndMessaging::MSG::default();
                        while windows::Win32::UI::WindowsAndMessaging::PeekMessageW(&mut m, None, 0, 0, windows::Win32::UI::WindowsAndMessaging::PM_REMOVE).as_bool() {
                            let _ = windows::Win32::UI::WindowsAndMessaging::TranslateMessage(&m);
                            windows::Win32::UI::WindowsAndMessaging::DispatchMessageW(&m);
                        }
                    }
                    std::thread::sleep(Duration::from_millis(10));
                    if last_draw.elapsed() >= Duration::from_millis(50) {
                        draw_now(scene);
                        last_draw = Instant::now();
                    }
                }
            }
            _ => {}
        }
        scene.tick();
    }
    drop(draw_now);
    let wp = scene.wallpaper.clone().and_then(|p| g.decode(&p)).and_then(|c| rt.CreateBitmapFromWicBitmap(&c, None).ok());
    rt.BeginDraw();
    rt.Clear(Some(&rgba(0.05, 0.05, 0.06, 1.0)));
    let c = Ctx::new(&g, &rt, translate(-sc.x, -sc.y))?;
    scene.draw(&c, None, wp.as_ref());
    rt.EndDraw(None, None)?;

    let encoder = g.wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
    let stream = g.wic.CreateStream()?;
    stream.InitializeFromFilename(&HSTRING::from(out), GENERIC_WRITE.0)?;
    encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
    let mut frame = None;
    encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
    let frame = frame.unwrap();
    frame.Initialize(None)?;
    frame.WriteSource(&bitmap, std::ptr::null())?;
    frame.Commit()?;
    encoder.Commit()?;
    Ok(())
}

// ---------------------------------------------------------------- shared window plumbing

struct Host {
    scene: Scene,
    preview: Option<Preview>,
    live: HashMap<&'static str, LiveSurface>,
    pointer_on: Option<isize>,
    hidden_for_fullscreen: bool,
    frame_timer: bool,
    last_polled: Option<(f32, f32)>,
}

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
}

fn with_host<R>(f: impl FnOnce(&mut Host) -> R) -> Option<R> {
    HOST.with(|h| h.try_borrow_mut().ok().and_then(|mut h| h.as_mut().map(f)))
}

unsafe fn register_class(name: PCWSTR, proc_: WNDPROC) -> Result<HINSTANCE> {
    let inst: HINSTANCE = GetModuleHandleW(None)?.into();
    let wc = WNDCLASSW {
        lpfnWndProc: proc_,
        hInstance: inst,
        hCursor: LoadCursorW(None, IDC_ARROW)?,
        lpszClassName: name,
        ..Default::default()
    };
    RegisterClassW(&wc);
    Ok(inst)
}

fn run_loop() {
    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

impl Host {
    /// After any input or state change: redraw if needed and keep the frame timer running while animating.
    unsafe fn pump(&mut self, timer_hwnd: HWND) {
        self.scene.tick();
        if self.preview.is_none() {
            self.sync_live();
        }
        if self.scene.needs_frame() {
            if let Some(p) = &self.preview {
                let _ = InvalidateRect(p.hwnd, None, false);
            } else {
                self.render_live();
            }
        }
        let want = self.scene.wants_ticks() || (self.preview.is_none() && self.scene.tracking_pointer());
        if want != self.frame_timer {
            if self.preview.is_none() {
                // live: frames paced by the compositor (one per display refresh), not a coarse timer
                pacer(timer_hwnd, want);
            } else if want {
                SetTimer(timer_hwnd, TIMER_FRAME, 8, None);
            } else {
                let _ = KillTimer(timer_hwnd, TIMER_FRAME);
            }
            self.frame_timer = want;
        }
    }

    fn input(&mut self, ev: Input) {
        self.scene.input(ev);
    }
}

// ---------------------------------------------------------------- preview

struct Preview {
    hwnd: HWND,
    target: Option<ID2D1HwndRenderTarget>,
    wallpaper: Option<ID2D1Bitmap>,
    k: f32,
    outlines: bool,
}

pub unsafe fn preview(scene: Scene, outlines: bool) -> Result<()> {
    let inst = register_class(w!("AspiqBarPreview"), Some(preview_proc))?;
    let mut r = RECT { left: 0, top: 0, right: 1280, bottom: 720 };
    AdjustWindowRect(&mut r, WS_OVERLAPPEDWINDOW, false)?;
    let hwnd = CreateWindowExW(
        WINDOW_EX_STYLE::default(),
        w!("AspiqBarPreview"),
        w!("Aspiq Bar (preview)"),
        WS_OVERLAPPEDWINDOW | WS_VISIBLE,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        r.right - r.left,
        r.bottom - r.top,
        None,
        None,
        inst,
        None,
    )?;
    NOTIFY.store(hwnd.0 as isize, Ordering::Relaxed);
    HOST.with(|h| {
        *h.borrow_mut() = Some(Host {
            scene,
            preview: Some(Preview { hwnd, target: None, wallpaper: None, k: 1.0, outlines }),
            live: HashMap::new(),
            pointer_on: None,
            hidden_for_fullscreen: false,
            frame_timer: false,
            last_polled: None,
        })
    });
    SetTimer(hwnd, TIMER_SECOND, 1000, None);
    run_loop();
    Ok(())
}

impl Host {
    unsafe fn paint_preview(&mut self) -> Result<()> {
        let p = self.preview.as_mut().unwrap();
        let mut rc = RECT::default();
        GetClientRect(p.hwnd, &mut rc)?;
        let size = D2D_SIZE_U { width: (rc.right - rc.left) as u32, height: (rc.bottom - rc.top) as u32 };
        if p.target.is_none() {
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_UNKNOWN, alphaMode: D2D1_ALPHA_MODE_UNKNOWN },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let hp = D2D1_HWND_RENDER_TARGET_PROPERTIES { hwnd: p.hwnd, pixelSize: size, presentOptions: D2D1_PRESENT_OPTIONS_NONE };
            let rt = self.scene.w.g.d2d.CreateHwndRenderTarget(&props, &hp)?;
            p.wallpaper = self
                .scene
                .wallpaper
                .clone()
                .and_then(|w| self.scene.w.g.decode(&w))
                .and_then(|c| rt.CreateBitmapFromWicBitmap(&c, None).ok());
            p.target = Some(rt);
        }
        let rt = p.target.clone().unwrap();
        rt.Resize(&size)?;
        let sc = self.scene.screen();
        p.k = (size.width as f32 / sc.w).min(size.height as f32 / sc.h);
        let rt2: ID2D1RenderTarget = windows::core::Interface::cast(&rt)?;
        rt.BeginDraw();
        rt.Clear(Some(&rgba(0.05, 0.05, 0.06, 1.0)));
        {
            let g = self.scene.w.g.clone();
            let c = Ctx::new(&g, &rt2, mul(&translate(-sc.x, -sc.y), &scale(p.k)))?;
            self.scene.draw(&c, None, p.wallpaper.as_ref());
            if p.outlines {
                for s in self.scene.surfaces() {
                    c.brush.SetColor(&rgba(1.0, 0.2, 0.4, 0.8));
                    rt2.DrawRectangle(&s.rect.d2d(), &c.brush, 1.0 / p.k, None);
                }
            }
        }
        if let Err(e) = rt.EndDraw(None, None) {
            if e.code() == D2DERR_RECREATE_TARGET {
                p.target = None;
                p.wallpaper = None;
            } else {
                return Err(e);
            }
        }
        let (hwnd, k) = (p.hwnd, p.k);
        sync_thumbs(&self.scene.thumbs(), |_| Some((hwnd, (sc.x, sc.y), k)));
        Ok(())
    }

    fn preview_point(&self, l: LPARAM) -> (f32, f32) {
        let (x, y) = lparam_xy(l);
        let k = self.preview.as_ref().map(|p| p.k).unwrap_or(1.0).max(0.01);
        let s = self.scene.screen();
        (s.x + x / k, s.y + y / k)
    }
}

unsafe extern "system" fn preview_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let handled = with_host(|h| {
        match msg {
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                BeginPaint(hwnd, &mut ps);
                let _ = h.paint_preview();
                let _ = EndPaint(hwnd, &ps);
            }
            WM_MOUSEMOVE => {
                let (x, y) = h.preview_point(l);
                let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut tme);
                h.input(Input::Move(x, y));
            }
            WM_MOUSELEAVE => h.input(Input::Leave),
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => {
                let (x, y) = h.preview_point(l);
                let b = match msg {
                    WM_LBUTTONDOWN | WM_LBUTTONUP => Button::Left,
                    WM_RBUTTONDOWN | WM_RBUTTONUP => Button::Right,
                    _ => Button::Middle,
                };
                let down = matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN);
                h.input(if down { Input::Down(x, y, b) } else { Input::Up(x, y, b) });
            }
            WM_MOUSEWHEEL => {
                let mut p = POINT { x: lparam_xy(l).0 as i32, y: lparam_xy(l).1 as i32 };
                let _ = ScreenToClient(hwnd, &mut p);
                let (x, y) = h.preview_point(LPARAM(((p.y as u16 as isize) << 16) | p.x as u16 as isize));
                h.input(Input::Wheel(x, y, wheel_delta(w)));
            }
            WM_KEYDOWN | WM_KEYUP => h.input(Input::Key { vk: w.0 as u32, down: msg == WM_KEYDOWN }),
            WM_CHAR => {
                if let Some(ch) = char::from_u32(w.0 as u32) {
                    h.input(Input::Char(ch));
                }
            }
            WM_TIMER => {
                if w.0 == TIMER_SECOND {
                    h.scene.second();
                }
            }
            WM_STATE => h.scene.invalidate(),
            WM_SIZE => {
                let _ = InvalidateRect(hwnd, None, false);
            }
            WM_ERASEBKGND => return Some(LRESULT(1)),
            WM_DESTROY => {
                PostQuitMessage(0);
                return Some(LRESULT(0));
            }
            _ => return None,
        }
        if msg != WM_PAINT {
            h.pump(hwnd);
        }
        Some(LRESULT(0))
    })
    .flatten();
    handled.unwrap_or_else(|| DefWindowProcW(hwnd, msg, w, l))
}

// ---------------------------------------------------------------- live

struct LiveSurface {
    spec: Surface,
    hwnd: HWND,
    dc: HDC,
    dib: HBITMAP,
    old: HGDIOBJ,
    size: (i32, i32),
    rt: Option<ID2D1DCRenderTarget>,
    appbar: bool,
}

static HOST_HWND: AtomicIsize = AtomicIsize::new(0);

pub unsafe fn live(scene: Scene) -> Result<()> {
    let inst = register_class(w!("AspiqBarHost"), Some(host_proc))?;
    register_class(w!("AspiqBarSurface"), Some(surface_proc))?;
    let host = CreateWindowExW(WINDOW_EX_STYLE::default(), w!("AspiqBarHost"), w!("Aspiq Bar"), WS_POPUP, 0, 0, 0, 0, None, None, inst, None)?;
    HOST_HWND.store(host.0 as isize, Ordering::Relaxed);
    NOTIFY.store(host.0 as isize, Ordering::Relaxed);
    HOST.with(|h| {
        *h.borrow_mut() = Some(Host {
            scene,
            preview: None,
            live: HashMap::new(),
            pointer_on: None,
            hidden_for_fullscreen: false,
            frame_timer: false,
            last_polled: None,
        })
    });
    with_host(|h| crate::hotkeys::register(host, &h.scene.hotkeys()));
    SetTimer(host, TIMER_SECOND, 1000, None);
    with_host(|h| h.pump(host));
    if std::env::var_os("ASPIQ_NOTRAY").is_none() {
        let wic = with_host(|h| h.scene.w.g.wic.clone());
        if let Some(wic) = wic {
            crate::tray::start(wic, Some(Duration::from_millis(5000)));
        }
    }
    with_host(|h| h.pump(host));
    run_loop();
    with_host(|h| {
        for (_, s) in h.live.drain() {
            s.destroy();
        }
    });
    Ok(())
}

fn px(v: f32) -> i32 {
    v.round() as i32
}

impl LiveSurface {
    unsafe fn create(spec: Surface) -> Result<LiveSurface> {
        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        let mut ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
        if !spec.keyboard {
            ex |= WS_EX_NOACTIVATE;
        }
        let r = spec.rect;
        let hwnd = CreateWindowExW(
            ex,
            w!("AspiqBarSurface"),
            &HSTRING::from(format!("Aspiq Bar {}", spec.id)),
            WS_POPUP,
            px(r.x + if BENCH.load(Ordering::Relaxed) { BENCH_OFF } else { 0.0 }),
            px(r.y + if BENCH.load(Ordering::Relaxed) { BENCH_OFF } else { 0.0 }),
            px(r.w),
            px(r.h),
            None,
            None,
            inst,
            None,
        )?;
        let mut s = LiveSurface { spec: spec.clone(), hwnd, dc: HDC::default(), dib: HBITMAP::default(), old: HGDIOBJ::default(), size: (0, 0), rt: None, appbar: false };
        let bench = BENCH.load(Ordering::Relaxed);
        if bench {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            return Ok(LiveSurface { spec: spec.clone(), hwnd, dc: HDC::default(), dib: HBITMAP::default(), old: HGDIOBJ::default(), size: (0, 0), rt: None, appbar: false });
        }
        if let Some((edge, thick)) = spec.reserve {
            s.dock(edge, thick);
        }
        if spec.keyboard {
            let _ = ShowWindow(hwnd, SW_SHOW);
            crate::win::focus(hwnd.0 as isize);
        } else {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        Ok(s)
    }

    unsafe fn dock(&mut self, edge: Edge, thick: f32) {
        let mut abd = APPBARDATA {
            cbSize: std::mem::size_of::<APPBARDATA>() as u32,
            hWnd: self.hwnd,
            uCallbackMessage: WM_APPBAR,
            ..Default::default()
        };
        if SHAppBarMessage(ABM_NEW, &mut abd) == 0 {
            return;
        }
        self.appbar = true;
        let mon = monitor_rect();
        abd.uEdge = match edge {
            Edge::Left => ABE_LEFT,
            Edge::Top => ABE_TOP,
            Edge::Right => ABE_RIGHT,
            Edge::Bottom => ABE_BOTTOM,
        };
        abd.rc = mon;
        let t = px(thick);
        match edge {
            Edge::Left => abd.rc.right = mon.left + t,
            Edge::Top => abd.rc.bottom = mon.top + t,
            Edge::Right => abd.rc.left = mon.right - t,
            Edge::Bottom => abd.rc.top = mon.bottom - t,
        }
        SHAppBarMessage(ABM_QUERYPOS, &mut abd);
        match edge {
            Edge::Left => abd.rc.right = abd.rc.left + t,
            Edge::Top => abd.rc.bottom = abd.rc.top + t,
            Edge::Right => abd.rc.left = abd.rc.right - t,
            Edge::Bottom => abd.rc.top = abd.rc.bottom - t,
        }
        SHAppBarMessage(ABM_SETPOS, &mut abd);
    }

    unsafe fn destroy(self) {
        if self.appbar {
            let mut abd = APPBARDATA { cbSize: std::mem::size_of::<APPBARDATA>() as u32, hWnd: self.hwnd, ..Default::default() };
            SHAppBarMessage(ABM_REMOVE, &mut abd);
        }
        if !self.dc.is_invalid() {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.dib);
            let _ = DeleteDC(self.dc);
        }
        let _ = DestroyWindow(self.hwnd);
    }

    unsafe fn ensure_buffer(&mut self, g: &Gfx) -> Result<()> {
        let size = (px(self.spec.rect.w).max(1), px(self.spec.rect.h).max(1));
        if size == self.size && self.rt.is_some() {
            return Ok(());
        }
        if !self.dc.is_invalid() {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.dib);
            let _ = DeleteDC(self.dc);
        }
        let screen = GetDC(None);
        self.dc = CreateCompatibleDC(screen);
        ReleaseDC(None, screen);
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size.0,
                biHeight: -size.1,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        self.dib = CreateDIBSection(self.dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)?;
        self.old = SelectObject(self.dc, self.dib);
        self.size = size;
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
            // big panels draw faster on the GPU, despite reading the pixels back; the thin bars on the CPU
            r#type: if std::env::var_os("ASPIQ_HW").is_some() || (std::env::var_os("ASPIQ_SW").is_none() && size.0 as i64 * size.1 as i64 > 150_000) { D2D1_RENDER_TARGET_TYPE_DEFAULT } else { D2D1_RENDER_TARGET_TYPE_SOFTWARE },
            usage: D2D1_RENDER_TARGET_USAGE_GDI_COMPATIBLE,
            ..Default::default()
        };
        let rt = g.d2d.CreateDCRenderTarget(&props)?;
        rt.BindDC(self.dc, &RECT { left: 0, top: 0, right: size.0, bottom: size.1 })?;
        self.rt = Some(rt);
        Ok(())
    }

    unsafe fn render(&mut self, scene: &mut Scene) -> Result<()> {
        let g = scene.w.g.clone();
        self.ensure_buffer(&g)?;
        let rt = self.rt.clone().unwrap();
        let rt2: ID2D1RenderTarget = windows::core::Interface::cast(&rt)?;
        let r = self.spec.rect;
        let t0 = Instant::now();
        rt.BeginDraw();
        rt.Clear(Some(&rgba(0.0, 0.0, 0.0, 0.0)));
        {
            let c = Ctx::new(&g, &rt2, translate(-r.x, -r.y))?;
            scene.draw(&c, Some(self.spec.id), None);
        }
        if let Err(e) = rt.EndDraw(None, None) {
            self.rt = None;
            return Err(e);
        }
        let off = if BENCH.load(Ordering::Relaxed) { BENCH_OFF } else { 0.0 };
        let t1 = Instant::now();
        let pos = POINT { x: px(r.x + off), y: px(r.y + off) };
        let size = SIZE { cx: self.size.0, cy: self.size.1 };
        let src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        UpdateLayeredWindow(self.hwnd, None, Some(&pos), Some(&size), self.dc, Some(&src), COLORREF(0), Some(&blend), ULW_ALPHA)?;
        if BENCH.load(Ordering::Relaxed) && std::env::var_os("ASPIQ_PROF").is_some() {
            eprintln!("  {:<14} {:>4}x{:<4} draw {:>5.2} ulw {:>5.2}", self.spec.id, self.size.0, self.size.1, (t1 - t0).as_secs_f64() * 1e3, t1.elapsed().as_secs_f64() * 1e3);
        }
        Ok(())
    }
}

fn monitor_rect() -> RECT {
    unsafe {
        let m = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(m, &mut mi);
        mi.rcMonitor
    }
}

impl Host {
    /// Creates, moves and removes windows to match the scene's surfaces.
    unsafe fn sync_live(&mut self) {
        let want = self.scene.surfaces();
        let ids: Vec<&'static str> = want.iter().map(|s| s.id).collect();
        let gone: Vec<&'static str> = self.live.keys().copied().filter(|k| !ids.contains(k)).collect();
        for k in gone {
            if let Some(s) = self.live.remove(k) {
                s.destroy();
            }
        }
        for spec in want {
            // a window that starts or stops taking the keyboard is made again with the other style
            if self.live.get(spec.id).is_some_and(|s| s.spec.keyboard != spec.keyboard) {
                if let Some(s) = self.live.remove(spec.id) {
                    s.destroy();
                }
            }
            match self.live.get_mut(spec.id) {
                Some(s) => {
                    if s.spec.rect != spec.rect {
                        s.spec.rect = spec.rect;
                        self.scene.invalidate();
                    }
                }
                None => {
                    if let Ok(s) = LiveSurface::create(spec.clone()) {
                        if self.hidden_for_fullscreen {
                            let _ = ShowWindow(s.hwnd, SW_HIDE);
                        }
                        self.live.insert(spec.id, s);
                        self.scene.invalidate();
                    }
                }
            }
        }
    }

    unsafe fn place_live(&self) -> Vec<(&'static str, HWND, (f32, f32))> {
        self.live.values().map(|s| (s.spec.id, s.hwnd, (s.spec.rect.x, s.spec.rect.y))).collect()
    }

    unsafe fn render_live(&mut self) {
        let mut ids: Vec<&'static str> = self.live.keys().copied().collect();
        let which = self.scene.frame_surfaces();
        ids.retain(|id| which.as_ref().map_or(true, |w| w.contains(id)));
        ids.sort();
        for id in ids {
            let s = self.live.get_mut(id).unwrap();
            if s.render(&mut self.scene).is_err() {
                // the target was lost: rebuilt on the next frame
                self.scene.invalidate();
            }
        }
        let places = self.place_live();
        sync_thumbs(&self.scene.thumbs(), |id| places.iter().find(|p| p.0 == id).map(|p| (p.1, p.2, 1.0)));
    }

    fn surface_origin(&self, hwnd: HWND) -> Option<(f32, f32)> {
        self.live.values().find(|s| s.hwnd == hwnd).map(|s| (s.spec.rect.x, s.spec.rect.y))
    }

    fn is_ours(&self, hwnd: HWND) -> bool {
        self.live.values().any(|s| s.hwnd == hwnd)
    }

    unsafe fn fullscreen(&mut self, on: bool) {
        // our own full-screen power menu is not a full-screen app: hiding for it would hide it, which ends the "full
        // screen" and shows it again, over and over
        if on && (self.is_ours(GetForegroundWindow()) || self.live.contains_key("overlay")) {
            return;
        }
        if on == self.hidden_for_fullscreen {
            return;
        }
        self.hidden_for_fullscreen = on;
        for s in self.live.values() {
            let _ = ShowWindow(s.hwnd, if on { SW_HIDE } else { SW_SHOWNOACTIVATE });
        }
    }
}

unsafe extern "system" fn host_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => {
            if w.0 == TIMER_FRAME {
                // Posted frame messages come before input in the queue: handle waiting clicks and keys first, or a panel
                // that redraws every frame (the power menu's orbits) would never let them through.
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE | PM_QS_INPUT).as_bool() {
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
            with_host(|h| {
                if w.0 == TIMER_SECOND {
                    h.scene.second();
                }
                // While a panel is open, follow the pointer ourselves: its window is partly see-through, so the
                // pointer can be over it (or its hover margin) without any of our windows getting messages.
                if w.0 == TIMER_FRAME && h.scene.tracking_pointer() {
                    let mut p = POINT::default();
                    if GetCursorPos(&mut p).is_ok() {
                        let pos = (p.x as f32, p.y as f32);
                        if h.last_polled != Some(pos) {
                            h.last_polled = Some(pos);
                            h.input(Input::Move(pos.0, pos.1));
                        }
                    }
                }
                h.pump(hwnd);
            });
            if w.0 == TIMER_FRAME {
                // only now may the next frame be asked for: a frame slower than the display never queues another behind it
                PACE_PENDING.store(false, Ordering::Release);
            }
            LRESULT(0)
        }
        WM_STATE => {
            with_host(|h| {
                h.scene.invalidate();
                h.pump(hwnd);
            });
            LRESULT(0)
        }
        WM_HOTKEY => {
            with_host(|h| {
                h.input(Input::Hotkey(w.0 as u32));
                h.pump(hwnd);
            });
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}

unsafe extern "system" fn surface_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let host = HWND(HOST_HWND.load(Ordering::Relaxed) as *mut _);
    let r = with_host(|h| {
        let origin = h.surface_origin(hwnd)?;
        let at = |l: LPARAM| {
            let (x, y) = lparam_xy(l);
            (origin.0 + x, origin.1 + y)
        };
        match msg {
            WM_MOUSEMOVE => {
                let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut tme);
                h.pointer_on = Some(hwnd.0 as isize);
                let (x, y) = at(l);
                h.input(Input::Move(x, y));
            }
            WM_MOUSELEAVE => {
                // Moving onto another of our surfaces is not leaving
                let mut p = POINT::default();
                let _ = GetCursorPos(&mut p);
                let under = WindowFromPoint(p);
                if !h.is_ours(under) {
                    h.pointer_on = None;
                    h.input(Input::Leave);
                }
            }
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => {
                let (x, y) = at(l);
                let b = match msg {
                    WM_LBUTTONDOWN | WM_LBUTTONUP => Button::Left,
                    WM_RBUTTONDOWN | WM_RBUTTONUP => Button::Right,
                    _ => Button::Middle,
                };
                let down = matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN);
                h.input(if down { Input::Down(x, y, b) } else { Input::Up(x, y, b) });
            }
            WM_MOUSEWHEEL => {
                let (x, y) = lparam_xy(l); // screen pixels
                h.input(Input::Wheel(x, y, wheel_delta(w)));
            }
            WM_KEYDOWN | WM_KEYUP => h.input(Input::Key { vk: w.0 as u32, down: msg == WM_KEYDOWN }),
            WM_CHAR => {
                if let Some(ch) = char::from_u32(w.0 as u32) {
                    h.input(Input::Char(ch));
                }
            }
            WM_APPBAR => {
                if w.0 as u32 == ABN_FULLSCREENAPP {
                    h.fullscreen(l.0 != 0);
                }
            }
            WM_ACTIVATE => {
                if (w.0 & 0xFFFF) as u32 == WA_INACTIVE {
                    h.input(Input::Blur);
                } else {
                    return None;
                }
            }
            WM_MOUSEACTIVATE => {
                let keyboard = h.live.values().any(|s| s.hwnd == hwnd && s.spec.keyboard);
                return Some(LRESULT(if keyboard { MA_ACTIVATE } else { MA_NOACTIVATE } as isize));
            }
            _ => return None,
        }
        h.pump(host);
        Some(LRESULT(0))
    })
    .flatten();
    r.unwrap_or_else(|| DefWindowProcW(hwnd, msg, w, l))
}

// ---------------------------------------------------------------- live window previews (DWM thumbnails)

thread_local! {
    static THUMBS: RefCell<HashMap<(isize, isize), isize>> = RefCell::new(HashMap::new());
}

/// Shows the scene's requested thumbnails on real windows. `place` maps a surface id to (its window, the screen
/// point at the window's client origin, DIP->pixel scale).
unsafe fn sync_thumbs(wanted: &[crate::widgets::Thumb], place: impl Fn(&str) -> Option<(HWND, (f32, f32), f32)>) {
    use windows::Win32::Graphics::Dwm::*;
    let mut keep = Vec::new();
    for t in wanted {
        let Some((dest, origin, k)) = place(t.surface) else { continue };
        let key = (dest.0 as isize, t.source);
        keep.push(key);
        let id = THUMBS.with(|m| m.borrow().get(&key).copied());
        let id = match id {
            Some(i) => i,
            None => match DwmRegisterThumbnail(dest, HWND(t.source as *mut _)) {
                Ok(i) => {
                    THUMBS.with(|m| m.borrow_mut().insert(key, i));
                    i
                }
                Err(_) => continue,
            },
        };
        let r = RECT {
            left: ((t.rect.x - origin.0) * k).round() as i32,
            top: ((t.rect.y - origin.1) * k).round() as i32,
            right: ((t.rect.right() - origin.0) * k).round() as i32,
            bottom: ((t.rect.bottom() - origin.1) * k).round() as i32,
        };
        let visible = t.opacity > 0.01 && r.right > r.left && r.bottom > r.top;
        let props = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY | DWM_TNP_SOURCECLIENTAREAONLY,
            rcDestination: r,
            opacity: (t.opacity.clamp(0.0, 1.0) * 255.0) as u8,
            fVisible: visible.into(),
            fSourceClientAreaOnly: false.into(),
            ..Default::default()
        };
        let _ = DwmUpdateThumbnailProperties(id, &props);
    }
    THUMBS.with(|m| {
        m.borrow_mut().retain(|key, id| {
            let k = keep.contains(key);
            if !k {
                let _ = DwmUnregisterThumbnail(*id);
            }
            k
        })
    });
}

// ---------------------------------------------------------------- bench

/// Off-screen benchmark of the live drawing path: the real layered windows, moved far off every screen, never
/// docked or focused; the script (as for --shot) drives the scene internally, and every frame's cost is printed.
static BENCH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
const BENCH_OFF: f32 = -30000.0;
thread_local! {
    static BENCH_LOG: RefCell<Vec<(f64, usize, i64)>> = const { RefCell::new(Vec::new()) };
}

pub unsafe fn bench(scene: Scene, script: &str) -> Result<()> {
    BENCH.store(true, Ordering::Relaxed);
    let inst = register_class(w!("AspiqBarHost"), Some(host_proc))?;
    register_class(w!("AspiqBarSurface"), Some(surface_proc))?;
    let _ = inst;
    let host = CreateWindowExW(WINDOW_EX_STYLE::default(), w!("AspiqBarHost"), w!("Aspiq Bar bench"), WS_POPUP, 0, 0, 0, 0, None, None, inst, None)?;
    HOST.with(|h| {
        *h.borrow_mut() = Some(Host { scene, preview: None, live: HashMap::new(), pointer_on: None, hidden_for_fullscreen: false, frame_timer: false, last_polled: None })
    });
    with_host(|h| h.pump(host));
    let frame = |label: &str| {
        let t = Instant::now();
        with_host(|h| h.pump(host));
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        let _ = label;
        ms
    };
    for cmd in script.split(';').map(str::trim).filter(|c| !c.is_empty()) {
        let (verb, rest) = cmd.split_once(' ').unwrap_or((cmd, ""));
        let n: Vec<f32> = rest.split(',').filter_map(|v| v.trim().parse().ok()).collect();
        let at = |i: usize| n.get(i).copied().unwrap_or(0.0);
        let ev = |e: Input| { with_host(|h| h.input(e)); };
        match verb {
            "move" => ev(Input::Move(at(0), at(1))),
            "leave" => ev(Input::Leave),
            "click" => { ev(Input::Down(at(0), at(1), Button::Left)); ev(Input::Up(at(0), at(1), Button::Left)); }
            "hotkey" => ev(Input::Hotkey(at(0) as u32)),
            "wait" => {
                let end = Instant::now() + Duration::from_millis(at(0) as u64);
                let (mut n, mut sum, mut worst) = (0, 0.0f64, 0.0f64);
                while Instant::now() < end {
                    let mut m = MSG::default();
                    while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                        if m.message == WM_TIMER { continue; }
                        let _ = TranslateMessage(&m);
                        DispatchMessageW(&m);
                    }
                    let busy = with_host(|h| h.scene.needs_frame()).unwrap_or(false);
                    if busy {
                        let ms = frame(cmd);
                        n += 1; sum += ms; worst = worst.max(ms);
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
                let px = with_host(|h| h.live.values().map(|s| (s.size.0 * s.size.1) as i64).sum::<i64>()).unwrap_or(0);
                let k = with_host(|h| h.live.len()).unwrap_or(0);
                eprintln!("{cmd:<28} frames {n:>4}  avg {:>6.2} ms  worst {:>6.2} ms  surfaces {k}  {:.2} Mpx", if n > 0 { sum / n as f64 } else { 0.0 }, worst, px as f64 / 1e6);
                BENCH_LOG.with(|l| l.borrow_mut().push((sum, n, px)));
            }
            _ => {}
        }
        frame(cmd);
    }
    with_host(|h| { for (_, s) in h.live.drain() { s.destroy(); } });
    Ok(())
}

// ---------------------------------------------------------------- frame pacing

static PACE_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static PACE_PENDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static PACE_STARTED: std::sync::Once = std::sync::Once::new();
static PACE_HWND: AtomicIsize = AtomicIsize::new(0);

/// While on, a thread posts one frame message (WM_TIMER/TIMER_FRAME) to `hwnd` after each composition (DwmFlush:
/// returns at the next vblank), never more than one waiting.
fn pacer(hwnd: HWND, on: bool) {
    PACE_HWND.store(hwnd.0 as isize, Ordering::Relaxed);
    PACE_ON.store(on, Ordering::Relaxed);
    if !on {
        return;
    }
    PACE_STARTED.call_once(|| {
        std::thread::spawn(|| loop {
            if !PACE_ON.load(Ordering::Relaxed) {
                std::thread::park_timeout(Duration::from_millis(50));
                continue;
            }
            let t = Instant::now();
            if unsafe { windows::Win32::Graphics::Dwm::DwmFlush() }.is_err() || t.elapsed() < Duration::from_micros(500) {
                // no composition to wait for (or it returned at once): fall back to a ~180 Hz sleep
                std::thread::sleep(Duration::from_micros(5500));
            }
            if !PACE_PENDING.swap(true, Ordering::AcqRel) {
                let h = HWND(PACE_HWND.load(Ordering::Relaxed) as *mut _);
                unsafe {
                    if PostMessageW(h, WM_TIMER, WPARAM(TIMER_FRAME), LPARAM(0)).is_err() {
                        PACE_PENDING.store(false, Ordering::Release);
                    }
                }
            }
        });
    });
}
