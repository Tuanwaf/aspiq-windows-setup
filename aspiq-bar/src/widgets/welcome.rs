// FrameWelcome (specs/FrameWelcome.md): an 880 x 600 card in the middle of the screen with the five-page guide
// (welcome, what it needs, settings, where things are, extras) or "What's new". Its Settings page is the theme's
// settings: every change is saved to settings.json at once. Opens from the bar menu, on the first start and after an
// update of the theme.

use std::path::PathBuf;
use std::time::Instant;

use super::textedit::TextEdit;
use super::ui::{font, lh, Fit, Ui, RUBIK};
use super::{Widget, World};
use crate::anim::{Easing, Tween};
use crate::gfx::*;
use crate::scene::{Button, Input};

const W: f32 = 880.0;
const H: f32 = 600.0;
const PAGES: [&str; 5] = ["Welcome", "What it needs", "Settings", "Where things are", "Extras"];
const OUT: Easing = Easing::OutCubic;

#[derive(Clone, PartialEq, Debug)]
enum Hit {
    Close,
    Next,
    Back,
    Dot(usize),
    Section(usize),
    Opt(usize, usize),
    Switch(usize),
    Copy(String),
    CheckAgain,
    Row(usize),
    Sensors,
    Place,
    PlaceResult(usize),
    ChooseFolder,
    ResetFolder,
    Hotkey(usize),
    Restore,
    Card,
}

fn wid(g: &Gfx, s: &str, f: &Font) -> f32 {
    (super::ui::width(g, s, f) + 1.0).ceil()
}

fn yasb() -> PathBuf {
    PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join(r".config\yasb")
}

fn ic(size: f32) -> Font<'static> {
    Font::new(ICONS, 400, size)
}

/// Text height when wrapped to `w`.
fn text_h(g: &Gfx, s: &str, f: &Font, w: f32) -> f32 {
    if s.is_empty() {
        return 0.0;
    }
    unsafe { g.measure(s, &f.clone().wrap(), w).1.ceil() + 2.0 }
}

fn on_path(exe: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(exe).exists()))
}

#[derive(Clone, Default)]
struct Checks {
    komorebi: bool,
    whkd: bool,
    glazewm: bool,
    leopardwm: bool,
    matugen: bool,
    wallpaper_engine: bool,
    pawnio: bool,
    sensors: bool,
    cpu_temp: bool,
    fonts: bool,
}

fn checks(g: &Gfx) -> Checks {
    let pf = PathBuf::from(std::env::var_os("ProgramFiles").unwrap_or_default());
    let home = PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default());
    let font = |name: &str| unsafe {
        let mut coll = None;
        if g.dw.GetSystemFontCollection(&mut coll, false).is_err() {
            return false;
        }
        let (mut i, mut found) = (0u32, windows::Win32::Foundation::BOOL(0));
        coll.is_some_and(|c| c.FindFamilyName(&windows::core::HSTRING::from(name), &mut i, &mut found).is_ok() && found.as_bool())
    };
    Checks {
        komorebi: on_path("komorebic.exe"),
        whkd: on_path("whkd.exe"),
        glazewm: on_path("glazewm.exe") || pf.join(r"glzr.io\GlazeWM\glazewm.exe").exists(),
        leopardwm: on_path("lwm.exe"),
        matugen: on_path("matugen.exe") || home.join(r".cargo\bin\matugen.exe").exists(),
        wallpaper_engine: PathBuf::from(crate::wallpapers::ENGINE).join("wallpaper64.exe").exists(),
        pawnio: pf.join(r"PawnIO\PawnIOLib.dll").exists(),
        sensors: pf.join(r"yasbelestia\sensors.ps1").exists(),
        cpu_temp: pf.join(r"yasbelestia\cpu-temp.ps1").exists(),
        fonts: font("Rubik") && font("Material Symbols Rounded"),
    }
}

/// (name, detail, ok, fix command)
fn requirements(c: &Checks) -> Vec<(&'static str, &'static str, bool, &'static str)> {
    let mut v = Vec::new();
    if c.komorebi || !(c.glazewm || c.leopardwm) {
        v.push(("komorebi", "Tiling and the workspaces; GlazeWM or LeopardWM work too", c.komorebi, "winget install LGUG2Z.komorebi"));
        if c.komorebi {
            v.push(("whkd", "komorebi's keys", c.whkd, "winget install LGUG2Z.whkd"));
        }
    } else if c.glazewm {
        v.push(("GlazeWM", "Tiling and the workspaces", true, ""));
    } else {
        v.push(("LeopardWM", "Tiling and the workspaces", true, ""));
    }
    v.push(("matugen", "Colours from the wallpaper", c.matugen, "cargo install matugen"));
    v
}

fn key_text(k: &str) -> String {
    if k.is_empty() {
        return "Off".into();
    }
    k.split('+')
        .map(|p| {
            let mut c = p.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join("+")
}

fn auto_hide() -> bool {
    unsafe {
        use windows::Win32::UI::Shell::*;
        let mut d = APPBARDATA { cbSize: std::mem::size_of::<APPBARDATA>() as u32, ..Default::default() };
        SHAppBarMessage(ABM_GETSTATE, &mut d) & 1 != 0
    }
}

fn set_auto_hide(on: bool) {
    unsafe {
        use windows::Win32::UI::Shell::*;
        let tray = windows::Win32::UI::WindowsAndMessaging::FindWindowW(windows::core::w!("Shell_TrayWnd"), None).unwrap_or_default();
        let mut d = APPBARDATA { cbSize: std::mem::size_of::<APPBARDATA>() as u32, hWnd: tray, lParam: windows::Win32::Foundation::LPARAM(if on { 1 } else { 2 }), ..Default::default() };
        SHAppBarMessage(ABM_SETSTATE, &mut d);
    }
}

/// Rewrites YASB's config.yaml: every bar's `screens` and `update_check`.
fn config_yaml() -> String {
    std::fs::read_to_string(yasb().join("config.yaml")).unwrap_or_default().replace("\r\n", "\n")
}

fn set_config_yaml(f: impl Fn(&str) -> String) {
    let path = yasb().join("config.yaml");
    let Ok(raw) = std::fs::read_to_string(&path) else { return };
    let crlf = raw.contains("\r\n");
    let mut out = f(&raw.replace("\r\n", "\n"));
    if crlf {
        out = out.replace('\n', "\r\n");
    }
    let _ = std::fs::write(&path, out);
}

fn every_screen() -> bool {
    config_yaml().contains("screens:\n      - \"*\"") || config_yaml().lines().zip(config_yaml().lines().skip(1)).any(|(a, b)| a.trim() == "screens:" && b.trim() == "- \"*\"")
}

fn set_screens(all: bool) {
    set_config_yaml(|s| {
        let lines: Vec<&str> = s.split('\n').collect();
        let mut out = Vec::new();
        for (i, l) in lines.iter().enumerate() {
            let prev_screens = i > 0 && lines[i - 1].trim() == "screens:";
            let t = l.trim();
            if prev_screens && (t == "- primary" || t == "- \"*\"") {
                let indent = &l[..l.len() - l.trim_start().len()];
                out.push(format!("{indent}- {}", if all { "\"*\"" } else { "primary" }));
            } else {
                out.push(l.to_string());
            }
        }
        out.join("\n")
    });
}

fn update_check() -> bool {
    config_yaml().lines().any(|l| l.trim_start().starts_with("update_check:") && l.contains("true") && !l.starts_with(' '))
}

fn set_update_check(on: bool) {
    set_config_yaml(|s| s.split('\n').map(|l| if l.starts_with("update_check:") { format!("update_check: {on}") } else { l.to_string() }).collect::<Vec<_>>().join("\n"));
}

fn pick_folder() -> Option<String> {
    unsafe {
        use windows::Win32::System::Com::*;
        use windows::Win32::UI::Shell::*;
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        d.SetOptions(d.GetOptions().ok()? | FOS_PICKFOLDERS).ok()?;
        let _ = d.SetTitle(windows::core::w!("Folder of wallpapers"));
        d.Show(None).ok()?;
        let item = d.GetResult().ok()?;
        let p = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}

// ---------------------------------------------------------------- settings model

#[derive(Clone)]
enum Ctl {
    Pills(&'static str, Vec<(&'static str, &'static str)>),
    Switch(&'static str),
    Place,
    Folder,
    Hotkey(&'static str),
    Komorebi,
    Screens,
    UpdateCheck,
    AutoHide,
}

struct Card {
    title: &'static str,
    desc: String,
    ctl: Ctl,
}

const SECTIONS: [(&str, &str, &str); 7] = [
    ("partly_cloudy_day", "Weather & time", "Place, units, clock"),
    ("grid_view", "Workspaces", "Pills, app bar"),
    ("wallpaper", "Wallpapers", "Where they come from"),
    ("palette", "Colours", "Scheme, dark or light"),
    ("dashboard", "Panels", "Launcher, pop-ups, recorder"),
    ("computer", "System", "Screens, updates, taskbar"),
    ("keyboard", "Shortcuts", "Launcher, wallpapers, session"),
];

const HOTKEYS: [(&str, &str, &str); 4] = [("launcherHotkey", "Launcher", "alt+space"), ("wallpapersHotkey", "Wallpapers", "alt+shift+u"), ("sessionHotkey", "Session menu", "alt+w"), ("dashboardHotkey", "Dashboard", "")];

fn cards(section: usize, c: &Checks, s: &serde_json::Value) -> Vec<Card> {
    let card = |title, desc: &str, ctl| Card { title, desc: desc.to_string(), ctl };
    let hk = |k: &str| key_text(s[k].as_str().unwrap_or(""));
    match section {
        0 => vec![
            card("Place", "For the weather on the dashboard and the bar.", Ctl::Place),
            card("Units", "", Ctl::Pills("units", vec![("metric", "Metric · °C, km/h"), ("imperial", "Imperial · °F, mph")])),
            card("Clock", "", Ctl::Pills("clock", vec![("auto", "As Windows"), ("24h", "24h"), ("12h", "12h")])),
        ],
        1 => vec![
            card("Window icons", "The active workspace's pill shows the icons of its windows.", Ctl::Switch("workspaceIcons")),
            card("Hide empty workspaces", "Only workspaces with windows, and the active one, get a pill.", Ctl::Switch("hideEmptyWorkspaces")),
            card("Virtual desktops", "While komorebi, GlazeWM or LeopardWM isn't running, the pills show Windows' virtual desktops; off shows nothing.", Ctl::Switch("virtualDesktops")),
            card("App bar", "Under the workspaces: the pinned apps and the open windows of the screen, one icon per app. Click to switch, middle-click for a new one, right-click for more.", Ctl::Switch("taskbar")),
        ],
        2 => {
            let mut opts = vec![("auto", "Automatic"), ("folders", "Pictures")];
            if c.wallpaper_engine {
                opts.push(("wallpaperengine", "Wallpaper Engine"));
            }
            let mut v = vec![card("Source", "Automatic uses Wallpaper Engine when it's installed, your pictures otherwise.", Ctl::Pills("wallpaperSource", opts))];
            if s["wallpaperSource"].as_str() != Some("wallpaperengine") {
                v.push(card("Folder", &format!("Where the picker ({}) finds pictures.", hk("wallpapersHotkey")), Ctl::Folder));
            }
            v
        }
        3 => vec![
            card(
                "Scheme",
                if c.matugen { "How the colours are drawn from your wallpaper." } else { "Needs matugen: cargo install matugen" },
                Ctl::Pills("scheme", vec![("scheme-smart", "Smart"), ("scheme-tonal-spot", "Tonal"), ("scheme-vibrant", "Vibrant"), ("scheme-expressive", "Expressive"), ("scheme-fidelity", "Fidelity"), ("scheme-monochrome", "Mono")]),
            ),
            card("Mode", "Dark or light colours.", Ctl::Pills("schemeMode", vec![("dark", "Dark"), ("light", "Light")])),
        ],
        4 => vec![
            card("Open the launcher on hover", &format!("Besides a click on the bottom edge's middle and {}.", hk("launcherHotkey")), Ctl::Switch("launcherOnHover")),
            card(
                "Notification pop-ups",
                "How long new notifications stay on the right edge. Off leaves them to Windows' own banners.",
                Ctl::Pills("toastTimeout", vec![("0", "Off"), ("4000", "Short"), ("6000", "Normal"), ("10000", "Long")]),
            ),
            card(
                "Screen recorder",
                if s["recorder"].as_str() == Some("obs") {
                    "Turn on OBS's WebSocket server in Tools > WebSocket Server Settings, and give its password here when authentication is on."
                } else {
                    "What the utilities panel's record button uses."
                },
                Ctl::Pills("recorder", vec![("nvidia", "NVIDIA · Alt+F9"), ("obs", "OBS Studio")]),
            ),
        ],
        5 => {
            let mut v = vec![
                card("Screens", "Where the frame is drawn.", Ctl::Screens),
                card("Check for YASB updates", "YASB tells you when a new version of itself is out. The theme's own updates show in the utilities panel", Ctl::UpdateCheck),
                card("Hide Windows' taskbar", "Recommended: the frame takes its place. Shown, it sits over the frame's bottom edge and hides the launcher's corner.", Ctl::AutoHide),
            ];
            if c.komorebi {
                v.push(card("Start with komorebi", "What the bar's komorebi buttons start, stop and reload with it: whkd for its keys, masir for focus following the mouse, komorebi's own bar.", Ctl::Komorebi));
            }
            v
        }
        _ => HOTKEYS.iter().map(|(k, name, _)| card(name, "", Ctl::Hotkey(k))).collect(),
    }
}

/// (key, action, zone, image)
const ROWS: [(&str, &str, &str, &str); 8] = [
    ("Top edge, middle", "Dashboard: overview, media, performance, weather", "top", "dashboard"),
    ("Top edge, right end", "Notes and tasks", "topRight", "notes"),
    ("Right edge, middle", "Volume and brightness", "right", "osd"),
    ("Right edge, bottom", "Utilities: toggles, updates, power mode, Pomodoro", "rightBottom", "utilities"),
    ("launcherHotkey", "Launcher, also a click on the bottom edge's middle", "bottom", "launcher"),
    ("wallpapersHotkey", "Wallpapers, on the screen under the pointer", "top", "wallpapers"),
    ("sessionHotkey", "Session menu", "right", "session"),
    ("Right-click a bar", "Bar menu, with this guide", "left", "menu"),
];

// ---------------------------------------------------------------- the widget

pub struct Welcome {
    visible: bool,
    changes: bool,
    changes_since: u64,
    page: usize,
    section: usize,
    shown: Tween,
    grow: Tween,
    page_in: Tween,
    page_from: f32,
    hover: Option<Hit>,
    pressed: Option<Hit>,
    checks: Option<Checks>,
    settings: serde_json::Value,
    scroll: f32,
    row: usize,
    row_at: Instant,
    zone_at: Instant,
    zone: usize,
    place: TextEdit,
    places: Vec<crate::online::weather::Place>,
    last_query: String,
    recording: Option<usize>,
    problem: Option<String>,
    started: Instant,
    auto_checked: bool,
    version: u64,
}

impl Welcome {
    pub fn new() -> Welcome {
        let version = std::fs::read_to_string(yasb().join("manifest.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(t.trim_start_matches('\u{feff}')).ok())
            .and_then(|v| v["version"].as_u64())
            .unwrap_or(0);
        Welcome {
            visible: false,
            changes: false,
            changes_since: 0,
            page: 0,
            section: 0,
            shown: Tween::new(0.0),
            grow: Tween::new(0.0),
            page_in: Tween::new(1.0),
            page_from: 0.0,
            hover: None,
            pressed: None,
            checks: None,
            settings: serde_json::Value::Null,
            scroll: 0.0,
            row: 0,
            row_at: Instant::now(),
            zone_at: Instant::now(),
            zone: 0,
            place: TextEdit::new("", false),
            places: Vec::new(),
            last_query: String::new(),
            recording: None,
            problem: None,
            started: Instant::now(),
            auto_checked: false,
            version,
        }
    }

    fn open(&mut self, w: &World, what: &str) {
        self.changes = what == "changes";
        self.page = if what == "settings" { 2 } else { PAGES.iter().position(|p| p.to_lowercase() == what).unwrap_or(0) };
        self.settings = super::settings::read();
        self.checks = Some(checks(&w.g));
        self.scroll = 0.0;
        self.visible = true;
        self.shown.jump(0.0);
        self.shown.set(1.0, 300.0, OUT);
        self.grow.jump(0.0);
        self.grow.set(1.0, 560.0, Easing::OutBack(1.1));
        self.page_in.jump(1.0);
        self.place_text();
    }

    fn close(&mut self) {
        self.visible = false;
        self.recording = None;
        super::settings::set("seenVersion", serde_json::json!(self.version));
        super::settings::set("resume", serde_json::json!(""));
    }

    fn go(&mut self, page: usize) {
        if page == self.page || self.changes {
            return;
        }
        self.page_from = if page > self.page { 28.0 } else { -28.0 };
        self.page = page;
        self.page_in.jump(0.0);
        self.page_in.set(1.0, 340.0, OUT);
        self.scroll = 0.0;
        self.grow.jump(0.0);
        self.grow.set(1.0, 560.0, Easing::OutBack(1.1));
        self.recording = None;
        if page == 1 {
            self.checks = None;
        }
    }

    fn place_text(&mut self) {
        let f = crate::online::weather::get();
        self.place.set_text(&f.location);
        self.place.blur();
        self.last_query = self.place.text.clone();
    }

    fn set(&mut self, key: &str, v: serde_json::Value) {
        super::settings::set(key, v);
        self.settings = super::settings::read();
        if key == "scheme" || key == "schemeMode" {
            crate::wallpapers::recolour(None);
        }
    }

    fn picture_zone(&self) -> &'static str {
        if self.page == 3 {
            ROWS[self.row].2
        } else {
            ["top", "rightBottom", "bottom", "topRight", "right"][self.zone % 5]
        }
    }

    // ------------------------------------------------------------ layout

    fn layout(&self, w: &World) -> Ui<Hit> {
        let t = &w.theme;
        let mut ui = Ui::default();
        ui.hit(Hit::Card, Rect::new(0.0, 0.0, W, H));
        let pic = Rect::new(12.0, 12.0, 340.0, H - 24.0);
        ui.rrect(pic, 20.0, t.card);
        let col = Rect::new(pic.right() + 32.0, 36.0, W - 12.0 - 24.0 - (pic.right() + 32.0), H - 72.0);
        let page = if self.changes { 5 } else { self.page };
        // picture panel
        self.picture(w, &mut ui, pic, page);
        // step label
        let mut top = col.y;
        if !self.changes {
            ui.text(&format!("Step {} of 5 · {}", self.page + 1, PAGES[self.page]), Rect::new(col.x, top, col.w, lh(12.0)), font(12.0, 600), t.accent);
            top += lh(12.0) + 16.0;
        }
        let footer_y = col.bottom() - 36.0;
        let area = Rect::new(col.x, top, col.w, footer_y - 16.0 - top);
        let slide = self.page_from * (1.0 - self.page_in.value());
        let mut pg = Ui::default();
        self.text_page(w, &mut pg, Rect::new(area.x + slide, area.y, area.w, area.h), page);
        ui.push_clip(Rect::new(area.x - 30.0, area.y, area.w + 60.0, area.h));
        ui.extend(pg);
        ui.pop_clip();
        // footer
        if !self.changes {
            let mut x = col.x;
            for i in 0..5 {
                let wd = if i == self.page { 22.0 } else { 8.0 };
                let c = if i == self.page { t.accent } else if i < self.page { alpha(t.accent, 0.45) } else { t.text_tertiary };
                ui.rrect(Rect::new(x, footer_y + 14.0, wd, 8.0), 4.0, c);
                ui.hit(Hit::Dot(i), Rect::new(x - 3.0, footer_y + 8.0, wd + 6.0, 20.0));
                x += wd + 6.0;
            }
        }
        let last = self.changes || self.page == 4;
        let (glyph, label) = if last { ("check", "Done") } else { ("arrow_forward", "Next") };
        let nw = self.pill(w, &mut ui, col.right(), footer_y, 36.0, Some(glyph), label, true, Hit::Next, true, t.card);
        if !self.changes && self.page > 0 {
            self.pill(w, &mut ui, col.right() - nw - 8.0, footer_y, 36.0, None, "Back", false, Hit::Back, true, t.card);
        }
        // close
        let cr = Rect::new(W - 18.0 - 20.0, 18.0, 20.0, 20.0);
        ui.text("close", cr, ic(20.0), if self.hover == Some(Hit::Close) { t.text } else { t.text_secondary });
        ui.hit(Hit::Close, cr.inset(-4.0));
        ui
    }

    /// A pill ending at `right` (its width is returned).
    #[allow(clippy::too_many_arguments)]
    fn pill(&self, w: &World, ui: &mut Ui<Hit>, right: f32, y: f32, h: f32, glyph: Option<&str>, label: &str, filled: bool, hit: Hit, enabled: bool, rest: Color) -> f32 {
        let pw = self.pill_w(w, glyph.is_some(), label);
        self.pill_at(w, ui, right - pw, y, h, glyph, label, filled, hit, enabled, rest);
        pw
    }

    fn pill_w(&self, w: &World, glyph: bool, label: &str) -> f32 {
        wid(&w.g, label, &font(13.0, 600)) + 28.0 + if glyph { 22.0 } else { 0.0 }
    }

    #[allow(clippy::too_many_arguments)]
    fn pill_at(&self, w: &World, ui: &mut Ui<Hit>, x: f32, y: f32, h: f32, glyph: Option<&str>, label: &str, filled: bool, hit: Hit, enabled: bool, rest: Color) -> f32 {
        let t = &w.theme;
        let pw = self.pill_w(w, glyph.is_some(), label);
        let r = Rect::new(x, y, pw, h);
        let a = if enabled { 1.0 } else { 0.5 };
        let bg = if filled { t.accent } else if enabled && self.hover.as_ref() == Some(&hit) { t.hover } else { rest };
        let fg = if filled { t.text_on_accent } else { t.text };
        ui.rrect(r, h / 2.0, alpha(bg, bg.a * a));
        let mut tx = r.x + 14.0;
        if let Some(g) = glyph {
            ui.text(g, Rect::new(tx, y, 16.0, h), ic(16.0), alpha(fg, a));
            tx += 22.0;
        }
        ui.text(label, Rect::new(tx, y, r.right() - 14.0 - tx, h), font(13.0, 600), alpha(fg, a));
        if enabled {
            ui.hit(hit, r);
        }
        pw
    }

    fn heading(&self, w: &World, ui: &mut Ui<Hit>, r: Rect, title: &str, sub: &str) -> f32 {
        let t = &w.theme;
        ui.text(title, Rect::new(r.x, r.y, r.w, lh(24.0)), font(24.0, 700), t.text);
        let mut h = lh(24.0);
        if !sub.is_empty() {
            let sh = text_h(&w.g, sub, &font(13.0, 400), r.w);
            ui.text(sub, Rect::new(r.x, r.y + h + 4.0, r.w, sh), font(13.0, 400).wrap(), t.text_secondary);
            h += 4.0 + sh;
        }
        h
    }

    fn text_page(&self, w: &World, ui: &mut Ui<Hit>, r: Rect, page: usize) {
        let t = &w.theme;
        let a = self.page_in.value();
        let _ = a;
        match page {
            0 => {
                let sub = "A frame around your screen, with panels that grow out of it and colours taken from your wallpaper. This short guide checks what the theme needs, sets it up and shows where everything is.";
                let hh = lh(24.0) + 4.0 + text_h(&w.g, sub, &font(13.0, 400), r.w);
                let total = 48.0 + 16.0 + hh + 16.0 + lh(12.0);
                let y = r.y + (r.h - total) / 2.0;
                ui.text("waving_hand", Rect::new(r.x, y, 48.0, 48.0), ic(48.0), t.accent);
                self.heading(w, ui, Rect::new(r.x, y + 64.0, r.w, hh), "Welcome to yasbelestia", sub);
                ui.text(&format!("Version {} · ← and → move between the pages", self.version), Rect::new(r.x, y + 64.0 + hh + 16.0, r.w, lh(12.0)), font(12.0, 400), t.text_tertiary);
            }
            1 => {
                let checking = self.checks.is_none();
                let mut y = r.y + self.heading(w, ui, r, "What it needs", if checking { "Checking…" } else { "Install what's missing, then check again." }) + 16.0;
                let c = self.checks.clone().unwrap_or_default();
                for (name, detail, ok, fix) in requirements(&c) {
                    y = self.requirement(w, ui, Rect::new(r.x, y, r.w, 0.0), name, detail, ok, if ok || checking { None } else { Some(fix) }) + 12.0;
                }
                y += 8.0;
                let fonts_detail = "Rubik and Material Symbols, downloaded from Google and installed on the first start for your user, without administrator rights.";
                y = self.requirement(w, ui, Rect::new(r.x, y, r.w, 0.0), "Fonts in Windows", fonts_detail, c.fonts, None) + 16.0;
                self.pill_at(w, ui, r.x, y, 36.0, Some("refresh"), "Check again", false, Hit::CheckAgain, !checking, t.card);
            }
            2 => self.settings_page(w, ui, r),
            3 => {
                let mut y = r.y + self.heading(w, ui, r, "Where things are", "Most panels open by resting the pointer on an edge of the frame. Point at a row to see it.") + 16.0;
                for (i, (key, action, _, _)) in ROWS.iter().enumerate() {
                    let label = if key.ends_with("Hotkey") { key_text(self.settings[*key].as_str().unwrap_or("")) } else { key.to_string() };
                    let shown = i == self.row;
                    let rr = Rect::new(r.x, y, r.w, 36.0);
                    if shown {
                        ui.rrect(rr, 12.0, alpha(t.accent, 0.14));
                    }
                    let kc = Rect::new(rr.x + 5.0, rr.y + 5.0, 140.0, 26.0);
                    ui.rrect(kc, 8.0, if shown { t.accent } else { t.card });
                    ui.text(&label, kc, Font::new(RUBIK, 600, 12.0), if shown { t.text_on_accent } else { t.text });
                    ui.text(action, Rect::new(kc.right() + 12.0, rr.y, rr.right() - kc.right() - 17.0, 36.0), font(12.0, 400), if shown { t.text } else { t.text_secondary });
                    ui.hit(Hit::Row(i), rr);
                    y += 36.0 + 2.0;
                }
            }
            4 => {
                let mut y = r.y + self.heading(w, ui, r, "Extras", "Each is optional and can be set up later.") + 16.0;
                let c = self.checks.clone().unwrap_or_default();
                let detail = if c.pawnio {
                    "Of the CPU and the GPU, Intel, AMD or NVIDIA. Runs a small task as administrator from startup with LibreHardwareMonitor's library, which only writes a file for the dashboard."
                } else {
                    "Needs PawnIO: winget install namazso.PawnIO"
                };
                let label = if c.sensors { "Installed" } else if c.cpu_temp { "Update" } else { "Install" };
                let pw = self.pill_w(w, false, label);
                let ty = y;
                y = self.glyph_row(w, ui, Rect::new(r.x, y, r.w - pw - 12.0, 0.0), "thermostat", "Temperatures, clocks and voltages on the dashboard", detail);
                self.pill_at(w, ui, r.right() - pw, ty, 30.0, None, label, false, Hit::Sensors, c.pawnio && !c.sensors, t.card);
                y += 16.0;
                self.glyph_row(
                    w,
                    ui,
                    Rect::new(r.x, y, r.w, 0.0),
                    "tune",
                    "Options",
                    "The settings page opens again from the bar menu. Every other option is a property at the top of a widget's file in the widgets folder, such as the launcher's hotkey.",
                );
            }
            _ => {
                let mut y = r.y + self.heading(w, ui, r, "What's new", &if self.changes_since > 0 { format!("Since version {}", self.changes_since) } else { String::new() }) + 16.0;
                let log = std::fs::read_to_string(yasb().join("changelog.json"))
                    .ok()
                    .and_then(|t| serde_json::from_str::<serde_json::Value>(t.trim_start_matches('\u{feff}')).ok())
                    .and_then(|v| v.as_array().cloned())
                    .unwrap_or_default();
                ui.push_clip(r);
                y -= self.scroll;
                for e in log.iter().filter(|e| e["version"].as_u64().unwrap_or(0) > self.changes_since) {
                    ui.text(&format!("Version {} · {}", e["version"], e["date"].as_str().unwrap_or("")), Rect::new(r.x, y, r.w, lh(13.0)), font(13.0, 700), t.accent);
                    y += lh(13.0) + 8.0;
                    for ch in e["changes"].as_array().into_iter().flatten().filter_map(|c| c.as_str()) {
                        let h = text_h(&w.g, ch, &font(13.0, 400), r.w - 16.0);
                        ui.text("•", Rect::new(r.x, y, 10.0, lh(13.0)), font(13.0, 700), t.accent);
                        ui.text(ch, Rect::new(r.x + 16.0, y, r.w - 16.0, h), font(13.0, 400).wrap(), t.text);
                        y += h + 8.0;
                    }
                    y += 8.0;
                }
                ui.pop_clip();
            }
        }
    }

    fn requirement(&self, w: &World, ui: &mut Ui<Hit>, r: Rect, name: &str, detail: &str, ok: bool, fix: Option<&str>) -> f32 {
        let t = &w.theme;
        ui.text(if ok { "check_circle" } else { "error" }, Rect::new(r.x, r.y, 20.0, lh(13.0)), ic(20.0), if ok { t.success } else { t.critical });
        let pw = fix.map(|f| self.pill_w(w, true, f)).unwrap_or(0.0);
        let tw = r.w - 32.0 - if pw > 0.0 { pw + 12.0 } else { 0.0 };
        ui.text(name, Rect::new(r.x + 32.0, r.y, tw, lh(13.0)), font(13.0, 600), t.text);
        let dh = text_h(&w.g, detail, &font(11.0, 400), tw);
        ui.text(detail, Rect::new(r.x + 32.0, r.y + lh(13.0) + 2.0, tw, dh), font(11.0, 400).wrap(), t.text_secondary);
        if let Some(f) = fix {
            self.pill_at(w, ui, r.right() - pw, r.y, 30.0, Some("content_copy"), f, false, Hit::Copy(f.to_string()), true, t.card);
        }
        r.y + (lh(13.0) + 2.0 + dh).max(30.0)
    }

    fn glyph_row(&self, w: &World, ui: &mut Ui<Hit>, r: Rect, glyph: &str, name: &str, detail: &str) -> f32 {
        let t = &w.theme;
        ui.text(glyph, Rect::new(r.x, r.y, 20.0, lh(13.0)), ic(20.0), t.accent);
        ui.text(name, Rect::new(r.x + 32.0, r.y, r.w - 32.0, lh(13.0)), font(13.0, 600), t.text);
        let dh = text_h(&w.g, detail, &font(11.0, 400), r.w - 32.0);
        ui.text(detail, Rect::new(r.x + 32.0, r.y + lh(13.0) + 2.0, r.w - 32.0, dh), font(11.0, 400).wrap(), t.text_secondary);
        r.y + lh(13.0) + 2.0 + dh
    }

    fn settings_page(&self, w: &World, ui: &mut Ui<Hit>, r: Rect) {
        let t = &w.theme;
        let field = alpha(t.text, 0.07);
        ui.push_clip(r);
        let mut y = r.y - self.scroll;
        y += self.heading(w, ui, Rect::new(r.x, y, r.w, 0.0), SECTIONS[self.section].1, "") + 16.0;
        let c = self.checks.clone().unwrap_or_default();
        let s = &self.settings;
        for (ci, card) in cards(self.section, &c, s).into_iter().enumerate() {
            let inner = r.w - 28.0;
            let is_switch = matches!(card.ctl, Ctl::Switch(_) | Ctl::UpdateCheck | Ctl::AutoHide);
            let tw = inner - if is_switch { 54.0 } else { 0.0 };
            let dh = text_h(&w.g, &card.desc, &font(11.0, 400), tw);
            let head = lh(13.0) + if dh > 0.0 { 2.0 + dh } else { 0.0 };
            let mut body = Ui::default();
            let mut by = head;
            let mut push_pills = |body: &mut Ui<Hit>, opts: &[(&str, &str)], selected: &dyn Fn(&str) -> bool, enabled: bool| {
                by += 10.0;
                let mut x = 0.0;
                for (oi, (id, name)) in opts.iter().enumerate() {
                    let pw = self.pill_w(w, false, name);
                    if x + pw > inner && x > 0.0 {
                        x = 0.0;
                        by += 36.0;
                    }
                    self.pill_at(w, body, x, by, 30.0, None, name, selected(id), Hit::Opt(ci, oi), enabled, field);
                    x += pw + 6.0;
                }
                by += 30.0;
            };
            let mut switch: Option<bool> = None;
            match &card.ctl {
                Ctl::Pills(key, opts) => {
                    let cur = match &s[*key] {
                        serde_json::Value::String(v) => v.clone(),
                        v => v.to_string(),
                    };
                    let enabled = *key != "scheme" || c.matugen;
                    push_pills(&mut body, opts, &|id| id == cur, enabled);
                }
                Ctl::Switch(key) => switch = Some(s[*key].as_bool().unwrap_or(false)),
                Ctl::UpdateCheck => switch = Some(update_check()),
                Ctl::AutoHide => switch = Some(auto_hide()),
                Ctl::Screens => {
                    let all = every_screen();
                    push_pills(&mut body, &[("primary", "Main screen"), ("all", "Every screen")], &|id| (id == "all") == all, true);
                }
                Ctl::Komorebi => {
                    let with: Vec<String> = s["komorebiWith"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default();
                    push_pills(&mut body, &[("whkd", "whkd"), ("masir", "masir"), ("bar", "komorebi-bar")], &|id| with.iter().any(|x| x == id), true);
                }
                Ctl::Place => {
                    by += 10.0;
                    let fh = lh(13.0) + 16.0;
                    body.rrect(Rect::new(0.0, by, inner, fh), fh / 2.0, field);
                    body.hit(Hit::Place, Rect::new(0.0, by, inner, fh));
                    by += fh;
                    if self.place.focused() && self.place.text.chars().count() >= 2 && !self.places.is_empty() {
                        by += 6.0;
                        for (k, p) in self.places.iter().enumerate().take(3) {
                            let rr = Rect::new(0.0, by, inner, 32.0);
                            if self.hover == Some(Hit::PlaceResult(k)) {
                                body.rrect(rr, 8.0, t.hover);
                            }
                            body.text(&format!("{} · {}", p.name, p.region), Rect::new(12.0, by, inner - 24.0, 32.0), font(13.0, 400), t.text);
                            body.hit(Hit::PlaceResult(k), rr);
                            by += 32.0;
                        }
                    }
                }
                Ctl::Folder => {
                    by += 10.0;
                    let folder = s["wallpaperFolder"].as_str().unwrap_or("");
                    let mut x = inner;
                    if !folder.is_empty() {
                        x -= self.pill(w, &mut body, x, by, 30.0, None, "Reset", false, Hit::ResetFolder, true, field) + 6.0;
                    }
                    x -= self.pill(w, &mut body, x, by, 30.0, None, "Choose…", false, Hit::ChooseFolder, true, field) + 12.0;
                    body.text(if folder.is_empty() { "Your Pictures folder" } else { folder }, Rect::new(0.0, by, x, 30.0), font(11.0, 400), t.text_secondary);
                    by += 30.0;
                }
                Ctl::Hotkey(key) => {
                    let i = HOTKEYS.iter().position(|h| h.0 == *key).unwrap_or(0);
                    by += 10.0;
                    let focused = self.recording == Some(i);
                    let fr = Rect::new(0.0, by, inner, 34.0);
                    let bg = if focused { alpha(t.accent, 0.16) } else if self.hover == Some(Hit::Hotkey(i)) { alpha(t.text, 0.10) } else { field };
                    body.rrect(fr, 17.0, bg);
                    if focused {
                        body.stroke(fr.inset(0.5), 16.5, t.accent, 1.0);
                    }
                    body.text("keyboard", Rect::new(14.0, by, 16.0, 34.0), ic(16.0), t.text_secondary);
                    let (txt, col, wt) = match (&self.problem, focused) {
                        (Some(p), true) => (p.clone(), t.critical, 400),
                        (None, true) => ("Press the keys… Backspace turns it off, Escape leaves it".to_string(), t.text_secondary, 400),
                        _ => (key_text(s[*key].as_str().unwrap_or("")), t.text, 600),
                    };
                    body.text(&txt, Rect::new(38.0, by, inner - 52.0, 34.0), Font::new(RUBIK, wt, 12.0).align(Align::Start), col);
                    body.hit(Hit::Hotkey(i), fr);
                    by += 34.0;
                }
            }
            let ch = by + 28.0;
            let cr = Rect::new(r.x, y, r.w, ch);
            ui.rrect(cr, 14.0, t.card);
            ui.text(card.title, Rect::new(cr.x + 14.0, y + 14.0, tw, lh(13.0)), font(13.0, 600), t.text);
            if dh > 0.0 {
                ui.text(&card.desc, Rect::new(cr.x + 14.0, y + 14.0 + lh(13.0) + 2.0, tw, dh), font(11.0, 400).wrap(), t.text_secondary);
            }
            if let Some(on) = switch {
                let sr = Rect::new(cr.right() - 14.0 - 42.0, y + 14.0 + (head - 24.0).max(0.0) / 2.0, 42.0, 24.0);
                let hov = self.hover == Some(Hit::Switch(ci));
                ui.rrect(sr, 12.0, if on { t.accent } else { alpha(t.text, if hov { 0.20 } else { 0.14 }) });
                ui.circle(sr.x + if on { 30.0 } else { 12.0 }, sr.cy(), 9.0, if on { t.text_on_accent } else { t.text });
                ui.hit(Hit::Switch(ci), cr);
            }
            ui.extend_at(body, (cr.x + 14.0, y + 14.0));
            if card.title == "Place" {
                // the field's text is drawn by draw_overlay
            }
            y += ch + 8.0;
        }
        if self.section == 6 {
            let differs = HOTKEYS.iter().any(|(k, _, d)| s[*k].as_str().unwrap_or("") != *d);
            self.pill_at(w, ui, r.x, y, 36.0, Some("restart_alt"), "Restore the defaults", false, Hit::Restore, differs, t.card);
        }
        ui.pop_clip();
    }

    fn picture(&self, w: &World, ui: &mut Ui<Hit>, pic: Rect, page: usize) {
        let t = &w.theme;
        match page {
            0 => {
                let mw = pic.w - 48.0;
                self.mini_screen(w, ui, Rect::new(pic.x + 24.0, pic.cy() - mw * 5.0 / 16.0, mw, mw * 10.0 / 16.0), self.picture_zone(), None);
            }
            1 => {
                let c = self.checks.clone();
                let reqs = c.as_ref().map(requirements).unwrap_or_default();
                let total = reqs.len().max(1);
                let ready = reqs.iter().filter(|r| r.2).count();
                let (cx, cy) = (pic.cx(), pic.cy());
                ui.arc(cx, cy, 80.0, 0.0, 359.99, alpha(t.text, 0.08), 12.0);
                let p = (ready as f32 / total as f32).max(0.001) * self.grow.value().min(1.0);
                ui.arc(cx, cy, 80.0, -90.0, 360.0 * p, if ready == total { t.success } else { t.accent }, 12.0);
                ui.text(&format!("{ready}/{total}"), Rect::new(cx - 70.0, cy - 30.0, 140.0, lh(36.0)), Font::new(RUBIK, 700, 36.0), t.text);
                let status = if c.is_none() { "Checking…" } else if ready == total { "All set" } else { "Ready" };
                ui.text(status, Rect::new(cx - 70.0, cy + 14.0, 140.0, lh(13.0)), Font::new(RUBIK, 400, 13.0), t.text_secondary);
            }
            2 => {
                let i = pic.inset(16.0);
                ui.text("Settings", Rect::new(i.x + 8.0, i.y, i.w, lh(20.0)), font(20.0, 700), t.text);
                let mut y = i.y + lh(20.0) + 8.0 + 4.0;
                for (k, (glyph, name, detail)) in SECTIONS.iter().enumerate() {
                    let rr = Rect::new(i.x, y, i.w, 56.0);
                    let sel = k == self.section;
                    if sel {
                        ui.rrect(rr, 14.0, alpha(t.accent, 0.18));
                    } else if self.hover == Some(Hit::Section(k)) {
                        ui.rrect(rr, 14.0, t.hover);
                    }
                    ui.text(glyph, Rect::new(rr.x + 12.0, rr.y, 20.0, 56.0), ic(20.0), if sel { t.accent } else { t.text_secondary });
                    let ty = rr.cy() - (lh(13.0) + lh(11.0)) / 2.0;
                    ui.text(name, Rect::new(rr.x + 44.0, ty, rr.w - 56.0, lh(13.0)), font(13.0, 600), t.text);
                    ui.text(detail, Rect::new(rr.x + 44.0, ty + lh(13.0), rr.w - 56.0, lh(11.0)), font(11.0, 400), t.text_secondary);
                    ui.hit(Hit::Section(k), rr);
                    y += 60.0;
                }
                let note = "Saved as you change them, and kept across updates of the theme.";
                let nh = text_h(&w.g, note, &font(11.0, 400), i.w - 16.0);
                ui.text(note, Rect::new(i.x + 8.0, i.bottom() - nh, i.w - 16.0, nh), font(11.0, 400).wrap(), t.text_secondary);
            }
            3 => {
                let i = pic.inset(24.0);
                let mh = i.w * 10.0 / 16.0;
                let (key, _, zone, image) = ROWS[self.row];
                let hk = key.ends_with("Hotkey").then(|| key_text(self.settings[key].as_str().unwrap_or("")));
                self.mini_screen(w, ui, Rect::new(i.x, i.y, i.w, mh), zone, hk.as_deref());
                let ir = Rect::new(i.x, i.y + mh + 16.0, i.w, i.h - mh - 16.0);
                let path = yasb().join(format!(r"widgets\FrameWelcome\images\{image}.png"));
                match super::ui::load(&w.g, &path.to_string_lossy(), 600) {
                    Some(img) => {
                        let (iw, ih) = super::ui::image_size(&img);
                        let k = (ir.w / iw).min(ir.h / ih);
                        let (dw, dh) = (iw * k, ih * k);
                        ui.image(img, Rect::new(ir.cx() - dw / 2.0, ir.y, dw, dh), self.grow.value().clamp(0.0, 1.0), Fit::Stretch, None);
                    }
                    None => ui.text(if zone == "left" { "menu" } else { "power_settings_new" }, ir, ic(64.0), t.accent),
                }
            }
            _ => {
                let bob = (self.started.elapsed().as_secs_f32() * std::f32::consts::PI / 1.6).sin() * -6.0;
                let glyph = if page == 4 { "thermostat" } else { "new_releases" };
                ui.text(glyph, Rect::new(pic.x, pic.cy() - 60.0 + bob, pic.w, 120.0), ic(96.0), t.accent);
                if page == 5 {
                    ui.text(&format!("Version {}", self.version), Rect::new(pic.x, pic.bottom() - 40.0 - lh(13.0), pic.w, lh(13.0)), Font::new(RUBIK, 600, 13.0), t.text_secondary);
                }
            }
        }
    }

    /// The animated diagram of the frame with one panel growing out of it.
    fn mini_screen(&self, w: &World, ui: &mut Ui<Hit>, r: Rect, zone: &str, hotkey: Option<&str>) {
        let t = &w.theme;
        ui.rrect(r, 14.0, t.background);
        ui.stroke(r.inset(0.5), 13.5, alpha(t.text, 0.08), 1.0);
        let wall = Rect::new(r.x + 18.0, r.y + 6.0, r.w - 24.0, r.h - 12.0);
        ui.rrect(wall, 10.0, alpha(t.accent, 0.2));
        ui.rrect(Rect::new(wall.x, wall.y, wall.w, wall.h / 2.0), 10.0, alpha(t.accent, 0.08));
        let mut y = r.y + 12.0;
        for i in 0..4 {
            let h = if i == 1 { 14.0 } else { 6.0 };
            ui.rrect(Rect::new(r.x + 6.0, y, 6.0, h), 3.0, if i == 1 { t.accent } else { t.text_tertiary });
            y += h + 4.0;
        }
        ui.rrect(Rect::new(r.x + 5.0, r.bottom() - 22.0, 8.0, 12.0), 3.0, t.text_tertiary);
        let (f, dir): ([f32; 4], &str) = match zone {
            "topRight" => ([0.7, 0.0, 0.27, 0.52], "down"),
            "right" => ([0.86, 0.3, 0.14, 0.4], "left"),
            "rightBottom" => ([0.68, 0.4, 0.32, 0.6], "left"),
            "bottom" => ([0.3, 0.52, 0.4, 0.48], "up"),
            "center" => ([0.32, 0.3, 0.36, 0.4], "fade"),
            "left" => ([0.0, 0.4, 0.28, 0.26], "right"),
            _ => ([0.28, 0.0, 0.44, 0.42], "down"),
        };
        let p = self.grow.value().max(0.0);
        let full = Rect::new(r.x + f[0] * r.w, r.y + f[1] * r.h, f[2] * r.w, f[3] * r.h);
        let pr = match dir {
            "down" => Rect::new(full.x, full.y, full.w, full.h * p),
            "up" => Rect::new(full.x, full.y + full.h * (1.0 - p.min(1.0)), full.w, full.h * p),
            "left" => Rect::new(full.x + full.w * (1.0 - p.min(1.0)), full.y, full.w * p, full.h),
            "right" => Rect::new(full.x, full.y, full.w * p, full.h),
            _ => full,
        };
        let op = if dir == "fade" { p.min(1.0) } else { 1.0 };
        ui.rrect(pr, 10.0, alpha(t.background, op));
        ui.push_clip(pr);
        let bx = pr.x + 10.0 + if dir == "right" { 14.0 } else { 0.0 };
        let mut by = full.y + 10.0 + if dir == "down" { 6.0 } else { 0.0 };
        let bw = full.w - 20.0 - if dir == "right" { 18.0 } else if dir == "left" { 6.0 } else { 0.0 };
        let bh = (full.h * 0.14).max(4.0);
        for (k, frac) in [1.0, 0.75, 0.5].into_iter().enumerate() {
            ui.rrect(Rect::new(bx, by, bw * frac, bh), bh / 2.0, alpha(if k == 0 { alpha(t.accent, 0.7) } else { t.card }, p.min(1.0)));
            by += bh + 5.0;
        }
        ui.pop_clip();
        ui.text("yasbelestia", wall, Font::new(RUBIK, 700, r.w * 0.085), t.text);
        match hotkey {
            Some(k) => {
                let kw = wid(&w.g, k, &Font::new(RUBIK, 700, 12.0)) + 20.0;
                let s = self.grow.value().clamp(0.0, 1.0);
                let cy = r.y + if zone == "bottom" { 0.3 } else { 0.7 } * r.h;
                let kr = Rect::new(r.cx() + 9.0 - kw * s / 2.0, cy - 14.0 * s, kw * s, 28.0 * s);
                ui.rrect(kr, 8.0, t.text);
                if s > 0.5 {
                    ui.text(k, kr, Font::new(RUBIK, 700, 12.0), t.background);
                }
            }
            None => {
                let pp = match zone {
                    "topRight" => (0.9, 0.02),
                    "right" => (0.985, 0.5),
                    "rightBottom" => (0.985, 0.88),
                    "bottom" => (0.5, 0.98),
                    "center" => (0.5, 0.5),
                    "left" => (0.03, 0.55),
                    _ => (0.5, 0.02),
                };
                let (px, py) = (r.x + pp.0 * r.w, r.y + pp.1 * r.h);
                ui.circle(px, py, 6.0, t.accent);
                ui.circle(px, py, 4.0, t.text);
            }
        }
    }

    fn record(&mut self, vk: u32) {
        use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
        let Some(i) = self.recording else { return };
        let down = |k: i32| unsafe { GetKeyState(k) < 0 };
        let (ctrl, alt, shift, win) = (down(0x11), down(0x12), down(0x10), down(0x5B) || down(0x5C));
        if vk == 0x1B {
            self.recording = None;
            self.problem = None;
            return;
        }
        if vk == 0x08 && !(ctrl || alt || shift || win) {
            self.set(HOTKEYS[i].0, serde_json::json!(""));
            self.recording = None;
            return;
        }
        if matches!(vk, 0x10 | 0x11 | 0x12 | 0x5B | 0x5C | 0xA0..=0xA5) {
            return;
        }
        let name = match vk {
            0x41..=0x5A | 0x30..=0x39 => ((vk as u8) as char).to_ascii_lowercase().to_string(),
            0x70..=0x87 => format!("f{}", vk - 0x6F),
            0x20 => "space".into(),
            0x09 => "tab".into(),
            0x0D => "enter".into(),
            0x2E => "delete".into(),
            0x2D => "insert".into(),
            0x24 => "home".into(),
            0x23 => "end".into(),
            0x21 => "pageup".into(),
            0x22 => "pagedown".into(),
            0x25 => "left".into(),
            0x26 => "up".into(),
            0x27 => "right".into(),
            0x28 => "down".into(),
            0x13 => "pause".into(),
            0x2C => "printscreen".into(),
            0xBA => "semicolon".into(),
            0xBB => "equal".into(),
            0xBC => "comma".into(),
            0xBD => "minus".into(),
            0xBE => "period".into(),
            0xBF => "slash".into(),
            0xC0 => "backquote".into(),
            0xDB => "bracketleft".into(),
            0xDC => "backslash".into(),
            0xDD => "bracketright".into(),
            0xDE => "quote".into(),
            _ => {
                self.problem = Some("YASB can't use that key".into());
                return;
            }
        };
        if !(ctrl || alt || shift || win) && !name.starts_with('f') {
            self.problem = Some("Hold Alt, Ctrl, Shift or Win with it".into());
            return;
        }
        let mut parts = Vec::new();
        for (on, m) in [(win, "win"), (ctrl, "ctrl"), (alt, "alt"), (shift, "shift")] {
            if on {
                parts.push(m.to_string());
            }
        }
        parts.push(name);
        let combo = parts.join("+");
        if let Some((_, other, _)) = HOTKEYS.iter().enumerate().find(|(k, h)| *k != i && self.settings[h.0].as_str() == Some(combo.as_str())).map(|(_, h)| *h) {
            self.problem = Some(format!("Already the {}'s", other.to_lowercase()));
            return;
        }
        self.set(HOTKEYS[i].0, serde_json::json!(combo));
        self.recording = None;
        self.problem = None;
    }

    fn click(&mut self, w: &World, hit: Hit) {
        match hit {
            Hit::Close => self.close(),
            Hit::Next => {
                if self.changes || self.page == 4 {
                    self.close();
                } else {
                    self.go(self.page + 1);
                }
            }
            Hit::Back => self.go(self.page.saturating_sub(1)),
            Hit::Dot(i) => self.go(i),
            Hit::Section(k) => {
                self.section = k;
                self.scroll = 0.0;
                self.recording = None;
                self.place_text();
            }
            Hit::Opt(ci, oi) => {
                let c = self.checks.clone().unwrap_or_default();
                let Some(card) = cards(self.section, &c, &self.settings).into_iter().nth(ci) else { return };
                match card.ctl {
                    Ctl::Pills(key, opts) => {
                        let id = opts[oi].0;
                        let v = if key == "toastTimeout" { serde_json::json!(id.parse::<u64>().unwrap_or(6000)) } else { serde_json::json!(id) };
                        self.set(key, v);
                    }
                    Ctl::Screens => set_screens(oi == 1),
                    Ctl::Komorebi => {
                        let id = ["whkd", "masir", "bar"][oi];
                        let mut with: Vec<String> = self.settings["komorebiWith"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default();
                        if let Some(p) = with.iter().position(|x| x == id) {
                            with.remove(p);
                        } else {
                            with.push(id.to_string());
                        }
                        self.set("komorebiWith", serde_json::json!(with));
                    }
                    _ => {}
                }
            }
            Hit::Switch(ci) => {
                let c = self.checks.clone().unwrap_or_default();
                let Some(card) = cards(self.section, &c, &self.settings).into_iter().nth(ci) else { return };
                match card.ctl {
                    Ctl::Switch(key) => {
                        let on = self.settings[key].as_bool().unwrap_or(false);
                        self.set(key, serde_json::json!(!on));
                    }
                    Ctl::UpdateCheck => set_update_check(!update_check()),
                    Ctl::AutoHide => set_auto_hide(!auto_hide()),
                    _ => {}
                }
            }
            Hit::Copy(s) => crate::win::set_clipboard(&s),
            Hit::CheckAgain => self.checks = Some(checks(&w.g)),
            Hit::Sensors => {
                let script = yasb().join(r"widgets\FrameDashboard\sensors.ps1");
                crate::apps::open("powershell.exe", &format!("-NoProfile -ExecutionPolicy Bypass -File \"{}\" -Install", script.display()));
            }
            Hit::PlaceResult(k) => {
                crate::online::weather::set_location(k);
                if let Some(p) = self.places.get(k) {
                    self.place.set_text(&p.name);
                }
                self.place.blur();
                self.places.clear();
            }
            Hit::ChooseFolder => {
                if let Some(f) = pick_folder() {
                    self.set("wallpaperFolder", serde_json::json!(f.replace('/', "\\")));
                }
            }
            Hit::ResetFolder => self.set("wallpaperFolder", serde_json::json!("")),
            Hit::Hotkey(i) => {
                self.recording = Some(i);
                self.problem = None;
            }
            Hit::Restore => {
                for (k, _, d) in HOTKEYS {
                    self.set(k, serde_json::json!(d));
                }
            }
            _ => {}
        }
    }

    fn origin(w: &World) -> (f32, f32) {
        let s = w.screen;
        ((s.x + (s.w - W) / 2.0).round(), (s.y + (s.h - H) / 2.0).round())
    }
}

impl Widget for Welcome {
    fn prepare(&mut self, w: &World) {
        // the bar menu asked for a page
        if let Some(page) = crate::widgets::barmenu::WELCOME_REQUEST.lock().unwrap().take() {
            self.changes_since = 0;
            self.open(w, &page);
        }
        // first start, after an update, or coming back from a restart it caused
        if !self.auto_checked && self.started.elapsed().as_millis() >= 2500 {
            self.auto_checked = true;
            let s = super::settings::read();
            let seen = s["seenVersion"].as_u64().unwrap_or(0);
            let resume = s["resume"].as_str().unwrap_or("").to_string();
            if !resume.is_empty() {
                self.changes_since = if resume == "changes" { seen } else { 0 };
                self.open(w, &resume);
                super::settings::set("resume", serde_json::json!(""));
            } else if seen == 0 && self.version > 0 {
                self.open(w, "guide");
            } else if seen < self.version {
                self.changes_since = seen;
                self.open(w, "changes");
            }
        }
        if !self.visible {
            return;
        }
        if self.page == 1 && self.checks.is_none() {
            self.checks = Some(checks(&w.g));
        }
        // the pictures' own timers
        if !self.changes && self.page == 0 && self.zone_at.elapsed().as_millis() >= 1700 {
            self.zone_at = Instant::now();
            self.zone += 1;
            self.grow.jump(0.0);
            self.grow.set(1.0, 560.0, Easing::OutBack(1.1));
        }
        let pointer_on_page = w.pointer.is_some_and(|(x, y)| {
            let (ox, oy) = Self::origin(w);
            Rect::new(ox + 384.0, oy, W - 384.0, H).contains(x, y)
        });
        if !self.changes && self.page == 3 && !pointer_on_page && self.row_at.elapsed().as_millis() >= 2600 {
            self.row_at = Instant::now();
            self.row = (self.row + 1) % ROWS.len();
            self.grow.jump(0.0);
            self.grow.set(1.0, 560.0, Easing::OutBack(1.1));
        }
        if !self.place.focused() && self.place.text.is_empty() {
            self.place_text();
        }
        if self.place.focused() {
            if self.place.text != self.last_query {
                self.last_query = self.place.text.clone();
                crate::online::weather::search(&self.place.text);
            }
            self.places = crate::online::weather::results();
        }
    }

    fn length(&self, _w: &World) -> f32 {
        0.0
    }

    fn draw(&mut self, _w: &World, _c: &Ctx, _r: Rect) {}

    fn overlay(&self) -> bool {
        self.visible
    }

    fn overlay_rect(&self, w: &World) -> Rect {
        let (x, y) = Self::origin(w);
        Rect::new(x, y, W, H)
    }

    fn draw_overlay(&mut self, w: &World, c: &Ctx, _screen: Rect) {
        let t = &w.theme;
        let (ox, oy) = Self::origin(w);
        let card = Rect::new(ox, oy, W, H);
        let ui = self.layout(w);
        let v = self.shown.value();
        let s = 0.96 + 0.04 * v;
        let m = mul(&mul(&translate(-card.cx(), -card.cy()), &scale(s)), &translate(card.cx(), card.cy()));
        unsafe {
            c.with_transform(&m, || {
                c.with_opacity(v.clamp(0.0, 1.0), card, || {
                    c.rrect(card, 28.0, t.background);
                    c.stroke_rrect(card.inset(0.5), 27.5, t.border, 1.0);
                    ui.draw(c, (ox, oy));
                    if self.page == 2 && !self.changes && self.section == 0 {
                        if let Some(fr) = ui.rect_of(Hit::Place) {
                            let at = Rect::new(ox + fr.x + 14.0, oy + fr.y, fr.w - 28.0, fr.h);
                            self.place.draw(c, at, &Font::new(RUBIK, 400, 13.0), t.text, t.accent, ("Search a place, such as New York", t.text_tertiary));
                        }
                    }
                });
            });
        }
    }

    fn overlay_input(&mut self, w: &World, ev: &Input, _screen: Rect) -> bool {
        let (ox, oy) = Self::origin(w);
        let ui = self.layout(w);
        let at = |x: f32, y: f32| ui.at(x - ox, y - oy).filter(|h| *h != Hit::Card);
        match *ev {
            Input::Move(x, y) => {
                self.hover = at(x, y);
                if let Some(Hit::Row(i)) = self.hover {
                    if i != self.row {
                        self.row = i;
                        self.grow.jump(0.0);
                        self.grow.set(1.0, 560.0, Easing::OutBack(1.1));
                    }
                }
                self.place.drag(x, y);
            }
            Input::Leave => self.hover = None,
            Input::Wheel(_, _, d) => self.scroll = (self.scroll - d / 120.0 * 48.0).clamp(0.0, 2000.0),
            Input::Down(x, y, Button::Left) => {
                let h = at(x, y);
                if h == Some(Hit::Place) {
                    self.place.press(x, y);
                } else if self.place.focused() && !matches!(h, Some(Hit::PlaceResult(_))) {
                    self.place_text();
                }
                if self.recording.is_some() && !matches!(h, Some(Hit::Hotkey(_))) {
                    self.recording = None;
                }
                self.pressed = h;
            }
            Input::Up(x, y, Button::Left) => {
                self.place.release();
                if let Some(p) = self.pressed.take() {
                    if at(x, y) == Some(p.clone()) {
                        self.click(w, p);
                    }
                }
            }
            Input::Key { vk, down: true } => {
                if self.recording.is_some() {
                    self.record(vk);
                } else if self.place.focused() {
                    if vk == 0x1B {
                        self.place_text();
                    } else {
                        self.place.input(ev);
                    }
                } else {
                    match vk {
                        0x1B => self.close(),
                        0x27 if !self.changes => self.go((self.page + 1).min(4)),
                        0x25 if !self.changes => self.go(self.page.saturating_sub(1)),
                        _ => {}
                    }
                }
            }
            Input::Char(_) if self.place.focused() => {
                self.place.input(ev);
            }
            _ => {}
        }
        true
    }

    fn animating(&self) -> bool {
        self.visible
    }
}
