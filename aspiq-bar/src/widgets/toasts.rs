// FrameToasts (specs/FrameToasts.md): new Windows notifications as cards in a drawer at the top of the right border.
// Cards leave after the theme's toastTimeout (hover holds them), merge per app ("App · 3 new"), at most 4. Windows'
// own banners are kept off by holding Do Not Disturb on "priority only".

use std::collections::HashSet;
use std::time::{Duration, Instant};

use super::ui::{font, lh, Fit, Ui};
use super::{DrawerCmd, Widget, World};
use crate::gfx::*;
use crate::notifications::{self, Note};
use crate::scene::{Button, Input};

const MAX_SHOWN: usize = 4;
const CARD_W: f32 = 340.0;

#[derive(Clone)]
struct Card {
    note: Option<Note>,
    app: String,
    count: u32,
    app_name: String,
    app_id: String,
    title: String,
    body: String,
    logo: String,
    /// When it leaves (None while hovered)
    until: Option<Instant>,
    key: u64,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    Card(u64),
    Close(u64),
}

pub struct Toasts {
    started: Instant,
    seen: HashSet<u32>,
    primed: bool,
    cards: Vec<Card>,
    cmd: Option<DrawerCmd>,
    hover: Option<Hit>,
    pressed: Option<(Hit, Button)>,
    timeout: u64,
    next_key: u64,
}

impl Toasts {
    pub fn new() -> Toasts {
        let timeout = crate::system::settings()["toastTimeout"].as_u64().unwrap_or(6000);
        Toasts { started: Instant::now(), seen: HashSet::new(), primed: std::env::var_os("ASPIQ_TOAST_DEMO").is_some(), cards: Vec::new(), cmd: None, hover: None, pressed: None, timeout, next_key: 1 }
    }

    fn add(&mut self, mut c: Card) {
        if let Some(i) = self.cards.iter().position(|o| o.app == c.app) {
            c.count += self.cards[i].count;
            self.cards.remove(i);
        }
        c.key = self.next_key;
        self.next_key += 1;
        c.until = Some(Instant::now() + Duration::from_millis(self.timeout));
        self.cards.insert(0, c);
        self.cards.truncate(MAX_SHOWN);
    }

    fn collect(&mut self) {
        let center = notifications::get();
        let quiet = center.dnd == "alarms";
        let mut fresh = Vec::new();
        for n in center.notes {
            if !self.seen.insert(n.id) {
                continue;
            }
            if self.primed && !quiet && self.timeout > 0 {
                fresh.push(n);
            }
        }
        // the bar's own (Pomodoro)
        for t in crate::toasts::take() {
            if self.primed && !quiet && self.timeout > 0 {
                let c = Card { note: None, app: "|Aspiq Bar".into(), count: 1, app_name: "Aspiq Bar".into(), app_id: String::new(), title: t.title, body: t.message, logo: String::new(), until: None, key: 0 };
                self.add(c);
                self.cmd = Some(DrawerCmd::Open(false));
            }
        }
        let any = !fresh.is_empty();
        for n in fresh.into_iter().rev() {
            let c = Card {
                app: format!("{}|{}", n.app_id, n.app_name),
                count: 1,
                app_name: if n.app_name.is_empty() { "Notification".into() } else { n.app_name.clone() },
                app_id: n.app_id.clone(),
                title: n.title.clone(),
                body: n.body.clone(),
                logo: n.logo.clone(),
                note: Some(n),
                until: None,
                key: 0,
            };
            self.add(c);
        }
        if any {
            self.cmd = Some(DrawerCmd::Open(false));
        }
    }

    /// Keeps Windows' banners off while cards show (DND "priority"), as the theme does.
    fn hide_native_banners(&self) {
        let dnd = notifications::get().dnd;
        if dnd.is_empty() || dnd == "unknown" {
            return;
        }
        if self.timeout > 0 && dnd == "disabled" {
            notifications::set_dnd("priority");
        } else if self.timeout == 0 && dnd == "priority" {
            notifications::set_dnd("disabled");
        }
    }

    fn layout(&self, w: &World) -> (Ui<Hit>, f32) {
        let t = &w.theme;
        let mut ui = Ui::<Hit>::default();
        let mut y = 0.0;
        for c in &self.cards {
            let logo = if c.logo.is_empty() { None } else { super::ui::load(&w.g, &c.logo, 80) };
            let icon = if c.app_id.is_empty() { None } else { crate::apps::shell_icon(&w.g.wic, &format!("shell:AppsFolder\\{}", c.app_id), 28) };
            let tx = if logo.is_some() { 12.0 + 40.0 + 12.0 } else { 12.0 };
            let tw = CARD_W - 12.0 - tx;
            let head_h = lh(11.0).max(lh(14.0));
            let title_h = if c.title.is_empty() { 0.0 } else { lh(13.0) };
            let bf = font(12.0, 400).wrap();
            let body_h = if c.body.is_empty() { 0.0 } else { unsafe { w.g.measure(&c.body, &bf, tw).1 }.min(lh(12.0) * 3.0) };
            let mut col_h = head_h;
            if title_h > 0.0 {
                col_h += 2.0 + title_h;
            }
            if body_h > 0.0 {
                col_h += 2.0 + body_h;
            }
            let row_h = col_h.max(if logo.is_some() { 40.0 } else { 0.0 });
            let card = Rect::new(0.0, y, CARD_W, row_h + 24.0);
            let hovered = matches!(self.hover, Some(Hit::Card(k)) | Some(Hit::Close(k)) if k == c.key);
            ui.rrect(card, 18.0, if hovered { lighter(t.card, 1.15) } else { t.card });
            ui.hit(Hit::Card(c.key), card);
            if let Some(l) = logo {
                ui.image(l, Rect::new(12.0, y + 12.0, 40.0, 40.0), 1.0, Fit::Cover, None);
            }
            let mut cy = y + 12.0;
            let mut hx = tx;
            if let Some(i) = icon {
                ui.image(i, Rect::new(hx, cy + (head_h - 14.0) / 2.0, 14.0, 14.0), 1.0, Fit::Stretch, None);
                hx += 14.0 + 6.0;
            }
            let label = if c.count > 1 { format!("{} · {} new", c.app_name, c.count) } else { c.app_name.clone() };
            let close = Rect::new(CARD_W - 12.0 - 14.0, cy, 14.0, head_h);
            ui.text(&label, Rect::new(hx, cy, close.x - 6.0 - hx, head_h), font(11.0, 400), t.text_secondary);
            ui.icon(0xe14c, close, 14.0, if self.hover == Some(Hit::Close(c.key)) { t.text } else { t.text_tertiary });
            ui.hit(Hit::Close(c.key), close);
            cy += head_h;
            if title_h > 0.0 {
                cy += 2.0;
                ui.text(&c.title, Rect::new(tx, cy, tw, title_h), font(13.0, 600), t.text);
                cy += title_h;
            }
            if body_h > 0.0 {
                cy += 2.0;
                ui.text(&c.body, Rect::new(tx, cy, tw, body_h), font(12.0, 400).wrap(), t.text_secondary);
            }
            y += card.h + 8.0;
        }
        (ui, (y - 8.0).max(0.0))
    }

    fn remove(&mut self, key: u64) {
        self.cards.retain(|c| c.key != key);
    }
}

impl Widget for Toasts {
    fn prepare(&mut self, _w: &World) {
        if !self.primed && self.started.elapsed() >= Duration::from_millis(3000) {
            self.collect();
            self.primed = true;
            self.hide_native_banners();
        } else {
            self.collect();
        }
        let now = Instant::now();
        let before = self.cards.len();
        self.cards.retain(|c| c.until.is_none_or(|t| now < t));
        if self.cards.len() != before {
            self.hover = None;
        }
    }

    fn length(&self, _w: &World) -> f32 {
        0.0
    }

    fn draw(&mut self, _w: &World, _c: &Ctx, _r: Rect) {}

    fn drawer(&self) -> Option<crate::drawer::Spec> {
        Some(crate::drawer::Spec { align: crate::drawer::Align::Start, bar_holds_open: false, close_delay_ms: 200, ..Default::default() })
    }

    fn drawer_size(&self, w: &World) -> (f32, f32) {
        let (_, h) = self.layout(w);
        (CARD_W, h)
    }

    fn draw_drawer(&mut self, w: &World, c: &Ctx, r: Rect) {
        let (ui, _) = self.layout(w);
        ui.draw(c, (r.x, r.y));
    }

    fn drawer_input(&mut self, w: &World, ev: &Input, r: Rect) -> bool {
        let (ui, _) = self.layout(w);
        let at = |x: f32, y: f32| ui.at(x - r.x, y - r.y);
        match *ev {
            Input::Move(x, y) => {
                let h = at(x, y);
                if h != self.hover {
                    let key = |h: Option<Hit>| match h {
                        Some(Hit::Card(k)) | Some(Hit::Close(k)) => Some(k),
                        None => None,
                    };
                    let (old, new) = (key(self.hover), key(h));
                    let timeout = self.timeout;
                    for c in self.cards.iter_mut() {
                        if Some(c.key) == new {
                            c.until = None;
                        } else if Some(c.key) == old {
                            c.until = Some(Instant::now() + Duration::from_millis(timeout));
                        }
                    }
                    self.hover = h;
                    return true;
                }
                false
            }
            Input::Leave => {
                let timeout = self.timeout;
                for c in self.cards.iter_mut().filter(|c| c.until.is_none()) {
                    c.until = Some(Instant::now() + Duration::from_millis(timeout));
                }
                self.hover = None;
                true
            }
            Input::Down(x, y, b) => {
                self.pressed = at(x, y).map(|h| (h, b));
                true
            }
            Input::Up(x, y, b) => {
                let Some((h, pb)) = self.pressed.take() else { return false };
                if pb != b || at(x, y) != Some(h) {
                    return true;
                }
                match (h, b) {
                    (Hit::Close(k), Button::Left) | (Hit::Card(k), Button::Middle) => self.remove(k),
                    (Hit::Card(k), Button::Left) => {
                        if let Some(n) = self.cards.iter().find(|c| c.key == k).and_then(|c| c.note.clone()) {
                            notifications::activate(&n);
                        }
                        self.remove(k);
                    }
                    _ => {}
                }
                self.hover = None;
                true
            }
            _ => false,
        }
    }

    fn drawer_keep_open(&self) -> bool {
        !self.cards.is_empty()
    }

    fn drawer_cmd(&mut self) -> Option<DrawerCmd> {
        self.cmd.take()
    }

    fn second(&mut self, _w: &World) -> bool {
        if self.primed && self.started.elapsed().as_secs() % 5 == 0 {
            self.hide_native_banners();
        }
        !self.cards.is_empty()
    }

    fn animating(&self) -> bool {
        false
    }
}
