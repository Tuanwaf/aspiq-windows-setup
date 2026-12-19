// AppInfo.qml: the details of an app, shown in a taskbar button's or the window title's panel after a right-click:
// memory, processes, windows, start time, file, things it can start, its windows, and Pin/Folder/Close/End task.

use std::sync::{Arc, Mutex};
use std::time::Instant;

use super::World;
use crate::apps::{self, App, JumpItem, JumpKind, Stats};
use crate::gfx::*;
use crate::scene::{Button, Input};

const MAX_ITEMS: usize = 8;
const END_TIMEOUT_MS: u128 = 3000;

fn lh(size: f32) -> f32 {
    size * 1.185
}

fn size(b: u64) -> String {
    if b >= 1 << 30 {
        format!("{:.1} GB", b as f64 / (1u64 << 30) as f64)
    } else {
        format!("{} MB", (b as f64 / (1u64 << 20) as f64).round())
    }
}

fn safe_program(p: &str) -> bool {
    !p.is_empty() && p.chars().all(|c| c.is_alphanumeric() || c == '_' || " .()+-".contains(c))
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Action {
    Pin,
    Folder,
    Close,
    End,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    Jump(usize),
    Window(usize),
    WindowEnd(usize),
    Action(Action),
}

enum Piece {
    Header,
    Stats,
    Grid,
    Jump(usize),
    Caption,
    Window(usize),
    Action(Action, String, u32),
}

pub struct AppInfo {
    pub app: App,
    known: bool,
    pinnable: bool,
    width: f32,
    /// A name to fall back on (the active window's app name)
    name: String,
    program: String,
    stats: Arc<Mutex<Option<Stats>>>,
    jump: Vec<JumpItem>,
    end_armed: Option<Instant>,
    hover: Option<Hit>,
    pressed: Option<Hit>,
}

impl AppInfo {
    pub fn new(app: App, pinnable: bool, width: f32, name: &str, program: &str) -> AppInfo {
        let path = apps::program_path(&app);
        let program = if program.is_empty() { path.rsplit('\\').next().unwrap_or("").to_string() } else { program.to_string() };
        let known = !app.id.is_empty() && !app.id.starts_with("window:");
        let stats = Arc::new(Mutex::new(None));
        if safe_program(&program) {
            let (s, p) = (stats.clone(), program.clone());
            std::thread::spawn(move || {
                *s.lock().unwrap() = Some(apps::stats(&p));
                crate::host::notify();
            });
        }
        let jump = if known { apps::jump_list(&app) } else { Vec::new() };
        AppInfo { app, known, pinnable, width, name: name.to_string(), program, stats, jump, end_armed: None, hover: None, pressed: None }
    }

    fn stats(&self) -> Option<Stats> {
        self.stats.lock().unwrap().clone()
    }

    fn armed(&self) -> bool {
        self.end_armed.is_some_and(|t| t.elapsed().as_millis() < END_TIMEOUT_MS)
    }

    fn title(&self) -> String {
        [&self.app.name, &self.name, &self.program].into_iter().find(|s| !s.is_empty()).cloned().unwrap_or_default()
    }

    fn grid_rows(&self) -> Vec<(&'static str, String)> {
        let s = self.stats().unwrap_or_default();
        let mut v = Vec::new();
        if !s.started.is_empty() {
            v.push(("Started", s.started));
        }
        if !s.path.is_empty() {
            v.push(("File", s.path));
        }
        v
    }

    fn actions(&self) -> Vec<(Action, u32, String)> {
        let mut v = Vec::new();
        if self.pinnable && self.known {
            v.push(if self.app.pinned { (Action::Pin, 0xe6f9, "Unpin".into()) } else { (Action::Pin, 0xe6aa, "Pin".into()) });
        }
        if self.stats().is_some_and(|s| !s.path.is_empty()) {
            v.push((Action::Folder, 0xe2c8, "Folder".into()));
        }
        let n = self.app.windows.len();
        if n > 0 {
            v.push((Action::Close, 0xe5cd, if n > 1 { "Close all".into() } else { "Close".into() }));
        }
        if safe_program(&self.program) {
            v.push((Action::End, 0xe99a, if self.armed() { "Click again to end".into() } else { "End task".into() }));
        }
        v
    }

    fn layout(&self, w: &World) -> (Vec<(Piece, Rect)>, f32) {
        let width = self.width;
        let mut v = Vec::new();
        let mut y = 0.0;
        let push = |v: &mut Vec<(Piece, Rect)>, y: &mut f32, p: Piece, h: f32| {
            if !v.is_empty() {
                *y += 10.0;
            }
            v.push((p, Rect::new(0.0, *y, width, h)));
            *y += h;
        };
        push(&mut v, &mut y, Piece::Header, (lh(14.0) + 2.0 + lh(12.0)).max(32.0));
        push(&mut v, &mut y, Piece::Stats, 48.0);
        let rows = self.grid_rows().len();
        if rows > 0 {
            push(&mut v, &mut y, Piece::Grid, rows as f32 * lh(11.0) + (rows as f32 - 1.0) * 4.0);
        }
        let jumps = self.jump.len().min(MAX_ITEMS);
        if jumps > 0 {
            y += 10.0;
            for i in 0..jumps {
                v.push((Piece::Jump(i), Rect::new(0.0, y, width, 32.0)));
                y += 32.0;
            }
        }
        if self.app.windows.len() > 1 {
            push(&mut v, &mut y, Piece::Caption, lh(11.0));
            y += 2.0;
            for i in 0..self.app.windows.len().min(MAX_ITEMS) {
                v.push((Piece::Window(i), Rect::new(0.0, y, width, 32.0)));
                y += 32.0;
            }
        }
        let actions = self.actions();
        if !actions.is_empty() {
            y += 10.0;
            let (mut x, mut row_y) = (0.0, y);
            let f = Font::new("Rubik", 400, 12.0);
            for (a, glyph, label) in actions {
                let cw = unsafe { w.g.measure(&label, &f, 10_000.0).0 } + 16.0 + 6.0 + 20.0;
                if x > 0.0 && x + cw > width {
                    x = 0.0;
                    row_y += 30.0 + 6.0;
                }
                v.push((Piece::Action(a, label, glyph), Rect::new(x, row_y, cw, 30.0)));
                x += cw + 6.0;
            }
            y = row_y + 30.0;
        }
        (v, y)
    }

    pub fn size(&self, w: &World) -> (f32, f32) {
        (self.width, self.layout(w).1)
    }

    fn hit(&self, w: &World, x: f32, y: f32) -> Option<Hit> {
        for (p, r) in self.layout(w).0 {
            if !r.contains(x, y) {
                continue;
            }
            return match p {
                Piece::Jump(i) => Some(Hit::Jump(i)),
                Piece::Window(i) => Some(if Self::end_rect(r).contains(x, y) { Hit::WindowEnd(i) } else { Hit::Window(i) }),
                Piece::Action(a, ..) => Some(Hit::Action(a)),
                _ => None,
            };
        }
        None
    }

    fn end_rect(row: Rect) -> Rect {
        Rect::new(row.right() - 4.0 - 24.0, row.cy() - 12.0, 24.0, 24.0)
    }

    fn row_hovered(&self, h: Option<Hit>, i: usize) -> bool {
        matches!(h, Some(Hit::Window(j)) | Some(Hit::WindowEnd(j)) if j == i)
    }

    unsafe fn menu_row(&self, w: &World, c: &Ctx, r: Rect, image: Option<windows::Win32::Graphics::Imaging::IWICBitmapSource>, glyph: Option<u32>, label: &str, strong: bool, hovered: bool, end: Option<(u32, bool)>) {
        let t = &w.theme;
        if hovered {
            c.rrect(r, 8.0, alpha(t.text, 0.08));
        }
        let slot = Rect::new(r.x + 8.0, r.cy() - 9.0, 18.0, 18.0);
        if let Some(img) = image {
            c.image(&img, slot, 1.0);
        } else if let Some(g) = glyph {
            c.icon(g, slot, 18.0, t.text_secondary);
        }
        let lx = slot.right() + 10.0;
        let right = if end.is_some() && hovered { Self::end_rect(r).x - 10.0 } else { r.right() - 4.0 };
        c.text(label, Rect::new(lx, r.y, right - lx, r.h), &Font::new("Rubik", if strong { 600 } else { 400 }, 12.0).align(Align::Start), t.text);
        if let (Some((g, end_hovered)), true) = (end, hovered) {
            let e = Self::end_rect(r);
            c.circle(e.cx(), e.cy(), 12.0, alpha(t.text, if end_hovered { 0.18 } else { 0.08 }));
            c.icon(g, e, 16.0, t.text);
        }
    }

    fn elide_middle(w: &World, s: &str, f: &Font, max: f32) -> String {
        let fits = |s: &str| unsafe { w.g.measure(s, f, 100_000.0).0 <= max };
        if fits(s) {
            return s.to_string();
        }
        let chars: Vec<char> = s.chars().collect();
        let (mut lo, mut hi) = (0usize, chars.len());
        while lo < hi {
            let keep = (lo + hi + 1) / 2;
            let head = keep / 2;
            let tail = keep - head;
            let cand: String = chars[..head].iter().chain(std::iter::once(&'…')).chain(chars[chars.len() - tail..].iter()).collect();
            if fits(&cand) {
                lo = keep;
            } else {
                hi = keep - 1;
            }
        }
        let head = lo / 2;
        chars[..head].iter().chain(std::iter::once(&'…')).chain(chars[chars.len() - (lo - head)..].iter()).collect()
    }

    pub fn draw(&self, w: &World, c: &Ctx, r: Rect) {
        let t = &w.theme;
        let at = |q: Rect| Rect::new(r.x + q.x, r.y + q.y, q.w, q.h);
        let left = |size: f32, weight: i32| Font::new("Rubik", weight, size).align(Align::Start);
        let stats = self.stats();
        unsafe {
            for (p, q) in self.layout(w).0 {
                let q = at(q);
                match p {
                    Piece::Header => {
                        let icon = apps::app_icon(&w.g.wic, &self.app);
                        if let Some(img) = icon {
                            c.image(&img, Rect::new(q.x, q.cy() - 16.0, 32.0, 32.0), 1.0);
                        }
                        let ty = q.y + (q.h - lh(14.0) - 2.0 - lh(12.0)) / 2.0;
                        c.text(&self.title(), Rect::new(q.x + 42.0, ty, q.w - 42.0, lh(14.0)), &left(14.0, 600), t.text);
                        let sub = format!("{}{}", self.program, if self.app.pinned { " · pinned" } else { "" });
                        c.text(&sub, Rect::new(q.x + 42.0, ty + lh(14.0) + 2.0, q.w - 42.0, lh(12.0)), &left(12.0, 400), t.text_secondary);
                    }
                    Piece::Stats => {
                        let tw = (q.w - 12.0) / 3.0;
                        let dash = "\u{2013}".to_string();
                        let values = [
                            ("Memory", stats.as_ref().filter(|s| s.memory > 0).map(|s| size(s.memory)).unwrap_or(dash.clone())),
                            ("Processes", stats.as_ref().filter(|s| s.count > 0).map(|s| s.count.to_string()).unwrap_or(dash)),
                            ("Windows", self.app.windows.len().to_string()),
                        ];
                        for (i, (label, value)) in values.iter().enumerate() {
                            let tile = Rect::new(q.x + i as f32 * (tw + 6.0), q.y, tw, 48.0);
                            c.rrect(tile, 10.0, alpha(t.text, 0.06));
                            let ch = lh(14.0) + 1.0 + lh(10.0);
                            let ty = tile.y + (48.0 - ch) / 2.0;
                            c.text(value, Rect::new(tile.x, ty, tile.w, lh(14.0)), &Font::new("Rubik", 600, 14.0), t.text);
                            c.text(label, Rect::new(tile.x, ty + lh(14.0) + 1.0, tile.w, lh(10.0)), &Font::new("Rubik", 400, 10.0), t.text_secondary);
                        }
                    }
                    Piece::Grid => {
                        let f = left(11.0, 400);
                        let rows = self.grid_rows();
                        let lw = rows.iter().map(|(l, _)| w.g.measure(l, &f, 1000.0).0).fold(0.0, f32::max);
                        let vx = q.x + 4.0 + lw + 12.0;
                        for (i, (label, value)) in rows.iter().enumerate() {
                            let y = q.y + i as f32 * (lh(11.0) + 4.0);
                            c.text(label, Rect::new(q.x + 4.0, y, lw + 1.0, lh(11.0)), &f, t.text_secondary);
                            let shown = if *label == "File" { Self::elide_middle(w, value, &f, q.right() - vx) } else { value.clone() };
                            c.text(&shown, Rect::new(vx, y, q.right() - vx, lh(11.0)), &f, t.text);
                        }
                    }
                    Piece::Jump(i) => {
                        let item = &self.jump[i];
                        let (glyph, label) = match item.kind {
                            JumpKind::Window => (0xe89e, item.text.clone()),
                            JumpKind::Private => (0xe8f5, item.text.clone()),
                            JumpKind::Profile => (0xeb8e, item.text.clone()),
                            JumpKind::Folder => (0xe2c7, item.text.clone()),
                            JumpKind::RecycleBin { items, bytes } => (
                                0xe872,
                                if items > 0 {
                                    format!("Empty · {items} items, {}", size(bytes.max(0) as u64))
                                } else {
                                    "The Recycle Bin is empty".into()
                                },
                            ),
                        };
                        self.menu_row(w, c, q, None, Some(glyph), &label, false, self.hover == Some(Hit::Jump(i)), None);
                    }
                    Piece::Caption => {
                        c.text("Windows", Rect::new(q.x + 8.0, q.y, q.w - 8.0, q.h), &left(11.0, 600), t.text_secondary);
                    }
                    Piece::Window(i) => {
                        let win = &self.app.windows[i];
                        let img = crate::win::icon(&w.g.wic, win.hwnd).or_else(|| apps::app_icon(&w.g.wic, &self.app));
                        let hovered = self.row_hovered(self.hover, i);
                        self.menu_row(w, c, q, img, None, &win.title, win.active, hovered, Some((0xe5cd, self.hover == Some(Hit::WindowEnd(i)))));
                    }
                    Piece::Action(a, label, glyph) => {
                        let hovered = self.hover == Some(Hit::Action(a));
                        c.rrect(q, 15.0, alpha(t.text, if hovered { 0.16 } else { 0.07 }));
                        c.icon(glyph, Rect::new(q.x + 10.0, q.y, 16.0, q.h), 16.0, t.text);
                        c.text(&label, Rect::new(q.x + 32.0, q.y, q.w - 32.0, q.h), &left(12.0, 400), t.text);
                    }
                }
            }
        }
    }

    fn act(&mut self, h: Hit) {
        match h {
            Hit::Jump(i) => {
                let item = &self.jump[i];
                match item.kind {
                    JumpKind::RecycleBin { items, .. } => {
                        if items > 0 {
                            apps::empty_recycle_bin();
                        }
                    }
                    _ => apps::open(&item.target, &item.arguments),
                }
            }
            Hit::Window(i) => crate::win::focus(self.app.windows[i].hwnd),
            Hit::WindowEnd(i) => crate::foreground::close(self.app.windows[i].hwnd),
            Hit::Action(Action::Pin) => {
                if self.app.pinned {
                    apps::unpin(&self.app.id);
                } else {
                    apps::pin(&self.app);
                }
                self.app.pinned = !self.app.pinned;
            }
            Hit::Action(Action::Folder) => {
                if let Some(s) = self.stats() {
                    crate::win::spawn("explorer.exe", &[&format!("/select,{}", s.path)]);
                }
            }
            Hit::Action(Action::Close) => {
                for w in &self.app.windows {
                    crate::foreground::close(w.hwnd);
                }
            }
            Hit::Action(Action::End) => {
                if self.armed() {
                    self.end_armed = None;
                    let p = if self.program.to_lowercase().ends_with(".exe") { self.program.clone() } else { format!("{}.exe", self.program) };
                    crate::win::spawn("taskkill.exe", &["/F", "/T", "/IM", &p]);
                } else {
                    self.end_armed = Some(Instant::now());
                }
            }
        }
    }

    pub fn input(&mut self, w: &World, ev: &Input, r: Rect) -> bool {
        match *ev {
            Input::Move(x, y) => {
                let h = self.hit(w, x - r.x, y - r.y);
                let changed = h != self.hover;
                self.hover = h;
                changed
            }
            Input::Down(x, y, Button::Left) => {
                self.pressed = self.hit(w, x - r.x, y - r.y);
                false
            }
            Input::Up(x, y, Button::Left) => {
                let h = self.hit(w, x - r.x, y - r.y);
                if let (Some(p), Some(h)) = (self.pressed.take(), h) {
                    // a press on a row's close button that ends on the row (or the reverse) does nothing
                    if p == h {
                        self.act(h);
                    }
                }
                true
            }
            _ => false,
        }
    }

    /// The End task label must turn back after 3 s.
    pub fn animating(&self) -> bool {
        self.end_armed.is_some()
    }

    pub fn expire(&mut self) {
        if self.end_armed.is_some() && !self.armed() {
            self.end_armed = None;
        }
    }
}
