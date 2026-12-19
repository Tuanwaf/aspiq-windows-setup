// FrameLauncher (specs/FrameLauncher.md): Alt+Space (or a click on the middle of the bottom border) toggles a search
// card floating in the screen's centre: pinned apps when empty, else app/file/calc/system/web results. It grows from
// 94 % at its top edge, takes the keyboard and closes when it loses it.

use super::textedit::TextEdit;
use super::ui::{font, Ui};
use super::{Widget, World};
use crate::anim::{Easing, Tween};
use crate::gfx::*;
use crate::scene::{Button, Input};
use crate::search::{self, Item, Kind};

const ZONE: f32 = 300.0;
const PANEL_W: f32 = 760.0;
const ROW_H: f32 = 44.0;
const VISIBLE_ROWS: usize = 6;
const FIELD_H: f32 = 60.0;
const LIST_PAD: f32 = 8.0;
const HEADING_H: f32 = 30.0;
const MARGIN: f32 = 40.0;
const MAX_DEPTH: f32 = 60.0 + 1.0 + 6.0 * 44.0 + 30.0 + 16.0;
const MENU_W: f32 = 220.0;
const MENU_ITEM_H: f32 = 32.0;
const SPATIAL: Easing = Easing::Bezier(0.38, 1.21, 0.22, 1.0);
const FADE_IN: Easing = Easing::Bezier(0.2, 0.0, 0.0, 1.0);
const EXIT: Easing = Easing::Bezier(0.05, 0.7, 0.1, 1.0);

#[derive(Clone, PartialEq, Debug)]
enum Hit {
    Row(usize),
    Button(usize, &'static str),
    MenuItem(usize),
    Card,
}

struct Menu {
    row: usize,
    items: Vec<(&'static str, &'static str)>,
}

pub struct Launcher {
    visible: bool,
    exiting: bool,
    reveal: Tween,
    contents: Tween,
    depth: Tween,
    field: TextEdit,
    home: Vec<Item>,
    results: Vec<Item>,
    current: usize,
    scroll: f32,
    hover: Option<Hit>,
    pressed: Option<(Hit, Button)>,
    menu: Option<Menu>,
    hotkey: String,
}

fn ctrl_shift() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
    unsafe { GetKeyState(0x11) < 0 && GetKeyState(0x10) < 0 }
}

fn shift() -> bool {
    unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState(0x10) < 0 }
}

impl Launcher {
    pub fn new() -> Launcher {
        let s = crate::system::settings();
        search::refresh_apps();
        Launcher {
            visible: false,
            exiting: false,
            reveal: Tween::new(0.0),
            contents: Tween::new(0.0),
            depth: Tween::new(FIELD_H),
            field: TextEdit::new("", false),
            home: Vec::new(),
            results: Vec::new(),
            current: 0,
            scroll: 0.0,
            hover: None,
            pressed: None,
            menu: None,
            hotkey: s["launcherHotkey"].as_str().unwrap_or("alt+space").to_string(),
        }
    }

    fn home_mode(&self) -> bool {
        self.field.text.is_empty()
    }

    fn rows(&self) -> &[Item] {
        if self.home_mode() {
            &self.home
        } else {
            &self.results
        }
    }

    fn list_h(&self) -> f32 {
        let n = self.rows().len();
        n.min(VISIBLE_ROWS) as f32 * ROW_H + if self.home_mode() && n > 0 { HEADING_H } else { 0.0 }
    }

    fn target_depth(&self) -> f32 {
        FIELD_H + if self.rows().is_empty() { 0.0 } else { 1.0 + self.list_h() + 2.0 * LIST_PAD }
    }

    fn card_origin(w: &World) -> (f32, f32) {
        let s = w.screen;
        ((s.x + (s.w - PANEL_W) / 2.0).round(), (s.y + (s.h - MAX_DEPTH) / 2.0).round())
    }

    fn load_pins(&mut self) {
        self.home = crate::apps::pins()
            .into_iter()
            .map(|(id, title, shortcut)| {
                let exe = id.strip_prefix("path:").map(|p| p.split('|').next().unwrap_or("").to_string());
                let target = shortcut
                    .filter(|s| std::path::Path::new(s).exists())
                    .or(exe.filter(|e| std::path::Path::new(e).exists()))
                    .unwrap_or_else(|| format!("shell:AppsFolder\\{}", id.strip_prefix("aumid:").unwrap_or(&id)));
                let name = if title.is_empty() { std::path::Path::new(&target).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default() } else { title };
                Item { kind: Kind::App, title: name, icon: target.clone(), path: target, glyph: None }
            })
            .collect();
    }

    pub fn open(&mut self) {
        self.field.set_text("");
        self.field.focus();
        self.current = 0;
        self.scroll = 0.0;
        self.menu = None;
        self.hover = None;
        self.load_pins();
        search::refresh_apps();
        self.exiting = false;
        if !self.visible {
            self.reveal.jump(0.0);
            self.contents.jump(0.0);
            self.depth.jump(self.target_depth());
        }
        self.visible = true;
        self.reveal.set(1.0, 450.0, SPATIAL);
        self.contents.set(1.0, 220.0, FADE_IN);
    }

    pub fn close(&mut self) {
        if !self.visible || self.exiting {
            return;
        }
        self.exiting = true;
        self.menu = None;
        self.reveal.set(0.0, 200.0, EXIT);
        self.contents.set(0.0, 140.0, EXIT);
    }

    fn toggle(&mut self) {
        if self.visible && !self.exiting {
            self.close();
        } else {
            self.open();
        }
    }

    fn requery(&mut self) {
        let t = self.field.text.clone();
        self.results = if t.is_empty() { Vec::new() } else if t.starts_with(':') { Vec::new() } else { search::query(&t) };
    }

    fn select(&mut self, d: i32) {
        let n = self.rows().len();
        if n == 0 {
            return;
        }
        self.current = (self.current as i32 + d).clamp(0, n as i32 - 1) as usize;
        // keep the current row in view
        let top = self.current as f32 * ROW_H;
        let view = VISIBLE_ROWS as f32 * ROW_H;
        if top < self.scroll {
            self.scroll = top;
        } else if top + ROW_H > self.scroll + view {
            self.scroll = top + ROW_H - view;
        }
    }

    fn actions_of(&self, i: usize) -> Vec<&'static str> {
        let Some(item) = self.rows().get(i) else { return Vec::new() };
        let mut a = item.actions();
        if self.home_mode() {
            a.retain(|x| *x != "run_as_diff_user");
        }
        a
    }

    fn act(&mut self, i: usize, action: &str) {
        let Some(item) = self.rows().get(i).cloned() else { return };
        if matches!(item.kind, Kind::Message | Kind::Loading) {
            return;
        }
        search::run(&item, action);
        if !action.starts_with("copy") {
            self.close();
        }
    }

    fn open_menu(&mut self, row: usize) {
        let Some(item) = self.rows().get(row) else { return };
        let items: Vec<(&'static str, &'static str)> = if self.home_mode() {
            vec![("run", "Open"), ("run_as_admin", "Run as administrator"), ("open_file_location", "Open file location"), ("copy_path", "Copy path")]
        } else {
            item.menu()
        };
        if !items.is_empty() {
            self.menu = Some(Menu { row, items });
        }
    }

    /// The card (screen) and its layout at the card's origin.
    fn layout(&self, w: &World) -> (Ui<Hit>, Rect) {
        let t = &w.theme;
        let (cx, cy) = Self::card_origin(w);
        let depth = self.depth.value().max(FIELD_H);
        let card = Rect::new(cx, cy, PANEL_W, depth);
        let mut ui = Ui::<Hit>::default();
        ui.hit(Hit::Card, Rect::new(0.0, 0.0, PANEL_W, depth));
        // field
        let action_mode = self.field.text.starts_with(':');
        ui.icon(if action_mode { 0xe3b7 } else { 0xe8b6 }, Rect::new(20.0, 0.0, 22.0, FIELD_H), 22.0, t.text_secondary);
        let rows = self.rows();
        if rows.is_empty() {
            return (ui, card);
        }
        ui.rrect(Rect::new(0.0, FIELD_H, PANEL_W, 1.0), 0.0, t.divider);
        let lx = LIST_PAD;
        let ly = FIELD_H + 1.0 + LIST_PAD;
        let lw = PANEL_W - 2.0 * LIST_PAD;
        let lh = (depth - ly - LIST_PAD).clamp(0.0, self.list_h());
        ui.push_clip(Rect::new(lx, ly, lw, lh));
        let mut y = ly - self.scroll;
        if self.home_mode() {
            ui.text("Recommended", Rect::new(lx + 12.0, y, lw - 12.0, HEADING_H), font(12.0, 500), t.text_secondary);
            y += HEADING_H;
        }
        for (i, item) in rows.iter().enumerate() {
            let r = Rect::new(lx, y, lw, ROW_H);
            y += ROW_H;
            if r.bottom() < ly || r.y > ly + lh {
                continue;
            }
            let current = i == self.current;
            let hovered = matches!(self.hover, Some(Hit::Row(k)) | Some(Hit::Button(k, _)) if k == i);
            let selectable = !matches!(item.kind, Kind::Message | Kind::Loading);
            if selectable {
                ui.rrect(r, 10.0, if current { t.control } else if hovered { t.hover } else { rgba(0.0, 0.0, 0.0, 0.0) });
                ui.hit(Hit::Row(i), r);
            }
            let mut tx = r.x + 12.0;
            let icon_r = Rect::new(r.x + 12.0, r.cy() - 12.0, 24.0, 24.0);
            if let Some(g) = item.glyph {
                ui.icon(g, icon_r, 19.2, t.text_secondary);
                tx = icon_r.right() + 12.0;
            } else if !item.icon.is_empty() {
                if let Some(img) = crate::apps::shell_icon(&w.g.wic, &item.icon, 48) {
                    ui.image(img, icon_r, 1.0, super::ui::Fit::Stretch, None);
                }
                tx = icon_r.right() + 12.0;
            }
            let mut right = r.right() - 12.0;
            if selectable && (current || hovered) {
                let acts = self.actions_of(i);
                let bw = acts.len() as f32 * 34.0 - 2.0;
                let mut bx = r.right() - 6.0 - bw;
                right = bx - 12.0;
                for a in acts {
                    let b = Rect::new(bx, r.cy() - 16.0, 32.0, 32.0);
                    let h = self.hover == Some(Hit::Button(i, a));
                    if h {
                        ui.rrect(b, 8.0, t.hover);
                    }
                    // by ligature name: the font draws the icon
                    let name = match a {
                        "run" => "play_arrow",
                        "run_as_admin" => "shield_person",
                        "run_as_diff_user" => "group",
                        "open_file_location" => "folder_open",
                        _ => "content_copy",
                    };
                    ui.text(name, b, Font::new(ICONS, 400, 18.0), if h { t.text } else { t.text_secondary });
                    ui.tip(b, match a {
                        "run" => "Open  (Enter)",
                        "run_as_admin" => "Run as administrator  (Ctrl+Shift+Enter)",
                        "run_as_diff_user" => "Run as different user",
                        "open_file_location" => "Open file location  (Ctrl+Shift+E)",
                        _ => "Copy path  (Ctrl+Shift+C)",
                    });
                    ui.hit(Hit::Button(i, a), b);
                    bx += 34.0;
                }
            }
            let col = if item.kind == Kind::Loading || item.kind == Kind::Message { t.text_secondary } else { t.text };
            ui.text(&item.title, Rect::new(tx, r.y, (right - tx).max(0.0), ROW_H), font(14.0, 400), col);
        }
        ui.pop_clip();
        // the context menu, right-aligned under its row
        if let Some(m) = &self.menu {
            let row_y = ly - self.scroll + if self.home_mode() { HEADING_H } else { 0.0 } + m.row as f32 * ROW_H;
            let mr = Rect::new(lx + lw - MENU_W - 8.0, row_y + ROW_H, MENU_W, m.items.len() as f32 * MENU_ITEM_H + 8.0);
            ui.rrect(mr, 8.0, t.background);
            ui.stroke(mr.inset(0.5), 7.5, t.border, 1.0);
            ui.hit(Hit::Card, mr);
            for (k, (_, label)) in m.items.iter().enumerate() {
                let ir = Rect::new(mr.x + 4.0, mr.y + 4.0 + k as f32 * MENU_ITEM_H, MENU_W - 8.0, MENU_ITEM_H);
                if self.hover == Some(Hit::MenuItem(k)) {
                    ui.rrect(ir, 4.0, t.hover);
                }
                ui.text(label, Rect::new(ir.x + 12.0, ir.y, ir.w - 24.0, ir.h), font(14.0, 400), t.text);
                ui.hit(Hit::MenuItem(k), ir);
            }
        }
        (ui, card)
    }
}

impl Widget for Launcher {
    fn prepare(&mut self, _w: &World) {
        if self.visible {
            // files stream in; the app list may have just been built
            if self.field.text.starts_with('/') || (!self.home_mode() && self.results.is_empty()) {
                self.requery();
                self.current = self.current.min(self.rows().len().saturating_sub(1));
            }
            let d = self.target_depth();
            if (self.depth.target() - d).abs() > 0.1 {
                self.depth.set(d, 450.0, SPATIAL);
            }
        }
        if self.exiting && !self.reveal.running() && !self.contents.running() {
            self.visible = false;
            self.exiting = false;
            self.field.blur();
            search::cancel();
        }
    }

    fn length(&self, _w: &World) -> f32 {
        ZONE
    }

    fn draw(&mut self, _w: &World, _c: &Ctx, _r: Rect) {}

    fn input(&mut self, _w: &World, ev: &Input, r: Rect) -> bool {
        if let Input::Down(x, y, Button::Left) = *ev {
            if r.contains(x, y) {
                self.toggle();
                return true;
            }
        }
        false
    }

    fn overlay(&self) -> bool {
        self.visible
    }

    fn overlay_rect(&self, w: &World) -> Rect {
        let (cx, cy) = Self::card_origin(w);
        Rect::new(cx - MARGIN, cy - MARGIN, PANEL_W + 2.0 * MARGIN, (MAX_DEPTH * 1.1 + 2.0 * MARGIN).ceil())
    }

    fn draw_overlay(&mut self, w: &World, c: &Ctx, _screen: Rect) {
        let t = &w.theme;
        let (ui, card) = self.layout(w);
        let rv = self.reveal.value();
        let s = 0.94 + 0.06 * rv;
        let (ox, oy) = (card.cx(), card.y);
        let m = mul(&mul(&translate(-ox, -oy), &scale(s)), &translate(ox, oy));
        let a = rv.clamp(0.0, 1.0);
        unsafe {
            c.with_transform(&m, || {
                let bounds = self.overlay_rect(w);
                c.with_opacity(a, bounds, || {
                    if let Ok(geo) = w.g.d2d.CreateRoundedRectangleGeometry(&windows::Win32::Graphics::Direct2D::D2D1_ROUNDED_RECT { rect: card.d2d(), radiusX: 24.0, radiusY: 24.0 }) {
                        c.shadow(&geo.into(), &m, 14.4, 0.5);
                    }
                    c.rrect(card, 24.0, t.background);
                    c.stroke_rrect(card.inset(0.5), 23.5, t.divider, 1.0);
                    c.clip_rrect(card, 24.0, || {
                        c.with_opacity(self.contents.value(), card, || {
                            ui.draw(c, (card.x, card.y));
                            let fr = Rect::new(card.x + 56.0, card.y, PANEL_W - 56.0 - 20.0, FIELD_H);
                            self.field.draw(c, fr, &Font::new(super::ui::RUBIK, 400, 20.0), t.text, t.accent, ("Search", t.text_tertiary));
                        });
                    });
                });
            });
        }
    }

    fn overlay_input(&mut self, w: &World, ev: &Input, _screen: Rect) -> bool {
        if self.exiting {
            return false;
        }
        let (ui, card) = self.layout(w);
        let at = |x: f32, y: f32| ui.at(x - card.x, y - card.y);
        match *ev {
            Input::Blur => {
                self.close();
                true
            }
            Input::Move(x, y) => {
                self.hover = at(x, y).filter(|h| *h != Hit::Card);
                true
            }
            Input::Leave => {
                self.hover = None;
                true
            }
            Input::Wheel(x, y, d) => {
                if card.contains(x, y) {
                    let max = (self.rows().len() as f32 * ROW_H + if self.home_mode() { HEADING_H } else { 0.0 } - self.list_h()).max(0.0);
                    self.scroll = (self.scroll - d / 120.0 * ROW_H).clamp(0.0, max);
                }
                true
            }
            Input::Down(x, y, b) => {
                let h = at(x, y);
                if h.is_none() {
                    // beside the card, in its window
                    self.close();
                    return true;
                }
                if self.menu.is_some() && !matches!(h, Some(Hit::MenuItem(_))) {
                    self.menu = None;
                    return true;
                }
                if let Some(Hit::Row(i)) = h {
                    self.current = i;
                }
                if h == Some(Hit::Card) && y - card.y < FIELD_H {
                    self.field.press(x, y);
                }
                self.pressed = h.map(|h| (h, b));
                true
            }
            Input::Up(x, y, b) => {
                self.field.release();
                let Some((p, pb)) = self.pressed.take() else { return true };
                if pb != b || at(x, y) != Some(p.clone()) {
                    return true;
                }
                match (p, b) {
                    (Hit::Row(i), Button::Left) => {
                        let a = if ctrl_shift() { "run_as_admin" } else { "run" };
                        let a = if self.actions_of(i).contains(&a) { a } else { "run" };
                        self.act(i, a);
                    }
                    (Hit::Row(i), Button::Right) => self.open_menu(i),
                    (Hit::Button(i, a), Button::Left) => self.act(i, a),
                    (Hit::MenuItem(k), Button::Left) => {
                        if let Some(m) = self.menu.take() {
                            let id = m.items[k].0;
                            self.act(m.row, id);
                        }
                    }
                    _ => {}
                }
                true
            }
            Input::Key { vk, down: true } => {
                if let Some(m) = &self.menu {
                    let _ = m;
                    if vk == 0x1B {
                        self.menu = None;
                        return true;
                    }
                }
                match vk {
                    0x1B => self.close(),
                    0x28 => self.select(1),
                    0x26 => self.select(-1),
                    0x0D => {
                        let i = self.current;
                        let a = if ctrl_shift() && self.actions_of(i).contains(&"run_as_admin") { "run_as_admin" } else { "run" };
                        self.act(i, a);
                    }
                    0x45 if ctrl_shift() && self.actions_of(self.current).contains(&"open_file_location") => self.act(self.current, "open_file_location"),
                    0x43 if ctrl_shift() && self.actions_of(self.current).contains(&"copy_path") => self.act(self.current, "copy_path"),
                    0x5D => self.open_menu(self.current),
                    0x79 if shift() => self.open_menu(self.current),
                    _ => {
                        let before = self.field.text.clone();
                        self.field.input(ev);
                        if self.field.text != before {
                            self.current = 0;
                            self.scroll = 0.0;
                            self.requery();
                        }
                    }
                }
                true
            }
            Input::Char(_) => {
                let before = self.field.text.clone();
                self.field.input(ev);
                if self.field.text != before {
                    self.current = 0;
                    self.scroll = 0.0;
                    self.menu = None;
                    self.requery();
                }
                true
            }
            _ => false,
        }
    }

    fn hotkeys(&self) -> Vec<(u32, String)> {
        if self.hotkey.is_empty() {
            Vec::new()
        } else {
            vec![(0, self.hotkey.clone())]
        }
    }

    fn hotkey(&mut self, _w: &World, _id: u32) {
        self.toggle();
    }

    fn animating(&self) -> bool {
        self.visible
    }
}
