// FrameDashboard (specs/FrameDashboard*.md): a 400 px zone in the middle of the top bar grows a four-tab dashboard
// (overview, media, performance, weather). The panel morphs to each tab's size; pages slide in 40 px and fade.

use std::sync::Arc;

use super::ui::{font, lh, Fit, Ui, RUBIK};

fn wid(g: &Gfx, s: &str, f: &Font) -> f32 {
    (super::ui::width(g, s, f) + 1.0).ceil()
}
use super::{DrawerCmd, Widget, World};
use crate::anim::{Easing, Tween};
use crate::gfx::*;
use crate::media::{Media, Repeat};
use crate::online::{claude, github, lyrics, weather};
use crate::perf::Perf;
use crate::scene::{Button, Input};
use super::textedit::TextEdit;

const ZONE: f32 = 400.0;
const SPATIAL: Easing = Easing::Bezier(0.38, 1.21, 0.22, 1.0);
const FADE_IN: Easing = Easing::Bezier(0.2, 0.0, 0.0, 1.0);
const GAP: f32 = 10.0;
const CARD_R: f32 = 18.0;
const TAB_H: f32 = 48.0;
const CHROME: f32 = TAB_H + 3.0 + 12.0;
const TABS: [(&str, &str); 4] = [("dashboard", "Dashboard"), ("music_note", "Media"), ("speed", "Performance"), ("partly_cloudy_day", "Weather")];
const LYRICS_DELAY: f64 = 0.35;
const RESYNC: f64 = 1.5;

#[derive(Clone, PartialEq, Debug)]
enum Hit {
    Tab(usize),
    Prev,
    PlayPause,
    Next,
    Shuffle,
    Repeat,
    Pin,
    Seek,
    Lyrics,
    Line(usize),
    EditPlace,
    Field,
    Place(usize),
    /// a GitHub contribution square: its tooltip text
    Day(String),
}

/// The GitHub card under the top row of the overview.
const GITHUB_H: f32 = 190.0;
const WEEKS: i64 = 53;

/// Drawing that the display list can't do.
enum Extra {
    Graph(Rect, Vec<f32>, f32),
    Visualizer(f32, f32),
    Lyrics(Rect),
    Rich(Rect, Vec<(String, Color)>, Font<'static>),
}

fn ic(size: f32) -> Font<'static> {
    Font::new(ICONS, 400, size)
}

fn centred(size: f32, weight: i32) -> Font<'static> {
    font(size, weight).align(Align::Center)
}

fn gib(b: u64) -> String {
    format!("{:.1}", b as f64 / 1073741824.0)
}

fn uptime_text(s: u64) -> String {
    let (d, h, m) = (s / 86400, s % 86400 / 3600, s % 3600 / 60);
    if d > 0 {
        format!("{d} d {h} h")
    } else if h > 0 {
        format!("{h} h {m} min")
    } else {
        format!("{m} min")
    }
}

fn time_text(sec: f64) -> String {
    let s = sec.max(0.0).floor() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

fn speed(bps: f64, per_s: bool) -> String {
    let units = ["B", "KB", "MB", "GB"];
    let (mut v, mut u) = (bps.max(0.0), 0);
    while v >= 1024.0 && u < 3 {
        v /= 1024.0;
        u += 1;
    }
    let n = if v < 10.0 && u > 0 { format!("{v:.1}") } else { format!("{v:.0}") };
    format!("{n} {}{}", units[u], if per_s { "/s" } else { "" })
}

fn picture(condition: &str) -> String {
    let f = match condition {
        "sunnyDay" => "sunny-day",
        "clearNight" => "clear-night",
        "cloudyDay" => "cloudy-day",
        "cloudyNight" => "cloudy-night",
        "foggyDay" | "foggyNight" => "foggy",
        "drizzleDay" | "drizzleNight" => "drizzle",
        "rainyDay" => "rainy-day",
        "rainyNight" => "rainy-night",
        "snowyDay" | "snowyNight" => "snowy",
        "thunderstormDay" | "thunderstormNight" => "thunderstorm",
        _ => "sunny-day",
    };
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    format!(r"{home}\.config\yasb\widgets\FrameWeather\icons\{f}.svg")
}

fn local_time() -> (u32, u32, u32) {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    (t.wHour as u32, t.wMinute as u32, t.wSecond as u32)
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn use24() -> bool {
    match super::settings::string("clock").as_deref() {
        Some("24h") => true,
        Some("12h") => false,
        _ => {
            let mut buf = [0u16; 64];
            let n = unsafe { windows::Win32::Globalization::GetLocaleInfoEx(windows::core::PCWSTR::null(), windows::Win32::Globalization::LOCALE_SSHORTTIME, Some(&mut buf)) };
            String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize]).contains('H')
        }
    }
}

/// The full path of a running program by its exe name (for the player's icon), cached.
fn exe_path(process: &str) -> Option<String> {
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    use windows::Win32::System::Threading::*;
    thread_local! {
        static CACHE: std::cell::RefCell<std::collections::HashMap<String, Option<String>>> = Default::default();
    }
    if process.is_empty() {
        return None;
    }
    let key = process.to_lowercase();
    if let Some(p) = CACHE.with(|c| c.borrow().get(&key).cloned()) {
        return p;
    }
    let found = unsafe {
        (|| -> Option<String> {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
            let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut ok = Process32FirstW(snap, &mut e).is_ok();
            let mut out = None;
            while ok {
                let n = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(0);
                if String::from_utf16_lossy(&e.szExeFile[..n]).to_lowercase() == key {
                    if let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, e.th32ProcessID) {
                        let mut buf = [0u16; 1024];
                        let mut len = buf.len() as u32;
                        if QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut len).is_ok() {
                            out = Some(String::from_utf16_lossy(&buf[..len as usize]));
                        }
                        let _ = windows::Win32::Foundation::CloseHandle(h);
                    }
                    break;
                }
                ok = Process32NextW(snap, &mut e).is_ok();
            }
            let _ = windows::Win32::Foundation::CloseHandle(snap);
            out
        })()
    };
    CACHE.with(|c| c.borrow_mut().insert(key, found.clone()));
    found
}

/// A line of lyrics as laid out: its top inside the column and its wrapped height.
struct LineBox {
    y: f32,
    h: f32,
    scale: Tween,
    opacity: Tween,
}

pub struct Dashboard {
    tab: usize,
    shown: bool,
    pinned: bool,
    zone: bool,
    cmd: Option<DrawerCmd>,
    indicator: Tween,
    slide: Tween,
    fade: Tween,
    gauges: [Tween; 3],
    rings: [Tween; 2],
    hover: Option<Hit>,
    pressed: Option<Hit>,
    seek_drag: Option<f32>,
    // data, refreshed in prepare()
    perf: Perf,
    media: Media,
    forecast: weather::Forecast,
    limits: (bool, Vec<claude::Limit>),
    github: github::Calendar,
    lyrics: (lyrics::State, Arc<Vec<lyrics::Line>>),
    places: Vec<weather::Place>,
    // the lyrics' playhead clock
    anchor_pos: f64,
    anchor_ms: u64,
    playhead: f64,
    last_title: String,
    last_playing: bool,
    last_report: (f64, u64),
    lyric_index: i32,
    boxes: Vec<LineBox>,
    boxes_for: usize,
    scroll: Tween,
    // weather place search
    editing: bool,
    field: TextEdit,
    last_query: String,
    use24: bool,
}

impl Dashboard {
    pub fn new() -> Dashboard {
        crate::media::start();
        Dashboard {
            tab: 0,
            shown: false,
            pinned: false,
            zone: false,
            cmd: None,
            indicator: Tween::new(0.0),
            slide: Tween::new(0.0),
            fade: Tween::new(1.0),
            gauges: [Tween::new(0.0), Tween::new(0.0), Tween::new(0.0)],
            rings: [Tween::new(0.0), Tween::new(0.0)],
            hover: None,
            pressed: None,
            seek_drag: None,
            perf: Perf::default(),
            media: Media::default(),
            forecast: weather::Forecast::default(),
            limits: (false, Vec::new()),
            github: github::Calendar::default(),
            lyrics: (lyrics::State::None, Arc::new(Vec::new())),
            places: Vec::new(),
            anchor_pos: 0.0,
            anchor_ms: 0,
            playhead: 0.0,
            last_title: String::new(),
            last_playing: false,
            last_report: (0.0, 0),
            lyric_index: -1,
            boxes: Vec::new(),
            boxes_for: 0,
            scroll: Tween::new(0.0),
            editing: false,
            field: TextEdit::new("", false),
            last_query: String::new(),
            use24: use24(),
        }
    }

    fn page_size(&self, w: &World, tab: usize) -> (f32, f32) {
        match tab {
            0 => (940.0, self.overview_row0(w) + GAP + GITHUB_H),
            1 => (916.0, 300.0),
            2 => (820.0, 375.0),
            _ => {
                let (now, days) = self.weather_heights();
                (820.0, now + if self.forecast.days.is_empty() { 0.0 } else { GAP + days })
            }
        }
    }

    fn overview_row0(&self, _w: &World) -> f32 {
        let time = lh(11.0) + 4.0 + lh(48.0) + 4.0 + lh(12.0).max(20.0) + 32.0;
        let mut claude = 28.0 + lh(16.0);
        if self.limits.1.is_empty() {
            claude += 6.0 + lh(11.0);
        }
        for l in &self.limits.1 {
            claude += 6.0 + lh(11.0) + 3.0 + 5.0 + if l.resets_at > 0 { 3.0 + lh(10.0) } else { 0.0 };
        }
        time.max(112.0).max(claude)
    }

    fn weather_heights(&self) -> (f32, f32) {
        let left = lh(46.0) + lh(14.0) + if self.forecast.ready { lh(12.0) } else { 0.0 };
        let right = if self.editing {
            let n = if self.field.text.chars().count() >= 2 { self.places.len() } else { 0 };
            lh(13.0) + 12.0 + if n > 0 { 10.0 + (n as f32 * 28.0).min(96.0) } else { 0.0 }
        } else {
            lh(12.0).max(18.0) + if self.forecast.ready { 10.0 + 30.0 } else { 0.0 }
        };
        let now = 84f32.max(left).max(right) + 36.0;
        let days = 28.0 + 16.0 + lh(11.0) + 2.0 + 32.0 + 2.0 + lh(12.0);
        (now, days)
    }

    fn set_tab(&mut self, i: usize) {
        if i == self.tab {
            return;
        }
        self.slide.jump(if i > self.tab { 40.0 } else { -40.0 });
        self.slide.set(0.0, 450.0, SPATIAL);
        self.fade.jump(0.0);
        self.fade.set(1.0, 220.0, FADE_IN);
        self.indicator.set(i as f32, 450.0, SPATIAL);
        self.tab = i;
        self.editing = false;
        self.field.blur();
    }

    // ------------------------------------------------------------ the playhead and lyrics

    fn estimate(&self) -> f64 {
        if self.media.playing {
            self.anchor_pos + ((crate::pomodoro::now_ms() as u64).saturating_sub(self.anchor_ms)) as f64 / 1000.0
        } else {
            self.anchor_pos
        }
    }

    fn anchor(&mut self, pos: f64) {
        self.anchor_pos = pos;
        self.anchor_ms = (crate::pomodoro::now_ms() as u64);
        self.playhead = pos;
    }

    fn sync_media(&mut self) {
        let (pos, at) = crate::media::position();
        let reported = if self.media.playing { pos + (crate::pomodoro::now_ms() as u64).saturating_sub(at) as f64 / 1000.0 } else { pos };
        let title = format!("{}|{}", self.media.artist, self.media.title);
        if title != self.last_title || self.media.playing != self.last_playing {
            self.last_title = title;
            self.last_playing = self.media.playing;
            self.anchor(reported);
        } else if (pos, at) != self.last_report && (!self.media.playing || (reported - self.estimate()).abs() > RESYNC) {
            self.anchor(reported);
        }
        self.last_report = (pos, at);
        if self.media.playing {
            self.playhead = self.estimate();
        }
    }

    /// Lays the lyric lines out (when the lyrics changed) and follows the current line.
    fn follow_lyrics(&mut self, w: &World) {
        let lines = self.lyrics.1.clone();
        let key = Arc::as_ptr(&lines) as usize;
        let col_w = 300.0 - 24.0;
        if key != self.boxes_for {
            self.boxes_for = key;
            let mut y = 0.0;
            self.boxes = lines
                .iter()
                .map(|l| {
                    let text = if l.text.is_empty() { "♪" } else { l.text.as_str() };
                    let h = unsafe { w.g.measure(text, &centred(16.0, 700).wrap(), col_w / 1.15).1.ceil() + 2.0 }.max(lh(16.0));
                    let b = LineBox { y, h, scale: Tween::new(1.0), opacity: Tween::new(1.0) };
                    y += h + 14.0;
                    b
                })
                .collect();
            self.lyric_index = -2;
            self.scroll.jump(-138.0);
        }
        let idx = lyrics::index(&lines, self.playhead - LYRICS_DELAY);
        if idx != self.lyric_index {
            self.lyric_index = idx;
            for (i, (b, l)) in self.boxes.iter_mut().zip(lines.iter()).enumerate() {
                let synced = l.time >= 0.0;
                let d = if synced && idx >= 0 { (i as i32 - idx).abs() } else { 0 };
                let (s, o) = if i as i32 == idx {
                    (1.15, 1.0)
                } else if d == 0 {
                    (1.0, 1.0)
                } else {
                    (0.9, (0.6 - (d - 1) as f32 * 0.15).max(0.15))
                };
                b.scale.set(s, 500.0, SPATIAL);
                b.opacity.set(o, 400.0, FADE_IN);
            }
            let view = 300.0 - 24.0;
            let total = self.boxes.last().map(|b| b.y + b.h).unwrap_or(0.0);
            let to = match self.boxes.get(idx.max(0) as usize).filter(|_| idx >= 0) {
                Some(b) => (b.y + b.h / 2.0 - view / 2.0).clamp(-view / 2.0, (total - view + view / 2.0).max(-view / 2.0)),
                None => -view / 2.0,
            };
            self.scroll.set(to, 650.0, SPATIAL);
        }
    }

    // ------------------------------------------------------------ layout

    /// The tab bar and the current page (page at (0, CHROME)); extras are in the same coordinates.
    fn layout(&self, w: &World) -> (Ui<Hit>, Ui<Hit>, Vec<Extra>, (f32, f32)) {
        let t = &w.theme;
        let (pw, ph) = self.page_size(w, self.tab);
        let mut ui = Ui::<Hit>::default();
        let tw = pw / 4.0;
        for (i, (glyph, label)) in TABS.iter().enumerate() {
            let r = Rect::new(i as f32 * tw, 0.0, tw, TAB_H);
            let tint = if i == self.tab { t.accent } else if self.hover == Some(Hit::Tab(i)) { t.text } else { t.text_secondary };
            let col_h = 22.0 + 2.0 + lh(12.0);
            let top = (TAB_H - col_h) / 2.0;
            ui.text(glyph, Rect::new(r.x, top, tw, 22.0), ic(18.0), tint);
            ui.text(label, Rect::new(r.x, top + 24.0, tw, lh(12.0)), centred(12.0, if i == self.tab { 600 } else { 400 }), tint);
            ui.hit(Hit::Tab(i), r);
        }
        ui.rrect(Rect::new(0.0, TAB_H + 2.0, pw, 1.0), 0.0, t.divider);
        let sw = tw * 0.4;
        ui.rrect(Rect::new(self.indicator.value() * tw + (tw - sw) / 2.0, TAB_H, sw, 3.0), 1.5, t.accent);
        let mut page = Ui::<Hit>::default();
        let mut extras = Vec::new();
        match self.tab {
            0 => self.overview(w, &mut page, &mut extras, pw, ph),
            1 => self.media_page(w, &mut page, &mut extras),
            2 => self.performance(w, &mut page, &mut extras),
            _ => self.weather_page(w, &mut page, pw),
        }
        (ui, page, extras, (pw, ph))
    }

    fn overview(&self, w: &World, ui: &mut Ui<Hit>, ex: &mut Vec<Extra>, _pw: f32, ph: f32) {
        let t = &w.theme;
        let row0 = self.overview_row0(w);
        let (c0, c1, c2, c3) = (0.0, 210.0, 520.0, 730.0);
        let y1 = row0 + GAP;
        // Top row: time, you, Claude; under it the GitHub year; media down the right.
        // you
        let r = Rect::new(c1, 0.0, 300.0, row0);
        ui.rrect(r, CARD_R, t.card);
        let av = Rect::new(r.x + 14.0, r.cy() - 42.0, 84.0, 84.0);
        let name = std::env::var("USERNAME").unwrap_or_default();
        let home = std::env::var("USERPROFILE").unwrap_or_default();
        match super::ui::load(&w.g, &format!(r"{home}\.config\yasb\widgets\FrameDashboard\avatar.jpg"), 192) {
            Some(img) => ui.image(img, av, 1.0, Fit::Cover, Some(12.0)),
            None => {
                ui.rrect(av, 12.0, t.accent);
                ui.text(&name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default(), av, centred(38.0, 700), t.text_on_accent);
            }
        }
        let tx = av.right() + 16.0;
        let col_h = lh(20.0) + 4.0 + lh(12.0) + 4.0 + 6.0 + 26.0;
        let mut y = r.cy() - col_h / 2.0;
        ui.text(&name, Rect::new(tx, y, r.right() - 14.0 - tx, lh(20.0)), font(20.0, 700), t.text);
        y += lh(20.0) + 4.0;
        ui.text("me think, claude do", Rect::new(tx, y, r.right() - 14.0 - tx, lh(12.0)), font(12.0, 400), t.text_secondary);
        y += lh(12.0) + 4.0 + 6.0;
        let up = format!("up {}", uptime_text(crate::perf::uptime()));
        let pw = 15.0 + 6.0 + wid(&w.g, &up, &font(12.0, 600)) + 20.0;
        ui.rrect(Rect::new(tx, y, pw, 26.0), 13.0, alpha(t.accent, 0.14));
        ui.text("schedule", Rect::new(tx + 10.0, y, 15.0, 26.0), ic(15.0), t.accent);
        ui.text(&up, Rect::new(tx + 31.0, y, pw - 41.0, 26.0), font(12.0, 600), t.text);
        // claude
        let r = Rect::new(c2, 0.0, 200.0, row0);
        ui.rrect(r, CARD_R, t.card);
        let inner = r.w - 28.0;
        let mut col_h = lh(16.0);
        if self.limits.1.is_empty() {
            col_h += 6.0 + lh(11.0);
        }
        for l in &self.limits.1 {
            col_h += 6.0 + lh(11.0) + 8.0 + if l.resets_at > 0 { 3.0 + lh(10.0) } else { 0.0 };
        }
        let mut y = r.cy() - col_h / 2.0;
        let x = r.x + 14.0;
        ui.text("auto_awesome", Rect::new(x, y, 16.0, lh(16.0)), ic(16.0), t.accent);
        ui.text("Claude", Rect::new(x + 22.0, y, inner - 22.0, lh(16.0)), font(13.0, 600), t.text);
        y += lh(16.0);
        if self.limits.1.is_empty() {
            y += 6.0;
            ui.text(if self.limits.0 { "Reading…" } else { "No usage yet" }, Rect::new(x, y, inner, lh(11.0)), font(11.0, 400), t.text_tertiary);
        }
        for l in &self.limits.1 {
            y += 6.0;
            let pct = format!("{}%", l.percent.round() as i32);
            let pwid = wid(&w.g, &pct, &font(11.0, 600));
            ui.text(&l.name, Rect::new(x, y, inner - pwid - 4.0, lh(11.0)), font(11.0, 400), t.text_secondary);
            ui.text(&pct, Rect::new(x + inner - pwid, y, pwid, lh(11.0)), font(11.0, 600), t.text);
            y += lh(11.0) + 3.0;
            ui.rrect(Rect::new(x, y, inner, 5.0), 2.5, t.hover);
            let fw = inner * l.percent.clamp(0.0, 100.0) / 100.0;
            if fw > 0.0 {
                ui.rrect(Rect::new(x, y, fw, 5.0), 2.5, if l.percent >= 80.0 { t.critical } else { t.accent });
            }
            y += 5.0;
            if l.resets_at > 0 {
                y += 3.0;
                let mins = (l.resets_at.saturating_sub(now_ms()) / 60000) as u64;
                let left = if mins >= 1440 {
                    format!("{}d {}h", mins / 1440, mins % 1440 / 60)
                } else if mins >= 60 {
                    format!("{}h {}m", mins / 60, mins % 60)
                } else {
                    format!("{mins}m")
                };
                ui.text(&format!("Resets in {left}"), Rect::new(x, y, inner, lh(10.0)), font(10.0, 400), t.text_tertiary);
                y += lh(10.0);
            }
        }
        // time
        let r = Rect::new(c0, 0.0, 200.0, row0);
        ui.rrect(r, CARD_R, t.card);
        let (hh, mm, _) = local_time();
        let today = crate::dates::today();
        let col_h = lh(11.0) + 4.0 + lh(48.0) + 4.0 + lh(12.0).max(20.0);
        let mut y = r.cy() - col_h / 2.0;
        ui.text(&crate::dates::format(today, "dddd").to_uppercase(), Rect::new(r.x, y, r.w, lh(11.0)), centred(11.0, 600), t.text_tertiary);
        y += lh(11.0) + 4.0;
        let hours = if self.use24 { format!("{hh:02}") } else { format!("{}", if hh % 12 == 0 { 12 } else { hh % 12 }) };
        let mins = format!("{mm:02}");
        let (hw, cw, mw) = (wid(&w.g, &hours, &font(48.0, 600)), wid(&w.g, ":", &font(40.0, 600)), wid(&w.g, &mins, &font(48.0, 600)));
        let x = r.cx() - (hw + cw + mw) / 2.0;
        ui.text(&hours, Rect::new(x, y, hw, lh(48.0)), font(48.0, 600), t.accent);
        ui.text(":", Rect::new(x + hw, y - 4.0, cw, lh(48.0)), font(40.0, 600), t.text_tertiary);
        ui.text(&mins, Rect::new(x + hw + cw, y, mw, lh(48.0)), font(48.0, 600), t.text);
        y += lh(48.0) + 4.0;
        let date = crate::dates::format(today, "d MMM yyyy");
        let dw = wid(&w.g, &date, &font(12.0, 400));
        if self.use24 {
            ui.text(&date, Rect::new(r.cx() - dw / 2.0, y, dw, 20.0), font(12.0, 400), t.text_secondary);
        } else {
            let ap = if hh < 12 { "AM" } else { "PM" };
            let aw = wid(&w.g, ap, &font(11.0, 700)) + 14.0;
            let x = r.cx() - (aw + 8.0 + dw) / 2.0;
            ui.rrect(Rect::new(x, y, aw, 20.0), 10.0, alpha(t.accent, 0.18));
            ui.text(ap, Rect::new(x, y, aw, 20.0), centred(11.0, 700), t.accent);
            ui.text(&date, Rect::new(x + aw + 8.0, y, dw, 20.0), font(12.0, 400), t.text_secondary);
        }
        // GitHub contributions, the whole year
        let r = Rect::new(c0, y1, c3 - GAP - c0, ph - y1);
        ui.rrect(r, CARD_R, t.card);
        self.contributions(w, ui, r.inset(16.0));
        // media
        let r = Rect::new(c3, 0.0, 210.0, ph);
        ui.rrect(r, CARD_R, t.card);
        let inner = r.inset(18.0);
        let m = &self.media;
        let (cx, cy) = (inner.cx(), inner.y + 66.0);
        ui.arc(cx, cy, 64.0, 0.0, 359.99, t.hover, 4.0);
        if m.duration > 0.0 {
            ui.arc(cx, cy, 64.0, -90.0, 360.0 * (self.playhead / m.duration).clamp(0.0, 1.0) as f32, t.accent, 4.0);
        }
        self.cover(w, ui, Rect::new(cx - 56.0, cy - 56.0, 112.0, 112.0), 224, t.hover, 36.0);
        let mut y = inner.y + 132.0 + 8.0;
        let title = if m.available && !m.title.is_empty() { m.title.as_str() } else { "Nothing playing" };
        ui.text(title, Rect::new(inner.x, y, inner.w, lh(13.0)), centred(13.0, 600), t.text);
        y += lh(13.0) + 6.0;
        if m.available && !m.album.is_empty() {
            ui.text(&m.album, Rect::new(inner.x, y, inner.w, lh(12.0)), centred(12.0, 400), t.text_secondary);
            y += lh(12.0) + 6.0;
        }
        if m.available {
            ui.text(&m.artist, Rect::new(inner.x, y, inner.w, lh(12.0)), centred(12.0, 400), t.accent);
            y += lh(12.0) + 6.0;
            if m.duration > 0.0 {
                ui.text(&format!("{} / {}", time_text(self.playhead), time_text(m.duration)), Rect::new(inner.x, y, inner.w, lh(11.0)), centred(11.0, 400), t.text_tertiary);
            }
            // controls at the bottom
            let by = inner.bottom() - 32.0;
            let ws = [26.0, 32.0, 26.0];
            let total = ws.iter().sum::<f32>() + 28.0;
            let mut x = inner.cx() - total / 2.0;
            for (k, (hit, glyph, size, on)) in [
                (Hit::Prev, "skip_previous", 18.0, m.can_previous),
                (Hit::PlayPause, if m.playing { "pause" } else { "play_arrow" }, 24.0, m.can_play_pause),
                (Hit::Next, "skip_next", 18.0, m.can_next),
            ]
            .into_iter()
            .enumerate()
            {
                let b = Rect::new(x, by, ws[k], 32.0);
                let col = if k == 1 { t.accent } else if on { t.text } else { t.text_tertiary };
                ui.text(glyph, b, ic(size), col);
                if on {
                    ui.hit(hit, b);
                }
                x += ws[k] + 14.0;
            }
        }
        let _ = ex;
    }

    fn cover(&self, w: &World, ui: &mut Ui<Hit>, r: Rect, decode: u32, placeholder: Color, glyph: f32) {
        let t = &w.theme;
        let img = self.media.art.as_ref().filter(|_| self.media.available).and_then(|a| decode_bytes(&w.g, &format!("art{}", self.media.art_rev), a, decode));
        match img {
            Some(img) => ui.image(img, r, 1.0, Fit::Cover, Some(r.w / 2.0)),
            None => {
                ui.circle(r.cx(), r.cy(), r.w / 2.0, placeholder);
                ui.text("music_note", r, ic(glyph), t.text_tertiary);
            }
        }
    }

    /// The GitHub contribution year: 53 week columns ending this week, shaded with the theme's accent by GitHub's
    /// level (0-4); hovering a square shows its count and date in the header.
    fn contributions(&self, w: &World, ui: &mut Ui<Hit>, r: Rect) {
        let t = &w.theme;
        let g = &self.github;
        let today = crate::dates::today();
        let fw = crate::dates::first_weekday();
        let shade = |level: u8| match level {
            0 => t.hover,
            1 => alpha(t.accent, 0.35),
            2 => alpha(t.accent, 0.55),
            3 => alpha(t.accent, 0.78),
            _ => t.accent,
        };
        // header: icon, title, @user ... hovered day or status
        let hh = lh(16.0);
        ui.text("commit", Rect::new(r.x, r.y, 18.0, hh), ic(18.0), t.accent);
        let title_w = wid(&w.g, "GitHub", &font(13.0, 600));
        ui.text("GitHub", Rect::new(r.x + 24.0, r.y, title_w, hh), font(13.0, 600), t.text);
        let user = if g.user.is_empty() { github::user() } else { g.user.clone() };
        ui.text(&format!("@{user}"), Rect::new(r.x + 24.0 + title_w + 8.0, r.y, 200.0, hh), font(11.0, 400), t.text_tertiary);
        let (status, scol) = match &self.hover {
            Some(Hit::Day(s)) => (s.clone(), t.text),
            _ if g.days.is_empty() && g.loading => ("Loading…".to_string(), t.text_tertiary),
            _ if g.days.is_empty() && g.failed => ("Couldn't reach GitHub".to_string(), t.text_tertiary),
            _ if g.failed => ("Offline: last saved copy".to_string(), t.text_tertiary),
            _ => (String::new(), t.text_tertiary),
        };
        let sw = wid(&w.g, &status, &font(11.0, 500));
        ui.text(&status, Rect::new(r.right() - sw, r.y, sw, hh), font(11.0, 500), scol);

        // grid geometry: day labels on the left, weeks right-aligned so this week sits at the edge
        let label_w = 30.0;
        let gap = 3.0;
        let months_y = r.y + hh + 10.0;
        let grid_y = months_y + lh(10.0) + 4.0;
        let footer_h = lh(11.0);
        let avail_h = r.bottom() - footer_h - 12.0 - grid_y;
        let pitch = ((r.w - label_w) / WEEKS as f32).min(avail_h / 7.0).floor();
        let cell = pitch - gap;
        let grid_w = pitch * WEEKS as f32 - gap;
        let gx = r.right() - grid_w;
        let this_week = today - ((crate::dates::weekday(today) + 7 - fw) % 7) as i64;
        let first = this_week - 7 * (WEEKS - 1);

        for row in [1u32, 3, 5] {
            let y = grid_y + row as f32 * pitch;
            ui.text(&crate::dates::day_short((fw + row) % 7), Rect::new(r.x, y - 2.0, label_w - 6.0, cell + 4.0), font(9.0, 400), t.text_tertiary);
        }

        // month names over the week where each month starts (not when the next one is too close)
        // (a week belongs to the month of its last day)
        let mut marks: Vec<(i64, String)> = Vec::new();
        let mut prev = 0u32;
        for col in 0..WEEKS {
            let end = first + col * 7 + 6;
            let (_, m, _) = crate::dates::civil(end);
            if col == 0 || m != prev {
                marks.push((col, crate::dates::format(end, "MMM")));
            }
            prev = m;
        }
        for (i, (col, name)) in marks.iter().enumerate() {
            if marks.get(i + 1).map(|n| n.0 - col < 3).unwrap_or(false) {
                continue;
            }
            ui.text(name, Rect::new(gx + *col as f32 * pitch, months_y, pitch * 4.0, lh(10.0)), font(10.0, 400), t.text_tertiary);
        }

        // squares
        let (mut total, mut run, mut longest) = (0u32, 0u32, 0u32);
        for col in 0..WEEKS {
            for row in 0..7 {
                let z = first + col * 7 + row;
                if z > today {
                    continue;
                }
                let day = g.days.get(&crate::dates::key(z)).copied();
                let (level, count) = day.map(|d| (d.level, d.count)).unwrap_or((0, 0));
                total += count;
                run = if count > 0 { run + 1 } else { 0 };
                longest = longest.max(run);
                let sq = Rect::new(gx + col as f32 * pitch, grid_y + row as f32 * pitch, cell, cell);
                ui.rrect(sq, 2.5, shade(level));
                if day.is_some() {
                    let date = crate::dates::format(z, "d MMM yyyy");
                    let tip = match count {
                        0 => format!("No contributions on {date}"),
                        1 => format!("1 contribution on {date}"),
                        n => format!("{n} contributions on {date}"),
                    };
                    let hovered = self.hover.as_ref() == Some(&Hit::Day(tip.clone()));
                    if hovered || z == today {
                        ui.stroke(sq, 2.5, if hovered { t.text } else { t.text_secondary }, 1.0);
                    }
                    ui.hit(Hit::Day(tip), Rect::new(sq.x - gap / 2.0, sq.y - gap / 2.0, pitch, pitch));
                }
            }
        }
        // the current streak counts today only once there is something today
        let mut streak = 0u32;
        let mut z = today;
        if g.days.get(&crate::dates::key(z)).map(|d| d.count).unwrap_or(0) == 0 {
            z -= 1;
        }
        while g.days.get(&crate::dates::key(z)).map(|d| d.count > 0).unwrap_or(false) {
            streak += 1;
            z -= 1;
        }

        // footer: totals on the left, legend on the right
        let fy = (grid_y + 7.0 * pitch - gap + 14.0).min(r.bottom() - footer_h);
        if !g.days.is_empty() {
            let days = |n: u32| if n == 1 { "1 day".to_string() } else { format!("{n} days") };
            let parts = [
                (format!("{total}"), t.text, 600),
                (format!(" contribution{} in the last year", if total == 1 { "" } else { "s" }), t.text_secondary, 400),
                ("   ·   streak ".to_string(), t.text_tertiary, 400),
                (days(streak), t.text, 600),
                ("   ·   longest ".to_string(), t.text_tertiary, 400),
                (days(longest), t.text, 600),
            ];
            let mut x = gx;
            for (s, c, weight) in parts {
                let sw = wid(&w.g, &s, &font(11.0, weight));
                ui.text(&s, Rect::new(x, fy, sw + 1.0, footer_h), font(11.0, weight), c);
                x += sw;
            }
        }
        let more_w = wid(&w.g, "More", &font(10.0, 400));
        let less_w = wid(&w.g, "Less", &font(10.0, 400));
        let mut x = r.right() - more_w;
        ui.text("More", Rect::new(x, fy, more_w + 1.0, footer_h), font(10.0, 400), t.text_tertiary);
        x -= 6.0 + 5.0 * pitch - gap;
        for lv in 0..5u8 {
            ui.rrect(Rect::new(x + lv as f32 * pitch, fy + (footer_h - cell) / 2.0, cell, cell), 2.5, shade(lv));
        }
        x -= 6.0 + less_w;
        ui.text("Less", Rect::new(x, fy, less_w + 1.0, footer_h), font(10.0, 400), t.text_tertiary);
    }

    fn media_page(&self, w: &World, ui: &mut Ui<Hit>, ex: &mut Vec<Extra>) {
        let t = &w.theme;
        let m = &self.media;
        // cover and visualizer
        let (cx, cy) = (130.0, 150.0);
        ex.push(Extra::Visualizer(cx, cy));
        self.cover(w, ui, Rect::new(cx - 88.0, cy - 88.0, 176.0, 176.0), 440, t.card, 56.0);
        // track column
        let x = 284.0;
        let cw = 300.0;
        let title = if m.available && !m.title.is_empty() { m.title.as_str() } else { "Nothing playing" };
        let title_h = unsafe { w.g.measure(title, &font(24.0, 700).wrap(), cw).1.ceil() + 2.0 }.min(lh(24.0) * 2.0 + 2.0).max(lh(24.0));
        let mut h = title_h;
        if m.available {
            h += 28.0 + 10.0 + 4.0 + 2.0 + lh(14.0) + 4.0;
            if !m.album.is_empty() {
                h += lh(12.0) + 4.0;
            }
        }
        h += 16.0 + 16.0 + 4.0 + lh(11.0) + 4.0 + 6.0 + 48.0;
        let mut y = (300.0 - h) / 2.0;
        if m.available {
            let name = if m.app_name.is_empty() { m.process.trim_end_matches(".exe").to_string() } else { m.app_name.clone() };
            let icon = exe_path(&m.process).and_then(|p| crate::apps::shell_icon(&w.g.wic, &p, 32));
            let pw = 16.0 + 6.0 + wid(&w.g, &name, &font(12.0, 400)) + 20.0;
            ui.rrect(Rect::new(x, y, pw, 28.0), 14.0, t.card);
            match icon {
                Some(img) => ui.image(img, Rect::new(x + 10.0, y + 6.0, 16.0, 16.0), 1.0, Fit::Stretch, None),
                None => ui.text("music_note", Rect::new(x + 10.0, y + 6.0, 16.0, 16.0), ic(16.0), t.text_secondary),
            }
            ui.text(&name, Rect::new(x + 32.0, y, pw - 42.0, 28.0), font(12.0, 400), t.text_secondary);
            let pinned = super::settings::bool("mediaPinned").unwrap_or(false);
            let label = if pinned { "Pinned" } else { "Pin" };
            let pinw = 15.0 + 4.0 + wid(&w.g, label, &font(12.0, 600)) + 20.0;
            let pr = Rect::new(x + cw - pinw, y, pinw, 28.0);
            ui.rrect(pr, 14.0, if pinned { t.accent } else if self.hover == Some(Hit::Pin) { t.hover } else { t.card });
            let fg = if pinned { t.text_on_accent } else { t.text_secondary };
            ui.text("push_pin", Rect::new(pr.x + 10.0, y, 15.0, 28.0), ic(15.0), fg);
            ui.text(label, Rect::new(pr.x + 29.0, y, pinw - 39.0, 28.0), font(12.0, 600), fg);
            ui.hit(Hit::Pin, pr);
            y += 28.0 + 10.0 + 4.0;
        }
        ui.text(title, Rect::new(x, y, cw, title_h), font(24.0, 700).wrap(), t.text);
        y += title_h + 4.0;
        if m.available {
            ui.text(&m.artist, Rect::new(x, y + 2.0, cw, lh(14.0)), font(14.0, 600), t.accent);
            y += 2.0 + lh(14.0) + 4.0;
            if !m.album.is_empty() {
                ui.text(&m.album, Rect::new(x, y, cw, lh(12.0)), font(12.0, 400), t.text_secondary);
                y += lh(12.0) + 4.0;
            }
        }
        // seek
        y += 16.0;
        let can_seek = m.available && m.can_seek && m.duration > 0.0;
        let frac = self.seek_drag.unwrap_or(if m.duration > 0.0 { (self.playhead / m.duration).clamp(0.0, 1.0) as f32 } else { 0.0 });
        let sr = Rect::new(x, y, cw, 16.0);
        ui.rrect(Rect::new(x, sr.cy() - 2.0, cw, 4.0), 2.0, t.hover);
        if frac > 0.0 {
            ui.rrect(Rect::new(x, sr.cy() - 2.0, cw * frac, 4.0), 2.0, t.accent);
        }
        if can_seek {
            ui.circle(x + (cw - 12.0) * frac + 6.0, sr.cy(), 6.0, t.accent);
            ui.hit(Hit::Seek, sr);
        }
        y += 16.0 + 4.0;
        ui.text(&time_text(frac as f64 * m.duration), Rect::new(x, y, cw / 2.0, lh(11.0)), font(11.0, 400), t.text_tertiary);
        ui.text(&time_text(m.duration), Rect::new(x + cw / 2.0, y, cw / 2.0, lh(11.0)), font(11.0, 400).align(Align::End), t.text_tertiary);
        y += lh(11.0) + 4.0 + 6.0;
        // controls
        let ws = [23.0, 26.0, 48.0, 26.0, 23.0];
        let total = ws.iter().sum::<f32>() + 4.0 * 18.0;
        let mut bx = x + (cw - total) / 2.0;
        let on = m.available;
        let dim = |e: bool| if e { t.text } else { t.text_tertiary };
        let items: [(Hit, &str, f32, Color, bool); 5] = [
            (Hit::Shuffle, "shuffle", 15.0, if m.shuffle { t.accent } else if on && m.can_shuffle { t.text_secondary } else { t.text_tertiary }, on && m.can_shuffle),
            (Hit::Prev, "skip_previous", 18.0, dim(on && m.can_previous), on && m.can_previous),
            (Hit::PlayPause, if m.playing { "pause" } else { "play_arrow" }, 20.0, t.text_on_accent, on && m.can_play_pause),
            (Hit::Next, "skip_next", 18.0, dim(on && m.can_next), on && m.can_next),
            (
                Hit::Repeat,
                if m.repeat == Repeat::Track { "repeat_one" } else { "repeat" },
                15.0,
                if m.repeat != Repeat::None { t.accent } else if on && m.can_repeat { t.text_secondary } else { t.text_tertiary },
                on && m.can_repeat,
            ),
        ];
        for (k, (hit, glyph, size, col, enabled)) in items.into_iter().enumerate() {
            let b = Rect::new(bx, y, ws[k], 48.0);
            if k == 2 {
                ui.circle(b.cx(), b.cy(), 24.0, alpha(t.accent, if m.can_play_pause { 1.0 } else { 0.5 }));
            }
            ui.text(glyph, b, ic(size), col);
            if enabled {
                ui.hit(hit, b);
            }
            bx += ws[k] + 18.0;
        }
        // lyrics
        let lr = Rect::new(616.0, 0.0, 300.0, 300.0);
        ui.rrect(lr, CARD_R, t.card);
        ui.hit(Hit::Lyrics, lr);
        if self.lyrics.0 == lyrics::State::Ready && !self.lyrics.1.is_empty() {
            ex.push(Extra::Lyrics(lr));
            for (i, b) in self.boxes.iter().enumerate() {
                let top = lr.y + 12.0 + b.y - self.scroll.value();
                if top + b.h > lr.y && top < lr.bottom() && self.lyrics.1[i].time >= 0.0 && m.can_seek {
                    ui.hit(Hit::Line(i), Rect::new(lr.x + 12.0, top.max(lr.y), 276.0, b.h));
                }
            }
        } else {
            let msg = match self.lyrics.0 {
                lyrics::State::Loading => "Looking for lyrics…",
                _ if m.available => "No lyrics found",
                _ => "Nothing playing",
            };
            ui.text(msg, lr, centred(12.0, 400), t.text_tertiary);
        }
    }

    fn performance(&self, w: &World, ui: &mut Ui<Hit>, ex: &mut Vec<Extra>) {
        let t = &w.theme;
        let p = &self.perf;
        let chip_h = 159.0;
        let ghz = p.cpu_mhz / 1000.0;
        let cpu_details = format!("{ghz:.2} GHz · {} cores / {} threads", p.cores_physical, p.cores_total);
        let gpu_details = format!("{} / {} GB video memory", gib(p.vram_used), gib(p.vram_total));
        for (k, (glyph, title, sub, value, temp, details, hist)) in [
            ("memory", "CPU", p.cpu_name.trim().to_string(), p.cpu, p.cpu_temp, cpu_details, &p.cpu_hist),
            ("developer_board", "GPU", p.gpu_name.clone(), p.gpu, p.gpu_temp, gpu_details, &p.gpu_hist),
        ]
        .into_iter()
        .enumerate()
        {
            let r = Rect::new(k as f32 * 310.0, 0.0, 300.0, chip_h);
            ui.rrect(r, CARD_R, t.card);
            let i = r.inset(16.0);
            ui.rrect(Rect::new(i.x, i.y, 34.0, 34.0), 11.0, alpha(t.accent, 0.14));
            ui.text(glyph, Rect::new(i.x, i.y, 34.0, 34.0), ic(19.0), t.accent);
            let val = format!("{}%", value.round() as i32);
            let bw = (wid(&w.g, &val, &font(22.0, 700)) + 24.0).max(72.0);
            let br = Rect::new(i.right() - bw, i.y, bw, 54.0);
            ui.rrect(br, 18.0, alpha(t.accent, 0.14));
            let bh = lh(9.0) + lh(22.0) - 2.0;
            ui.text("USAGE", Rect::new(br.x, br.cy() - bh / 2.0, bw, lh(9.0)), centred(9.0, 600), t.text_tertiary);
            ui.text(&val, Rect::new(br.x, br.cy() - bh / 2.0 + lh(9.0) - 2.0, bw, lh(22.0)), centred(22.0, 700), t.text);
            let tx = i.x + 44.0;
            ui.text(title, Rect::new(tx, i.y, br.x - 10.0 - tx, lh(15.0)), font(15.0, 700), t.text);
            if !sub.is_empty() {
                ui.text(&sub, Rect::new(tx, i.y + lh(15.0), br.x - 10.0 - tx, lh(11.0)), font(11.0, 400), t.text_tertiary);
            }
            let y = i.y + 54.0 + 12.0;
            ui.text(if temp > 0.0 { "device_thermostat" } else { "info" }, Rect::new(i.x, y, 15.0, 16.0), ic(15.0), t.text_tertiary);
            if temp > 0.0 {
                let s = format!("{} °C", temp.round() as i32);
                let sw = wid(&w.g, &s, &font(12.0, 400));
                ui.text(&s, Rect::new(i.x + 23.0, y, sw, 16.0), font(12.0, 400), t.text_secondary);
                let bx = i.x + 23.0 + sw + 8.0;
                ui.rrect(Rect::new(bx, y + 6.0, i.right() - bx, 4.0), 2.0, t.hover);
                ui.rrect(Rect::new(bx, y + 6.0, (i.right() - bx) * (temp / 100.0).min(1.0), 4.0), 2.0, if temp >= 85.0 { t.critical } else { t.accent });
            } else {
                ui.text(&details, Rect::new(i.x + 23.0, y, i.right() - i.x - 23.0, 16.0), font(12.0, 400), t.text_secondary);
            }
            if hist.len() > 1 {
                ex.push(Extra::Graph(Rect::new(i.x, i.bottom() - 34.0, i.w, 34.0), hist.clone(), 100.0));
            }
        }
        // rings
        let y1 = chip_h + GAP;
        let disk = p.disk_used + p.disk_free;
        let disk_amounts = if disk > 0 { format!("{} / {} GB", (p.disk_used as f64 / 1073741824.0).round(), (disk as f64 / 1073741824.0).round()) } else { "Reading…".into() };
        for (k, (r, glyph, title, v, amounts)) in [
            (Rect::new(620.0, 0.0, 200.0, 375.0), "memory_alt", "Memory", p.mem_percent, format!("{} / {} GB", gib(p.mem_used), gib(p.mem_total))),
            (Rect::new(0.0, y1, 300.0, 375.0 - y1), "hard_drive", "Storage", if disk > 0 { 100.0 * p.disk_used as f32 / disk as f32 } else { 0.0 }, disk_amounts),
        ]
        .into_iter()
        .enumerate()
        {
            ui.rrect(r, CARD_R, t.card);
            let i = r.inset(16.0);
            ui.text(glyph, Rect::new(i.x, i.y, 18.0, lh(15.0)), ic(18.0), t.accent);
            ui.text(title, Rect::new(i.x + 26.0, i.y, i.w - 26.0, lh(15.0)), font(15.0, 700), t.text);
            let holder = Rect::new(i.x, i.y + lh(15.0) + 10.0, i.w, i.h - lh(15.0) - 20.0 - lh(12.0));
            let size = holder.w.min(holder.h).min(140.0);
            let (cx, cy) = (holder.cx(), holder.cy());
            let rad = size / 2.0 - 6.0;
            ui.arc(cx, cy, rad, 135.0, 270.0, t.hover, 9.0);
            ui.arc(cx, cy, rad, 135.0, 270.0 * self.rings[k].value().clamp(0.003, 1.0), t.accent, 9.0);
            let ch = lh(26.0) + lh(11.0) - 2.0;
            ui.text(&format!("{}%", v.round() as i32), Rect::new(cx - 50.0, cy - ch / 2.0, 100.0, lh(26.0)), centred(26.0, 700), t.text);
            ui.text("Used", Rect::new(cx - 50.0, cy - ch / 2.0 + lh(26.0) - 2.0, 100.0, lh(11.0)), centred(11.0, 400), t.text_tertiary);
            ui.text(&amounts, Rect::new(i.x, i.bottom() - lh(12.0), i.w, lh(12.0)), centred(12.0, 600), t.text_secondary);
        }
        // network
        let r = Rect::new(310.0, y1, 300.0, 375.0 - y1);
        ui.rrect(r, CARD_R, t.card);
        let i = r.inset(16.0);
        ui.text("swap_vert", Rect::new(i.x, i.y, 18.0, lh(15.0)), ic(18.0), t.accent);
        ui.text("Network", Rect::new(i.x + 26.0, i.y, i.w - 26.0, lh(15.0)), font(15.0, 700), t.text);
        let rows_h = 3.0 * 16.0 + 2.0 * 8.0;
        let gtop = i.y + lh(15.0) + 8.0;
        let gh = i.bottom() - rows_h - 8.0 - gtop;
        if p.down_hist.len() > 1 {
            let max = p.down_hist.iter().chain(p.up_hist.iter()).fold(1024f32, |a, &b| a.max(b));
            ex.push(Extra::Graph(Rect::new(i.x, gtop, i.w, gh.max(40.0)), p.down_hist.clone(), max));
        }
        let session = format!("↓ {}   ↑ {}", speed(p.session_down as f64, false), speed(p.session_up as f64, false));
        for (k, (glyph, name, value)) in
            [("download", "Download", speed(p.down, true)), ("upload", "Upload", speed(p.up, true)), ("sync_alt", "This session", session)].into_iter().enumerate()
        {
            let y = i.bottom() - rows_h + k as f32 * 24.0;
            ui.text(glyph, Rect::new(i.x, y, 15.0, 16.0), ic(15.0), t.text_tertiary);
            let vw = wid(&w.g, &value, &font(12.0, 700));
            ui.text(name, Rect::new(i.x + 23.0, y, i.w - 23.0 - vw - 8.0, 16.0), font(12.0, 400), t.text_secondary);
            ui.text(&value, Rect::new(i.right() - vw, y, vw, 16.0), font(12.0, 700), t.text);
        }
    }

    fn weather_page(&self, w: &World, ui: &mut Ui<Hit>, pw: f32) {
        let t = &w.theme;
        let f = &self.forecast;
        let (now_h, days_h) = self.weather_heights();
        let r = Rect::new(0.0, 0.0, pw, now_h);
        ui.rrect(r, CARD_R, t.card);
        let i = r.inset(18.0);
        ui.svg(&picture(&f.condition), Rect::new(i.x, i.cy() - 42.0, 84.0, 84.0));
        let left_h = lh(46.0) + lh(14.0) + if f.ready { lh(12.0) } else { 0.0 };
        let x = i.x + 84.0 + 18.0;
        let mut y = i.cy() - left_h / 2.0;
        ui.text(if f.ready { &f.temp } else { "--" }, Rect::new(x, y, 220.0, lh(46.0)), font(46.0, 700), t.text);
        y += lh(46.0);
        let cond = if f.condition_text.is_empty() { "No weather" } else { f.condition_text.as_str() };
        ui.text(cond, Rect::new(x, y, 220.0, lh(14.0)), font(14.0, 600), t.text);
        y += lh(14.0);
        if f.ready {
            ui.text(&format!("Feels {} · H {} · L {}", f.feels, f.max_temp, f.min_temp), Rect::new(x, y, 220.0, lh(12.0)), font(12.0, 400), t.text_tertiary);
        }
        // the right column
        let right = i.right();
        if self.editing {
            let fh = lh(13.0) + 12.0;
            let n = if self.field.text.chars().count() >= 2 { self.places.len() } else { 0 };
            let col_h = fh + if n > 0 { 10.0 + (n as f32 * 28.0).min(96.0) } else { 0.0 };
            let y = i.cy() - col_h / 2.0;
            let fr = Rect::new(right - 260.0, y, 260.0, fh);
            ui.rrect(fr, fh / 2.0, t.hover);
            ui.hit(Hit::Field, fr);
            let ly = y + fh + 10.0;
            ui.push_clip(Rect::new(right - 260.0, ly, 260.0, (n as f32 * 28.0).min(96.0)));
            for (k, p) in self.places.iter().enumerate().take(n) {
                let rr = Rect::new(right - 260.0, ly + k as f32 * 28.0, 260.0, 28.0);
                if self.hover == Some(Hit::Place(k)) {
                    ui.rrect(rr, 8.0, t.hover);
                }
                ui.text(&format!("{} · {}", p.name, p.region), Rect::new(rr.x + 12.0, rr.y, rr.w - 24.0, 28.0), font(12.0, 400), t.text);
                ui.hit(Hit::Place(k), rr);
            }
            ui.pop_clip();
        } else {
            let col_h = lh(12.0).max(18.0) + if f.ready { 40.0 } else { 0.0 };
            let y = i.cy() - col_h / 2.0;
            let place = if f.location.is_empty() { "Choose a place" } else { f.location.as_str() };
            let nw = wid(&w.g, place, &font(12.0, 600)).min(240.0);
            let ex = right - 14.0;
            ui.text("edit", Rect::new(ex, y, 14.0, 18.0), ic(14.0), if self.hover == Some(Hit::EditPlace) { t.text } else { t.text_tertiary });
            ui.hit(Hit::EditPlace, Rect::new(ex - 2.0, y - 2.0, 18.0, 22.0));
            ui.text(place, Rect::new(ex - 4.0 - nw, y, nw, 18.0), font(12.0, 600), t.text_secondary);
            ui.text("location_on", Rect::new(ex - 8.0 - nw - 15.0, y, 15.0, 18.0), ic(15.0), t.accent);
            if f.ready {
                let py = y + 18.0 + 10.0;
                let mut px = right;
                for (glyph, v) in [("umbrella", &f.rain_chance), ("air", &f.wind), ("humidity_percentage", &f.humidity)] {
                    let v = if v.is_empty() { "--" } else { v.as_str() };
                    let pwid = 15.0 + 6.0 + wid(&w.g, v, &font(12.0, 600)) + 22.0;
                    px -= pwid;
                    ui.rrect(Rect::new(px, py, pwid, 30.0), 15.0, alpha(t.accent, 0.14));
                    ui.text(glyph, Rect::new(px + 11.0, py, 15.0, 30.0), ic(15.0), t.accent);
                    ui.text(v, Rect::new(px + 32.0, py, pwid - 43.0, 30.0), font(12.0, 600), t.text);
                    px -= 8.0;
                }
            }
        }
        // days
        if !f.days.is_empty() {
            let r = Rect::new(0.0, now_h + GAP, pw, days_h);
            ui.rrect(r, CARD_R, t.card);
            let i = r.inset(14.0);
            let n = f.days.len() as f32;
            let cw = (i.w - 6.0 * (n - 1.0)) / n;
            for (k, d) in f.days.iter().enumerate() {
                let c = Rect::new(i.x + k as f32 * (cw + 6.0), i.y, cw, i.h);
                if k == 0 {
                    ui.rrect(c, 14.0, alpha(t.accent, 0.14));
                }
                let mut y = c.y + 8.0;
                let name = if k == 0 { "Today".to_string() } else { crate::dates::day_short(d.weekday) };
                ui.text(&name, Rect::new(c.x, y, cw, lh(11.0)), centred(11.0, 600), if k == 0 { t.accent } else { t.text_secondary });
                y += lh(11.0) + 2.0;
                ui.svg(&picture(&d.condition), Rect::new(c.cx() - 16.0, y, 32.0, 32.0));
                y += 34.0;
                ui.text(&format!("{}  {}", d.high, d.low), Rect::new(c.x, y, cw, lh(12.0)), centred(12.0, 600), t.text);
            }
        }
    }

    // ------------------------------------------------------------ custom drawing

    unsafe fn draw_extra(&self, w: &World, c: &Ctx, e: &Extra, o: (f32, f32)) {
        let t = &w.theme;
        match e {
            Extra::Graph(r, values, max) => graph(c, Rect::new(r.x + o.0, r.y + o.1, r.w, r.h), values, *max, t.accent),
            Extra::Visualizer(cx, cy) => {
                let (cx, cy) = (cx + o.0, cy + o.1);
                let lv = crate::levels::levels(64);
                for (i, l) in lv.iter().enumerate() {
                    let h = 4.0 + l.clamp(0.0, 1.0) * 36.0;
                    let a = (i as f32 * 360.0 / 64.0).to_radians();
                    let rot = windows::Foundation::Numerics::Matrix3x2 { M11: a.cos(), M12: a.sin(), M21: -a.sin(), M22: a.cos(), M31: 0.0, M32: 0.0 };
                    let m = mul(&mul(&translate(-cx, -cy), &rot), &translate(cx, cy));
                    let m = mul(&m, &self.current_transform(c));
                    c.rt.SetTransform(&m);
                    c.rrect(Rect::new(cx - 2.0, cy - 88.0 - 6.0 - h, 4.0, h), 2.0, alpha(t.accent, 0.75));
                }
                c.rt.SetTransform(&self.current_transform(c));
            }
            Extra::Lyrics(r) => self.draw_lyrics(w, c, Rect::new(r.x + o.0, r.y + o.1, r.w, r.h)),
            Extra::Rich(r, parts, f) => rich(c, Rect::new(r.x + o.0, r.y + o.1, r.w, r.h), parts, f),
        }
    }

    fn current_transform(&self, c: &Ctx) -> windows::Foundation::Numerics::Matrix3x2 {
        TRANSFORM.with(|m| m.get()).unwrap_or(c.base)
    }

    unsafe fn draw_lyrics(&self, w: &World, c: &Ctx, card: Rect) {
        let t = &w.theme;
        let lines = &self.lyrics.1;
        let at = self.playhead - LYRICS_DELAY;
        let base = self.current_transform(c);
        c.clip_rrect(card, CARD_R, || {
            let col = Rect::new(card.x + 12.0, card.y + 12.0, 276.0, 276.0);
            for (i, (b, l)) in self.boxes.iter().zip(lines.iter()).enumerate() {
                let top = col.y + b.y - self.scroll.value();
                if top + b.h * 1.2 < card.y || top - b.h * 0.2 > card.bottom() {
                    continue;
                }
                let lr = Rect::new(col.x + (col.w - col.w / 1.15) / 2.0, top, col.w / 1.15, b.h);
                let current = i as i32 == self.lyric_index;
                let text = if l.text.is_empty() { "♪".to_string() } else { l.text.clone() };
                let f = centred(16.0, if current { 700 } else { 500 }).wrap();
                let s = b.scale.value();
                let m = mul(&mul(&translate(-lr.cx(), -lr.cy()), &scale(s)), &translate(lr.cx(), lr.cy()));
                c.rt.SetTransform(&mul(&m, &base));
                // effects (synced lines within 3 of the current one): the current line glows in the accent, pulsing with the
                // bass; the others are blurred more the further they are
                let synced = l.time >= 0.0 && self.lyric_index >= 0;
                let d = if synced { (i as i32 - self.lyric_index).abs() } else { 0 };
                let (blur, glow) = if !synced || d > 3 {
                    (0.0, None)
                } else if current {
                    let lv = crate::levels::levels(64);
                    let beat = lv.iter().take(6).sum::<f32>() / 6.0;
                    (0.0, Some((alpha(t.accent, (0.2 + 0.5 * beat.clamp(0.0, 1.0)) * t.accent.a), 7.0 / 2.0)))
                } else {
                    ((d as f32 * 0.3).min(1.0) * 12.0 / 2.0, None)
                };
                c.with_opacity(b.opacity.value(), Rect::new(lr.x - 40.0, lr.y - 20.0, lr.w + 80.0, lr.h + 40.0), || with_effect(c, lr, blur, glow, |c| {
                    if current && l.time >= 0.0 {
                        let sung = lyrics::sung_chars(lines, i, at);
                        let chars: Vec<char> = text.chars().collect();
                        let n = (sung.floor() as usize).min(chars.len());
                        let dim = alpha(t.text, 0.3);
                        let mut parts = vec![(chars[..n].iter().collect::<String>(), t.accent)];
                        if n < chars.len() {
                            parts.push((chars[n].to_string(), mix(dim, t.accent, sung.fract())));
                            parts.push((chars[n + 1..].iter().collect(), dim));
                        }
                        rich(c, lr, &parts, &f);
                    } else {
                        let col = if l.time >= 0.0 && (i as i32) < self.lyric_index { t.text_tertiary } else { t.text_secondary };
                        c.text(&text, lr, &f, col);
                    }
                }));
                c.rt.SetTransform(&base);
            }
        });
    }
}

thread_local! {
    static TRANSFORM: std::cell::Cell<Option<windows::Foundation::Numerics::Matrix3x2>> = const { std::cell::Cell::new(None) };
}

/// HistoryGraph: a smoothed line with a fading fill.
unsafe fn graph(c: &Ctx, r: Rect, values: &[f32], max: f32, color: Color) {
    use windows::Win32::Graphics::Direct2D::Common::*;
    use windows::Win32::Graphics::Direct2D::*;
    let n = values.len();
    if n < 2 {
        return;
    }
    let pts: Vec<(f32, f32)> = values
        .iter()
        .enumerate()
        .map(|(i, v)| (r.x + i as f32 * r.w / (n - 1) as f32, r.y + 1.0 + (r.h - 2.0) * (1.0 - if max > 0.0 { (v / max).clamp(0.0, 1.0) } else { 0.0 })))
        .collect();
    let curve = |p: &Path| {
        for i in 0..n - 1 {
            let (p0, p1, p2, p3) = (pts[i.saturating_sub(1)], pts[i], pts[i + 1], pts[(i + 2).min(n - 1)]);
            let (lo, hi) = (p1.1.min(p2.1), p1.1.max(p2.1));
            let c1 = (p1.0 + (p2.0 - p0.0) * 0.2, (p1.1 + (p2.1 - p0.1) * 0.2).clamp(lo, hi));
            let c2 = (p2.0 - (p3.0 - p1.0) * 0.2, (p2.1 - (p3.1 - p1.1) * 0.2).clamp(lo, hi));
            p.cubic(c1.0, c1.1, c2.0, c2.1, p2.0, p2.1);
        }
    };
    // fill
    if let Ok(p) = Path::new(c.g, false) {
        p.begin(r.x, r.bottom());
        p.line(pts[0].0, pts[0].1);
        curve(&p);
        p.line(r.right(), r.bottom());
        p.close();
        if let Ok(geo) = p.done() {
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: alpha(color, 100.0 / 255.0 * color.a) },
                D2D1_GRADIENT_STOP { position: 1.0, color: alpha(color, 10.0 / 255.0 * color.a) },
            ];
            if let Ok(coll) = c.rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) {
                let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: pt(r.x, r.y), endPoint: pt(r.x, r.bottom()) };
                if let Ok(b) = c.rt.CreateLinearGradientBrush(&props, None, &coll) {
                    c.rt.FillGeometry(&geo, &b, None);
                }
            }
        }
    }
    // line
    if let Ok(geo) = c.g.d2d.CreatePathGeometry() {
        if let Ok(sink) = geo.Open() {
            sink.BeginFigure(pt(pts[0].0, pts[0].1), D2D1_FIGURE_BEGIN_HOLLOW);
            for i in 0..n - 1 {
                let (p0, p1, p2, p3) = (pts[i.saturating_sub(1)], pts[i], pts[i + 1], pts[(i + 2).min(n - 1)]);
                let (lo, hi) = (p1.1.min(p2.1), p1.1.max(p2.1));
                let c1 = (p1.0 + (p2.0 - p0.0) * 0.2, (p1.1 + (p2.1 - p0.1) * 0.2).clamp(lo, hi));
                let c2 = (p2.0 - (p3.0 - p1.0) * 0.2, (p2.1 - (p3.1 - p1.1) * 0.2).clamp(lo, hi));
                sink.AddBezier(&D2D1_BEZIER_SEGMENT { point1: pt(c1.0, c1.1), point2: pt(c2.0, c2.1), point3: pt(p2.0, p2.1) });
            }
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            if sink.Close().is_ok() {
                let props = D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_FLAT, endCap: D2D1_CAP_STYLE_FLAT, lineJoin: D2D1_LINE_JOIN_BEVEL, ..Default::default() };
                let style = c.g.d2d.CreateStrokeStyle(&props, None).ok();
                c.brush.SetColor(&color);
                c.rt.DrawGeometry(&geo, &c.brush, 2.0, style.as_ref());
            }
        }
    }
}

/// Draws `f` (drawing in the current coordinates, inside `r`) through Direct2D effects: Gaussian-blurred by `blur`
/// (standard deviation in local units), or sharp over a glow (a zero-offset shadow of `glow.0`'s colour and
/// deviation). It is drawn first into an off-screen bitmap the size of its blurred extent on screen.
unsafe fn with_effect(c: &Ctx, r: Rect, blur: f32, glow: Option<(Color, f32)>, f: impl Fn(&Ctx)) {
    use windows::core::Interface;
    use windows::Win32::Graphics::Direct2D::Common::*;
    use windows::Win32::Graphics::Direct2D::*;
    if blur <= 0.05 && glow.is_none() {
        f(c);
        return;
    }
    let mut m = windows::Foundation::Numerics::Matrix3x2::default();
    c.rt.GetTransform(&mut m);
    let k = (m.M11 * m.M11 + m.M12 * m.M12).sqrt().max(0.01);
    let sigma = blur.max(glow.map_or(0.0, |g| g.1));
    let pad = sigma * 3.0 + 2.0;
    let pts = [(r.x - pad, r.y - pad), (r.right() + pad, r.y - pad), (r.x - pad, r.bottom() + pad), (r.right() + pad, r.bottom() + pad)];
    let dev: Vec<(f32, f32)> = pts.iter().map(|(x, y)| (x * m.M11 + y * m.M21 + m.M31, x * m.M12 + y * m.M22 + m.M32)).collect();
    let x0 = dev.iter().map(|p| p.0).fold(f32::MAX, f32::min).floor();
    let y0 = dev.iter().map(|p| p.1).fold(f32::MAX, f32::min).floor();
    let x1 = dev.iter().map(|p| p.0).fold(f32::MIN, f32::max).ceil();
    let y1 = dev.iter().map(|p| p.1).fold(f32::MIN, f32::max).ceil();
    let (Ok(dc), true) = (c.rt.cast::<ID2D1DeviceContext>(), x1 > x0 && y1 > y0) else {
        f(c);
        return;
    };
    let size = D2D_SIZE_F { width: x1 - x0, height: y1 - y0 };
    let Ok(off) = c.rt.CreateCompatibleRenderTarget(Some(&size), None, None, D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS_NONE) else {
        f(c);
        return;
    };
    let Ok(off_rt) = off.cast::<ID2D1RenderTarget>() else { return };
    off.BeginDraw();
    off.Clear(Some(&rgba(0.0, 0.0, 0.0, 0.0)));
    if let Ok(oc) = Ctx::new(c.g, &off_rt, mul(&m, &translate(-x0, -y0))) {
        f(&oc);
    }
    if off.EndDraw(None, None).is_err() {
        return;
    }
    let Ok(bmp) = off.GetBitmap() else { return };
    let Ok(img) = bmp.cast::<ID2D1Image>() else { return };
    c.rt.SetTransform(&windows::Foundation::Numerics::Matrix3x2 { M11: 1.0, M22: 1.0, ..Default::default() });
    let at = pt(x0, y0);
    if let Some((col, s)) = glow {
        if let Ok(fx) = dc.CreateEffect(&CLSID_D2D1Shadow) {
            fx.SetInput(0, &img, true);
            let _ = fx.SetValue(D2D1_SHADOW_PROP_BLUR_STANDARD_DEVIATION.0 as u32, D2D1_PROPERTY_TYPE_FLOAT, &(s * k).to_le_bytes());
            let rgba4: Vec<u8> = [col.r, col.g, col.b, col.a].iter().flat_map(|v| v.to_le_bytes()).collect();
            let _ = fx.SetValue(D2D1_SHADOW_PROP_COLOR.0 as u32, D2D1_PROPERTY_TYPE_VECTOR4, &rgba4);
            if let Ok(o) = fx.cast::<ID2D1Image>() {
                dc.DrawImage(&o, Some(&at), None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
            }
        }
        dc.DrawImage(&img, Some(&at), None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
    } else if let Ok(fx) = dc.CreateEffect(&CLSID_D2D1GaussianBlur) {
        fx.SetInput(0, &img, true);
        let _ = fx.SetValue(D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32, D2D1_PROPERTY_TYPE_FLOAT, &(blur * k).to_le_bytes());
        if let Ok(o) = fx.cast::<ID2D1Image>() {
            dc.DrawImage(&o, Some(&at), None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
        }
    }
    c.rt.SetTransform(&m);
}

/// Text in several colours (one layout, coloured ranges).
unsafe fn rich(c: &Ctx, r: Rect, parts: &[(String, Color)], f: &Font) {
    use windows::Win32::Graphics::Direct2D::*;
    let text: String = parts.iter().map(|p| p.0.as_str()).collect();
    let wide: Vec<u16> = text.encode_utf16().collect();
    let Ok(format) = c.g.format(f) else { return };
    let Ok(layout) = c.g.dw.CreateTextLayout(&wide, &format, r.w, r.h) else { return };
    let mut at = 0u32;
    for (s, col) in parts {
        let n = s.encode_utf16().count() as u32;
        if n > 0 {
            if let Ok(b) = c.rt.CreateSolidColorBrush(col, None) {
                let _ = layout.SetDrawingEffect(&b, windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_RANGE { startPosition: at, length: n });
            }
        }
        at += n;
    }
    c.brush.SetColor(&parts.first().map(|p| p.1).unwrap_or_default());
    c.rt.DrawTextLayout(pt(r.x, r.y), &layout, &c.brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
}

impl Widget for Dashboard {
    fn prepare(&mut self, w: &World) {
        if !self.shown {
            return;
        }
        crate::perf::want();
        self.perf = crate::perf::get();
        self.media = crate::media::get();
        self.forecast = weather::get();
        self.limits = claude::get();
        if self.tab == 0 {
            self.github = github::get();
        }
        self.lyrics = lyrics::get();
        if self.editing {
            self.places = weather::results();
        }
        if self.tab == 1 {
            crate::levels::want(64);
        }
        if self.media.available {
            lyrics::request(&self.media.artist, &self.media.title, self.media.duration);
        }
        self.sync_media();
        self.follow_lyrics(w);
        for (k, v) in [self.perf.cpu, self.perf.mem_percent, self.perf.gpu].into_iter().enumerate() {
            let v = (v / 100.0).clamp(0.0, 1.0);
            if (self.gauges[k].target() - v).abs() > 0.001 {
                self.gauges[k].set(v, 400.0, FADE_IN);
            }
        }
        let disk = self.perf.disk_used + self.perf.disk_free;
        for (k, v) in [self.perf.mem_percent / 100.0, if disk > 0 { self.perf.disk_used as f32 / disk as f32 } else { 0.0 }].into_iter().enumerate() {
            if (self.rings[k].target() - v).abs() > 0.001 {
                self.rings[k].set(v.clamp(0.0, 1.0), 400.0, FADE_IN);
            }
        }
        if self.editing && self.field.text != self.last_query {
            self.last_query = self.field.text.clone();
            weather::search(&self.field.text);
        }
    }

    fn length(&self, _w: &World) -> f32 {
        ZONE
    }

    fn draw(&mut self, _w: &World, _c: &Ctx, _r: Rect) {}

    fn input(&mut self, _w: &World, ev: &Input, r: Rect) -> bool {
        let was = self.zone;
        match *ev {
            Input::Move(x, y) => self.zone = r.contains(x, y),
            Input::Leave => self.zone = false,
            _ => {}
        }
        if self.zone && !was {
            self.cmd = Some(DrawerCmd::Open(false));
        }
        false
    }

    fn drawer(&self) -> Option<crate::drawer::Spec> {
        Some(crate::drawer::Spec { morph: true, ..Default::default() })
    }

    fn drawer_size(&self, w: &World) -> (f32, f32) {
        let (pw, ph) = self.page_size(w, self.tab);
        (pw, CHROME + ph)
    }

    fn draw_drawer(&mut self, w: &World, c: &Ctx, r: Rect) {
        let (ui, page, extras, _) = self.layout(w);
        ui.draw(c, (r.x, r.y));
        let o = (r.x + self.slide.value(), r.y + CHROME);
        unsafe {
            let mut base = windows::Foundation::Numerics::Matrix3x2::default();
            c.rt.GetTransform(&mut base);
            TRANSFORM.with(|m| m.set(Some(base)));
            c.with_opacity(self.fade.value(), Rect::new(r.x - 60.0, r.y, r.w + 120.0, r.h + 40.0), || {
                page.draw(c, o);
                for e in &extras {
                    self.draw_extra(w, c, e, o);
                }
                if self.editing && self.tab == 3 {
                    if let Some(fr) = page.rect_of(Hit::Field) {
                        let fr = Rect::new(fr.x + o.0 + 12.0, fr.y + o.1, fr.w - 24.0, fr.h);
                        self.field.draw(c, fr, &Font::new(RUBIK, 400, 13.0), w.theme.text, w.theme.accent, ("Search a place", w.theme.text_tertiary));
                    }
                }
            });
            TRANSFORM.with(|m| m.set(None));
        }
    }

    fn drawer_input(&mut self, w: &World, ev: &Input, r: Rect) -> bool {
        let (ui, page, _, _) = self.layout(w);
        let po = (r.x + self.slide.value(), r.y + CHROME);
        let at = |x: f32, y: f32| ui.at(x - r.x, y - r.y).or_else(|| page.at(x - po.0, y - po.1));
        let seek_frac = |x: f32| page.rect_of(Hit::Seek).map(|s| ((x - po.0 - s.x) / s.w).clamp(0.0, 1.0));
        match *ev {
            Input::Move(x, y) => {
                if self.seek_drag.is_some() {
                    self.seek_drag = seek_frac(x);
                }
                if self.editing {
                    self.field.drag(x, y);
                }
                let h = at(x, y);
                let changed = h != self.hover;
                self.hover = h;
                changed || self.seek_drag.is_some()
            }
            Input::Leave => {
                self.hover = None;
                true
            }
            Input::Wheel(x, y, d) => {
                if at(x, y).is_some_and(|h| matches!(h, Hit::Lyrics | Hit::Line(_))) {
                    let total = self.boxes.last().map(|b| b.y + b.h).unwrap_or(0.0);
                    let v = (self.scroll.value() - d / 120.0 * 60.0).clamp(-138.0, (total - 276.0 + 138.0).max(-138.0));
                    self.scroll.jump(v);
                }
                true
            }
            Input::Down(x, y, Button::Left) => {
                let h = at(x, y);
                if self.editing && h != Some(Hit::Field) && !matches!(h, Some(Hit::Place(_))) {
                    self.editing = false;
                    self.field.blur();
                }
                if h == Some(Hit::Seek) {
                    self.seek_drag = seek_frac(x);
                }
                if h == Some(Hit::Field) {
                    self.field.press(x, y);
                }
                self.pressed = h;
                true
            }
            Input::Up(x, y, Button::Left) => {
                self.field.release();
                if let Some(f) = self.seek_drag.take() {
                    crate::media::seek(f as f64 * self.media.duration);
                    self.anchor(f as f64 * self.media.duration);
                    self.pressed = None;
                    return true;
                }
                let Some(p) = self.pressed.take() else { return true };
                if at(x, y) != Some(p.clone()) {
                    return true;
                }
                match p {
                    Hit::Tab(i) => self.set_tab(i),
                    Hit::Prev => crate::media::previous(),
                    Hit::PlayPause => crate::media::play_pause(),
                    Hit::Next => crate::media::next(),
                    Hit::Shuffle => crate::media::toggle_shuffle(),
                    Hit::Repeat => crate::media::cycle_repeat(),
                    Hit::Pin => {
                        let on = super::settings::bool("mediaPinned").unwrap_or(false);
                        super::settings::set("mediaPinned", serde_json::Value::Bool(!on));
                        super::island::set_pinned(!on);
                    }
                    Hit::Line(i) => {
                        if let Some(l) = self.lyrics.1.get(i) {
                            crate::media::seek(l.time);
                            self.anchor(l.time);
                        }
                    }
                    Hit::EditPlace => {
                        self.cmd = Some(DrawerCmd::Open(true));
                        self.editing = true;
                        self.field.set_text("");
                        self.field.focus();
                        self.last_query.clear();
                        self.places.clear();
                    }
                    Hit::Place(k) => {
                        weather::set_location(k);
                        self.editing = false;
                        self.field.blur();
                    }
                    _ => {}
                }
                true
            }
            Input::Key { vk: 0x1B, down: true } if self.editing => {
                self.editing = false;
                self.field.blur();
                true
            }
            Input::Key { .. } | Input::Char(_) if self.editing => {
                self.field.input(ev);
                true
            }
            _ => false,
        }
    }

    fn drawer_keep_open(&self) -> bool {
        self.zone
    }

    fn drawer_cmd(&mut self) -> Option<DrawerCmd> {
        self.cmd.take()
    }

    fn drawer_state(&mut self, _w: &World, shown: bool, pinned: bool) {
        if shown && !self.shown {
            claude::refresh();
            self.use24 = use24();
        }
        super::island::DASHBOARD_SHOWN.store(shown, std::sync::atomic::Ordering::Relaxed);
        self.shown = shown;
        self.pinned = pinned;
        crate::media::set_fast(shown);
        if !shown || !pinned {
            self.editing = false;
            self.field.blur();
        }
        if !shown {
            self.hover = None;
            self.seek_drag = None;
        }
    }

    fn second(&mut self, _w: &World) -> bool {
        self.shown
    }

    fn hotkeys(&self) -> Vec<(u32, String)> {
        match super::settings::string("dashboardHotkey") {
            Some(k) if !k.is_empty() => vec![(0, k)],
            _ => Vec::new(),
        }
    }

    fn hotkey(&mut self, _w: &World, _id: u32) {
        self.cmd = Some(DrawerCmd::Toggle);
    }

    fn animating(&self) -> bool {
        self.shown
            && (self.slide.running()
                || self.fade.running()
                || self.indicator.running()
                || self.gauges.iter().any(|g| g.running())
                || self.rings.iter().any(|g| g.running())
                || self.scroll.running()
                || self.editing
                || (self.tab == 1 && (self.media.playing || self.boxes.iter().any(|b| b.scale.running() || b.opacity.running())))
                || (self.tab == 0 && self.media.playing))
    }
}
