// FrameTaskbar (specs/FrameTaskbar.md): pinned apps and this screen's open windows, one 26 px button per app, with a
// running dot beside it. Hover: the app's windows, each with a live preview. Click: activate (or start); middle:
// another instance; drag a pinned app along the bar to reorder the pins.

use std::collections::HashMap;

use super::{Thumb, World, Widget};
use crate::anim::{ColorTween, Easing, Tween, STANDARD};
use crate::apps::{self, App};
use crate::gfx::*;
use crate::scene::{Button, Input};

const ITEM: f32 = 26.0;
const ICON: f32 = 16.0;
const GAP: f32 = 8.0;
const STEP: f32 = ITEM + GAP;
const PREVIEW_W: f32 = 280.0;
const PREVIEW_MAX_H: f32 = 180.0;
const MAX_PREVIEWS: usize = 4;
const DRAG_THRESHOLD: f32 = 4.0;

fn lh(size: f32) -> f32 {
    size * 1.185
}

struct Anim {
    bg: ColorTween,
    scale: Tween,
    dot_len: Tween,
    dot_opacity: Tween,
    shift: Tween,
}

struct Drag {
    id: String,
    from: usize,
    start_y: f32,
    travel: f32,
    active: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum PanelHit {
    Close(usize),
    Thumb(usize),
}

pub struct Taskbar {
    on: bool,
    apps: Vec<App>,
    anims: HashMap<String, Anim>,
    hover: Option<usize>,
    pressed: Option<usize>,
    drag: Option<Drag>,
    /// After a reorder: the pins file was written, offsets stay until the new order arrives (or 600 ms pass)
    held: Option<(std::time::Instant, String, usize, usize)>,
    panel_hover: Option<PanelHit>,
    panel_pressed: Option<PanelHit>,
    /// After a right-click: the app details shown in that button's panel instead
    info: Option<(u32, super::appinfo::AppInfo)>,
    monitor: Option<windows::Win32::Graphics::Gdi::HMONITOR>,
}

impl Taskbar {
    pub fn new() -> Taskbar {
        Taskbar {
            on: super::settings::bool("taskbar").unwrap_or(true),
            apps: Vec::new(),
            anims: HashMap::new(),
            hover: None,
            pressed: None,
            drag: None,
            held: None,
            panel_hover: None,
            panel_pressed: None,
            info: None,
            monitor: None,
        }
    }

    fn shown(&self) -> bool {
        self.on && !self.apps.is_empty()
    }

    fn pinned_count(&self) -> usize {
        self.apps.iter().filter(|a| a.pinned).count()
    }

    fn button(&self, r: Rect, i: usize) -> Rect {
        Rect::new(r.cx() - ITEM / 2.0, r.y + i as f32 * STEP, ITEM, ITEM)
    }

    fn at(&self, r: Rect, x: f32, y: f32) -> Option<usize> {
        (0..self.apps.len()).find(|&i| self.button(r, i).contains(x, y))
    }

    fn drag_to(&self) -> Option<(usize, usize)> {
        if let Some((_, _, from, to)) = &self.held {
            return Some((*from, *to));
        }
        let d = self.drag.as_ref().filter(|d| d.active)?;
        let n = self.pinned_count() as i32;
        let to = (d.from as i32 + (d.travel / STEP).round() as i32).clamp(0, (n - 1).max(0)) as usize;
        Some((d.from, to))
    }

    fn preview_size(hwnd: isize) -> (f32, f32) {
        let aspect = unsafe {
            let mut s = windows::Win32::Foundation::SIZE::default();
            let mut r = windows::Win32::Foundation::RECT::default();
            let _ = &mut s;
            windows::Win32::UI::WindowsAndMessaging::GetWindowRect(windows::Win32::Foundation::HWND(hwnd as *mut _), &mut r).ok().and_then(|_| {
                let (w, h) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
                (w > 0.0 && h > 0.0).then_some(w / h)
            })
        }
        .unwrap_or(16.0 / 9.0);
        let w = PREVIEW_W.min(PREVIEW_MAX_H * aspect);
        (w, w / aspect)
    }

    /// The panel's entries: (window index, header rect, preview rect) relative to the contents' top-left.
    fn entries(&self, part: u32) -> Vec<(usize, Rect, Option<Rect>)> {
        let Some(app) = self.apps.get(part as usize) else { return Vec::new() };
        let mut y = 0.0;
        let mut out = Vec::new();
        for (i, w) in app.windows.iter().take(MAX_PREVIEWS).enumerate() {
            if i > 0 {
                y += 10.0;
            }
            let header = Rect::new(0.0, y, PREVIEW_W, 22.0);
            y += 22.0;
            let preview = (!w.minimized).then(|| {
                let (pw, ph) = Self::preview_size(w.hwnd);
                let p = Rect::new((PREVIEW_W - pw) / 2.0, y + 6.0, pw, ph);
                y += 6.0 + ph;
                p
            });
            out.push((i, header, preview));
        }
        out
    }

    fn close_rect(header: Rect) -> Rect {
        Rect::new(header.right() - 22.0, header.y, 22.0, 22.0)
    }

    fn panel_hit(&self, part: u32, x: f32, y: f32) -> Option<PanelHit> {
        for (i, h, p) in self.entries(part) {
            if Self::close_rect(h).contains(x, y) {
                return Some(PanelHit::Close(i));
            }
            if p.is_some_and(|p| p.contains(x, y)) {
                return Some(PanelHit::Thumb(i));
            }
        }
        None
    }

    fn click(&self, i: usize) {
        let Some(app) = self.apps.get(i) else { return };
        if app.windows.is_empty() {
            apps::launch(app);
        } else {
            let w = app.windows.iter().find(|w| w.active).or(app.windows.last()).unwrap();
            apps::activate(w.hwnd);
        }
    }

    fn retarget(&mut self, w: &World) {
        let t = &w.theme;
        let drag = self.drag_to();
        let dragged = self.drag.as_ref().filter(|d| d.active).map(|d| (d.id.clone(), d.travel));
        let held_id = self.held.as_ref().map(|h| h.1.clone());
        for (i, app) in self.apps.iter().enumerate() {
            let fresh = !self.anims.contains_key(&app.id);
            let a = self.anims.entry(app.id.clone()).or_insert_with(|| Anim {
                bg: ColorTween::new(rgba(0.0, 0.0, 0.0, 0.0)),
                scale: Tween::new(1.0),
                dot_len: Tween::new(4.0),
                dot_opacity: Tween::new(0.0),
                shift: Tween::new(0.0),
            });
            let bg = if self.hover == Some(i) { alpha(t.text, 0.1) } else { rgba(0.0, 0.0, 0.0, 0.0) };
            if fresh {
                a.bg = ColorTween::new(bg);
            } else {
                a.bg.set(bg, 192.0, STANDARD);
            }
            let pressed = self.pressed == Some(i) && !self.drag.as_ref().is_some_and(|d| d.active);
            a.scale.set(if pressed { 0.85 } else { 1.0 }, 140.0, STANDARD);
            let len = if app.active() { 12.0 } else { 4.0 };
            let op = if app.windows.is_empty() { 0.0 } else { 1.0 };
            if fresh {
                a.dot_len.jump(len);
                a.dot_opacity.jump(op);
            } else {
                a.dot_len.set(len, 200.0, Easing::OutCubic);
                a.dot_opacity.set(op, 160.0, Easing::Linear);
            }
            // reordering pins
            let shift = match (&dragged, drag) {
                (Some((id, travel)), _) if *id == app.id => {
                    a.shift.jump(*travel);
                    continue;
                }
                (_, Some((from, to))) if held_id.as_deref() == Some(app.id.as_str()) => (to as f32 - from as f32) * STEP,
                (_, Some((from, to))) if app.pinned => {
                    if from < i && i <= to {
                        -STEP
                    } else if to <= i && i < from {
                        STEP
                    } else {
                        0.0
                    }
                }
                _ => 0.0,
            };
            a.shift.set(shift, 180.0, Easing::OutCubic);
        }
    }
}

impl Widget for Taskbar {
    fn prepare(&mut self, w: &World) {
        apps::follow();
        let monitor = *self.monitor.get_or_insert_with(|| unsafe {
            windows::Win32::Graphics::Gdi::MonitorFromPoint(
                windows::Win32::Foundation::POINT { x: (w.screen.x + 1.0) as i32, y: (w.screen.y + 1.0) as i32 },
                windows::Win32::Graphics::Gdi::MONITOR_DEFAULTTOPRIMARY,
            )
        });
        if apps::stale() {
            let fresh = apps::list(monitor);
            if fresh != self.apps {
                let order_changed = fresh.iter().map(|a| &a.id).ne(self.apps.iter().map(|a| &a.id));
                self.apps = fresh;
                if order_changed && self.held.is_some() {
                    self.held = None;
                    for a in self.anims.values_mut() {
                        a.shift.jump(0.0);
                    }
                }
                if let Some((_, info)) = self.info.as_mut() {
                    if let Some(a) = self.apps.iter().find(|a| a.id == info.app.id) {
                        info.app.windows = a.windows.clone();
                        info.app.pinned = a.pinned;
                    }
                }
                let ids: Vec<_> = self.apps.iter().map(|a| a.id.clone()).collect();
                self.anims.retain(|k, _| ids.contains(k));
            }
        }
        if let Some((_, info)) = self.info.as_mut() {
            info.expire();
        }
        if self.held.as_ref().is_some_and(|h| h.0.elapsed().as_millis() > 600) {
            self.held = None;
        }
        self.retarget(w);
    }

    fn length(&self, _w: &World) -> f32 {
        if self.shown() {
            let n = self.apps.len() as f32;
            n * ITEM + (n - 1.0) * GAP
        } else {
            0.0
        }
    }

    fn draw(&mut self, w: &World, c: &Ctx, r: Rect) {
        if !self.shown() {
            return;
        }
        let t = &w.theme;
        // the dragged button is drawn last, above the others
        let mut order: Vec<usize> = (0..self.apps.len()).collect();
        if let Some(d) = self.drag.as_ref().filter(|d| d.active) {
            if let Some(p) = self.apps.iter().position(|a| a.id == d.id) {
                order.retain(|&i| i != p);
                order.push(p);
            }
        }
        unsafe {
            for i in order {
                let app = &self.apps[i];
                let Some(a) = self.anims.get(&app.id) else { continue };
                let b = self.button(r, i);
                let b = Rect::new(b.x, b.y + a.shift.value(), b.w, b.h);
                let m = super::workspaces::Matrix3x2Ext::scale_about(a.scale.value(), b.cx(), b.cy());
                c.with_transform(&m, || {
                    c.rrect(b, 8.0, a.bg.value());
                    if let Some(img) = apps::app_icon(&w.g.wic, app) {
                        c.image(&img, Rect::new(b.cx() - ICON / 2.0, b.cy() - ICON / 2.0, ICON, ICON), 1.0);
                    }
                });
                let len = a.dot_len.value();
                let dot = Rect::new(b.x - 7.0, b.y + (ITEM - len) / 2.0, 4.0, len);
                let col = if app.active() { t.accent } else { t.text_secondary };
                c.rrect(dot, 2.0, alpha(col, col.a * a.dot_opacity.value()));
            }
        }
    }

    fn parts(&self, _w: &World, r: Rect) -> Vec<(u32, Rect)> {
        if !self.shown() || self.drag.as_ref().is_some_and(|d| d.active) {
            return Vec::new();
        }
        (0..self.apps.len()).map(|i| (i as u32, self.button(r, i))).collect()
    }

    fn popout_size(&self, w: &World, part: u32) -> (f32, f32) {
        if let Some((p, info)) = &self.info {
            if *p == part {
                return info.size(w);
            }
        }
        let Some(app) = self.apps.get(part as usize) else { return (0.0, 0.0) };
        if app.windows.is_empty() {
            let name = unsafe { w.g.measure(&app.name, &Font::new("Rubik", 600, 14.0), 10_000.0).0.min(PREVIEW_W - 34.0) };
            let note = unsafe { w.g.measure("Pinned · click to start", &Font::new("Rubik", 400, 12.0), 10_000.0).0 };
            let row_h = lh(14.0).max(24.0);
            return ((34.0 + name).max(note), row_h + 10.0 + lh(12.0));
        }
        let e = self.entries(part);
        let h = e.last().map(|(_, h, p)| p.map(|p| p.bottom()).unwrap_or(h.bottom())).unwrap_or(0.0);
        (PREVIEW_W, h)
    }

    fn popout_opened(&mut self, _w: &World, _part: u32) {
        self.info = None;
        self.panel_hover = None;
        self.panel_pressed = None;
    }

    fn draw_popout(&mut self, w: &World, c: &Ctx, r: Rect, part: u32) {
        if let Some((p, info)) = &self.info {
            if *p == part {
                info.draw(w, c, r);
                return;
            }
        }
        let Some(app) = self.apps.get(part as usize) else { return };
        let t = &w.theme;
        let left = |size: f32, weight: i32| Font::new("Rubik", weight, size).align(Align::Start);
        unsafe {
            if app.windows.is_empty() {
                let row_h = lh(14.0).max(24.0);
                if let Some(img) = apps::app_icon(&w.g.wic, app) {
                    c.image(&img, Rect::new(r.x, r.y + (row_h - 24.0) / 2.0, 24.0, 24.0), 1.0);
                }
                c.text(&app.name, Rect::new(r.x + 34.0, r.y, PREVIEW_W - 34.0, row_h), &left(14.0, 600), t.text);
                c.text("Pinned · click to start", Rect::new(r.x, r.y + row_h + 10.0, r.w, lh(12.0)), &left(12.0, 400), t.text_secondary);
                return;
            }
            for (i, h, p) in self.entries(part) {
                let win = &app.windows[i];
                let h = Rect::new(r.x + h.x, r.y + h.y, h.w, h.h);
                let icon = crate::win::icon(&w.g.wic, win.hwnd).or_else(|| apps::app_icon(&w.g.wic, app));
                if let Some(img) = icon {
                    c.image(&img, Rect::new(h.x, h.cy() - 8.0, 16.0, 16.0), 1.0);
                }
                let (weight, col) = if win.active { (600, t.text) } else { (400, t.text_secondary) };
                c.text(&win.title, Rect::new(h.x + 24.0, h.y, h.w - 24.0 - 30.0, h.h), &left(12.0, weight), col);
                let cr = Self::close_rect(h);
                let hovered = self.panel_hover == Some(PanelHit::Close(i));
                c.circle(cr.cx(), cr.cy(), 11.0, alpha(t.text, if hovered { 0.18 } else { 0.08 }));
                c.icon(0xe5cd, cr, 16.0, if hovered { t.text } else { t.text_secondary });
                if let Some(p) = p {
                    let p = Rect::new(r.x + p.x, r.y + p.y, p.w, p.h);
                    w.thumbs.borrow_mut().push(Thumb { source: win.hwnd, rect: p, opacity: 1.0, surface: "" });
                }
            }
        }
    }

    fn popout_input(&mut self, w: &World, ev: &Input, r: Rect, part: u32) -> bool {
        if let Some((p, info)) = self.info.as_mut() {
            if *p == part {
                return info.input(w, ev, r);
            }
        }
        match *ev {
            Input::Move(x, y) => {
                let h = self.panel_hit(part, x - r.x, y - r.y);
                let changed = h != self.panel_hover;
                self.panel_hover = h;
                changed
            }
            Input::Down(x, y, Button::Left) => {
                self.panel_pressed = self.panel_hit(part, x - r.x, y - r.y);
                false
            }
            Input::Up(x, y, Button::Left) => {
                let h = self.panel_hit(part, x - r.x, y - r.y);
                if let (Some(p), Some(h)) = (self.panel_pressed.take(), h) {
                    if p == h {
                        if let Some(app) = self.apps.get(part as usize) {
                            match h {
                                PanelHit::Close(i) => crate::foreground::close(app.windows[i].hwnd),
                                PanelHit::Thumb(i) => crate::win::focus(app.windows[i].hwnd),
                            }
                        }
                    }
                }
                true
            }
            _ => false,
        }
    }

    fn input(&mut self, _w: &World, ev: &Input, r: Rect) -> bool {
        if !self.shown() {
            return false;
        }
        match *ev {
            Input::Move(x, y) => {
                if let Some(d) = self.drag.as_mut() {
                    d.travel = y - d.start_y;
                    if !d.active && d.travel.abs() >= DRAG_THRESHOLD {
                        d.active = true;
                    }
                    return d.active;
                }
                let h = self.at(r, x, y);
                let changed = h != self.hover;
                self.hover = h;
                changed
            }
            Input::Leave => {
                let changed = self.hover.is_some();
                self.hover = None;
                changed
            }
            Input::Down(x, y, Button::Left) => {
                self.pressed = self.at(r, x, y);
                if let Some(i) = self.pressed {
                    let app = &self.apps[i];
                    if app.pinned && self.held.is_none() {
                        self.drag = Some(Drag { id: app.id.clone(), from: i, start_y: y, travel: 0.0, active: false });
                    }
                }
                self.pressed.is_some()
            }
            Input::Up(x, y, Button::Left) => {
                let pressed = self.pressed.take();
                let drag_to = self.drag_to();
                let drag = self.drag.take();
                if let (Some(d), Some((from, to))) = (drag, drag_to) {
                    // glide into the new place (or back), then wait for the new order
                    if to != from {
                        apps::move_pin(&d.id, to);
                    }
                    self.held = Some((std::time::Instant::now(), d.id, from, to));
                    return true;
                }
                if let (Some(p), Some(h)) = (pressed, self.at(r, x, y)) {
                    if p == h {
                        self.click(h);
                    }
                }
                pressed.is_some()
            }
            Input::Up(x, y, Button::Right) => {
                if let Some(i) = self.at(r, x, y) {
                    let same = self.info.as_ref().is_some_and(|(p, _)| *p == i as u32);
                    self.info = if same { None } else { Some((i as u32, super::appinfo::AppInfo::new(self.apps[i].clone(), true, PREVIEW_W, "", ""))) };
                    return true;
                }
                false
            }
            Input::Up(x, y, Button::Middle) => {
                if let Some(app) = self.at(r, x, y).and_then(|i| self.apps.get(i)) {
                    apps::launch(app);
                }
                false
            }
            _ => false,
        }
    }

    fn animating(&self) -> bool {
        self.held.is_some()
            || self.info.as_ref().is_some_and(|(_, i)| i.animating())
            || self
                .anims
                .values()
                .any(|a| a.bg.running() || a.scale.running() || a.dot_len.running() || a.dot_opacity.running() || a.shift.running())
    }
}
