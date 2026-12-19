// FrameMenu (specs/Frame-core.md 7): the bar's right-click menu: Task Manager, a screenshot of the bar, the welcome
// guide's pages, auto hide, reload and exit. A small activatable window at the click, closed by losing activation,
// Escape, a choice or a press on a bar.

use std::sync::Mutex;

use super::{Widget, World};
use crate::anim::{Tween, STANDARD};
use crate::gfx::*;
use crate::scene::{Button, Edge, Input};

const W: f32 = 210.0;
const PAD: f32 = 5.0;
const ITEM_H: f32 = 30.0;
const SEP_H: f32 = 5.0;
const SPACING: f32 = 4.0;

/// A page of the welcome guide someone asked for ("guide", "settings", "changes").
pub static WELCOME_REQUEST: Mutex<Option<String>> = Mutex::new(None);

#[derive(Clone, Copy, PartialEq)]
enum Entry {
    Item(u32, &'static str, &'static str),
    Sep,
}

pub struct BarMenu {
    at: Option<(f32, f32, Edge)>,
    shown: Tween,
    hover: Option<usize>,
    pressed: Option<usize>,
    auto_hide: bool,
}

impl BarMenu {
    pub fn new() -> BarMenu {
        BarMenu { at: None, shown: Tween::new(0.0), hover: None, pressed: None, auto_hide: false }
    }

    fn entries(&self) -> Vec<Entry> {
        vec![
            Entry::Item(0xf190, "Task Manager", "taskmgr"),
            Entry::Item(0xf7d2, "Take Screenshot", "screenshot"),
            Entry::Sep,
            Entry::Item(0xe766, "Welcome Guide", "guide"),
            Entry::Item(0xe8b8, "Theme Settings", "settings"),
            Entry::Item(0xe031, "What's New", "changes"),
            Entry::Sep,
            if self.auto_hide { Entry::Item(0xe6aa, "Disable Auto Hide", "autohide") } else { Entry::Item(0xe017, "Enable Auto Hide", "autohide") },
            Entry::Item(0xe5d5, "Reload Bar", "reload"),
            Entry::Item(0xe14c, "Exit", "exit"),
        ]
    }

    fn height(&self) -> f32 {
        let e = self.entries();
        let items = e.iter().filter(|x| matches!(x, Entry::Item(..))).count() as f32;
        let seps = e.len() as f32 - items;
        2.0 * PAD + items * ITEM_H + seps * SEP_H + (e.len() as f32 - 1.0) * SPACING
    }

    fn rect(&self, w: &World) -> Rect {
        let Some((x, y, edge)) = self.at else { return Rect::default() };
        let s = w.screen;
        let h = self.height();
        let mx = (if edge == Edge::Right { x - W } else { x }).clamp(s.x, s.right() - W);
        let my = (if edge == Edge::Bottom { y - h } else { y }).clamp(s.y, s.bottom() - h);
        Rect::new(mx.round(), my.round(), W, h)
    }

    /// Each entry's rect.
    fn rows(&self, r: Rect) -> Vec<(Entry, Rect)> {
        let mut y = r.y + PAD;
        self.entries()
            .into_iter()
            .map(|e| {
                let h = if e == Entry::Sep { SEP_H } else { ITEM_H };
                let row = Rect::new(r.x + PAD, y, W - 2.0 * PAD, h);
                y += h + SPACING;
                (e, row)
            })
            .collect()
    }

    fn run(&mut self, id: &str, edge: Edge, w: &World) {
        self.at = None;
        match id {
            "taskmgr" => crate::apps::open("taskmgr.exe", ""),
            "screenshot" => screenshot(bar_rect(w.screen, edge), edge),
            "guide" | "settings" | "changes" => *WELCOME_REQUEST.lock().unwrap() = Some(id.to_string()),
            "autohide" => self.auto_hide = !self.auto_hide,
            "reload" => {
                if let Ok(exe) = std::env::current_exe() {
                    let mut args: Vec<String> = Vec::new();
                    let mut it = std::env::args().skip(1);
                    while let Some(a) = it.next() {
                        if a == "--after" {
                            it.next();
                        } else {
                            args.push(a);
                        }
                    }
                    args.push("--after".into());
                    args.push(std::process::id().to_string());
                    let _ = std::process::Command::new(exe).args(args).spawn();
                }
                unsafe { windows::Win32::UI::WindowsAndMessaging::PostQuitMessage(0) };
            }
            "exit" => {
                let m = crate::exited_marker();
                if let Some(d) = m.parent() {
                    let _ = std::fs::create_dir_all(d);
                }
                let _ = std::fs::write(&m, b"");
                unsafe { windows::Win32::UI::WindowsAndMessaging::PostQuitMessage(0) };
            }
            _ => {}
        }
    }
}

/// The screen area of a bar's window.
fn bar_rect(s: Rect, edge: Edge) -> Rect {
    let reach = crate::scene::EDGE + crate::scene::Scene::corner_span();
    match edge {
        Edge::Left => Rect::new(s.x, s.y, crate::scene::LEFT + reach, s.h),
        Edge::Right => Rect::new(s.right() - crate::scene::EDGE - reach, s.y, crate::scene::EDGE + reach, s.h),
        Edge::Top => Rect::new(s.x, s.y, s.w, crate::scene::EDGE),
        Edge::Bottom => Rect::new(s.x, s.bottom() - crate::scene::EDGE, s.w, crate::scene::EDGE),
    }
}

/// Saves the bar's area as Pictures\YASB_Screenshots\yasb_bar_<bar>_<time>.png, once the menu has gone.
fn screenshot(r: Rect, edge: Edge) {
    std::thread::spawn(move || unsafe {
        use windows::Win32::Graphics::Gdi::*;
        use windows::Win32::Graphics::Imaging::*;
        use windows::Win32::System::Com::*;
        std::thread::sleep(std::time::Duration::from_millis(300));
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let k = windows::Win32::UI::HiDpi::GetDpiForSystem() as f32 / 96.0;
        let (x, y, w, h) = ((r.x * k) as i32, (r.y * k) as i32, (r.w * k).ceil() as i32, (r.h * k).ceil() as i32);
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(dc, bmp);
        let _ = BitBlt(dc, 0, 0, w, h, screen, x, y, SRCCOPY);
        SelectObject(dc, old);
        let name = match edge {
            Edge::Left => "frame-left",
            Edge::Top => "frame-top",
            Edge::Right => "frame-right",
            Edge::Bottom => "frame-bottom",
        };
        let t = windows::Win32::System::SystemInformation::GetLocalTime();
        let dir = std::path::PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join(r"Pictures\YASB_Screenshots");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(format!("yasb_bar_{name}_{:04}{:02}{:02}_{:02}{:02}{:02}.png", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond));
        let saved = (|| -> windows::core::Result<()> {
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let src = wic.CreateBitmapFromHBITMAP(bmp, None, WICBitmapIgnoreAlpha)?;
            let stream = wic.CreateStream()?;
            stream.InitializeFromFilename(&windows::core::HSTRING::from(path.as_os_str()), 0x40000000)?;
            let enc = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
            enc.Initialize(&stream, WICBitmapEncoderNoCache)?;
            let mut frame = None;
            enc.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
            let frame = frame.unwrap();
            frame.Initialize(None)?;
            frame.WriteSource(&src, std::ptr::null())?;
            frame.Commit()?;
            enc.Commit()
        })();
        let _ = saved;
        let _ = DeleteObject(bmp);
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
    });
}

impl Widget for BarMenu {
    fn length(&self, _w: &World) -> f32 {
        0.0
    }

    fn draw(&mut self, _w: &World, _c: &Ctx, _r: Rect) {}

    fn bar_menu(&mut self, _w: &World, x: f32, y: f32, edge: Edge) -> bool {
        self.at = Some((x, y, edge));
        self.hover = None;
        self.shown.jump(0.0);
        self.shown.set(1.0, 150.0, STANDARD);
        true
    }

    fn overlay(&self) -> bool {
        self.at.is_some()
    }

    fn overlay_rect(&self, w: &World) -> Rect {
        self.rect(w)
    }

    fn draw_overlay(&mut self, w: &World, c: &Ctx, _screen: Rect) {
        let t = &w.theme;
        let r = self.rect(w);
        // Windows' dark app mode highlight
        let dark = crate::system::dark();
        let (hl, sep) = if dark { (rgba(1.0, 1.0, 1.0, 0.0605), rgba(1.0, 1.0, 1.0, 0x15 as f32 / 255.0)) } else { (rgba(0.0, 0.0, 0.0, 0.0373), rgba(0.0, 0.0, 0.0, 0x0f as f32 / 255.0)) };
        unsafe {
            c.with_opacity(self.shown.value(), r, || {
                c.rrect(r, 8.0, t.background);
                c.stroke_rrect(r.inset(0.5), 7.5, t.border, 1.0);
                for (i, (e, row)) in self.rows(r).into_iter().enumerate() {
                    match e {
                        Entry::Sep => c.fill(Rect::new(row.x, row.cy().floor(), row.w, 1.0), sep),
                        Entry::Item(glyph, label, _) => {
                            if self.hover == Some(i) {
                                c.rrect(row, 4.0, hl);
                            }
                            c.icon(glyph, Rect::new(row.x + 10.0, row.y, 14.0, row.h), 14.0, t.text);
                            c.text(label, Rect::new(row.x + 34.0, row.y, row.w - 46.0, row.h), &super::ui::font(12.0, 400), t.text);
                        }
                    }
                }
            });
        }
    }

    fn overlay_input(&mut self, w: &World, ev: &Input, _screen: Rect) -> bool {
        let r = self.rect(w);
        let rows = self.rows(r);
        let at = |x: f32, y: f32| rows.iter().position(|(e, row)| *e != Entry::Sep && row.contains(x, y));
        let edge = self.at.map(|a| a.2).unwrap_or(Edge::Left);
        match *ev {
            Input::Blur => self.at = None,
            Input::Move(x, y) => self.hover = at(x, y),
            Input::Leave => self.hover = None,
            Input::Down(x, y, Button::Left) => self.pressed = at(x, y),
            Input::Up(x, y, Button::Left) => {
                if let Some(i) = self.pressed.take().filter(|&i| at(x, y) == Some(i)) {
                    if let Entry::Item(_, _, id) = rows[i].0 {
                        self.run(id, edge, w);
                    }
                }
            }
            Input::Key { vk, down: true } => {
                let items: Vec<usize> = rows.iter().enumerate().filter(|(_, (e, _))| *e != Entry::Sep).map(|(i, _)| i).collect();
                let pos = self.hover.and_then(|h| items.iter().position(|&i| i == h));
                match vk {
                    0x1B => self.at = None,
                    0x28 => self.hover = Some(items[pos.map(|p| (p + 1).min(items.len() - 1)).unwrap_or(0)]),
                    0x26 => self.hover = Some(items[pos.map(|p| p.saturating_sub(1)).unwrap_or(items.len() - 1)]),
                    0x0D => {
                        if let Some(Entry::Item(_, _, id)) = self.hover.map(|h| rows[h].0) {
                            self.run(id, edge, w);
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        true
    }

    fn animating(&self) -> bool {
        self.shown.running()
    }
}
