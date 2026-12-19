// FrameStatus (specs/FrameStatus.md) with FrameNotifications (specs/FrameNotifications.md) in its last cell: sound,
// network, Bluetooth, battery and the notification bell in one capsule, each with its own panel.

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use super::ui::{self, font, lh, width, Fit, Ui};
use super::{World, Widget};
use crate::anim::{Easing, Tween, STANDARD};
use crate::gfx::*;
use crate::scene::{Button, Input};
use crate::{audio, bluetooth, network, notifications, wifi};

const ITEM: f32 = 30.0;
const PAD: f32 = 4.0;
const ICON: f32 = 16.0;

const SOUND: u32 = 0;
const NETWORK: u32 = 1;
const BLUETOOTH: u32 = 2;
const BATTERY: u32 = 3;
const NOTIFICATIONS: u32 = 4;

const NOTE_W: f32 = 364.0;
const NOTE_MAX_H: f32 = 544.0;

/// Wi-Fi rows shown before the list scrolls
const AP_ROWS: usize = 7;
const AP_ROW: f32 = 36.0;
/// Unpaired Bluetooth devices listed at most
const FOUND_ROWS: usize = 6;
/// How long a Forget click stays armed
const FORGET_ARM_MS: u128 = 3000;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Lv {
    Out,
    In,
    App(usize),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Page {
    Network,
    Bluetooth,
    Battery,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Id {
    Tune,
    Mute(Lv),
    Track(Lv),
    Picker(usize),
    Dev(usize, usize),
    AppsHeader,
    WifiSwitch,
    WifiRescan,
    /// A nearby Wi-Fi network, by its index in the list
    Ap(usize),
    ApList,
    ApDisconnect,
    Password,
    PassEye,
    PassConnect,
    PassCancel,
    BtSwitch,
    BtDev(usize),
    BtForget(usize),
    BtFound(usize),
    Settings(Page),
    Dnd,
    ClearAll,
    TurnOff,
    GroupMore(usize),
    GroupClose(usize),
    Card(usize),
    CardClose(usize),
    List,
    FooterSettings,
    FooterCenter,
}

fn volume_glyph(v: i32, muted: bool) -> u32 {
    if muted {
        0xe04f
    } else if v == 0 {
        0xe04e
    } else if v < 67 {
        0xe04d
    } else {
        0xe050
    }
}

fn battery_glyph(percent: i32, charging: bool) -> u32 {
    const BARS: [u32; 7] = [0xebdc, 0xebd9, 0xebe0, 0xebdd, 0xebe2, 0xebd4, 0xebd2];
    if charging {
        0xe1a3
    } else if percent >= 100 {
        0xe1a4
    } else {
        BARS[((percent as f32 * 6.0 / 100.0 + 0.5).floor() as usize).min(6)]
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn age(t: i64) -> String {
    let s = ((now_ms() - t) / 1000).max(0);
    if s < 60 {
        "now".into()
    } else if s < 3600 {
        format!("{}m", s / 60)
    } else if s < 86400 {
        format!("{}h", s / 3600)
    } else {
        format!("{}d", s / 86400)
    }
}

/// The Wi-Fi row that is opened up under the list's cursor.
#[derive(Clone, Debug, PartialEq)]
enum Sel {
    /// The connected network: offers Disconnect
    Disconnect(String),
    /// A secured network Windows doesn't know: asks for its password
    Password(String),
}

/// The Wi-Fi password field: deliberately bare (typing, Backspace, paste; no selection and no copying out), shown as
/// dots unless revealed, and wiped when it is let go.
#[derive(Default)]
struct Secret {
    text: String,
    shown: bool,
    /// The last keystroke, for the caret's blink
    since: Option<Instant>,
}

impl Secret {
    fn clear(&mut self) {
        // overwrite before freeing, so the password doesn't linger in freed memory
        unsafe { self.text.as_mut_vec().fill(0) };
        self.text.clear();
        self.shown = false;
        self.since = Some(Instant::now());
    }

    /// Typing and editing keys; Enter and Escape are the caller's.
    fn input(&mut self, ev: &Input) -> bool {
        let ctrl = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState(0x11) } < 0;
        let changed = match *ev {
            Input::Char(ch) if !ch.is_control() && self.text.chars().count() < 64 => {
                self.text.push(ch);
                true
            }
            Input::Key { vk: 0x08, down: true } => {
                if ctrl {
                    self.clear();
                } else {
                    self.text.pop();
                }
                true
            }
            Input::Key { vk: 0x56, down: true } if ctrl => {
                if let Some(s) = crate::win::clipboard() {
                    let line: String = s.chars().take_while(|c| *c != '\r' && *c != '\n').collect();
                    self.text.extend(line.chars().take(64usize.saturating_sub(self.text.chars().count())));
                }
                true
            }
            _ => false,
        };
        if changed {
            self.since = Some(Instant::now());
        }
        changed
    }

    fn caret_on(&self) -> bool {
        self.since.map_or(true, |t| (t.elapsed().as_millis() / 500) % 2 == 0)
    }
}

struct Group {
    key: String,
    app_id: String,
    name: String,
    items: Vec<usize>,
}

pub struct Status {
    out: audio::Flow,
    inp: audio::Flow,
    net: network::Net,
    bt: bluetooth::Bt,
    bt_present: bool,
    battery: Option<(i32, bool, bool, String)>,
    center: notifications::Center,
    open: Option<u32>,
    hover: Option<Id>,
    pressed: Option<Id>,
    drag: Option<Lv>,
    pickers: [bool; 2],
    apps_open: bool,
    apps: Vec<audio::AppSession>,
    tracks: HashMap<Lv, Tween>,
    switches: [Tween; 2],
    scroll: f32,
    expanded: HashSet<String>,
    ages_at: Instant,
    bar_hover: Option<u32>,
    bar_pressed: Option<u32>,
    wifi: wifi::Wifi,
    sel: Option<Sel>,
    secret: Secret,
    /// Why the password wasn't sent (too short)
    secret_note: String,
    ap_scroll: f32,
    /// SSIDs in the order first shown since the panel opened
    ap_order: Vec<String>,
    /// The paired device whose Forget was clicked once, and when
    forget_armed: Option<(u64, Instant)>,
}

impl Status {
    pub fn new() -> Status {
        // start the readers now, so their first answers are in before anyone looks
        let _ = (network::get(), notifications::get(), bluetooth::get());
        Status {
            out: Default::default(),
            inp: Default::default(),
            net: Default::default(),
            bt: Default::default(),
            bt_present: bluetooth::present(),
            battery: None,
            center: Default::default(),
            open: None,
            hover: None,
            pressed: None,
            drag: None,
            pickers: [false; 2],
            apps_open: false,
            apps: Vec::new(),
            tracks: HashMap::new(),
            switches: [Tween::new(-1.0), Tween::new(-1.0)],
            scroll: 0.0,
            expanded: HashSet::new(),
            ages_at: Instant::now(),
            bar_hover: None,
            bar_pressed: None,
            wifi: Default::default(),
            sel: None,
            secret: Secret::default(),
            secret_note: String::new(),
            ap_scroll: 0.0,
            ap_order: Vec::new(),
            forget_armed: None,
        }
    }

    /// The pill's cells, top to bottom.
    fn cells(&self) -> Vec<u32> {
        let mut v = Vec::new();
        if self.out.available {
            v.push(SOUND);
        }
        v.push(NETWORK);
        if self.bt_present {
            v.push(BLUETOOTH);
        }
        if self.battery.is_some() {
            v.push(BATTERY);
        }
        v.push(NOTIFICATIONS);
        v
    }

    fn pill(&self, r: Rect) -> Rect {
        let n = self.cells().len() as f32;
        Rect::new(r.cx() - (ITEM + 2.0 * PAD) / 2.0, r.y, ITEM + 2.0 * PAD, ITEM * n + 2.0 * PAD)
    }

    fn cell(&self, r: Rect, i: usize) -> Rect {
        let p = self.pill(r);
        Rect::new(p.x + PAD, p.y + PAD + i as f32 * ITEM, ITEM, ITEM)
    }

    fn quiet(&self) -> bool {
        self.center.dnd == "alarms"
    }

    fn online(&self) -> bool {
        self.net.primary.connectivity == "internet"
    }

    fn glyph(&self, w: &World, part: u32) -> (u32, Color) {
        let t = &w.theme;
        match part {
            SOUND => (volume_glyph(self.out.volume, self.out.muted), if self.out.muted { t.text_tertiary } else { t.text }),
            NETWORK => (
                match self.net.primary.kind.as_str() {
                    "wifi" => 0xe63e,
                    "ethernet" | "other" => 0xeb2f,
                    "mobile" => 0xe202,
                    _ => 0xf239,
                },
                if self.online() { t.text } else { t.text_tertiary },
            ),
            BLUETOOTH => (
                0xe1a7,
                if !self.net.bluetooth.on {
                    t.text_tertiary
                } else if self.bt.devices.iter().any(|d| d.connected) {
                    t.accent
                } else {
                    t.text
                },
            ),
            BATTERY => {
                let (p, charging, ..) = self.battery.clone().unwrap_or((100, false, false, String::new()));
                (battery_glyph(p, charging), if charging { t.accent } else if p <= 15 { t.critical } else { t.text })
            }
            _ => (if self.quiet() { 0xe7f6 } else { 0xe7f4 }, t.text),
        }
    }

    fn track_height(&self, lv: Lv) -> f32 {
        self.tracks.get(&lv).map(|t| t.value()).unwrap_or(if matches!(lv, Lv::App(_)) { 4.0 } else { 6.0 })
    }

    fn groups(&self) -> Vec<Group> {
        let mut v: Vec<Group> = Vec::new();
        for (i, n) in self.center.notes.iter().enumerate() {
            let key = format!("{}|{}", n.app_id, n.app_name);
            match v.iter_mut().find(|g| g.key == key) {
                Some(g) => g.items.push(i),
                None => v.push(Group { key, app_id: n.app_id.clone(), name: if n.app_name.is_empty() { "Other".into() } else { n.app_name.clone() }, items: vec![i] }),
            }
        }
        v
    }

    // ------------------------------------------------------------ controls

    fn header(&self, w: &World, u: &mut Ui<Id>, x: f32, y: f32, wd: f32, title: &str, sub: &str) -> f32 {
        let t = &w.theme;
        u.text(title, Rect::new(x, y, wd, lh(14.0)), font(14.0, 600), t.text);
        if sub.is_empty() {
            return lh(14.0);
        }
        u.text(sub, Rect::new(x, y + lh(14.0), wd.min(240.0), lh(12.0)), font(12.0, 400), t.text_secondary);
        lh(14.0) + lh(12.0)
    }

    fn header_width(&self, w: &World, title: &str, sub: &str) -> f32 {
        width(&w.g, title, &font(14.0, 600)).max(if sub.is_empty() { 0.0 } else { width(&w.g, sub, &font(12.0, 400)).min(240.0) })
    }

    fn switch(&self, w: &World, u: &mut Ui<Id>, id: Id, x: f32, y: f32, which: usize) {
        let t = &w.theme;
        let on = self.switches[which].target() > 0.5;
        let r = Rect::new(x, y, 40.0, 22.0);
        if on {
            u.rrect(r, 11.0, t.accent);
        } else {
            u.stroke(r.inset(0.5), 10.5, t.text_secondary, 1.0);
        }
        let k = self.switches[which].value().clamp(0.0, 1.0);
        let kx = x + 5.0 + k * (40.0 - 12.0 - 10.0);
        u.circle(kx + 6.0, y + 11.0, 6.0, if on { t.text_on_accent } else { t.text_secondary });
        u.hit(id, r);
    }

    fn row(&self, w: &World, u: &mut Ui<Id>, id: Id, x: f32, y: f32, wd: f32, text: &str, detail: &str, current: bool) {
        self.row_trail(w, u, id, x, y, wd, text, detail, current, 0.0);
    }

    /// A row whose detail stops `trail` short of its right edge (room for a button drawn over it).
    #[allow(clippy::too_many_arguments)]
    fn row_trail(&self, w: &World, u: &mut Ui<Id>, id: Id, x: f32, y: f32, wd: f32, text: &str, detail: &str, current: bool, trail: f32) {
        let t = &w.theme;
        let r = Rect::new(x, y, wd, 34.0);
        let bg = if current { alpha(t.accent, 0.18) } else if self.hover == Some(id) { t.hover } else { rgba(0.0, 0.0, 0.0, 0.0) };
        u.rrect(r, 10.0, bg);
        let dw = if detail.is_empty() { 0.0 } else { width(&w.g, detail, &font(11.0, 400)) };
        let tw = (wd - 20.0 - trail - if dw > 0.0 { dw + 10.0 } else { 0.0 }).min(220.0);
        u.text(text, Rect::new(x + 10.0, y, tw, 34.0), font(12.0, if current { 600 } else { 400 }), if current { t.accent } else { t.text });
        if dw > 0.0 {
            u.text(detail, Rect::new(x + wd - 10.0 - trail - dw, y, dw + 1.0, 34.0), font(11.0, 400), t.text_tertiary);
        }
        u.hit(id, r);
    }

    /// A paired device's Forget (unpair) button; armed, it turns red and the next click forgets.
    fn forget_button(&self, w: &World, u: &mut Ui<Id>, i: usize, r: Rect, armed: bool) {
        let t = &w.theme;
        let hovered = self.hover == Some(Id::BtForget(i));
        let bg = if armed { alpha(t.critical, 0.18) } else if hovered { t.hover } else { rgba(0.0, 0.0, 0.0, 0.0) };
        u.rrect(r, 6.0, bg);
        let fg = if armed { t.critical } else { alpha(t.text, t.text.a * if hovered { 1.0 } else { 0.6 }) };
        u.icon(0xe872, r, 15.0, fg);
        u.hit(Id::BtForget(i), r);
        u.tip(r, if armed { "Click again to forget it" } else { "Forget this device" });
    }

    /// "Available devices": what discovery has found, at most FOUND_ROWS of them. Returns its height.
    fn found_list(&self, w: &World, u: &mut Ui<Id>, y0: f32, wd: f32, detail: &dyn Fn(&bluetooth::Found) -> String) -> f32 {
        let t = &w.theme;
        let sf = font(11.0, 400);
        let mut y = y0 + 14.0;
        u.text("Available devices", Rect::new(0.0, y, 160.0, 22.0), sf, t.text_tertiary);
        if self.bt.discovering {
            let lw = width(&w.g, "Searching…", &sf);
            u.text("Searching…", Rect::new(wd - lw - 1.0, y, lw + 1.0, 22.0), sf, t.text_tertiary);
            u.icon(0xe1aa, Rect::new(wd - lw - 6.0 - 14.0, y, 14.0, 22.0), 14.0, t.text_tertiary);
        }
        y += 22.0;
        if self.bt.available.is_empty() {
            y += 4.0;
            u.text("No devices found yet", Rect::new(10.0, y, wd - 10.0, 30.0), font(12.0, 400), t.text_tertiary);
            return y + 30.0 - y0;
        }
        for (i, f) in self.bt.available.iter().take(FOUND_ROWS).enumerate() {
            y += 4.0;
            let pairing = self.bt.pairing.as_deref() == Some(f.id.as_str());
            self.row(w, u, Id::BtFound(i), 0.0, y, wd, &f.name, &detail(f), pairing);
            y += 34.0;
        }
        let more = self.bt.available.len().saturating_sub(FOUND_ROWS);
        if more > 0 {
            y += 4.0;
            u.text(&format!("and {more} more"), Rect::new(10.0, y, wd - 10.0, lh(11.0)), sf, t.text_tertiary);
            y += lh(11.0);
        }
        y - y0
    }

    fn row_width(&self, w: &World, text: &str, detail: &str) -> f32 {
        let tw = width(&w.g, text, &font(12.0, 400)).min(220.0);
        let dw = if detail.is_empty() { 0.0 } else { width(&w.g, detail, &font(11.0, 400)) + 10.0 };
        tw + dw + 20.0
    }

    fn settings_link(&self, w: &World, u: &mut Ui<Id>, page: Page, x: f32, y: f32) -> f32 {
        let t = &w.theme;
        let f = font(12.0, 400);
        let tw = width(&w.g, "More settings", &f);
        let hovered = self.hover == Some(Id::Settings(page));
        let col = if hovered { t.accent } else { t.text_secondary };
        let r = Rect::new(x, y + 4.0, tw + 1.0, lh(12.0));
        u.text("More settings", r, f, col);
        if hovered {
            u.rrect(Rect::new(r.x, r.bottom() - 2.0, tw, 1.0), 0.0, col);
        }
        u.hit(Id::Settings(page), r);
        4.0 + lh(12.0)
    }

    fn text_button(&self, w: &World, u: &mut Ui<Id>, id: Id, x: f32, y: f32, glyph: Option<u32>, label: &str) -> f32 {
        let t = &w.theme;
        let lw = width(&w.g, label, &font(12.0, 400));
        let cw = lw + if glyph.is_some() { 14.0 + 5.0 } else { 0.0 };
        let r = Rect::new(x, y, cw + 16.0, 28.0);
        let hovered = self.hover == Some(id);
        if hovered {
            u.rrect(r, 14.0, t.hover);
        }
        let mut cx = x + 8.0;
        if let Some(g) = glyph {
            u.icon(g, Rect::new(cx, y, 14.0, 28.0), 14.0, t.text);
            cx += 19.0;
        }
        u.text(label, Rect::new(cx, y, lw + 1.0, 28.0), font(12.0, 400), if hovered { t.text } else { t.text_secondary });
        u.hit(id, r);
        r.w
    }

    fn text_button_width(&self, w: &World, glyph: bool, label: &str) -> f32 {
        width(&w.g, label, &font(12.0, 400)) + if glyph { 19.0 } else { 0.0 } + 16.0
    }

    fn icon_button(&self, w: &World, u: &mut Ui<Id>, id: Id, r: Rect, glyph: u32, size: f32, checked: bool) {
        let t = &w.theme;
        let hovered = self.hover == Some(id);
        u.rrect(r, 4.0, if hovered { t.hover } else if checked { t.selected } else { rgba(0.0, 0.0, 0.0, 0.0) });
        u.icon(glyph, r, size, alpha(t.text, t.text.a * if checked || hovered { 1.0 } else { 0.6 }));
        u.hit(id, r);
    }

    /// A Level: mute button, (name,) track, value. Returns its height.
    #[allow(clippy::too_many_arguments)]
    fn level(&self, w: &World, u: &mut Ui<Id>, lv: Lv, x: f32, y: f32, wd: f32, value: i32, muted: bool, glyph: u32, image: Option<windows::Win32::Graphics::Imaging::IWICBitmapSource>, name: &str) -> f32 {
        let t = &w.theme;
        let compact = matches!(lv, Lv::App(_));
        let b: f32 = if compact { 24.0 } else { 32.0 };
        let gap = if compact { 8.0 } else { 10.0 };
        let h = b.max(if compact { 18.0 } else { 24.0 });
        let br = Rect::new(x, y + (h - b) / 2.0, b, b);
        let bh = self.hover == Some(Id::Mute(lv));
        u.circle(br.cx(), br.cy(), b / 2.0, if muted { alpha(t.critical, 0.18) } else if bh { t.hover } else { rgba(0.0, 0.0, 0.0, 0.0) });
        match image {
            Some(img) => {
                let s = if compact { 16.0 } else { 20.0 };
                u.image(img, Rect::new(br.cx() - s / 2.0, br.cy() - s / 2.0, s, s), if muted { 0.4 } else { 1.0 }, Fit::Stretch, None);
            }
            None => u.icon(glyph, br, 18.0, if muted { t.critical } else { t.text }),
        }
        u.hit(Id::Mute(lv), br);
        u.tip(br, if muted { "Unmute" } else { "Mute" });
        let mut ax = br.right() + gap;
        if compact {
            u.text(name, Rect::new(ax, y, 80.0, h), font(11.0, 400), t.text_secondary);
            ax += 80.0 + gap;
        }
        let aw = (x + wd - 34.0 - gap - ax).max(10.0);
        let ah = if compact { 18.0 } else { 24.0 };
        let area = Rect::new(ax, y + (h - ah) / 2.0, aw, ah);
        let th = self.track_height(lv);
        let tr = Rect::new(area.x, area.cy() - th / 2.0, area.w, th);
        u.rrect(tr, th / 2.0, t.hover);
        let pressed = self.drag == Some(lv);
        let knob = (if pressed { 16.0 } else { 14.0 }) - if compact { 4.0 } else { 0.0 };
        let kx = (aw - knob) * value.clamp(0, 100) as f32 / 100.0;
        let col = if muted { t.text_tertiary } else { t.accent };
        u.rrect(Rect::new(tr.x, tr.y, th.max(kx + knob / 2.0), th), th / 2.0, col);
        u.circle(area.x + kx + knob / 2.0, area.cy(), knob / 2.0, col);
        u.hit(Id::Track(lv), area);
        u.text(&format!("{value}%"), Rect::new(x + wd - 34.0, y, 34.0, h), font(11.0, 400).align(Align::End), t.text_secondary);
        h
    }

    fn picker(&self, w: &World, u: &mut Ui<Id>, which: usize, flow: &audio::Flow, x: f32, y: f32, wd: f32) -> f32 {
        let t = &w.theme;
        let many = flow.devices.len() > 1;
        let r = Rect::new(x, y, wd, 34.0);
        if many && self.hover == Some(Id::Picker(which)) {
            u.rrect(r, 10.0, t.hover);
        }
        let name = if flow.device_name.is_empty() { "No device" } else { &flow.device_name };
        u.text(name, Rect::new(x + 10.0, y, wd - 10.0 - 8.0 - if many { 24.0 } else { 0.0 }, 34.0), font(12.0, 400), t.text_secondary);
        if many {
            u.icon(if self.pickers[which] { 0xe5ce } else { 0xe5cf }, Rect::new(x + wd - 8.0 - 16.0, y, 16.0, 34.0), 16.0, t.text_secondary);
            u.hit(Id::Picker(which), r);
        }
        let mut h = 34.0;
        if self.pickers[which] && many {
            for (i, d) in flow.devices.iter().enumerate() {
                h += 2.0;
                self.row(w, u, Id::Dev(which, i), x + 8.0, y + h, wd - 8.0, &d.name, "", d.current);
                h += 34.0;
            }
        }
        h
    }

    /// Starts a section: returns the op index its background goes in.
    fn section_start(u: &Ui<Id>) -> usize {
        u.ops.len()
    }

    fn section_end(w: &World, u: &mut Ui<Id>, at: usize, r: Rect) {
        u.ops.insert(at, ui::Op::RRect(r, 14.0, alpha(w.theme.text, 0.05)));
    }

    // ------------------------------------------------------------ panels

    fn sound(&self, w: &World, u: &mut Ui<Id>) -> (f32, f32) {
        let t = &w.theme;
        let wd = 300.0;
        let mut y = 0.0;
        let hh = lh(14.0).max(18.0);
        self.header(w, u, 0.0, (hh - lh(14.0)) / 2.0, wd - 26.0, "Sound", "");
        let tune = Rect::new(wd - 18.0, (hh - 18.0) / 2.0, 18.0, 18.0);
        u.icon(0xe429, tune, 18.0, if self.hover == Some(Id::Tune) { t.accent } else { t.text_secondary });
        u.hit(Id::Tune, tune);
        u.tip(tune, "Sound settings");
        y += hh + 10.0;
        let s0 = Self::section_start(u);
        let (sx, sw) = (10.0, wd - 20.0);
        let top = y;
        y += 10.0;
        y += self.level(w, u, Lv::Out, sx, y, sw, self.out.volume, self.out.muted, volume_glyph(self.out.volume, self.out.muted), None, "");
        y += 6.0;
        y += self.picker(w, u, 0, &self.out, sx, y, sw);
        if self.inp.available {
            y += 6.0 + 4.0;
            u.rrect(Rect::new(sx, y, sw, 1.0), 0.0, alpha(t.text, 0.08));
            y += 1.0 + 4.0 + 6.0;
            y += self.level(w, u, Lv::In, sx, y, sw, self.inp.volume, self.inp.muted, if self.inp.muted { 0xe02b } else { 0xe029 }, None, "");
            y += 6.0;
            y += self.picker(w, u, 1, &self.inp, sx, y, sw);
        }
        y += 10.0;
        Self::section_end(w, u, s0, Rect::new(0.0, top, wd, y - top));
        if !self.apps.is_empty() {
            y += 10.0 + 2.0;
            let hovered = self.hover == Some(Id::AppsHeader);
            let col = if hovered { t.text } else { t.text_tertiary };
            let label = format!("Apps · {}", self.apps.len());
            let lw = width(&w.g, &label, &font(11.0, 400));
            let rh = lh(11.0).max(16.0);
            u.text(&label, Rect::new(0.0, y, lw + 1.0, rh), font(11.0, 400), col);
            u.icon(if self.apps_open { 0xe5ce } else { 0xe5cf }, Rect::new(lw + 4.0, y, 16.0, rh), 16.0, col);
            u.hit(Id::AppsHeader, Rect::new(0.0, y, lw + 20.0, rh));
            y += rh;
            if self.apps_open {
                y += 10.0;
                let s1 = Self::section_start(u);
                let top = y;
                y += 10.0;
                for (i, a) in self.apps.iter().enumerate() {
                    if i > 0 {
                        y += 6.0;
                    }
                    let img = if a.exe.is_empty() { None } else { crate::apps::shell_icon(&w.g.wic, &a.exe, 32) };
                    y += self.level(w, u, Lv::App(i), sx, y, sw, a.volume, a.muted, 0xe3a1, img, &a.name);
                }
                y += 10.0;
                Self::section_end(w, u, s1, Rect::new(0.0, top, wd, y - top));
            }
        }
        (wd, y)
    }

    fn network(&self, w: &World, u: &mut Ui<Id>) -> (f32, f32) {
        let t = &w.theme;
        let p = &self.net.primary;
        let sub = if p.kind == "none" { "Not connected".to_string() } else if !p.ssid.is_empty() { p.ssid.clone() } else { p.name.clone() };
        let rows: Vec<(&str, String)> = if p.kind == "none" {
            Vec::new()
        } else {
            vec![
                (
                    "Type",
                    match p.kind.as_str() {
                        "wifi" => "Wi-Fi".into(),
                        "ethernet" => "Ethernet".into(),
                        k => k.into(),
                    },
                ),
                (
                    "Internet",
                    if self.online() {
                        "Connected".into()
                    } else if p.connectivity == "local" {
                        "Local only".into()
                    } else {
                        "Limited".into()
                    },
                ),
                ("Adapter", p.adapter.clone()),
                ("IP", p.ip.clone()),
            ]
        };
        let f = font(12.0, 400);
        let kw = rows.iter().map(|r| width(&w.g, r.0, &f).min(200.0)).fold(0.0, f32::max);
        let vw = rows.iter().map(|r| width(&w.g, &r.1, &f).min(200.0)).fold(0.0, f32::max);
        let grid_w = if rows.is_empty() { 0.0 } else { kw + 14.0 + vw };
        let wifi_w = if self.net.wifi.available { width(&w.g, "Wi-Fi", &f) + 5.0 + 40.0 } else { 0.0 };
        let list_w = if self.wifi_listed() { 300.0 } else { 0.0 };
        let wd = self.header_width(w, "Network", &sub).max(grid_w).max(wifi_w).max(list_w).max(width(&w.g, "More settings", &f)).ceil();
        let mut y = self.header(w, u, 0.0, 0.0, wd, "Network", &sub);
        if !rows.is_empty() {
            y += 10.0;
            for (i, (k, v)) in rows.iter().enumerate() {
                if i > 0 {
                    y += 4.0;
                }
                u.text(k, Rect::new(0.0, y, kw + 1.0, lh(12.0)), f, t.text_tertiary);
                u.text(v, Rect::new(kw + 14.0, y, vw.max(1.0) + 1.0, lh(12.0)), f, t.text);
                y += lh(12.0);
            }
        }
        if self.net.wifi.available {
            y += 10.0;
            u.text("Wi-Fi", Rect::new(0.0, y, wd - 45.0, 22.0), f, t.text);
            self.switch(w, u, Id::WifiSwitch, wd - 40.0, y, 0);
            y += 22.0;
        }
        if self.wifi_listed() {
            y += 12.0;
            y += self.wifi_list(w, u, y, wd);
        }
        y += 10.0;
        y += self.settings_link(w, u, Page::Network, 0.0, y);
        (wd, y)
    }

    /// The nearby networks are listed: a Wi-Fi adapter that is on.
    fn wifi_listed(&self) -> bool {
        self.net.wifi.available && self.net.wifi.on && self.wifi.present
    }

    /// "Networks" with its rescan button, then the list (scrolling past AP_ROWS rows). Returns its height.
    fn wifi_list(&self, w: &World, u: &mut Ui<Id>, y0: f32, wd: f32) -> f32 {
        let t = &w.theme;
        let sf = font(11.0, 400);
        let hh = 22.0;
        u.text("Networks", Rect::new(0.0, y0, 120.0, hh), sf, t.text_tertiary);
        if self.wifi.scanning {
            let lw = width(&w.g, "Scanning…", &sf);
            u.text("Scanning…", Rect::new(wd - lw - 1.0, y0, lw + 1.0, hh), sf, t.text_tertiary);
        } else {
            self.icon_button(w, u, Id::WifiRescan, Rect::new(wd - 22.0, y0, 22.0, 22.0), 0xe5d5, 15.0, false);
            u.tip(Rect::new(wd - 22.0, y0, 22.0, 22.0), "Scan again");
        }
        let mut y = y0 + hh + 4.0;
        if self.wifi.networks.is_empty() {
            let msg = if self.wifi.scanning { "Looking for networks…" } else { "No networks found" };
            u.text(msg, Rect::new(10.0, y, wd - 10.0, 34.0), font(12.0, 400), t.text_tertiary);
            return y + 34.0 - y0;
        }
        // lay the column out once to know its height, then clip and scroll it
        let mut col: Ui<Id> = Ui::default();
        let ch = self.wifi_column(w, &mut col, wd);
        let list_h = ch.min(AP_ROWS as f32 * AP_ROW - 2.0);
        let max_scroll = (ch - list_h).max(0.0);
        let scroll = self.ap_scroll.clamp(0.0, max_scroll);
        let area = Rect::new(0.0, y, wd, list_h);
        u.hit(Id::ApList, area);
        u.push_clip(area);
        for op in col.ops {
            u.ops.push(shift(op, y - scroll));
        }
        for (id, r) in col.hits {
            u.hit(id, Rect::new(r.x, r.y + y - scroll, r.w, r.h));
        }
        u.pop_clip();
        let in_list = matches!(self.hover, Some(Id::ApList | Id::Ap(_) | Id::ApDisconnect | Id::Password | Id::PassEye | Id::PassConnect | Id::PassCancel));
        if max_scroll > 0.0 && in_list {
            let bar_h = (list_h * list_h / ch).max(24.0);
            let by = y + (list_h - bar_h) * scroll / max_scroll;
            u.rrect(Rect::new(wd - 4.0, by, 3.0, bar_h), 1.5, alpha(t.text, 0.4));
        }
        y += list_h;
        y - y0
    }

    /// The network rows from y = 0, with the selected one opened up. Returns the height.
    fn wifi_column(&self, w: &World, u: &mut Ui<Id>, wd: f32) -> f32 {
        let t = &w.theme;
        let mut y = 0.0;
        for (i, a) in self.wifi.networks.iter().enumerate() {
            if i > 0 {
                y += AP_ROW - 34.0;
            }
            let pending = self.wifi.pending.as_deref() == Some(a.ssid.as_str());
            let error = self.wifi.error.as_ref().filter(|e| e.0 == a.ssid).map(|e| e.1.as_str());
            let open = match &self.sel {
                Some(Sel::Disconnect(s) | Sel::Password(s)) => *s == a.ssid,
                None => false,
            };
            let r = Rect::new(0.0, y, wd, 34.0);
            let bg = if a.connected {
                alpha(t.accent, 0.18)
            } else if self.hover == Some(Id::Ap(i)) || open {
                t.hover
            } else {
                rgba(0.0, 0.0, 0.0, 0.0)
            };
            u.rrect(r, 10.0, bg);
            let fg = if a.connected { t.accent } else { t.text };
            u.icon(wifi::signal_glyph(a.signal), Rect::new(10.0, y, 16.0, 34.0), 16.0, fg);
            // right side, from the edge in: the lock, then the state
            let mut right = wd - 10.0;
            if a.secure {
                u.icon(0xe897, Rect::new(right - 14.0, y, 14.0, 34.0), 13.0, t.text_tertiary);
                right -= 14.0 + 8.0;
            }
            let (detail, dcol) = if pending {
                (if a.connected { "Disconnecting…" } else { "Connecting…" }, t.text_secondary)
            } else if let Some(e) = error {
                (e, t.critical)
            } else if a.connected {
                ("Connected", t.accent)
            } else {
                ("", t.text_tertiary)
            };
            if !detail.is_empty() {
                let dw = width(&w.g, detail, &font(11.0, 400));
                u.text(detail, Rect::new(right - dw - 1.0, y, dw + 1.0, 34.0), font(11.0, 400), dcol);
                right -= dw + 10.0;
            }
            u.text(&a.ssid, Rect::new(34.0, y, (right - 34.0).max(10.0), 34.0), font(12.0, if a.connected { 600 } else { 400 }), fg);
            u.hit(Id::Ap(i), r);
            y += 34.0;
            if open && !pending {
                y += match self.sel {
                    Some(Sel::Disconnect(_)) => self.disconnect_row(w, u, y, wd),
                    _ => self.password_row(w, u, y, wd),
                };
            }
        }
        y
    }

    fn disconnect_row(&self, w: &World, u: &mut Ui<Id>, y: f32, wd: f32) -> f32 {
        let bw = self.text_button_width(w, true, "Disconnect");
        self.text_button(w, u, Id::ApDisconnect, wd - bw - 4.0, y + 4.0, Some(0xe1da), "Disconnect");
        4.0 + 28.0
    }

    /// The password field, its reveal button and Cancel / Connect.
    fn password_row(&self, w: &World, u: &mut Ui<Id>, y0: f32, wd: f32) -> f32 {
        let t = &w.theme;
        let y = y0 + 6.0;
        let f = Rect::new(10.0, y, wd - 20.0, 32.0);
        u.rrect(f, 8.0, alpha(t.text, 0.06));
        u.stroke(f.inset(0.5), 7.5, t.accent, 1.0);
        u.hit(Id::Password, f);
        let inner = Rect::new(f.x + 10.0, f.y, f.w - 10.0 - 32.0, f.h);
        let tf = font(12.0, 400);
        let shown = if self.secret.shown { self.secret.text.clone() } else { "•".repeat(self.secret.text.chars().count()) };
        let tw = if shown.is_empty() { 0.0 } else { width(&w.g, &shown, &tf) };
        // keep the caret's end in view when the text outgrows the field
        let tx = inner.x - (tw + 2.0 - inner.w).max(0.0);
        u.push_clip(inner);
        if shown.is_empty() {
            u.text("Password", inner, tf, t.text_tertiary);
        } else {
            u.text(&shown, Rect::new(tx, f.y, tw + 2.0, f.h), tf, t.text);
        }
        if self.secret.caret_on() {
            u.rrect(Rect::new((tx + tw).round(), f.cy() - 7.0, 1.0, 14.0), 0.0, t.text);
        }
        u.pop_clip();
        let eye = Rect::new(f.right() - 28.0, f.y + 4.0, 24.0, 24.0);
        self.icon_button(w, u, Id::PassEye, eye, if self.secret.shown { 0xe8f5 } else { 0xe8f4 }, 15.0, false);
        u.tip(eye, if self.secret.shown { "Hide password" } else { "Show password" });
        // buttons
        let by = f.bottom() + 6.0;
        let cw = self.text_button_width(w, false, "Connect");
        let cx = wd - 10.0 - cw;
        let hovered = self.hover == Some(Id::PassConnect);
        let cr = Rect::new(cx, by, cw, 28.0);
        u.rrect(cr, 14.0, if hovered { mix(t.accent, rgba(1.0, 1.0, 1.0, 1.0), 0.12) } else { t.accent });
        u.text("Connect", cr, Font::new(ui::RUBIK, 600, 12.0), t.text_on_accent);
        u.hit(Id::PassConnect, cr);
        let kw = self.text_button_width(w, false, "Cancel");
        self.text_button(w, u, Id::PassCancel, cx - 6.0 - kw, by, None, "Cancel");
        if !self.secret_note.is_empty() {
            u.text(&self.secret_note, Rect::new(10.0, by, cx - 6.0 - kw - 14.0, 28.0), font(11.0, 400), t.critical);
        }
        by + 28.0 + 4.0 - y0
    }

    fn bluetooth(&self, w: &World, u: &mut Ui<Id>) -> (f32, f32) {
        let t = &w.theme;
        let on = self.net.bluetooth.on;
        let connected: Vec<&str> = self.bt.devices.iter().filter(|d| d.connected).map(|d| d.name.as_str()).collect();
        let sub = if !on {
            "Off".to_string()
        } else if !connected.is_empty() {
            connected.join(", ")
        } else {
            "No devices connected".into()
        };
        let detail = |d: &bluetooth::Device| {
            if self.bt.forgetting == Some(d.address) {
                "Forgetting…".to_string()
            } else if self.forget_armed.is_some_and(|a| a.0 == d.address) {
                "Forget?".to_string()
            } else if self.bt.pending == Some(d.address) {
                "…".to_string()
            } else if d.battery >= 0 {
                format!("{}%", d.battery)
            } else {
                String::new()
            }
        };
        let found_detail = |f: &bluetooth::Found| {
            if self.bt.pairing.as_deref() != Some(f.id.as_str()) {
                String::new()
            } else if !self.bt.pin.is_empty() {
                format!("PIN {}", self.bt.pin)
            } else {
                "Pairing…".to_string()
            }
        };
        let mut wd = (self.header_width(w, "Bluetooth", &sub) + 5.0 + 40.0).max(260.0);
        if on {
            for d in &self.bt.devices {
                wd = wd.max(self.row_width(w, &d.name, &detail(d)) + 30.0);
            }
            for f in self.bt.available.iter().take(FOUND_ROWS) {
                wd = wd.max(self.row_width(w, &f.name, &found_detail(f)));
            }
        }
        if !self.bt.error.is_empty() {
            wd = wd.max(width(&w.g, &self.bt.error, &font(12.0, 400)).min(320.0));
        }
        let wd = wd.ceil();
        let hh = (lh(14.0) + lh(12.0)).max(22.0);
        self.header(w, u, 0.0, (hh - lh(14.0) - lh(12.0)) / 2.0, wd - 45.0, "Bluetooth", &sub);
        self.switch(w, u, Id::BtSwitch, wd - 40.0, (hh - 22.0) / 2.0, 1);
        let mut y = hh;
        if on {
            for (i, d) in self.bt.devices.iter().enumerate() {
                y += 10.0;
                let armed = self.forget_armed.is_some_and(|a| a.0 == d.address);
                let forget_shown = armed || matches!(self.hover, Some(Id::BtDev(j) | Id::BtForget(j)) if j == i);
                // the row leaves room for its Forget button on the right
                self.row_trail(w, u, Id::BtDev(i), 0.0, y, wd, &d.name, &detail(d), d.connected, if forget_shown { 30.0 } else { 0.0 });
                if forget_shown && self.bt.forgetting.is_none() {
                    self.forget_button(w, u, i, Rect::new(wd - 6.0 - 24.0, y + 5.0, 24.0, 24.0), armed);
                }
                y += 34.0;
            }
            y += self.found_list(w, u, y, wd, &found_detail);
        }
        if !self.bt.error.is_empty() {
            y += 10.0;
            u.text(&self.bt.error, Rect::new(0.0, y, wd, lh(12.0)), font(12.0, 400), t.critical);
            y += lh(12.0);
        }
        y += 10.0;
        y += self.settings_link(w, u, Page::Bluetooth, 0.0, y);
        (wd, y)
    }

    fn battery_panel(&self, w: &World, u: &mut Ui<Id>) -> (f32, f32) {
        let t = &w.theme;
        let (p, charging, plugged, natural) = self.battery.clone().unwrap_or((0, false, false, String::new()));
        let sub = format!("{p}% · {}", if charging { "Charging" } else if plugged { "Plugged in" } else { "On battery" });
        let f = font(12.0, 400);
        let wd = self.header_width(w, "Battery", &sub).max(width(&w.g, &natural, &f)).max(width(&w.g, "More settings", &f)).ceil();
        let mut y = self.header(w, u, 0.0, 0.0, wd, "Battery", &sub);
        if !natural.is_empty() {
            y += 6.0;
            u.text(&natural, Rect::new(0.0, y, wd, lh(12.0)), f, t.text_secondary);
            y += lh(12.0);
        }
        y += 6.0;
        y += self.settings_link(w, u, Page::Battery, 0.0, y);
        (wd, y)
    }

    fn notifications(&self, w: &World, u: &mut Ui<Id>) -> (f32, f32) {
        let t = &w.theme;
        let wd = NOTE_W;
        let count = self.center.notes.len();
        let quiet = self.quiet();
        let dnd_available = self.center.dnd != "unknown";
        // header
        let hh = lh(16.0).max(if count > 0 { 28.0 } else { 26.0 });
        let tf = Font::new(ui::RUBIK, 600, 16.0).align(Align::Start);
        let tw = width(&w.g, "Notifications", &tf);
        u.text("Notifications", Rect::new(4.0, 0.0, tw + 1.0, hh), tf, t.text);
        if count > 0 {
            let s = count.to_string();
            let bw = (width(&w.g, &s, &font(11.0, 400)) + 12.0).max(20.0);
            let b = Rect::new(4.0 + tw + 8.0, (hh - 20.0) / 2.0, bw, 20.0);
            u.rrect(b, 10.0, t.selected);
            u.text(&s, b, Font::new(ui::RUBIK, 400, 11.0), t.text);
        }
        let mut right = wd;
        if count > 0 {
            let cw = self.text_button_width(w, true, "Clear all");
            right -= cw;
            self.text_button(w, u, Id::ClearAll, right, (hh - 28.0) / 2.0, Some(0xe0b8), "Clear all");
            right -= 8.0;
        }
        if dnd_available {
            let r = Rect::new(right - 26.0, (hh - 26.0) / 2.0, 26.0, 26.0);
            self.icon_button(w, u, Id::Dnd, r, if quiet { 0xe7f6 } else { 0xe7f4 }, 14.0, quiet);
            u.tip(r, if quiet { "Turn off do not disturb" } else { "Do not disturb" });
        }
        let mut y = hh + 10.0;
        let header_h = y;
        // quiet banner
        let quiet_h = if quiet { 36.0 + 10.0 } else { 0.0 };
        if quiet {
            let b = Rect::new(0.0, y, wd, 36.0);
            u.rrect(b, 10.0, t.selected);
            u.icon(0xe7f6, Rect::new(12.0, y, 16.0, 36.0), 16.0, t.text);
            let bw = self.text_button_width(w, false, "Turn off");
            u.text("Do not disturb is on", Rect::new(36.0, y, wd - 36.0 - 4.0 - bw - 8.0, 36.0), font(12.0, 400), t.text);
            self.text_button(w, u, Id::TurnOff, wd - 4.0 - bw, y + 4.0, None, "Turn off");
            y += quiet_h;
        }
        let footer_h = 10.0 + 28.0;
        let groups = self.groups();
        let list_top = y;
        if groups.is_empty() {
            let area = Rect::new(0.0, y, wd, 140.0);
            let msg = if self.center.allowed { "You're all caught up" } else { "Notification access is turned off in Windows privacy settings" };
            let mf = Font::new(ui::RUBIK, 400, 13.0).wrap();
            let (_, mh) = unsafe { w.g.measure(msg, &mf, wd - 32.0) };
            let total = 56.0 + 10.0 + mh;
            let top = area.cy() - total / 2.0;
            u.circle(area.cx(), top + 28.0, 28.0, t.background_secondary);
            u.icon(if self.center.allowed { 0xe7f7 } else { 0xe7f6 }, Rect::new(area.cx() - 28.0, top, 56.0, 56.0), 28.0, t.text_secondary);
            u.text(msg, Rect::new(16.0, top + 66.0, wd - 32.0, mh + 2.0), mf, t.text_secondary);
            y += 140.0;
        } else {
            let col_w = wd - 6.0;
            // lay the column out once to know its height, then clip and scroll it
            let mut col: Ui<Id> = Ui::default();
            let ch = self.note_column(w, &mut col, &groups, col_w);
            let list_h = ch.min(NOTE_MAX_H - header_h - quiet_h - footer_h - 28.0).max(0.0);
            let max_scroll = (ch - list_h).max(0.0);
            let scroll = self.scroll.clamp(0.0, max_scroll);
            let area = Rect::new(0.0, list_top, wd, list_h);
            u.hit(Id::List, area);
            u.push_clip(area);
            for op in col.ops {
                u.ops.push(shift(op, list_top - scroll));
            }
            for (id, r) in col.hits {
                u.hit(id, Rect::new(r.x, r.y + list_top - scroll, r.w, r.h));
            }
            u.pop_clip();
            if max_scroll > 0.0 && matches!(self.hover, Some(Id::List | Id::Card(_) | Id::CardClose(_) | Id::GroupMore(_) | Id::GroupClose(_))) {
                let bar_h = (list_h * list_h / ch).max(24.0);
                let by = list_top + (list_h - bar_h) * scroll / max_scroll;
                u.rrect(Rect::new(wd - 4.0, by, 3.0, bar_h), 1.5, alpha(t.text, 0.4));
            }
            y += list_h;
        }
        // footer
        y += 10.0;
        self.text_button(w, u, Id::FooterSettings, 0.0, y, Some(0xe8b8), "Settings");
        let cw = self.text_button_width(w, true, "Notification center");
        self.text_button(w, u, Id::FooterCenter, wd - cw, y, Some(0xe89e), "Notification center");
        y += 28.0;
        (wd, y)
    }

    /// The groups and their cards, from y = 0. Returns the height.
    fn note_column(&self, w: &World, u: &mut Ui<Id>, groups: &[Group], cw: f32) -> f32 {
        let t = &w.theme;
        let mut y = 0.0;
        for (gi, g) in groups.iter().enumerate() {
            if gi > 0 {
                y += 14.0;
            }
            let open = self.expanded.contains(&g.key);
            let hidden = g.items.len() - 1;
            // header
            let hh = lh(12.0).max(if hidden > 0 { 28.0 } else { 24.0 });
            let mut x = 0.0;
            if let Some(icon) = crate::apps::shell_icon(&w.g.wic, &format!("shell:AppsFolder\\{}", g.app_id), 16).filter(|_| !g.app_id.is_empty()) {
                u.image(icon, Rect::new(4.0, y + (hh - 16.0) / 2.0, 16.0, 16.0), 1.0, Fit::Stretch, None);
                x = 4.0 + 16.0 + 8.0;
            }
            let mut right = cw - 24.0;
            self.icon_button(w, u, Id::GroupClose(gi), Rect::new(right, y + (hh - 24.0) / 2.0, 24.0, 24.0), 0xe5cd, 12.0, false);
            u.tip(Rect::new(right, y + (hh - 24.0) / 2.0, 24.0, 24.0), &format!("Clear {}", if g.name.is_empty() { "these" } else { g.name.as_str() }));
            if hidden > 0 {
                let label = if open { "Show less".to_string() } else { format!("{hidden} more") };
                let bw = self.text_button_width(w, true, &label);
                right -= 8.0 + bw;
                self.text_button(w, u, Id::GroupMore(gi), right, y + (hh - 28.0) / 2.0, Some(if open { 0xe5ce } else { 0xe5cf }), &label);
            }
            u.text(&g.name, Rect::new(x, y, right - 8.0 - x, hh), font(12.0, 600), t.text_secondary);
            y += hh + 6.0;
            let shown: Vec<usize> = if open { g.items.clone() } else { g.items[..1].to_vec() };
            for (k, &ni) in shown.iter().enumerate() {
                if k > 0 {
                    y += 6.0;
                }
                let stacked = k == 0 && !open && hidden > 0;
                y += self.card(w, u, ni, &g.name, y, cw, stacked);
            }
        }
        y
    }

    fn card(&self, w: &World, u: &mut Ui<Id>, ni: usize, group_name: &str, y0: f32, cw: f32, stacked: bool) -> f32 {
        let t = &w.theme;
        let n = &self.center.notes[ni];
        let bw = cw - 20.0;
        // measure the body first
        let hero = ui::load(&w.g, &n.hero, (bw * 2.0) as u32);
        let logo = ui::load(&w.g, &n.logo, 72);
        let inline = ui::load(&w.g, &n.image, (bw * 2.0) as u32);
        let tx = if logo.is_some() { 46.0 } else { 0.0 };
        let text_w = bw - tx;
        let bf = font(12.0, 400).wrap();
        let body_h = if n.body.is_empty() { 0.0 } else { unsafe { w.g.measure(&n.body, &bf, text_w).1 }.min(lh(12.0) * 4.0) };
        let title_h = lh(13.0).max(22.0);
        let mut col_h = title_h;
        if body_h > 0.0 {
            col_h += 2.0 + body_h;
        }
        if !n.attribution.is_empty() {
            col_h += 2.0 + lh(11.0);
        }
        let row_h = col_h.max(if logo.is_some() { 36.0 } else { 0.0 });
        let hero_h = if hero.is_some() { (bw / 2.0).round() } else { 0.0 };
        let inline_h = inline.as_ref().map(|i| {
            let (iw, ih) = ui::image_size(i);
            (ih * bw / iw.max(1.0)).min(160.0)
        });
        let mut inner = row_h;
        if hero.is_some() {
            inner += hero_h + 8.0;
        }
        if let Some(h) = inline_h {
            inner += 8.0 + h;
        }
        let face_h = inner + 20.0;
        if stacked {
            let s = Rect::new(12.0, y0 + 8.0, cw - 24.0, face_h);
            u.rrect(s, 10.0, alpha(t.card, 0.6));
            u.stroke(s.inset(0.5), 9.5, alpha(t.card_border, t.card_border.a * 0.6), 1.0);
        }
        let face = Rect::new(0.0, y0, cw, face_h);
        let hovered = matches!(self.hover, Some(Id::Card(i)) | Some(Id::CardClose(i)) if i == ni);
        u.rrect(face, 10.0, if hovered { mix(t.card, rgba(t.text.r, t.text.g, t.text.b, 1.0), 0.1) } else { t.card });
        u.stroke(face.inset(0.5), 9.5, t.card_border, 1.0);
        u.hit(Id::Card(ni), face);
        let (bx, mut by) = (10.0, y0 + 10.0);
        if let Some(h) = hero {
            u.image(h, Rect::new(bx, by, bw, hero_h), 1.0, Fit::Cover, None);
            by += hero_h + 8.0;
        }
        if let Some(l) = logo {
            u.image(l, Rect::new(bx, by, 36.0, 36.0), 1.0, Fit::Cover, if n.logo_circle { Some(18.0) } else { None });
        }
        let cx = bx + tx;
        let a = age(n.time);
        let af = font(11.0, 400);
        let aw = width(&w.g, &a, &af);
        let close = Rect::new(cx + text_w - 22.0, by, 22.0, 22.0);
        self.icon_button(w, u, Id::CardClose(ni), close, 0xe5cd, 12.0, false);
        u.tip(close, "Dismiss");
        u.text(&a, Rect::new(close.x - 6.0 - aw, by, aw + 1.0, title_h), af, t.text_secondary);
        let title = if n.title.is_empty() { group_name } else { &n.title };
        u.text(title, Rect::new(cx, by, close.x - 12.0 - aw - cx, title_h), font(13.0, 600), t.text);
        let mut ty = by + title_h;
        if body_h > 0.0 {
            ty += 2.0;
            u.text(&n.body, Rect::new(cx, ty, text_w, body_h + 0.5), bf.valign(Align::Start), t.text_secondary);
            ty += body_h;
        }
        if !n.attribution.is_empty() {
            ty += 2.0;
            u.text(&n.attribution, Rect::new(cx, ty, text_w, lh(11.0)), af, t.text_secondary);
        }
        by += row_h;
        if let (Some(img), Some(h)) = (inline, inline_h) {
            let (iw, ih) = ui::image_size(&img);
            let dw = (iw * h / ih.max(1.0)).min(bw);
            u.image(img, Rect::new(bx, by + 8.0, dw, h), 1.0, Fit::Stretch, None);
        }
        face_h + if stacked { 8.0 } else { 0.0 }
    }

    fn build(&self, w: &World, part: u32) -> (Ui<Id>, (f32, f32)) {
        let mut u = Ui::default();
        let size = match part {
            SOUND => self.sound(w, &mut u),
            NETWORK => self.network(w, &mut u),
            BLUETOOTH => self.bluetooth(w, &mut u),
            BATTERY => self.battery_panel(w, &mut u),
            _ => self.notifications(w, &mut u),
        };
        (u, size)
    }

    fn set_level(&mut self, lv: Lv, v: i32) {
        let v = v.clamp(0, 100);
        match lv {
            Lv::Out => audio::set_volume(false, v),
            Lv::In => audio::set_volume(true, v),
            Lv::App(i) => {
                if let Some(a) = self.apps.get_mut(i) {
                    a.volume = v;
                }
                audio::set_app_volume(i, v);
            }
        }
    }

    fn level_value(&self, lv: Lv) -> i32 {
        match lv {
            Lv::Out => self.out.volume,
            Lv::In => self.inp.volume,
            Lv::App(i) => self.apps.get(i).map(|a| a.volume).unwrap_or(0),
        }
    }

    fn click(&mut self, id: Id) {
        match id {
            Id::Tune => crate::apps::open("explorer.exe", "ms-settings:sound"),
            Id::Mute(Lv::Out) => audio::toggle_mute(false),
            Id::Mute(Lv::In) => audio::toggle_mute(true),
            Id::Mute(Lv::App(i)) => {
                if let Some(a) = self.apps.get_mut(i) {
                    a.muted = !a.muted;
                    audio::set_app_muted(i, a.muted);
                }
            }
            Id::Picker(i) => self.pickers[i] = !self.pickers[i],
            Id::Dev(f, i) => {
                let list = if f == 0 { &self.out.devices } else { &self.inp.devices };
                if let Some(d) = list.get(i) {
                    audio::set_device(&d.id);
                }
                self.pickers[f] = false;
            }
            Id::AppsHeader => self.apps_open = !self.apps_open,
            Id::WifiSwitch => network::set_radio(true, !self.net.wifi.on),
            Id::BtSwitch => {
                if !self.net.busy {
                    network::set_radio(false, !self.net.bluetooth.on)
                }
            }
            Id::WifiRescan => wifi::scan(),
            Id::Ap(i) => self.click_network(i),
            Id::ApDisconnect => {
                wifi::disconnect();
                self.sel = None;
            }
            Id::PassEye => self.secret.shown = !self.secret.shown,
            Id::PassConnect => self.submit_password(),
            Id::PassCancel => self.close_selection(),
            Id::BtForget(i) => {
                if let Some(d) = self.bt.devices.get(i) {
                    // the first click arms, a second one within FORGET_ARM_MS forgets
                    if self.forget_armed.is_some_and(|(a, t)| a == d.address && t.elapsed().as_millis() < FORGET_ARM_MS) {
                        self.forget_armed = None;
                        bluetooth::forget(d.address);
                    } else {
                        self.forget_armed = Some((d.address, Instant::now()));
                    }
                }
            }
            Id::BtFound(i) => {
                if let Some(f) = self.bt.available.get(i) {
                    bluetooth::pair(&f.id);
                }
            }
            Id::BtDev(i) => {
                if let Some(d) = self.bt.devices.get(i) {
                    if d.connected {
                        bluetooth::set_connected(d.address, false);
                    } else if d.can_connect {
                        bluetooth::set_connected(d.address, true);
                    }
                }
            }
            Id::Settings(p) => crate::apps::open(
                "explorer.exe",
                match p {
                    Page::Network => "ms-settings:network",
                    Page::Bluetooth => "ms-settings:bluetooth",
                    Page::Battery => "ms-settings:batterysaver",
                },
            ),
            Id::Dnd => notifications::set_dnd(if self.quiet() { "priority" } else { "alarms" }),
            Id::TurnOff => notifications::set_dnd("priority"),
            Id::ClearAll => notifications::clear_all(),
            Id::GroupMore(g) => {
                if let Some(g) = self.groups().get(g) {
                    if !self.expanded.remove(&g.key) {
                        self.expanded.insert(g.key.clone());
                    }
                }
            }
            Id::GroupClose(g) => {
                if let Some(g) = self.groups().get(g) {
                    notifications::clear_app(g.app_id.clone());
                }
            }
            Id::Card(i) => {
                if let Some(n) = self.center.notes.get(i) {
                    notifications::activate(n);
                }
            }
            Id::CardClose(i) => {
                if let Some(n) = self.center.notes.get(i) {
                    notifications::dismiss(n.id);
                }
            }
            Id::FooterSettings => crate::apps::open("explorer.exe", "ms-settings:notifications"),
            Id::FooterCenter => notifications::open_center(),
            _ => {}
        }
    }
}

impl Status {
    /// A network row was clicked: open the connected one's Disconnect, ask an unknown secured one for its password,
    /// connect straight to the rest.
    fn click_network(&mut self, i: usize) {
        let Some(a) = self.wifi.networks.get(i).cloned() else { return };
        if self.wifi.pending.is_some() {
            return;
        }
        let same = matches!(&self.sel, Some(Sel::Disconnect(s) | Sel::Password(s)) if *s == a.ssid);
        self.close_selection();
        if same {
            return;
        }
        if a.connected {
            self.sel = Some(Sel::Disconnect(a.ssid));
        } else if a.needs_password() {
            self.sel = Some(Sel::Password(a.ssid));
        } else {
            wifi::connect(&a.ssid, None);
        }
    }

    fn submit_password(&mut self) {
        let Some(Sel::Password(ssid)) = self.sel.clone() else { return };
        if !wifi::valid_passphrase(&self.secret.text) {
            self.secret_note = "Use 8 to 63 characters".into();
            return;
        }
        self.secret_note.clear();
        wifi::connect(&ssid, Some(self.secret.text.clone()));
        // the row stays open: on a wrong password it comes back for another try
        self.secret.clear();
    }

    fn close_selection(&mut self) {
        self.sel = None;
        self.secret.clear();
        self.secret_note.clear();
    }

    /// The password field is on screen and typing goes to it.
    fn typing(&self) -> bool {
        matches!(&self.sel, Some(Sel::Password(s)) if self.wifi.pending.as_deref() != Some(s.as_str()))
    }
}

fn shift(op: ui::Op, dy: f32) -> ui::Op {
    ui::moved(op, 0.0, dy)
}

impl Widget for Status {
    fn prepare(&mut self, _w: &World) {
        self.out = audio::output();
        self.inp = audio::input();
        self.net = network::get();
        self.bt = bluetooth::get();
        self.battery = bluetooth::battery();
        self.center = notifications::get();
        self.wifi = wifi::get();
        // rows stay where they first appeared while the panel is open: re-sorting by signal after every scan would move
        // click targets under the pointer
        for a in &self.wifi.networks {
            if !self.ap_order.contains(&a.ssid) {
                self.ap_order.push(a.ssid.clone());
            }
        }
        let order = &self.ap_order;
        self.wifi.networks.sort_by_key(|a| (!a.connected, order.iter().position(|o| *o == a.ssid)));
        // discovery runs while the Bluetooth panel is open with the radio on
        bluetooth::discover(self.open == Some(BLUETOOTH) && self.net.bluetooth.on);
        // an opened-up network row closes once it no longer applies (joined, dropped, gone from the list)
        if let Some(sel) = &self.sel {
            let (ssid, password) = match sel {
                Sel::Disconnect(s) => (s, false),
                Sel::Password(s) => (s, true),
            };
            let ap = self.wifi.networks.iter().find(|a| a.ssid == *ssid);
            let stale = match ap {
                None => true,
                Some(a) => if password { a.connected } else { !a.connected },
            };
            if stale && self.wifi.pending.is_none() {
                self.close_selection();
            }
        }
        // switches follow the radios
        for (i, on) in [self.net.wifi.on, self.net.bluetooth.on].into_iter().enumerate() {
            let v = if on { 1.0 } else { 0.0 };
            if self.switches[i].target() < 0.0 {
                self.switches[i].jump(v);
            } else {
                self.switches[i].set(v, 150.0, STANDARD);
            }
        }
        // track heights follow hover and drag
        let mut lvs = vec![Lv::Out, Lv::In];
        lvs.extend((0..self.apps.len()).map(Lv::App));
        for lv in lvs {
            let compact = matches!(lv, Lv::App(_));
            let active = self.drag == Some(lv) || self.hover == Some(Id::Track(lv));
            let target = (if active { 8.0 } else { 6.0 }) - if compact { 2.0 } else { 0.0 };
            let tw = self.tracks.entry(lv).or_insert_with(|| Tween::new(target));
            tw.set(target, 120.0, Easing::Linear);
        }
    }

    fn length(&self, _w: &World) -> f32 {
        ITEM * self.cells().len() as f32 + 2.0 * PAD
    }

    fn draw(&mut self, w: &World, c: &Ctx, r: Rect) {
        let t = &w.theme;
        unsafe {
            let p = self.pill(r);
            c.rrect(p, p.w / 2.0, t.card);
            for (i, part) in self.cells().into_iter().enumerate() {
                let cell = self.cell(r, i);
                let (g, col) = self.glyph(w, part);
                if part == NOTIFICATIONS {
                    let b = Rect::new(cell.cx() - ICON / 2.0, cell.cy() - ICON / 2.0, ICON, ICON);
                    c.icon(g, b, ICON, col);
                    if !self.center.notes.is_empty() {
                        c.circle(b.x + 10.0 + 3.0, b.y - 1.0 + 3.0, 3.0, t.critical);
                    }
                } else {
                    c.icon(g, cell, ICON, col);
                }
            }
        }
    }

    fn parts(&self, _w: &World, r: Rect) -> Vec<(u32, Rect)> {
        self.cells()
            .into_iter()
            .enumerate()
            .map(|(i, part)| {
                let cell = self.cell(r, i);
                // the bell answers only over itself
                let hit = if part == NOTIFICATIONS { Rect::new(cell.cx() - ICON / 2.0, cell.cy() - ICON / 2.0, ICON, ICON) } else { cell };
                (part, hit)
            })
            .collect()
    }

    fn popout_size(&self, w: &World, part: u32) -> (f32, f32) {
        self.build(w, part).1
    }

    fn popout_opened(&mut self, _w: &World, part: u32) {
        self.open = Some(part);
        self.hover = None;
        self.pressed = None;
        self.drag = None;
        self.pickers = [false; 2];
        self.apps_open = false;
        self.scroll = 0.0;
        match part {
            SOUND => self.apps = audio::refresh_apps(),
            NETWORK => {
                self.close_selection();
                self.ap_order.clear();
                self.ap_scroll = 0.0;
                wifi::scan();
            }
            BLUETOOTH => bluetooth::watch(true),
            NOTIFICATIONS => {
                notifications::refresh();
                self.ages_at = Instant::now();
            }
            _ => {}
        }
    }

    fn popout_closed(&mut self, _w: &World, part: u32) {
        if part == BLUETOOTH {
            bluetooth::watch(false);
            bluetooth::discover(false);
            self.forget_armed = None;
        }
        if part == NETWORK {
            self.close_selection();
        }
        if self.open == Some(part) {
            self.open = None;
        }
        self.drag = None;
    }

    fn takes_focus(&self, part: u32) -> bool {
        part == NETWORK && self.typing()
    }

    fn draw_popout(&mut self, w: &World, c: &Ctx, r: Rect, part: u32) {
        let (u, _) = self.build(w, part);
        u.draw(c, (r.x, r.y));
    }

    fn popout_input(&mut self, w: &World, ev: &Input, r: Rect, part: u32) -> bool {
        let (u, _) = self.build(w, part);
        let local = |x: f32, y: f32| (x - r.x, y - r.y);
        match *ev {
            Input::Move(x, y) => {
                let (lx, ly) = local(x, y);
                if let Some(lv) = self.drag {
                    if let Some(a) = u.rect_of(Id::Track(lv)) {
                        let v = (((lx - a.x) / a.w).clamp(0.0, 1.0) * 100.0).round() as i32;
                        if v != self.level_value(lv) {
                            self.set_level(lv, v);
                        }
                    }
                    return true;
                }
                let h = u.at(lx, ly);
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
                let (lx, ly) = local(x, y);
                self.pressed = u.at(lx, ly);
                if let Some(Id::Track(lv)) = self.pressed {
                    self.drag = Some(lv);
                    if let Some(a) = u.rect_of(Id::Track(lv)) {
                        self.set_level(lv, (((lx - a.x) / a.w).clamp(0.0, 1.0) * 100.0).round() as i32);
                    }
                }
                true
            }
            Input::Up(x, y, Button::Left) => {
                if self.drag.take().is_some() {
                    self.pressed = None;
                    return true;
                }
                let (lx, ly) = local(x, y);
                let h = u.at(lx, ly);
                if let (Some(p), Some(h)) = (self.pressed.take(), h) {
                    if p == h {
                        self.click(h);
                    }
                }
                true
            }
            Input::Up(x, y, Button::Middle) => {
                let (lx, ly) = local(x, y);
                if let Some(Id::Card(i)) = u.at(lx, ly) {
                    if let Some(n) = self.center.notes.get(i) {
                        notifications::dismiss(n.id);
                    }
                }
                false
            }
            Input::Wheel(x, y, d) => {
                let (lx, ly) = local(x, y);
                match u.at(lx, ly) {
                    Some(Id::Track(lv)) => {
                        let v = self.level_value(lv) + if d > 0.0 { 2 } else { -2 };
                        self.set_level(lv, v);
                        true
                    }
                    Some(Id::List | Id::Card(_) | Id::CardClose(_) | Id::GroupMore(_) | Id::GroupClose(_)) => {
                        self.scroll = (self.scroll - d / 120.0 * 60.0).max(0.0);
                        true
                    }
                    Some(Id::ApList | Id::Ap(_) | Id::ApDisconnect | Id::Password | Id::PassEye | Id::PassConnect | Id::PassCancel) => {
                        // clamp to the list's overflow, so scrolling back up answers at once
                        let mut col: Ui<Id> = Ui::default();
                        let wd = u.rect_of(Id::ApList).map(|a| a.w).unwrap_or(300.0);
                        let max = (self.wifi_column(w, &mut col, wd) - (AP_ROWS as f32 * AP_ROW - 2.0)).max(0.0);
                        self.ap_scroll = (self.ap_scroll - d / 120.0 * AP_ROW).clamp(0.0, max);
                        true
                    }
                    _ => false,
                }
            }
            Input::Key { vk: 0x1B, down: true } if part == NETWORK && self.typing() => {
                self.close_selection();
                true
            }
            Input::Key { vk: 0x0D, down: true } if part == NETWORK && self.typing() => {
                self.submit_password();
                true
            }
            Input::Key { .. } | Input::Char(_) if part == NETWORK && self.typing() => {
                let changed = self.secret.input(ev);
                if changed {
                    self.secret_note.clear();
                }
                changed
            }
            _ => false,
        }
    }

    fn input(&mut self, _w: &World, ev: &Input, r: Rect) -> bool {
        let cells = self.cells();
        let at = |x: f32, y: f32| cells.iter().enumerate().find(|(i, _)| self.cell(r, *i).contains(x, y)).map(|c| *c.1);
        match *ev {
            Input::Move(x, y) => {
                self.bar_hover = at(x, y);
                false
            }
            Input::Down(x, y, Button::Left) => {
                self.bar_pressed = at(x, y);
                false
            }
            Input::Up(x, y, Button::Left) => {
                let here = at(x, y);
                if self.bar_pressed.take() == Some(SOUND) && here == Some(SOUND) {
                    audio::toggle_mute(false);
                }
                false
            }
            Input::Up(x, y, Button::Right) => {
                let cell = cells.iter().position(|p| *p == NOTIFICATIONS).map(|i| self.cell(r, i));
                if cell.is_some_and(|c| Rect::new(c.cx() - ICON / 2.0, c.cy() - ICON / 2.0, ICON, ICON).contains(x, y)) {
                    notifications::open_center();
                }
                false
            }
            Input::Wheel(x, y, d) => {
                if at(x, y) == Some(SOUND) {
                    audio::set_volume(false, self.out.volume + if d > 0.0 { 2 } else { -2 });
                    return true;
                }
                false
            }
            _ => false,
        }
    }

    fn animating(&self) -> bool {
        self.switches.iter().any(|s| s.running()) || self.tracks.values().any(|t| t.running()) || (self.open == Some(NETWORK) && self.typing())
    }

    fn second(&mut self, _w: &World) -> bool {
        if self.forget_armed.is_some_and(|a| a.1.elapsed().as_millis() >= FORGET_ARM_MS) {
            self.forget_armed = None;
            return true;
        }
        if self.open == Some(NOTIFICATIONS) && self.ages_at.elapsed().as_secs() >= 30 {
            self.ages_at = Instant::now();
            return true;
        }
        false
    }
}
