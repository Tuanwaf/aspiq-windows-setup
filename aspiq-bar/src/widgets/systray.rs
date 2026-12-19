// FrameSystray (specs/FrameSystray.md): pinned tray icons on the bar, the others in its panel (5 columns), clicks
// passed to the apps, pin by badge or Ctrl+click, drag to pin, unpin or reorder. Pinned state and order are saved
// in %LOCALAPPDATA%\AspiqBar\systray.json as { state_key: { "is_pinned": bool, "index": n } }.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Instant;

use super::ui::{font, lh, width};
use super::{World, Widget};
use crate::gfx::*;
use crate::scene::{Button, Input};
use crate::tray::{self, Click, Icon};

const ICON: f32 = 18.0;
const SPACING: f32 = 8.0;
const CELL: f32 = 34.0;
const COLUMNS: usize = 5;
const DRAG_THRESHOLD: f32 = 4.0;
const TIP: &str = "Pin an icon with its pin or by dragging it to the bar; Ctrl+click it there to unpin";

fn state_path() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join(r"AspiqBar\systray.json")
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Spot {
    Bar(usize),
    Panel(usize),
    Badge(usize),
}

struct Drag {
    id: u32,
    from: (f32, f32),
    at: (f32, f32),
    active: bool,
}

pub struct Systray {
    /// state_key -> (pinned, index)
    saved: HashMap<String, (bool, i64)>,
    pinned: Vec<Icon>,
    unpinned: Vec<Icon>,
    hover: Option<Spot>,
    pressed: Option<Spot>,
    drag: Option<Drag>,
    tip: Option<String>,
    tip_since: Instant,
    /// The bar group's and the panel grid's last screen rects, for drops
    bar_rect: std::cell::Cell<Rect>,
    panel_rect: std::cell::Cell<Rect>,
    menu: bool,
    open: bool,
}

impl Systray {
    pub fn new() -> Systray {
        let saved = std::fs::read_to_string(state_path())
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .and_then(|v| v.as_object().cloned())
            .map(|o| o.into_iter().map(|(k, v)| (k, (v["is_pinned"].as_bool().unwrap_or(false), v["index"].as_i64().unwrap_or(i64::MAX)))).collect())
            .unwrap_or_default();
        Systray {
            saved,
            pinned: Vec::new(),
            unpinned: Vec::new(),
            hover: None,
            pressed: None,
            drag: None,
            tip: None,
            tip_since: Instant::now(),
            bar_rect: Default::default(),
            panel_rect: Default::default(),
            menu: false,
            open: false,
        }
    }

    fn save(&self) {
        let mut m = serde_json::Map::new();
        // keep absent icons' places
        for (k, (p, i)) in &self.saved {
            m.insert(k.clone(), serde_json::json!({ "is_pinned": p, "index": i }));
        }
        let _ = std::fs::create_dir_all(state_path().parent().unwrap());
        let _ = std::fs::write(state_path(), serde_json::to_string_pretty(&serde_json::Value::Object(m)).unwrap_or_default());
    }

    fn sort(&mut self) {
        if std::env::var_os("ASPIQ_TRACE").is_some() {
            for i in tray::icons() {
                eprintln!("tray {:?} {:?} shown {} tip {:?}", i.exe.rsplit('\\').next(), i.guid, i.shown(), i.tip);
            }
        }
        let mut all: Vec<Icon> = tray::icons().into_iter().filter(|i| i.shown()).collect();
        let key = |i: &Icon, saved: &HashMap<String, (bool, i64)>| saved.get(&i.state_key).copied().unwrap_or((false, i64::MAX));
        all.sort_by_key(|i| (key(i, &self.saved).1, i.id));
        let (p, u): (Vec<Icon>, Vec<Icon>) = all.into_iter().partition(|i| key(i, &self.saved).0);
        self.pinned = p;
        self.unpinned = u;
    }

    /// moveIcon: put an icon before the shown icon at `index` of a list (or at its end), then renumber and save.
    fn move_icon(&mut self, id: u32, pinned: bool, index: Option<usize>) {
        let Some(icon) = self.pinned.iter().chain(self.unpinned.iter()).find(|i| i.id == id).cloned() else { return };
        let before = index.and_then(|i| if pinned { self.pinned.get(i) } else { self.unpinned.get(i) }).map(|i| i.id);
        self.pinned.retain(|i| i.id != id);
        self.unpinned.retain(|i| i.id != id);
        let list = if pinned { &mut self.pinned } else { &mut self.unpinned };
        let at = before.and_then(|b| list.iter().position(|i| i.id == b)).unwrap_or(list.len());
        list.insert(at, icon);
        for (n, i) in self.pinned.iter().enumerate() {
            self.saved.insert(i.state_key.clone(), (true, n as i64));
        }
        for (n, i) in self.unpinned.iter().enumerate() {
            self.saved.insert(i.state_key.clone(), (false, n as i64));
        }
        self.save();
    }

    fn toggle_pinned(&mut self, id: u32) {
        let pinned = self.pinned.iter().any(|i| i.id == id);
        self.move_icon(id, !pinned, None);
    }

    fn icon_of(&self, s: Spot) -> Option<&Icon> {
        match s {
            Spot::Bar(i) => self.pinned.get(i),
            Spot::Panel(i) | Spot::Badge(i) => self.unpinned.get(i),
        }
    }

    // bar geometry: 4 px margin, then pinned cells of 18 and the chevron, 8 apart
    fn chevron_h(w: &World) -> f32 {
        unsafe { w.g.measure("\u{e5cc}", &Font::new(ICONS, 400, 16.0), 100.0).1 }
    }

    fn group_h(&self, w: &World) -> f32 {
        let n = self.pinned.len() as f32;
        let mut h = n * ICON + (n - 1.0).max(0.0) * SPACING;
        if !self.unpinned.is_empty() {
            h += if n > 0.0 { SPACING } else { 0.0 } + Self::chevron_h(w);
        }
        h
    }

    fn bar_cell(&self, r: Rect, i: usize) -> Rect {
        Rect::new(r.cx() - ICON / 2.0, r.y + 4.0 + i as f32 * (ICON + SPACING), ICON, ICON)
    }

    fn panel_cell(i: usize) -> Rect {
        Rect::new((i % COLUMNS) as f32 * CELL, (i / COLUMNS) as f32 * CELL, CELL, CELL)
    }

    fn grid_size(&self) -> (f32, f32) {
        let n = self.unpinned.len();
        (n.min(COLUMNS) as f32 * CELL, n.div_ceil(COLUMNS) as f32 * CELL)
    }

    fn tip_text(&self) -> String {
        self.tip.clone().unwrap_or_else(|| TIP.to_string()).replace(['\r', '\n'], " ")
    }

    /// The marquee's offset: pause 1.2 s, slide to the end at ~30 px/s, pause, slide back, forever.
    fn tip_offset(&self, overflow: f32) -> f32 {
        if overflow <= 0.0 {
            return 0.0;
        }
        let slide = overflow * 33.0;
        let cycle = 2.0 * (1200.0 + slide);
        let t = (self.tip_since.elapsed().as_secs_f32() * 1000.0) % cycle;
        if t < 1200.0 {
            0.0
        } else if t < 1200.0 + slide {
            -overflow * (t - 1200.0) / slide
        } else if t < 2400.0 + slide {
            -overflow
        } else {
            -overflow * (1.0 - (t - 2400.0 - slide) / slide)
        }
    }

    fn set_tip(&mut self, tip: Option<String>) {
        if tip != self.tip {
            self.tip = tip;
            self.tip_since = Instant::now();
        }
    }

    /// Where a drop at a point lands in a list (dropIndex).
    fn drop_index(&self, pinned: bool, x: f32, y: f32) -> Option<usize> {
        let (list_len, cell): (usize, Box<dyn Fn(usize) -> Rect>) = if pinned {
            let r = self.bar_rect.get();
            (self.pinned.len(), Box::new(move |i| Rect::new(r.cx() - ICON / 2.0, r.y + i as f32 * (ICON + SPACING), ICON, ICON)))
        } else {
            let p = self.panel_rect.get();
            (self.unpinned.len(), Box::new(move |i| {
                let c = Self::panel_cell(i);
                Rect::new(p.x + c.x, p.y + c.y, c.w, c.h)
            }))
        };
        for i in 0..list_len {
            let c = cell(i);
            let (along, across, len, thick) = if pinned { (y - c.y, x - c.x, c.h, c.w) } else { (x - c.x, y - c.y, c.w, c.h) };
            if across < 0.0 || (across < thick && along < len / 2.0) {
                return Some(i);
            }
        }
        None
    }

    unsafe fn draw_icon(&self, w: &World, c: &Ctx, icon: &Icon, cell: Rect, hovered: bool, badge: bool) {
        let t = &w.theme;
        let dragging = self.drag.as_ref().is_some_and(|d| d.active);
        let faded = self.drag.as_ref().is_some_and(|d| d.active && d.id == icon.id);
        if hovered && !dragging {
            c.rrect(cell, 8.0, t.hover);
        }
        if let Some(img) = &icon.image {
            c.image(img, Rect::new(cell.cx() - ICON / 2.0, cell.cy() - ICON / 2.0, ICON, ICON), if faded { 0.3 } else { 1.0 });
        }
        if badge && hovered && !dragging {
            let b = Rect::new(cell.right() - 16.0, cell.y, 16.0, 16.0);
            c.circle(b.cx(), b.cy(), 8.0, t.accent);
            c.icon(0xe6aa, b, 12.0, t.text_on_accent);
        }
    }

    unsafe fn draw_ghost(&self, c: &Ctx) {
        if let Some(d) = self.drag.as_ref().filter(|d| d.active) {
            if let Some(img) = self.pinned.iter().chain(self.unpinned.iter()).find(|i| i.id == d.id).and_then(|i| i.image.clone()) {
                c.image(&img, Rect::new(d.at.0 - 9.0, d.at.1 - 9.0, ICON, ICON), 1.0);
            }
        }
    }

    fn press(&mut self, spot: Option<Spot>, x: f32, y: f32) {
        self.pressed = spot;
        self.drag = spot.and_then(|s| self.icon_of(s)).map(|i| Drag { id: i.id, from: (x, y), at: (x, y), active: false });
    }

    fn release(&mut self, spot: Option<Spot>, button: Button, x: f32, y: f32) -> bool {
        let drag = self.drag.take();
        let pressed = self.pressed.take();
        if let Some(d) = drag.filter(|d| d.active) {
            let bar = self.bar_rect.get();
            let grown = Rect::new(bar.x - 4.0, bar.y - 4.0, bar.w + 8.0, bar.h + 8.0);
            let panel = self.panel_rect.get();
            if grown.contains(x, y) {
                let i = self.drop_index(true, x, y);
                self.move_icon(d.id, true, i);
            } else if panel.w > 0.0 && panel.contains(x, y) {
                let i = self.drop_index(false, x, y);
                self.move_icon(d.id, false, i);
            }
            return true;
        }
        let (Some(p), Some(s)) = (pressed, spot) else { return false };
        if p != s {
            return false;
        }
        let Some(id) = self.icon_of(s).map(|i| i.id) else { return false };
        let ctrl = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState(0x11) } < 0;
        match (s, button) {
            (Spot::Badge(_), Button::Left) => self.toggle_pinned(id),
            (_, Button::Left) if ctrl => self.toggle_pinned(id),
            (_, Button::Left) => tray::click(id, Click::Left),
            (_, Button::Right) => tray::click(id, Click::Right),
            (_, Button::Middle) => tray::click(id, Click::Middle),
            _ => {}
        }
        true
    }

    fn drag_move(&mut self, x: f32, y: f32) -> bool {
        if let Some(d) = self.drag.as_mut() {
            d.at = (x, y);
            if !d.active && ((x - d.from.0).powi(2) + (y - d.from.1).powi(2)).sqrt() >= DRAG_THRESHOLD {
                d.active = true;
            }
            return d.active;
        }
        false
    }
}

impl Widget for Systray {
    fn prepare(&mut self, _w: &World) {
        if tray::changed() || (self.pinned.is_empty() && self.unpinned.is_empty()) {
            self.sort();
        }
        if tray::watching_menu() {
            self.menu = tray::menu_open();
        } else {
            self.menu = false;
        }
    }

    fn length(&self, w: &World) -> f32 {
        self.group_h(w) + 8.0
    }

    fn draw(&mut self, w: &World, c: &Ctx, r: Rect) {
        let g = Rect::new(r.cx() - 12.0, r.y + 4.0, 24.0, self.group_h(w));
        self.bar_rect.set(g);
        unsafe {
            for (i, icon) in self.pinned.iter().enumerate() {
                self.draw_icon(w, c, icon, self.bar_cell(r, i), self.hover == Some(Spot::Bar(i)), false);
            }
            if !self.unpinned.is_empty() {
                let y = r.y + 4.0 + self.pinned.len() as f32 * (ICON + SPACING);
                c.icon(0xe5cc, Rect::new(r.cx() - 8.0, y, 16.0, Self::chevron_h(w)), 16.0, w.theme.text);
            }
            self.draw_ghost(c);
        }
    }

    fn parts(&self, w: &World, r: Rect) -> Vec<(u32, Rect)> {
        vec![(0, Rect::new(r.x, r.y, r.w, self.group_h(w) + 8.0))]
    }

    fn keeps_open(&self, _part: u32) -> bool {
        self.menu || self.drag.as_ref().is_some_and(|d| d.active)
    }

    fn popout_size(&self, w: &World, _part: u32) -> (f32, f32) {
        let f = font(12.0, 400);
        if self.unpinned.is_empty() {
            let msg = if self.drag.as_ref().is_some_and(|d| d.active) { "Drop here to hide it" } else { "No hidden icons" };
            return (width(&w.g, msg, &f).ceil(), lh(12.0));
        }
        let (gw, gh) = self.grid_size();
        (gw, gh + SPACING + lh(10.0))
    }

    fn draw_popout(&mut self, w: &World, c: &Ctx, r: Rect, _part: u32) {
        let t = &w.theme;
        let (gw, gh) = self.grid_size();
        self.panel_rect.set(r);
        unsafe {
            if self.unpinned.is_empty() {
                let msg = if self.drag.as_ref().is_some_and(|d| d.active) { "Drop here to hide it" } else { "No hidden icons" };
                c.text(msg, Rect::new(r.x, r.y, r.w + 1.0, lh(12.0)), &font(12.0, 400), t.text_tertiary);
            } else {
                for (i, icon) in self.unpinned.iter().enumerate() {
                    let cell = Self::panel_cell(i);
                    let cell = Rect::new(r.x + cell.x, r.y + cell.y, cell.w, cell.h);
                    let hovered = matches!(self.hover, Some(Spot::Panel(j)) | Some(Spot::Badge(j)) if j == i);
                    self.draw_icon(w, c, icon, cell, hovered, true);
                }
                let tf = font(10.0, 400);
                let text = self.tip_text();
                let tw = width(&w.g, &text, &tf);
                let line = Rect::new(r.x, r.y + gh + SPACING, gw, lh(10.0));
                let dx = self.tip_offset(tw - gw);
                c.clip(line, || c.text(&text, Rect::new(line.x + dx, line.y, tw + 2.0, line.h), &tf, t.text_tertiary));
            }
            self.draw_ghost(c);
        }
    }

    fn popout_opened(&mut self, _w: &World, _part: u32) {
        self.hover = None;
        self.open = true;
    }

    fn popout_closed(&mut self, _w: &World, _part: u32) {
        self.open = false;
    }

    fn popout_input(&mut self, _w: &World, ev: &Input, r: Rect, _part: u32) -> bool {
        let spot = |s: &Self, x: f32, y: f32| -> Option<Spot> {
            (0..s.unpinned.len()).find_map(|i| {
                let c = Self::panel_cell(i);
                let c = Rect::new(r.x + c.x, r.y + c.y, c.w, c.h);
                if Rect::new(c.right() - 16.0, c.y, 16.0, 16.0).contains(x, y) && s.hover.is_some_and(|h| matches!(h, Spot::Panel(j) | Spot::Badge(j) if j == i)) {
                    Some(Spot::Badge(i))
                } else if c.contains(x, y) {
                    Some(Spot::Panel(i))
                } else {
                    None
                }
            })
        };
        match *ev {
            Input::Move(x, y) => {
                if self.drag_move(x, y) {
                    return true;
                }
                let s = spot(self, x, y);
                if s.is_some() || self.hover.is_some_and(|h| !matches!(h, Spot::Bar(_))) {
                    self.hover = s;
                    let tip = s.and_then(|s| self.icon_of(s)).map(|i| i.tip.clone());
                    self.set_tip(tip);
                }
                true
            }
            Input::Down(x, y, _) => {
                let s = spot(self, x, y);
                self.press(s, x, y);
                true
            }
            Input::Up(x, y, b) => {
                let s = spot(self, x, y);
                self.release(s, b, x, y)
            }
            _ => false,
        }
    }

    fn input(&mut self, _w: &World, ev: &Input, r: Rect) -> bool {
        let spot = |s: &Self, x: f32, y: f32| (0..s.pinned.len()).find(|&i| s.bar_cell(r, i).contains(x, y)).map(Spot::Bar);
        match *ev {
            Input::Move(x, y) => {
                if self.drag_move(x, y) {
                    return true;
                }
                let s = spot(self, x, y);
                if s.is_some() || matches!(self.hover, Some(Spot::Bar(_))) {
                    self.hover = s;
                    let tip = s.and_then(|s| self.icon_of(s)).map(|i| i.tip.clone());
                    self.set_tip(tip);
                }
                true
            }
            Input::Down(x, y, _) if r.contains(x, y) => {
                let s = spot(self, x, y);
                self.press(s, x, y);
                true
            }
            Input::Up(x, y, b) if self.pressed.is_some_and(|p| matches!(p, Spot::Bar(_))) || self.drag.as_ref().is_some_and(|d| d.active) => {
                let s = spot(self, x, y);
                self.release(s, b, x, y)
            }
            _ => false,
        }
    }

    fn animating(&self) -> bool {
        // the tip marquee, the menu watch
        self.open || tray::watching_menu()
    }
}
