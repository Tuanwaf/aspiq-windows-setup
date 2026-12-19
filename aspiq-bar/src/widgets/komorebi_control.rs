// FrameKomorebiControl (specs/FrameKomorebiControl.md): a tiny live drawing of the active workspace's layout, tinted
// by komorebi's state. Its panel: name and version, state and layout, a layout picker, Start/Stop/Reload/Pause, the
// workspace-switch style toggle, and the whkd hotkeys (filterable).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use super::textinput::{TextInput, VK_ESCAPE};
use super::whkdrc;
use super::{World, Widget};
use crate::anim::{ColorTween, Easing, Tween};
use crate::gfx::*;
use crate::komorebi;
use crate::scene::{Button, Input};

const ICON: f32 = 18.0;
const OVERSHOOT: Easing = Easing::Bezier(0.42, 1.67, 0.21, 0.9);
const LAYOUTS: [&str; 9] = ["BSP", "VerticalStack", "RightMainVerticalStack", "HorizontalStack", "UltrawideVerticalStack", "Columns", "Rows", "Grid", "Scrolling"];
const LIST_MAX: f32 = 360.0;

type Tile = [f32; 4];

fn strip(x: f32, y: f32, w: f32, h: f32, n: usize, across: bool) -> Vec<Tile> {
    (0..n)
        .map(|i| {
            let k = i as f32 / n as f32;
            if across {
                [x + w * k, y, w / n as f32, h]
            } else {
                [x, y + h * k, w, h / n as f32]
            }
        })
        .collect()
}

/// The tiles of a layout in a unit square (port of tiles()).
pub fn tiles(layout: &str, count: usize, monocle: bool, tiling: bool) -> Vec<Tile> {
    if monocle {
        return vec![[0.0, 0.0, 1.0, 1.0]];
    }
    if !tiling {
        return vec![[0.0, 0.0, 0.62, 0.62], [0.38, 0.38, 0.62, 0.62]];
    }
    let c = count.max(1);
    match layout {
        "Columns" | "Scrolling" => strip(0.0, 0.0, 1.0, 1.0, c, true),
        "Rows" => strip(0.0, 0.0, 1.0, 1.0, c, false),
        "VerticalStack" => [vec![[0.0, 0.0, 0.5, 1.0]], strip(0.5, 0.0, 0.5, 1.0, c - 1, false)].concat(),
        "RightMainVerticalStack" => [vec![[0.5, 0.0, 0.5, 1.0]], strip(0.0, 0.0, 0.5, 1.0, c - 1, false)].concat(),
        "HorizontalStack" => [vec![[0.0, 0.0, 1.0, 0.5]], strip(0.0, 0.5, 1.0, 0.5, c - 1, true)].concat(),
        "UltrawideVerticalStack" => {
            if c == 2 {
                strip(0.0, 0.0, 1.0, 1.0, 2, true)
            } else {
                [vec![[0.25, 0.0, 0.5, 1.0], [0.0, 0.0, 0.25, 1.0]], strip(0.75, 0.0, 0.25, 1.0, c.saturating_sub(2), false)].concat()
            }
        }
        "Grid" => {
            let cols = (c as f32).sqrt().ceil() as usize;
            let rows = (c + cols - 1) / cols;
            (0..c).map(|i| [(i % cols) as f32 / cols as f32, (i / cols) as f32 / rows as f32, 1.0 / cols as f32, 1.0 / rows as f32]).collect()
        }
        _ => {
            let mut area = [0.0, 0.0, 1.0, 1.0];
            let mut out = Vec::new();
            for i in 0..c {
                if i == c - 1 {
                    out.push(area);
                } else if i % 2 == 0 {
                    out.push([area[0], area[1], area[2] / 2.0, area[3]]);
                    area = [area[0] + area[2] / 2.0, area[1], area[2] / 2.0, area[3]];
                } else {
                    out.push([area[0], area[1], area[2], area[3] / 2.0]);
                    area = [area[0], area[1] + area[3] / 2.0, area[2], area[3] / 2.0];
                }
            }
            out
        }
    }
}

/// Draws a layout icon (4 tiles) of `size` at (x, y) with the given tile rects/opacities already in pixels.
unsafe fn draw_tiles(c: &Ctx, x: f32, y: f32, size: f32, rects: &[(f32, f32, f32, f32, f32)], tint: Color) {
    let radius = (size * 0.12).max(1.5);
    for &(tx, ty, tw, th, a) in rects {
        if a > 0.001 && tw > 0.0 && th > 0.0 {
            c.rrect(Rect::new(x + tx, y + ty, tw, th), radius, alpha(tint, a));
        }
    }
}

fn tile_targets(shape: &[Tile], size: f32, filled: usize) -> [(f32, f32, f32, f32, f32); 4] {
    let gap = (size * 0.1).max(1.5);
    let mut out = [(0.0, 0.0, 0.0, 0.0, 0.0); 4];
    for (i, o) in out.iter_mut().enumerate() {
        let area = shape.get(i);
        let (ax, ay) = area.map(|a| (a[0], a[1])).unwrap_or((0.5, 0.5));
        *o = (
            ax * size + gap / 2.0,
            ay * size + gap / 2.0,
            area.map(|a| (a[2] * size - gap).max(1.0)).unwrap_or(0.0),
            area.map(|a| (a[3] * size - gap).max(1.0)).unwrap_or(0.0),
            if area.is_none() { 0.0 } else if i < filled { 1.0 } else { 0.3 },
        );
    }
    out
}

/// An animated LayoutIcon: every tile's geometry bounces to its target, opacity and tint ease linearly.
struct LayoutIcon {
    size: f32,
    tiles: Vec<[Tween; 5]>,
    tint: ColorTween,
    ready: bool,
}

impl LayoutIcon {
    fn new(size: f32) -> LayoutIcon {
        LayoutIcon { size, tiles: (0..4).map(|_| std::array::from_fn(|_| Tween::new(0.0))).collect(), tint: ColorTween::new(rgba(0.0, 0.0, 0.0, 0.0)), ready: false }
    }
    fn set(&mut self, shape: &[Tile], filled: usize, tint: Color) {
        let t = tile_targets(shape, self.size, filled);
        for (i, tile) in self.tiles.iter_mut().enumerate() {
            let v = [t[i].0, t[i].1, t[i].2, t[i].3, t[i].4];
            for k in 0..5 {
                if !self.ready {
                    tile[k].jump(v[k]);
                } else if k < 4 {
                    tile[k].set(v[k], 380.0, OVERSHOOT);
                } else {
                    tile[k].set(v[k], 200.0, Easing::Linear);
                }
            }
        }
        if !self.ready {
            self.tint = ColorTween::new(tint);
        } else {
            self.tint.set(tint, 200.0, Easing::Linear);
        }
        self.ready = true;
    }
    unsafe fn draw(&self, c: &Ctx, x: f32, y: f32) {
        let rects: Vec<_> = self.tiles.iter().map(|t| (t[0].value(), t[1].value(), t[2].value(), t[3].value(), t[4].value())).collect();
        draw_tiles(c, x, y, self.size, &rects, self.tint.value());
    }
    fn running(&self) -> bool {
        self.tint.running() || self.tiles.iter().any(|t| t.iter().any(|v| v.running()))
    }
}

fn home() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default())
}

fn kebab(name: &str) -> String {
    let mut out = String::new();
    let mut prev_lower = false;
    for ch in name.chars() {
        if ch.is_ascii_uppercase() && prev_lower {
            out.push('-');
        }
        prev_lower = ch.is_ascii_lowercase();
        out.push(ch.to_ascii_lowercase());
    }
    out
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    Layout(usize),
    Button(usize),
    Switch(usize),
    HotkeysHeader,
    Filter,
    List,
    Edit,
    RestartWhkd,
}

/// The panel's pieces, relative to its contents' top-left.
struct Layout {
    w: f32,
    h: f32,
    picker: Option<Rect>,
    buttons: Rect,
    switch: Option<Rect>,
    hotkeys: Option<Rect>,
    problem: Option<Rect>,
    filter: Option<Rect>,
    list: Option<Rect>,
    empty: Option<Rect>,
    actions: Option<Rect>,
}

fn lh(size: f32) -> f32 {
    size * 1.185
}

pub struct KomorebiControl {
    state: komorebi::State,
    version: Arc<Mutex<String>>,
    busy: Arc<AtomicBool>,
    companions: Vec<String>,
    slide_installed: bool,
    style: String,
    whkd_installed: bool,
    hotkeys_open: bool,
    file: Option<whkdrc::File>,
    filter: TextInput,
    scroll: f32,
    hover: Option<Hit>,
    pressed: Option<Hit>,
    bar_icon: LayoutIcon,
    header_icon: LayoutIcon,
    switch_x: Tween,
}

impl KomorebiControl {
    pub fn new() -> KomorebiControl {
        let companions = super::settings::read()
            .get("komorebiWith")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str()).filter(|x| matches!(*x, "whkd" | "masir" | "bar")).map(|x| format!("--{x}")).collect())
            .unwrap_or_else(|| vec!["--whkd".to_string()]);
        let slide = home().join(r".config\workspace-slide");
        let style = std::fs::read_to_string(slide.join("style")).map(|s| s.trim().to_string()).unwrap_or_default();
        let me = KomorebiControl {
            state: komorebi::State::default(),
            version: Arc::new(Mutex::new(String::new())),
            busy: Arc::new(AtomicBool::new(false)),
            companions,
            slide_installed: slide.join("workspace-slide.ps1").exists(),
            style: if style == "instant" { "instant".into() } else { "slide".into() },
            whkd_installed: whkdrc::path().exists(),
            hotkeys_open: false,
            file: None,
            filter: TextInput::default(),
            scroll: 0.0,
            hover: None,
            pressed: None,
            bar_icon: LayoutIcon::new(ICON),
            header_icon: LayoutIcon::new(28.0),
            switch_x: Tween::new(0.0),
        };
        me.check_version();
        me
    }

    fn check_version(&self) {
        let v = self.version.clone();
        std::thread::spawn(move || {
            use std::os::windows::process::CommandExt;
            if let Ok(o) = std::process::Command::new(r"C:\Program Files\komorebi\bin\komorebic.exe")
                .arg("--version")
                .creation_flags(crate::win::CREATE_NO_WINDOW)
                .output()
            {
                let first = String::from_utf8_lossy(&o.stdout).lines().next().unwrap_or("").trim().to_string();
                if !first.is_empty() {
                    *v.lock().unwrap() = first;
                    crate::host::notify();
                }
            }
        });
    }

    /// Runs a command; while it runs every button is disabled.
    fn run(&self, exe: &str, args: Vec<String>) {
        if self.busy.swap(true, Ordering::SeqCst) {
            return;
        }
        let busy = self.busy.clone();
        let exe = exe.to_string();
        std::thread::spawn(move || {
            use std::os::windows::process::CommandExt;
            let _ = std::process::Command::new(&exe).args(&args).creation_flags(crate::win::CREATE_NO_WINDOW).status();
            busy.store(false, Ordering::SeqCst);
            crate::host::notify();
        });
        crate::host::notify();
    }

    fn komorebic(&self, args: &[&str]) {
        self.run(r"C:\Program Files\komorebi\bin\komorebic.exe", args.iter().map(|s| s.to_string()).collect());
    }

    fn installed(&self) -> bool {
        self.state.connected || !self.version.lock().unwrap().is_empty()
    }

    fn running(&self) -> bool {
        self.state.connected
    }

    fn active(&self) -> Option<&komorebi::Workspace> {
        self.state.connected.then(|| self.state.workspaces.get(self.state.focused)).flatten()
    }

    fn state_color(&self, w: &World) -> Color {
        if !self.state.connected {
            w.theme.critical
        } else if self.state.paused {
            w.theme.warning
        } else {
            w.theme.accent
        }
    }

    fn shape(&self) -> (Vec<Tile>, usize) {
        let ws = self.active();
        let count = ws.map(|w| w.windows).unwrap_or(0);
        let layout = ws.map(|w| w.layout.clone()).unwrap_or_else(|| "BSP".into());
        (tiles(&layout, count.clamp(3, 4), ws.is_some_and(|w| w.monocle), ws.map(|w| w.tile).unwrap_or(true)), count)
    }

    fn rows(&self) -> Vec<whkdrc::Row> {
        self.file.as_ref().map(|f| whkdrc::rows(f, &self.filter.text)).unwrap_or_default()
    }

    fn list_content_height(&self) -> f32 {
        let rows = self.rows();
        let n = rows.len() as f32;
        rows.iter().map(|r| if matches!(r, whkdrc::Row::Title(_)) { 28.0 } else { 24.0 }).sum::<f32>() + (n - 1.0).max(0.0) * 2.0
    }

    fn layout(&self) -> Layout {
        let w = if self.hotkeys_open { 340.0 } else { 190.0 };
        let mut y = 0.0;
        let header = lh(15.0) + lh(11.0);
        y += header.max(28.0) + 10.0;
        y += lh(12.0) + 10.0; // state line
        let picker = self.running().then(|| {
            let r = Rect::new((w - 186.0) / 2.0, y, 186.0, 72.0);
            y += 72.0 + 10.0;
            r
        });
        let buttons = Rect::new(0.0, y, w, 66.0);
        y += 66.0 + 10.0;
        let switch = self.slide_installed.then(|| {
            let r = Rect::new(0.0, y, w, lh(12.0) + 6.0 + 32.0);
            y += r.h + 10.0;
            r
        });
        let mut problem = None;
        let mut filter = None;
        let mut list = None;
        let mut empty = None;
        let mut actions = None;
        let hotkeys = self.whkd_installed.then(|| {
            let top = y;
            y += 18.0;
            if self.hotkeys_open {
                if let Some(p) = self.file.as_ref().and_then(|f| f.problem.as_ref()) {
                    let _ = p;
                    y += 8.0;
                    problem = Some(Rect::new(0.0, y, w, lh(11.0) * 2.0));
                    y += lh(11.0) * 2.0;
                }
                y += 8.0;
                filter = Some(Rect::new(0.0, y, w, 30.0));
                y += 30.0;
                let content = self.list_content_height();
                if content > 0.0 {
                    y += 8.0;
                    let h = content.min(LIST_MAX);
                    list = Some(Rect::new(0.0, y, w, h));
                    y += h;
                } else {
                    y += 8.0;
                    empty = Some(Rect::new(0.0, y, w, lh(11.0)));
                    y += lh(11.0);
                }
                y += 8.0;
                actions = Some(Rect::new(0.0, y, w, 28.0));
                y += 28.0;
            }
            Rect::new(0.0, top, w, 18.0)
        });
        if hotkeys.is_none() {
            y -= 10.0;
        }
        Layout { w, h: y, picker, buttons, switch, hotkeys, problem, filter, list, empty, actions }
    }

    fn picker_cell(p: Rect, i: usize) -> Rect {
        Rect::new(p.x + (i % 5) as f32 * 38.0, p.y + (i / 5) as f32 * 38.0, 34.0, 34.0)
    }

    fn button_rect(b: Rect, i: usize) -> Rect {
        let bw = (b.w - 6.0) / 2.0;
        Rect::new(b.x + (i % 2) as f32 * (bw + 6.0), b.y + (i / 2) as f32 * 36.0, bw, 30.0)
    }

    fn switch_rect(s: Rect) -> Rect {
        Rect::new(s.x, s.y + lh(12.0) + 6.0, s.w, 32.0)
    }

    fn button_enabled(&self, i: usize) -> bool {
        let running = self.running();
        let enabled = if i == 0 { !running } else { running };
        enabled && !self.busy.load(Ordering::SeqCst)
    }

    fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        let l = self.layout();
        if let Some(p) = l.picker {
            for i in 0..LAYOUTS.len() {
                if Self::picker_cell(p, i).contains(x, y) {
                    return Some(Hit::Layout(i));
                }
            }
        }
        for i in 0..4 {
            if Self::button_rect(l.buttons, i).contains(x, y) {
                return Some(Hit::Button(i));
            }
        }
        if let Some(s) = l.switch {
            let r = Self::switch_rect(s);
            if r.contains(x, y) {
                return Some(Hit::Switch(if x < r.cx() { 0 } else { 1 }));
            }
        }
        if l.hotkeys.is_some_and(|h| h.contains(x, y)) {
            return Some(Hit::HotkeysHeader);
        }
        if l.filter.is_some_and(|f| f.contains(x, y)) {
            return Some(Hit::Filter);
        }
        if l.list.is_some_and(|f| f.contains(x, y)) {
            return Some(Hit::List);
        }
        if let Some(a) = l.actions {
            let bw = (a.w - 6.0) / 2.0;
            if Rect::new(a.x, a.y, bw, a.h).contains(x, y) {
                return Some(Hit::Edit);
            }
            if Rect::new(a.x + bw + 6.0, a.y, bw, a.h).contains(x, y) {
                return Some(Hit::RestartWhkd);
            }
        }
        None
    }

    fn click(&mut self, h: Hit) {
        match h {
            Hit::Layout(i) => {
                let current = self.active().is_some_and(|w| w.layout == LAYOUTS[i] && !w.monocle);
                if !current && !self.busy.load(Ordering::SeqCst) {
                    self.komorebic(&["change-layout", &kebab(LAYOUTS[i])]);
                }
            }
            Hit::Button(i) if self.button_enabled(i) => match i {
                0 => self.run(r"C:\Program Files\komorebi\bin\komorebic.exe", [vec!["start".to_string()], self.companions.clone()].concat()),
                1 => self.run(r"C:\Program Files\komorebi\bin\komorebic.exe", [vec!["stop".to_string()], self.companions.clone()].concat()),
                2 => {
                    let c = self.companions.join(" ");
                    let script = format!(
                        "komorebic stop {c}; $i = 0; while ((Get-Process komorebi -ErrorAction SilentlyContinue) -and $i++ -lt 50) {{ Start-Sleep -Milliseconds 200 }}; komorebic start {c}"
                    );
                    self.run("powershell.exe", vec!["-NoProfile".into(), "-NonInteractive".into(), "-Command".into(), script]);
                }
                _ => self.komorebic(&["toggle-pause"]),
            },
            Hit::Switch(i) => {
                let style = if i == 0 { "instant" } else { "slide" };
                if style != self.style {
                    if std::fs::write(home().join(r".config\workspace-slide\style"), style).is_ok() {
                        self.style = style.into();
                    }
                }
            }
            Hit::HotkeysHeader => self.set_hotkeys(!self.hotkeys_open),
            Hit::Edit => crate::win::spawn("notepad.exe", &[&whkdrc::path().to_string_lossy()]),
            Hit::RestartWhkd => crate::win::spawn(
                "powershell.exe",
                &[
                    "-NoProfile",
                    "-WindowStyle",
                    "Hidden",
                    "-Command",
                    "Stop-Process -Name whkd -Force -ErrorAction SilentlyContinue; Start-Process whkd -WindowStyle Hidden",
                ],
            ),
            _ => {}
        }
    }

    fn set_hotkeys(&mut self, open: bool) {
        self.hotkeys_open = open;
        self.scroll = 0.0;
        if open {
            let text = std::fs::read_to_string(whkdrc::path()).unwrap_or_default();
            self.file = Some(whkdrc::parse(&text));
            self.filter.focus();
        } else {
            self.filter.blur();
        }
    }

    unsafe fn button(c: &Ctx, w: &World, r: Rect, label: &str, usable: bool, hovered: bool, pressed: bool, radius: f32, size: f32) {
        let t = &w.theme;
        let fill = if !usable {
            rgba(0.0, 0.0, 0.0, 0.0)
        } else if pressed {
            t.control_pressed
        } else if hovered {
            t.control_hover
        } else {
            t.control
        };
        let o = if usable { 1.0 } else { 0.45 };
        c.rrect(r, radius, fill);
        c.stroke_rrect(r.inset(0.5), radius - 0.5, alpha(t.control_border, o), 1.0);
        c.text(label, r, &Font::new("Rubik", 400, size), alpha(t.text, o));
    }
}

impl Widget for KomorebiControl {
    fn prepare(&mut self, w: &World) {
        self.state = w.komorebi.lock().unwrap().clone();
        let (shape, filled) = self.shape();
        let tint = self.state_color(w);
        self.bar_icon.set(&shape, filled, tint);
        self.header_icon.set(&shape, filled, tint);
        let chosen = if self.style == "instant" { 0.0 } else { 1.0 };
        if self.switch_x.target() != chosen {
            self.switch_x.set(chosen, 260.0, Easing::OutCubic);
        }
    }

    fn length(&self, _w: &World) -> f32 {
        if self.installed() {
            ICON + 8.0
        } else {
            0.0
        }
    }

    fn draw(&mut self, _w: &World, c: &Ctx, r: Rect) {
        if r.h > 0.0 {
            unsafe { self.bar_icon.draw(c, r.cx() - ICON / 2.0, r.cy() - ICON / 2.0) };
        }
    }

    fn parts(&self, _w: &World, r: Rect) -> Vec<(u32, Rect)> {
        if r.h > 0.0 {
            vec![(0, r)]
        } else {
            Vec::new()
        }
    }

    fn popout_size(&self, _w: &World, _part: u32) -> (f32, f32) {
        let l = self.layout();
        (l.w, l.h)
    }

    fn popout_opened(&mut self, _w: &World, _part: u32) {
        // contents are created fresh on each open
        self.hotkeys_open = false;
        self.filter.clear();
        self.filter.blur();
        self.scroll = 0.0;
        self.check_version();
    }

    fn takes_focus(&self, _part: u32) -> bool {
        self.hotkeys_open
    }

    fn draw_popout(&mut self, w: &World, c: &Ctx, r: Rect, _part: u32) {
        let t = &w.theme;
        let l = self.layout();
        let at = |q: Rect| Rect::new(r.x + q.x, r.y + q.y, q.w, q.h);
        let left = |size: f32, weight: i32| Font::new("Rubik", weight, size).align(Align::Start);
        unsafe {
            // header
            let hh = (lh(15.0) + lh(11.0)).max(28.0);
            self.header_icon.draw(c, r.x, r.y + (hh - 28.0) / 2.0);
            let tx = r.x + 28.0 + 10.0;
            let ty = r.y + (hh - lh(15.0) - lh(11.0)) / 2.0;
            c.text("komorebi", Rect::new(tx, ty, l.w - 38.0, lh(15.0)), &left(15.0, 600), t.text);
            let v = self.version.lock().unwrap().clone();
            let v = if v.is_empty() { "Version unknown".to_string() } else { v };
            c.text(&v, Rect::new(tx, ty + lh(15.0), l.w - 38.0, lh(11.0)), &left(11.0, 400), t.text_secondary);

            // state line
            let sy = r.y + hh + 10.0;
            let state = if !self.state.connected {
                "Stopped"
            } else if self.state.paused {
                "Paused"
            } else {
                "Running"
            };
            let line = match self.active() {
                Some(ws) => format!("{} · {}", state, ws.layout),
                None => state.to_string(),
            };
            c.text(&line, Rect::new(r.x, sy, l.w, lh(12.0)), &left(12.0, 600), self.state_color(w));

            // layout picker
            if let Some(p) = l.picker {
                for (i, name) in LAYOUTS.iter().enumerate() {
                    let cell = at(Self::picker_cell(p, i));
                    let current = self.active().is_some_and(|ws| ws.layout == *name && !ws.monocle);
                    if current {
                        c.rrect(cell, 10.0, alpha(t.accent, 0.18));
                    } else if self.hover == Some(Hit::Layout(i)) {
                        c.rrect(cell, 10.0, t.control_hover);
                    }
                    let tint = if current { t.accent } else { t.text_secondary };
                    let rects = tile_targets(&tiles(name, 3, false, true), 20.0, 3);
                    draw_tiles(c, cell.cx() - 10.0, cell.cy() - 10.0, 20.0, &rects, tint);
                }
            }

            // buttons
            let labels = ["Start", "Stop", "Reload", if self.state.paused { "Resume" } else { "Pause" }];
            for (i, label) in labels.iter().enumerate() {
                let br = at(Self::button_rect(l.buttons, i));
                let usable = self.button_enabled(i);
                Self::button(c, w, br, label, usable, usable && self.hover == Some(Hit::Button(i)), usable && self.pressed == Some(Hit::Button(i)), 8.0, 12.0);
            }

            // workspace switch
            if let Some(s) = l.switch {
                let s = at(s);
                c.text("Workspace switch", Rect::new(s.x, s.y, s.w, lh(12.0)), &left(12.0, 600), t.text_secondary);
                let tr = Self::switch_rect(s);
                c.rrect(tr, 9.0, t.control);
                c.stroke_rrect(tr.inset(0.5), 8.5, t.control_border, 1.0);
                let half = (tr.w - 6.0) / 2.0;
                let pill = Rect::new(tr.x + 3.0 + self.switch_x.value() * half, tr.y + 3.0, half, 26.0);
                c.rrect(pill, 7.0, alpha(t.accent, 0.22));
                c.stroke_rrect(pill.inset(0.5), 6.5, alpha(t.accent, 0.45), 1.0);
                for (i, (icon, label, style)) in [(0xea0bu32, "Instant", "instant"), (0xe9ec, "Hyprland", "slide")].iter().enumerate() {
                    let cell = Rect::new(tr.x + 3.0 + i as f32 * half, tr.y + 3.0, half, 26.0);
                    let current = self.style == *style;
                    let col = if current { t.text } else { t.text_secondary };
                    let f = Font::new("Rubik", if current { 600 } else { 400 }, 12.0);
                    let tw = c.g.measure(label, &f, 1000.0).0;
                    let total = 15.0 + 5.0 + tw;
                    let x0 = cell.cx() - total / 2.0;
                    c.icon(*icon, Rect::new(x0, cell.y, 15.0, cell.h), 15.0, col);
                    c.text(label, Rect::new(x0 + 20.0, cell.y, tw + 2.0, cell.h), &f.align(Align::Start), col);
                }
            }

            // whkd hotkeys
            if let Some(h) = l.hotkeys {
                let h = at(h);
                let col = if self.hover == Some(Hit::HotkeysHeader) { t.text } else { t.text_secondary };
                c.text("whkd hotkeys", Rect::new(h.x, h.y, h.w - 24.0, h.h), &left(12.0, 600), col);
                c.icon(if self.hotkeys_open { 0xe5ce } else { 0xe5cf }, Rect::new(h.right() - 18.0, h.y, 18.0, 18.0), 18.0, col);
            }
            if let (Some(p), Some(f)) = (l.problem, self.file.as_ref()) {
                if let Some(prob) = &f.problem {
                    c.text(&whkdrc::problem_text(prob), at(p), &left(11.0, 400).wrap(), t.warning);
                }
            }
            if let Some(f) = l.filter {
                let f = at(f);
                c.rrect(f, 8.0, alpha(t.text, 0.07));
                self.filter.draw(
                    c,
                    Rect::new(f.x + 10.0, f.y, f.w - 20.0, f.h),
                    &Font::new("Rubik", 400, 12.0),
                    t.text,
                    t.accent,
                    ("Filter by key, command or category", t.text_tertiary),
                );
            }
            if let Some(lr) = l.list {
                let lr = at(lr);
                let max_scroll = (self.list_content_height() - lr.h).max(0.0);
                self.scroll = self.scroll.clamp(0.0, max_scroll);
                c.clip(lr, || {
                    let mut y = lr.y - self.scroll;
                    for row in self.rows() {
                        match row {
                            whkdrc::Row::Title(s) => {
                                if y + 28.0 >= lr.y && y <= lr.bottom() {
                                    c.text(&s, Rect::new(lr.x, y + 28.0 - 3.0 - lh(11.0), lr.w, lh(11.0)), &left(11.0, 600), t.accent);
                                }
                                y += 28.0 + 2.0;
                            }
                            whkdrc::Row::Hotkey { keys, what } => {
                                if y + 24.0 >= lr.y && y <= lr.bottom() {
                                    let mut x = lr.x;
                                    let f = Font::new("Rubik", 400, 11.0);
                                    for k in &keys {
                                        let kw = (c.g.measure(k, &f, 1000.0).0 + 10.0).max(20.0);
                                        let cap = Rect::new(x, y + 2.0, kw, 20.0);
                                        c.rrect(cap, 5.0, alpha(t.text, 0.09));
                                        c.stroke_rrect(cap.inset(0.5), 4.5, alpha(t.text, 0.14), 1.0);
                                        c.text(k, cap, &f, t.text);
                                        x += kw + 3.0;
                                    }
                                    let dx = x - 3.0 + 8.0;
                                    c.text(&what, Rect::new(dx, y, lr.right() - dx, 24.0), &left(11.0, 400), t.text_secondary);
                                }
                                y += 24.0 + 2.0;
                            }
                        }
                    }
                });
            }
            if let Some(e) = l.empty {
                let msg = if self.file.as_ref().is_some_and(|f| f.hotkeys.is_empty()) { "No hotkeys in whkdrc" } else { "No hotkey matches" };
                c.text(msg, at(e), &left(11.0, 400), t.text_tertiary);
            }
            if let Some(a) = l.actions {
                let a = at(a);
                let bw = (a.w - 6.0) / 2.0;
                for (i, (label, hit)) in [("Edit whkdrc", Hit::Edit), ("Restart whkd", Hit::RestartWhkd)].iter().enumerate() {
                    let br = Rect::new(a.x + i as f32 * (bw + 6.0), a.y, bw, a.h);
                    Self::button(c, w, br, label, true, self.hover == Some(*hit), false, 8.0, 12.0);
                }
            }
        }
    }

    fn popout_input(&mut self, _w: &World, ev: &Input, r: Rect, _part: u32) -> bool {
        let local = |x: f32, y: f32| (x - r.x, y - r.y);
        match *ev {
            Input::Move(x, y) => {
                let (lx, ly) = local(x, y);
                let h = self.hit(lx, ly);
                let changed = h != self.hover;
                self.hover = h;
                changed
            }
            Input::Down(x, y, Button::Left) => {
                let (lx, ly) = local(x, y);
                self.pressed = self.hit(lx, ly);
                true
            }
            Input::Up(x, y, Button::Left) => {
                let (lx, ly) = local(x, y);
                let h = self.hit(lx, ly);
                if let (Some(p), Some(h)) = (self.pressed.take(), h) {
                    if p == h {
                        self.click(h);
                    }
                }
                true
            }
            Input::Wheel(x, y, d) => {
                let (lx, ly) = local(x, y);
                if self.layout().list.is_some_and(|l| l.contains(lx, ly)) {
                    self.scroll -= d / 120.0 * 48.0;
                    return true;
                }
                false
            }
            Input::Key { vk: VK_ESCAPE, down: true } if self.hotkeys_open => {
                if self.filter.text.is_empty() {
                    self.set_hotkeys(false);
                } else {
                    self.filter.clear();
                    self.scroll = 0.0;
                }
                true
            }
            Input::Key { .. } | Input::Char(_) if self.hotkeys_open => {
                let changed = self.filter.input(ev);
                if changed {
                    self.scroll = 0.0;
                }
                changed
            }
            _ => false,
        }
    }

    fn animating(&self) -> bool {
        self.bar_icon.running() || self.header_icon.running() || self.switch_x.running() || (self.hotkeys_open && self.filter.animating())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bsp() {
        assert_eq!(tiles("BSP", 4, false, true), vec![[0.0, 0.0, 0.5, 1.0], [0.5, 0.0, 0.5, 0.5], [0.5, 0.5, 0.25, 0.5], [0.75, 0.5, 0.25, 0.5]]);
        assert_eq!(kebab("RightMainVerticalStack"), "right-main-vertical-stack");
        assert_eq!(kebab("BSP"), "bsp");
    }
    #[test]
    fn std_easing_used() {

    }
}
