// FrameActiveWindow (specs/FrameActiveWindow.md): the foreground window's icon with its title below, turned to read
// downwards. Hover: a panel with the app icon, app name, window title and a live preview. Middle-click closes the
// window. (Right-click's app details come with the taskbar's app service.)

use super::{Thumb, World, Widget};
use crate::foreground;
use crate::gfx::*;
use crate::scene::{Button, Input};

const ICON: f32 = 18.0;
const MAX_TITLE: f32 = 180.0;
const PREVIEW_W: f32 = 320.0;
const PREVIEW_MAX_H: f32 = 240.0;

fn lh(size: f32) -> f32 {
    size * 1.185
}

/// A quarter turn clockwise about (cx, cy): text reads downwards, glyph tops facing right.
fn turn_right(cx: f32, cy: f32) -> windows::Foundation::Numerics::Matrix3x2 {
    windows::Foundation::Numerics::Matrix3x2 { M11: 0.0, M12: 1.0, M21: -1.0, M22: 0.0, M31: cx + cy, M32: cy - cx }
}

pub struct ActiveWindow {
    win: Option<foreground::Window>,
    title_w: f32,
    info: Option<super::appinfo::AppInfo>,
}

impl ActiveWindow {
    pub fn new() -> ActiveWindow {
        ActiveWindow { win: None, title_w: 0.0, info: None }
    }

    fn title_font() -> Font<'static> {
        Font::new("Rubik", 500, 12.0)
    }

    /// The preview's size: 320 wide at most, 240 tall at most, in the window's proportions (16:9 if unknown).
    fn preview_size(&self) -> (f32, f32) {
        let aspect = self
            .win
            .as_ref()
            .and_then(|w| unsafe {
                let mut r = windows::Win32::Foundation::RECT::default();
                windows::Win32::UI::WindowsAndMessaging::GetWindowRect(windows::Win32::Foundation::HWND(w.hwnd as *mut _), &mut r).ok()?;
                let (ww, hh) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
                (ww > 0.0 && hh > 0.0).then_some(ww / hh)
            })
            .unwrap_or(16.0 / 9.0);
        let w = PREVIEW_W.min(PREVIEW_MAX_H * aspect);
        (w, w / aspect)
    }
}

impl Widget for ActiveWindow {
    fn popout_opened(&mut self, _w: &World, _part: u32) {
        self.info = None;
    }

    fn popout_input(&mut self, w: &World, ev: &Input, r: Rect, _part: u32) -> bool {
        match self.info.as_mut() {
            Some(info) => info.input(w, ev, r),
            None => false,
        }
    }

    fn animating(&self) -> bool {
        self.info.as_ref().is_some_and(|i| i.animating())
    }

    fn prepare(&mut self, w: &World) {
        self.win = foreground::current();
        if let Some(info) = self.info.as_mut() {
            info.expire();
        }
        self.title_w = match &self.win {
            Some(win) => unsafe { w.g.measure(&win.title, &Self::title_font(), 10_000.0).0.min(MAX_TITLE) },
            None => 0.0,
        };
    }

    fn length(&self, _w: &World) -> f32 {
        if self.win.is_some() {
            ICON + 8.0 + self.title_w
        } else {
            0.0
        }
    }

    fn draw(&mut self, w: &World, c: &Ctx, r: Rect) {
        let Some(win) = &self.win else { return };
        unsafe {
            if let Some(img) = crate::win::icon(&w.g.wic, win.hwnd) {
                c.image(&img, Rect::new(r.cx() - ICON / 2.0, r.y, ICON, ICON), 1.0);
            }
            let tw = self.title_w;
            let th = lh(12.0);
            let (cx, cy) = (r.cx(), r.y + ICON + 8.0 + tw / 2.0);
            c.with_transform(&turn_right(cx, cy), || {
                c.text(&win.title, Rect::new(cx - tw / 2.0, cy - th / 2.0, tw, th), &Self::title_font().align(Align::Start), w.theme.text);
            });
        }
    }

    fn parts(&self, _w: &World, r: Rect) -> Vec<(u32, Rect)> {
        if self.win.is_some() && r.h > 0.0 {
            vec![(0, r)]
        } else {
            Vec::new()
        }
    }

    fn popout_size(&self, w: &World, _part: u32) -> (f32, f32) {
        if let Some(info) = &self.info {
            return info.size(w);
        }
        let (pw, ph) = self.preview_size();
        let row = match &self.win {
            Some(win) => unsafe {
                let name = w.g.measure(&win.app_name, &Font::new("Rubik", 600, 14.0), 10_000.0).0.min(278.0);
                let title = w.g.measure(&win.title, &Font::new("Rubik", 400, 12.0), 10_000.0).0.min(278.0);
                32.0 + 10.0 + name.max(title)
            },
            None => 0.0,
        };
        let row_h = (lh(14.0) + 2.0 + lh(12.0)).max(32.0);
        (row.max(pw), row_h + 10.0 + ph)
    }

    fn draw_popout(&mut self, w: &World, c: &Ctx, r: Rect, _part: u32) {
        if let Some(info) = &self.info {
            info.draw(w, c, r);
            return;
        }
        let Some(win) = &self.win else { return };
        let t = &w.theme;
        unsafe {
            let row_h = (lh(14.0) + 2.0 + lh(12.0)).max(32.0);
            if let Some(img) = crate::win::icon(&w.g.wic, win.hwnd) {
                c.image(&img, Rect::new(r.x, r.y + (row_h - 32.0) / 2.0, 32.0, 32.0), 1.0);
            }
            let tx = r.x + 42.0;
            let ty = r.y + (row_h - lh(14.0) - 2.0 - lh(12.0)) / 2.0;
            c.text(&win.app_name, Rect::new(tx, ty, 278.0, lh(14.0)), &Font::new("Rubik", 600, 14.0).align(Align::Start), t.text);
            c.text(&win.title, Rect::new(tx, ty + lh(14.0) + 2.0, 278.0, lh(12.0)), &Font::new("Rubik", 400, 12.0).align(Align::Start), t.text_secondary);
            let (pw, ph) = self.preview_size();
            let pr = Rect::new(r.cx() - pw / 2.0, r.y + row_h + 10.0, pw, ph);
            w.thumbs.borrow_mut().push(Thumb { source: win.hwnd, rect: pr, opacity: 1.0, surface: "" });
        }
    }

    fn input(&mut self, _w: &World, ev: &Input, r: Rect) -> bool {
        if let Input::Up(x, y, Button::Right) = *ev {
            if r.contains(x, y) {
                if let Some(win) = &self.win {
                    self.info = match self.info {
                        Some(_) => None,
                        None => Some(Self::details(win)),
                    };
                    return true;
                }
            }
        }
        if let Input::Up(x, y, Button::Middle) = *ev {
            if r.contains(x, y) {
                if let Some(win) = &self.win {
                    foreground::close(win.hwnd);
                }
            }
        }
        false
    }
}

impl ActiveWindow {
    /// The app the window belongs to, as the taskbar groups it (or the window alone).
    fn details(win: &foreground::Window) -> super::appinfo::AppInfo {
        let monitor = unsafe {
            windows::Win32::Graphics::Gdi::MonitorFromWindow(windows::Win32::Foundation::HWND(win.hwnd as *mut _), windows::Win32::Graphics::Gdi::MONITOR_DEFAULTTONEAREST)
        };
        let app = crate::apps::list(monitor).into_iter().find(|a| a.windows.iter().any(|w| w.hwnd == win.hwnd)).unwrap_or(crate::apps::App {
            id: String::new(),
            name: String::new(),
            pinned: false,
            shortcut: None,
            windows: Vec::new(),
        });
        let program = win.exe_path.rsplit('\\').next().unwrap_or("").to_string();
        super::appinfo::AppInfo::new(app, false, PREVIEW_W, &win.app_name, &program)
    }
}
