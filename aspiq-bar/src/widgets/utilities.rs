// FrameUtilities (specs/FrameUtilities.md): a 160 px hover zone at the lower end of the right border opens a drawer
// with the control centre (9 tiles + battery), updates, power mode and a Pomodoro timer.

use std::time::{Duration, Instant};

use super::ui::{font, lh, width, Ui};
use super::{DrawerCmd, Widget, World};
use crate::gfx::*;
use crate::scene::{Button, Input};
use crate::{audio, bluetooth, network, notifications, pomodoro, system, updates};

const HOVER_LENGTH: f32 = 160.0;
const CARD_PAD: f32 = 14.0;
const SHOWN_MAX: usize = 4;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    Tile(usize),
    Expand,
    Refresh,
    Skip(usize),
    Action(usize),
    All,
    Mode(usize),
    Play,
    Next,
    Reset,
}

struct Tile {
    glyph: u32,
    name: &'static str,
    status: String,
    on: bool,
}

/// One row of the updates list, with what its button does.
struct Row {
    glyph: u32,
    name: String,
    detail: String,
    action: &'static str,
    /// index into the update list for skippable rows
    update: Option<usize>,
    run: RowRun,
}

#[derive(Clone)]
enum RowRun {
    Restart,
    Install(updates::Update),
}

pub struct Utilities {
    hovered_zone: bool,
    cmd: Option<DrawerCmd>,
    shown: bool,
    hover: Option<Hit>,
    pressed: Option<Hit>,
    // data
    net: network::Net,
    mic: audio::Flow,
    dnd: String,
    dark: bool,
    bt_name: Option<String>,
    recorder: String,
    recording: bool,
    power: Option<&'static str>,
    upd: updates::Updates,
    list_open: bool,
    pomo: pomodoro::Pomodoro,
    battery: Option<(i32, bool, bool, String)>,
    last_read: Option<Instant>,
}

impl Utilities {
    pub fn new() -> Utilities {
        // the updates service checks in the background from the start
        let _ = updates::get();
        Utilities {
            hovered_zone: false,
            cmd: None,
            shown: false,
            hover: None,
            pressed: None,
            net: Default::default(),
            mic: Default::default(),
            dnd: String::new(),
            dark: system::dark(),
            bt_name: None,
            recorder: "nvidia".into(),
            recording: false,
            power: None,
            upd: Default::default(),
            list_open: false,
            pomo: pomodoro::Pomodoro::load(),
            battery: bluetooth::battery(),
            last_read: None,
        }
    }

    /// Re-reads what the drawer shows (cheap ones every frame it is open, the rest at most once a second).
    fn read(&mut self, slow: bool) {
        self.net = network::get();
        self.mic = audio::input();
        self.upd = updates::get();
        if slow || self.last_read.is_none_or(|t| t.elapsed() > Duration::from_secs(1)) {
            self.last_read = Some(Instant::now());
            self.dnd = notifications::dnd();
            self.dark = system::dark();
            self.power = system::power_mode();
            self.battery = bluetooth::battery();
            self.bt_name = bluetooth::get().devices.into_iter().find(|d| d.connected).map(|d| d.name);
            self.recorder = system::settings()["recorder"].as_str().unwrap_or("nvidia").to_string();
        }
    }

    fn tiles(&self) -> Vec<(usize, Tile)> {
        let mut v = Vec::new();
        let n = &self.net;
        if n.wifi.available {
            let status = if !n.wifi.on {
                "Off".to_string()
            } else if n.primary.kind == "wifi" {
                n.primary.ssid.clone()
            } else {
                "Not connected".into()
            };
            v.push((0, Tile { glyph: if n.wifi.on { 0xe63e } else { 0xe648 }, name: "Wi-Fi", status, on: n.wifi.on }));
        }
        let bt = n.bluetooth.on;
        let status = if !bt { "Off".to_string() } else { self.bt_name.clone().unwrap_or_else(|| "On".into()) };
        v.push((1, Tile { glyph: if bt { 0xe1a7 } else { 0xe1a9 }, name: "Bluetooth", status, on: bt }));
        if self.dnd != "unknown" && !self.dnd.is_empty() {
            let on = self.dnd == "alarms";
            v.push((2, Tile { glyph: 0xe15c, name: "Do not disturb", status: if on { "On" } else { "Off" }.into(), on }));
        }
        if self.mic.available {
            let m = self.mic.muted;
            v.push((3, Tile { glyph: if m { 0xe02b } else { 0xe029 }, name: "Microphone", status: if m { "Muted" } else { "On" }.into(), on: !m }));
        }
        v.push((4, Tile { glyph: if self.dark { 0xe51c } else { 0xe518 }, name: "Dark mode", status: if self.dark { "On" } else { "Off" }.into(), on: self.dark }));
        let rec = if self.recording { "Recording" } else if self.recorder == "obs" { "OBS" } else { "NVIDIA" };
        v.push((5, Tile { glyph: 0xf679, name: "Record", status: rec.into(), on: self.recording }));
        let awake = system::awake();
        v.push((6, Tile { glyph: 0xefef, name: "Keep awake", status: if awake { "On" } else { "Off" }.into(), on: awake }));
        v.push((7, Tile { glyph: 0xf7d2, name: "Screenshot", status: String::new(), on: false }));
        v.push((8, Tile { glyph: 0xe8b8, name: "Settings", status: String::new(), on: false }));
        v
    }

    fn click_tile(&mut self, i: usize) {
        match i {
            0 => network::set_radio(true, !self.net.wifi.on),
            1 => network::set_radio(false, !self.net.bluetooth.on),
            2 => {
                notifications::set_dnd(if self.dnd == "alarms" { "priority" } else { "alarms" });
                self.dnd = notifications::dnd();
            }
            3 => audio::toggle_mute(true),
            4 => {
                system::set_dark(!self.dark);
                self.dark = !self.dark;
            }
            5 => {
                if self.recorder != "obs" {
                    self.recording = !self.recording;
                    system::press_record(&self.recorder);
                }
            }
            6 => system::set_awake(!system::awake()),
            7 => {
                self.cmd = Some(DrawerCmd::Close);
                crate::apps::open("explorer.exe", "ms-screenclip:");
            }
            8 => {
                self.cmd = Some(DrawerCmd::Close);
                crate::apps::open("explorer.exe", "ms-settings:");
            }
            _ => {}
        }
    }

    fn waiting(&self) -> usize {
        self.upd.updates.len() + self.upd.restart_required as usize
    }

    fn rows(&self) -> Vec<Row> {
        let mut v = Vec::new();
        if self.upd.restart_required {
            v.push(Row { glyph: 0xf053, name: "Restart to finish installing".into(), detail: "Windows Update".into(), action: "Open", update: None, run: RowRun::Restart });
        }
        for (i, u) in self.upd.updates.iter().take(SHOWN_MAX).enumerate() {
            let (glyph, detail) = if u.source == "windows" {
                let parts: Vec<&str> = [u.category.as_str(), u.kb.as_str(), if u.downloaded { "downloaded" } else { "" }].into_iter().filter(|s| !s.is_empty()).collect();
                (0xf088, parts.join(" · "))
            } else {
                (0xf720, format!("{} → {}", u.installed, u.available))
            };
            v.push(Row { glyph, name: u.name.clone(), detail, action: "Install", update: Some(i), run: RowRun::Install(u.clone()) });
        }
        v
    }

    fn content_width(&self, w: &World) -> f32 {
        let col = [
            width(&w.g, "Short break", &font(13.0, 600)),
            width(&w.g, &format!("Session {} of {}", pomodoro::SESSIONS, pomodoro::SESSIONS), &font(11.0, 400)),
            width(&w.g, &self.today_text(), &font(11.0, 400)),
        ]
        .into_iter()
        .fold(0.0, f32::max);
        let pomo = 64.0 + 14.0 + col + 14.0 + 3.0 * 48.0 + 2.0 * 14.0 + 2.0 * CARD_PAD;
        360f32.max(pomo.ceil())
    }

    fn today_text(&self) -> String {
        format!("Today: {} · {} min", self.pomo.sessions_today(), (self.pomo.focus_seconds_today() as f32 / 60.0).round())
    }

    fn layout(&self, w: &World) -> (Ui<Hit>, f32, f32) {
        let t = &w.theme;
        let mut ui = Ui::<Hit>::default();
        let cw = self.content_width(w);
        let inner = cw - 2.0 * CARD_PAD;
        let mut y = 0.0;
        let hov = |h: Hit| self.hover == Some(h);

        // control centre
        let card_y = y;
        let mut cy = y + CARD_PAD;
        let tiles = self.tiles();
        let tw = ((inner - 20.0) / 3.0).floor();
        let name_h = lh(11.0);
        let status_h = lh(10.0);
        let mut body = Vec::new();
        for (row, chunk) in tiles.chunks(3).enumerate() {
            let rh = chunk.iter().map(|(_, t)| 48.0 + 4.0 + name_h + if t.status.is_empty() { 0.0 } else { 4.0 - 3.0 + status_h }).fold(0.0, f32::max);
            for (col, (id, tile)) in chunk.iter().enumerate() {
                let x = CARD_PAD + col as f32 * (tw + 10.0);
                let b = Rect::new(x, cy, tw, 48.0);
                let h = hov(Hit::Tile(*id));
                let fill = if tile.on {
                    if h { lighter(t.accent, 1.1) } else { t.accent }
                } else if h {
                    t.control_hover
                } else {
                    t.control
                };
                let b2 = if self.pressed == Some(Hit::Tile(*id)) && h { Rect::new(b.x + b.w * 0.025, b.y + b.h * 0.025, b.w * 0.95, b.h * 0.95) } else { b };
                body.push((b2, fill, tile.glyph, if tile.on { t.text_on_accent } else { t.text }));
                let ny = cy + 48.0 + 4.0;
                body.push((Rect::new(x, ny, tw, name_h), rgba(0.0, 0.0, 0.0, 0.0), 0, t.text));
                ui.hit(Hit::Tile(*id), b);
                let _ = row;
                // labels
                let fname = Font::new(super::ui::RUBIK, 400, 11.0);
                ui.ops.push(super::ui::Op::Text(tile.name.to_string(), Rect::new(x, ny, tw, name_h), fname, t.text));
                if !tile.status.is_empty() {
                    let fs = Font::new(super::ui::RUBIK, 400, 10.0);
                    ui.ops.push(super::ui::Op::Text(tile.status.clone(), Rect::new(x, ny + name_h + 1.0, tw, status_h), fs, t.text_secondary));
                }
            }
            cy += rh + 10.0;
        }
        cy -= 10.0;
        if let Some((pct, charging, _, natural)) = &self.battery {
            cy += 14.0;
            let s = format!("{pct}%{}", if natural.is_empty() { String::new() } else { format!(" · {natural}") });
            body.push((Rect::new(CARD_PAD, cy, 16.0, lh(11.0)), rgba(0.0, 0.0, 0.0, 0.0), if *charging { 0xe1a3 } else { 0xe1a4 }, t.text_secondary));
            ui.ops.push(super::ui::Op::Icon(if *charging { 0xe1a3 } else { 0xe1a4 }, Rect::new(CARD_PAD, cy, 16.0, lh(11.0)), 16.0, t.text_secondary));
            ui.ops.push(super::ui::Op::Text(s, Rect::new(CARD_PAD + 22.0, cy, inner - 22.0, lh(11.0)), font(11.0, 400), t.text_secondary));
            cy += lh(11.0);
        }
        let card_h = cy + CARD_PAD - card_y;
        // the card goes under everything drawn for it
        let mut ops = vec![super::ui::Op::RRect(Rect::new(0.0, card_y, cw, card_h), 18.0, t.card)];
        for (r, fill, glyph, col) in body {
            if glyph != 0 && fill.a > 0.0 {
                ops.push(super::ui::Op::RRect(r, 12.0, fill));
                ops.push(super::ui::Op::Icon(glyph, r, 20.0, col));
            }
        }
        ops.append(&mut ui.ops);
        ui.ops = ops;
        y += card_h + 10.0;

        // updates
        let card_y = y;
        let card_at = ui.ops.len();
        let mut cy = y + CARD_PAD;
        let waiting = self.waiting();
        let busy = self.upd.checking;
        let head_h = 21.0;
        ui.text("Updates", Rect::new(CARD_PAD, cy, 70.0, head_h), font(13.0, 600), t.text);
        let hw = width(&w.g, "Updates", &font(13.0, 600)).ceil();
        let status = if busy {
            "Checking…".to_string()
        } else if waiting > 0 {
            format!("{waiting} waiting")
        } else if let Some(at) = self.upd.checked {
            format!("Up to date · {}", short_time(at))
        } else {
            "Not checked yet".into()
        };
        let mut right = cw - CARD_PAD;
        let refresh = Rect::new(right - 18.0, cy, 18.0, head_h);
        ui.icon(0xe5d5, refresh, 18.0, alpha(if hov(Hit::Refresh) { t.text } else { t.text_secondary }, if busy { 0.4 } else { 1.0 }));
        if !busy {
            ui.hit(Hit::Refresh, refresh);
            ui.tip(refresh, "Check for updates");
        }
        right -= 18.0 + 8.0;
        if waiting > 0 {
            let e = Rect::new(right - 18.0, cy, 18.0, head_h);
            ui.icon(if self.list_open { 0xe5ce } else { 0xe5cf }, e, 18.0, if hov(Hit::Expand) { t.text } else { t.text_secondary });
            ui.hit(Hit::Expand, e);
            ui.tip(e, if self.list_open { "Hide the list" } else { "Show the list" });
            right -= 18.0 + 8.0;
        }
        let sx = CARD_PAD + hw + 8.0;
        ui.text(&status, Rect::new(sx, cy, (right - sx).max(0.0), head_h), font(11.0, 400), if waiting > 0 { t.accent } else { t.text_secondary });
        cy += head_h;
        if self.list_open && waiting > 0 {
            for (i, r) in self.rows().iter().enumerate() {
                cy += 10.0;
                let rh = (lh(12.0) + if r.detail.is_empty() { 0.0 } else { lh(10.0) }).max(26.0);
                ui.icon(r.glyph, Rect::new(CARD_PAD, cy, 18.0, rh), 18.0, t.text_secondary);
                let bw = width(&w.g, r.action, &font(11.0, 600)).ceil() + 20.0;
                let b = Rect::new(cw - CARD_PAD - bw, cy + (rh - 26.0) / 2.0, bw, 26.0);
                ui.rrect(b, 13.0, if hov(Hit::Action(i)) { lighter(t.accent, 1.1) } else { t.accent });
                ui.text(r.action, b, Font::new(super::ui::RUBIK, 600, 11.0), t.text_on_accent);
                ui.hit(Hit::Action(i), b);
                let mut text_r = b.x - 10.0;
                if r.update.is_some() {
                    let x = Rect::new(text_r - 16.0, cy, 16.0, rh);
                    ui.icon(0xe14c, x, 16.0, if hov(Hit::Skip(i)) { t.text } else { t.text_secondary });
                    ui.hit(Hit::Skip(i), x);
                    ui.tip(x, "Skip this version");
                    text_r = x.x - 10.0;
                }
                let tx = CARD_PAD + 28.0;
                let ty = cy + (rh - lh(12.0) - if r.detail.is_empty() { 0.0 } else { lh(10.0) }) / 2.0;
                ui.text(&r.name, Rect::new(tx, ty, text_r - tx, lh(12.0)), font(12.0, 400), t.text);
                if !r.detail.is_empty() {
                    ui.text(&r.detail, Rect::new(tx, ty + lh(12.0), text_r - tx, lh(10.0)), font(10.0, 400), t.text_secondary);
                }
                cy += rh;
            }
            let count = self.upd.updates.len();
            if count > 1 {
                cy += 10.0;
                let label = format!("Update all ({count})");
                let bw = width(&w.g, &label, &font(11.0, 600)).ceil() + 20.0;
                let b = Rect::new(cw - CARD_PAD - bw, cy, bw, 26.0);
                ui.rrect(b, 13.0, if hov(Hit::All) { t.control_hover } else { t.control });
                ui.text(&label, b, Font::new(super::ui::RUBIK, 600, 11.0), t.text);
                ui.hit(Hit::All, b);
                if count > SHOWN_MAX {
                    ui.text(&format!("and {} more", count - SHOWN_MAX), Rect::new(CARD_PAD, cy, b.x - 8.0 - CARD_PAD, 26.0), font(11.0, 400), t.text_secondary);
                }
                cy += 26.0;
            }
        }
        let card_h = cy + CARD_PAD - card_y;
        ui.ops.insert(card_at, super::ui::Op::RRect(Rect::new(0.0, card_y, cw, card_h), 18.0, t.card));
        y += card_h + 10.0;

        // power mode
        if let Some(current) = self.power {
            let card_y = y;
            let card_at = ui.ops.len();
            let mut cy = y + CARD_PAD;
            ui.text("Power mode", Rect::new(CARD_PAD, cy, inner, lh(13.0)), font(13.0, 600), t.text);
            cy += lh(13.0) + 10.0;
            let pw = (inner - 2.0 * 6.0) / 3.0;
            for (i, (id, name, _)) in system::MODES.iter().enumerate() {
                let r = Rect::new(CARD_PAD + i as f32 * (pw + 6.0), cy, pw, 32.0);
                let cur = *id == current;
                ui.rrect(r, 16.0, if cur { t.accent } else if hov(Hit::Mode(i)) { t.control_hover } else { t.control });
                ui.text(name, r, Font::new(super::ui::RUBIK, if cur { 600 } else { 400 }, 12.0), if cur { t.text_on_accent } else { t.text });
                ui.hit(Hit::Mode(i), r);
            }
            cy += 32.0;
            let card_h = cy + CARD_PAD - card_y;
            ui.ops.insert(card_at, super::ui::Op::RRect(Rect::new(0.0, card_y, cw, card_h), 18.0, t.card));
            y += card_h + 10.0;
        }

        // pomodoro
        let card_y = y;
        let p = &self.pomo;
        let row_h = 64f32.max(48.0);
        let card_h = row_h + 2.0 * CARD_PAD;
        ui.rrect(Rect::new(0.0, card_y, cw, card_h), 18.0, t.card);
        let (cx, ccy) = (CARD_PAD + 32.0, card_y + CARD_PAD + 32.0);
        ui.arc(cx, ccy, 28.0, 0.0, 359.99, t.control, 5.0);
        let focus = p.phase == "focus";
        ui.arc(cx, ccy, 28.0, -90.0, 360.0 * p.progress().max(0.001), if focus { t.accent } else { t.success }, 5.0);
        let s = p.seconds_left();
        ui.text(&format!("{}:{:02}", s / 60, s % 60), Rect::new(CARD_PAD, card_y + CARD_PAD, 64.0, 64.0), Font::new(super::ui::RUBIK, 600, 13.0), t.text);
        let title = match p.phase.as_str() {
            "short" => "Short break",
            "long" => "Long break",
            _ => "Focus",
        };
        let n = pomodoro::SESSIONS;
        let line2 = if focus { format!("Session {} of {n}", (p.cycle + 1).min(n)) } else { format!("{} of {n} done", p.cycle.min(n)) };
        let col_x = CARD_PAD + 64.0 + 14.0;
        let toggles_x = cw - CARD_PAD - 3.0 * 48.0 - 2.0 * 14.0;
        let col_w = toggles_x - 14.0 - col_x;
        let col_h = lh(13.0) + 2.0 + lh(11.0) + 2.0 + lh(11.0);
        let ty = card_y + CARD_PAD + (row_h - col_h) / 2.0;
        ui.text(title, Rect::new(col_x, ty, col_w, lh(13.0)), font(13.0, 600), t.text);
        ui.text(&line2, Rect::new(col_x, ty + lh(13.0) + 2.0, col_w, lh(11.0)), font(11.0, 400), t.text_secondary);
        ui.text(&self.today_text(), Rect::new(col_x, ty + lh(13.0) + lh(11.0) + 4.0, col_w, lh(11.0)), font(11.0, 400), t.text_secondary);
        let toggles = [(Hit::Play, if p.running { 0xe034 } else { 0xe037 }, p.running, true), (Hit::Next, 0xe044, false, true), (Hit::Reset, 0xf053, false, p.started())];
        for (k, (hit, glyph, on, enabled)) in toggles.into_iter().enumerate() {
            let r = Rect::new(toggles_x + k as f32 * 62.0, card_y + CARD_PAD + (row_h - 48.0) / 2.0, 48.0, 48.0);
            let fill = if on { t.accent } else if hov(hit) && enabled { t.control_hover } else { t.control };
            let a = if enabled { 1.0 } else { 0.4 };
            ui.rrect(r, if on { 24.0 } else { 14.0 }, alpha(fill, fill.a * a));
            ui.icon(glyph, r, 18.0, alpha(if on { t.text_on_accent } else { t.text }, a));
            if enabled {
                ui.hit(hit, r);
                ui.tip(r, match k {
                    0 => if on { "Pause" } else { "Start" },
                    1 => "Skip",
                    _ => "Reset",
                });
            }
        }
        y += card_h;
        (ui, cw, y)
    }

    fn click(&mut self, h: Hit) {
        match h {
            Hit::Tile(i) => self.click_tile(i),
            Hit::Expand => self.list_open = !self.list_open,
            Hit::Refresh => updates::check(""),
            Hit::Skip(i) => {
                if let Some(RowRun::Install(u)) = self.rows().get(i).map(|r| r.run.clone()) {
                    updates::skip(&u);
                }
            }
            Hit::Action(i) => match self.rows().get(i).map(|r| r.run.clone()) {
                Some(RowRun::Restart) => updates::install("windows", &[]),
                Some(RowRun::Install(u)) => updates::install(&u.source, &[(u.id.clone(), u.name.clone())]),
                None => {}
            },
            Hit::All => {
                for src in ["windows", "winget"] {
                    let ids: Vec<(String, String)> = self.upd.updates.iter().filter(|u| u.source == src).map(|u| (u.id.clone(), u.name.clone())).collect();
                    if !ids.is_empty() {
                        updates::install(src, &ids);
                    }
                }
            }
            Hit::Mode(i) => {
                system::set_power_mode(system::MODES[i].0);
                self.power = system::power_mode();
            }
            Hit::Play => self.pomo.toggle(),
            Hit::Next => self.pomo.skip(),
            Hit::Reset => self.pomo.reset(),
        }
        self.read(true);
    }
}

/// A time in the locale's short format.
fn short_time(at: std::time::SystemTime) -> String {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::Globalization::{GetTimeFormatEx, TIME_NOSECONDS};
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    let ms = at.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    let ft = ms * 10_000 + 116_444_736_000_000_000;
    let f = FILETIME { dwLowDateTime: ft as u32, dwHighDateTime: (ft >> 32) as u32 };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    let mut buf = [0u16; 64];
    unsafe {
        let _ = FileTimeToSystemTime(&f, &mut utc);
        let _ = SystemTimeToTzSpecificLocalTime(None, &utc, &mut local);
        let n = GetTimeFormatEx(None, TIME_NOSECONDS, Some(&local), None, Some(&mut buf));
        String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize])
    }
}

impl Widget for Utilities {
    fn prepare(&mut self, _w: &World) {
        if self.shown {
            self.read(false);
        }
    }

    fn length(&self, _w: &World) -> f32 {
        HOVER_LENGTH
    }

    fn draw(&mut self, _w: &World, _c: &Ctx, _r: Rect) {}

    fn input(&mut self, _w: &World, ev: &Input, r: Rect) -> bool {
        let was = self.hovered_zone;
        match *ev {
            Input::Move(x, y) => self.hovered_zone = r.contains(x, y),
            Input::Leave => self.hovered_zone = false,
            _ => {}
        }
        if self.hovered_zone && !was {
            self.read(true);
            self.cmd = Some(DrawerCmd::Open(false));
        }
        false
    }

    fn drawer(&self) -> Option<crate::drawer::Spec> {
        Some(crate::drawer::Spec { align: crate::drawer::Align::End, ..Default::default() })
    }

    fn drawer_size(&self, w: &World) -> (f32, f32) {
        let (_, cw, h) = self.layout(w);
        (cw, h)
    }

    fn draw_drawer(&mut self, w: &World, c: &Ctx, r: Rect) {
        let (ui, _, _) = self.layout(w);
        ui.draw(c, (r.x, r.y));
    }

    fn drawer_input(&mut self, w: &World, ev: &Input, r: Rect) -> bool {
        let (ui, _, _) = self.layout(w);
        let at = |x: f32, y: f32| ui.at(x - r.x, y - r.y);
        match *ev {
            Input::Move(x, y) => {
                let h = at(x, y);
                let changed = h != self.hover;
                self.hover = h;
                changed
            }
            Input::Leave => {
                self.hover = None;
                true
            }
            Input::Down(x, y, Button::Left) => {
                self.pressed = at(x, y);
                true
            }
            Input::Up(x, y, Button::Left) => {
                let p = self.pressed.take();
                if let Some(h) = p.filter(|p| at(x, y) == Some(*p)) {
                    self.click(h);
                }
                true
            }
            _ => false,
        }
    }

    fn drawer_keep_open(&self) -> bool {
        self.hovered_zone
    }

    fn drawer_cmd(&mut self) -> Option<DrawerCmd> {
        self.cmd.take()
    }

    fn drawer_state(&mut self, _w: &World, shown: bool, _pinned: bool) {
        self.shown = shown;
        if !shown {
            self.hover = None;
            self.pressed = None;
        }
    }

    fn second(&mut self, _w: &World) -> bool {
        // the timer runs while the drawer is closed too
        if let Some((done, next)) = self.pomo.tick() {
            let (title, msg) = pomodoro::announcement(&done, &next);
            crate::toasts::push(&title, &msg);
        }
        self.shown && (self.pomo.running || self.upd.checking)
    }
}
