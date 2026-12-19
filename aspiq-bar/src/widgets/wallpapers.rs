// FrameWallpapers (specs/FrameWallpapers.md): Alt+Shift+U grows a 3-column grid of wallpapers down out of the top
// bar's middle: a Random card, then every Wallpaper Engine wallpaper (or picture in the folder). Picking one sets it
// and recolours the theme.

use std::collections::HashMap;
use std::sync::Mutex;

use super::ui::{font, lh, Fit, Ui};
use super::{DrawerCmd, Widget, World};
use crate::gfx::*;
use crate::scene::{Button, Input};
use crate::wallpapers;

const COLS: usize = 3;
const CARD_W: f32 = 200.0;
const CARD_H: f32 = 112.0;
const CELL_W: f32 = 212.0;
const CELL_H: f32 = 154.0;
const GRID_W: f32 = 636.0;
const GRID_H: f32 = 554.0;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    Card(usize),
}

// ---------------------------------------------------------------- thumbnails, decoded on a worker

type Pixels = (u32, u32, Vec<u8>);
static THUMBS: std::sync::LazyLock<Mutex<(HashMap<String, Option<Pixels>>, Vec<String>, bool)>> = std::sync::LazyLock::new(|| Mutex::new((HashMap::new(), Vec::new(), false)));

fn decode(wic: &windows::Win32::Graphics::Imaging::IWICImagingFactory, path: &str) -> Option<Pixels> {
    use windows::Win32::Graphics::Imaging::*;
    unsafe {
        let dec = wic.CreateDecoderFromFilename(&windows::core::HSTRING::from(path), None, windows::Win32::Foundation::GENERIC_READ, WICDecodeMetadataCacheOnDemand).ok()?;
        let frame = dec.GetFrame(0).ok()?;
        let (mut w, mut h) = (0u32, 0u32);
        frame.GetSize(&mut w, &mut h).ok()?;
        // cover 400 x 224 (2x the card), aspect kept
        let k = (400.0 / w.max(1) as f32).max(224.0 / h.max(1) as f32).min(1.0);
        let (tw, th) = (((w as f32 * k).round() as u32).max(1), ((h as f32 * k).round() as u32).max(1));
        let scaler = wic.CreateBitmapScaler().ok()?;
        scaler.Initialize(&frame, tw, th, WICBitmapInterpolationModeFant).ok()?;
        let conv = wic.CreateFormatConverter().ok()?;
        conv.Initialize(&scaler, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut).ok()?;
        let mut buf = vec![0u8; (tw * th * 4) as usize];
        conv.CopyPixels(std::ptr::null(), tw * 4, &mut buf).ok()?;
        Some((tw, th, buf))
    }
}

/// Queues a thumbnail; returns it once decoded.
fn thumb(path: &str) -> Option<Pixels> {
    let mut t = THUMBS.lock().unwrap();
    if let Some(p) = t.0.get(path) {
        return p.clone();
    }
    if !t.1.iter().any(|q| q == path) {
        t.1.push(path.to_string());
    }
    if !t.2 {
        t.2 = true;
        std::thread::spawn(|| unsafe {
            use windows::Win32::System::Com::*;
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let Ok(wic) = CoCreateInstance::<_, windows::Win32::Graphics::Imaging::IWICImagingFactory>(&windows::Win32::Graphics::Imaging::CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) else { return };
            loop {
                let next = {
                    let mut t = THUMBS.lock().unwrap();
                    if t.1.is_empty() {
                        t.2 = false;
                        None
                    } else {
                        Some(t.1.remove(0))
                    }
                };
                let Some(p) = next else { break };
                let px = decode(&wic, &p);
                THUMBS.lock().unwrap().0.insert(p, px);
                crate::host::notify();
            }
        });
    }
    None
}

thread_local! {
    static BITMAPS: std::cell::RefCell<HashMap<String, Option<windows::Win32::Graphics::Imaging::IWICBitmapSource>>> = Default::default();
}

fn bitmap(g: &Gfx, path: &str) -> Option<windows::Win32::Graphics::Imaging::IWICBitmapSource> {
    use windows::core::Interface;
    if let Some(b) = BITMAPS.with(|m| m.borrow().get(path).cloned()) {
        return b;
    }
    let (w, h, px) = thumb(path)?;
    let b = unsafe { g.wic.CreateBitmapFromMemory(w, h, &windows::Win32::Graphics::Imaging::GUID_WICPixelFormat32bppPBGRA, w * 4, &px).ok().and_then(|b| b.cast().ok()) };
    BITMAPS.with(|m| m.borrow_mut().insert(path.to_string(), b.clone()));
    b
}

// ---------------------------------------------------------------- the widget

pub struct Wallpapers {
    list: wallpapers::List,
    current: usize,
    hover: Option<usize>,
    pressed: Option<usize>,
    scroll: f32,
    shown: bool,
    cmd: Option<DrawerCmd>,
    hotkey: String,
}

impl Wallpapers {
    pub fn new() -> Wallpapers {
        wallpapers::refresh();
        Wallpapers {
            list: wallpapers::List::default(),
            current: 0,
            hover: None,
            pressed: None,
            scroll: 0.0,
            shown: false,
            cmd: None,
            hotkey: super::settings::string("wallpapersHotkey").unwrap_or_else(|| "alt+shift+u".into()),
        }
    }

    fn count(&self) -> usize {
        self.list.items.len() + 1
    }

    fn selected(&self) -> Option<usize> {
        self.list.items.iter().position(|i| i.folder.eq_ignore_ascii_case(&self.list.current)).map(|i| i + 1)
    }

    fn max_scroll(&self) -> f32 {
        let rows = self.count().div_ceil(COLS) as f32;
        (rows * CELL_H - GRID_H).max(0.0)
    }

    /// Scrolls the least so the current card is in view.
    fn contain(&mut self) {
        let top = (self.current / COLS) as f32 * CELL_H;
        if top < self.scroll {
            self.scroll = top;
        } else if top + CELL_H > self.scroll + GRID_H {
            self.scroll = top + CELL_H - GRID_H;
        }
        self.scroll = self.scroll.clamp(0.0, self.max_scroll());
    }

    fn pick(&mut self, i: usize) {
        if self.list.items.is_empty() {
            return;
        }
        wallpapers::pick(if i == 0 { None } else { Some(i - 1) });
        self.cmd = Some(DrawerCmd::Close);
    }

    fn layout(&self, w: &World) -> Ui<Hit> {
        let t = &w.theme;
        let mut ui = Ui::default();
        ui.push_clip(Rect::new(0.0, 0.0, GRID_W, GRID_H));
        let sel = self.selected().unwrap_or(0);
        let first_row = (self.scroll / CELL_H).floor() as usize;
        let last_row = ((self.scroll + GRID_H) / CELL_H).ceil() as usize;
        for i in first_row * COLS..((last_row + 1) * COLS).min(self.count()) {
            let (col, row) = (i % COLS, i / COLS);
            let f = Rect::new(col as f32 * CELL_W + 6.0, row as f32 * CELL_H + 6.0 - self.scroll, CARD_W, CARD_H);
            ui.rrect(f, 10.0, t.background_secondary);
            let item = if i == 0 { self.list.items.first() } else { self.list.items.get(i - 1) };
            if let Some(img) = item.and_then(|it| bitmap(&w.g, &it.preview)) {
                ui.image(img, f, 1.0, Fit::Cover, Some(10.0));
            }
            if i == 0 {
                // desaturated and darkened
                ui.rrect(f, 10.0, rgba(0.08, 0.08, 0.1, 0.45));
                ui.text("shuffle", f, Font::new(ICONS, 400, 26.0), rgba(1.0, 1.0, 1.0, 1.0));
            }
            let current = i == sel && i != 0;
            if i == self.current && i != 0 && current {
                ui.stroke(f.inset(1.0), 9.0, t.accent, 2.0);
            } else if current {
                ui.stroke(f.inset(1.0), 9.0, t.accent, 2.0);
            } else if self.hover == Some(i) || self.current == i {
                ui.stroke(f.inset(1.0), 9.0, t.border, 2.0);
            }
            if current {
                let b = Rect::new(f.right() - 28.0, f.y + 8.0, 20.0, 20.0);
                ui.circle(b.cx(), b.cy(), 10.0, t.accent);
                ui.text("check", b, Font::new(ICONS, 400, 11.0), t.text_on_accent);
            }
            let title = if i == 0 { "Random" } else { item.map(|it| it.title.as_str()).unwrap_or("") };
            let strong = i == 0 || current;
            ui.text(title, Rect::new(f.x, f.bottom() + 6.0, CARD_W, lh(12.0)), font(12.0, if strong { 600 } else { 400 }), if strong { t.text } else { t.text_secondary });
            ui.hit(Hit::Card(i), f);
        }
        // scroll bar
        let max = self.max_scroll();
        if max > 0.0 {
            let total = max + GRID_H;
            let th = (GRID_H * GRID_H / total).max(24.0);
            let ty = (GRID_H - th) * self.scroll / max;
            ui.rrect(Rect::new(GRID_W - 4.0, ty, 3.0, th), 1.5, alpha(t.text, 0.4));
        }
        ui.pop_clip();
        ui
    }
}

impl Widget for Wallpapers {
    fn prepare(&mut self, _w: &World) {
        if self.shown {
            let l = wallpapers::get();
            if l.items.len() != self.list.items.len() || l.current != self.list.current {
                self.list = l;
            }
        }
    }

    fn length(&self, _w: &World) -> f32 {
        0.0
    }

    fn draw(&mut self, _w: &World, _c: &Ctx, _r: Rect) {}

    fn drawer(&self) -> Option<crate::drawer::Spec> {
        Some(crate::drawer::Spec { bar_holds_open: false, ..Default::default() })
    }

    fn drawer_size(&self, _w: &World) -> (f32, f32) {
        (GRID_W, GRID_H)
    }

    fn draw_drawer(&mut self, w: &World, c: &Ctx, r: Rect) {
        self.layout(w).draw(c, (r.x, r.y));
    }

    fn drawer_input(&mut self, w: &World, ev: &Input, r: Rect) -> bool {
        let ui = self.layout(w);
        let at = |x: f32, y: f32| match ui.at(x - r.x, y - r.y) {
            Some(Hit::Card(i)) => Some(i),
            None => None,
        };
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
            Input::Wheel(_, _, d) => {
                self.scroll = (self.scroll - d / 120.0 * CELL_H / 2.0).clamp(0.0, self.max_scroll());
                true
            }
            Input::Down(x, y, Button::Left) => {
                self.pressed = at(x, y);
                if let Some(i) = self.pressed {
                    self.current = i;
                }
                true
            }
            Input::Up(x, y, Button::Left) => {
                if let Some(i) = self.pressed.take().filter(|&i| at(x, y) == Some(i)) {
                    self.pick(i);
                }
                true
            }
            Input::Key { vk, down: true } => {
                let n = self.count();
                match vk {
                    0x25 => self.current = self.current.saturating_sub(1),
                    0x27 => self.current = (self.current + 1).min(n - 1),
                    0x26 => self.current = self.current.saturating_sub(COLS),
                    0x28 => self.current = (self.current + COLS).min(n - 1),
                    0x0D => {
                        let i = self.current;
                        self.pick(i);
                        return true;
                    }
                    _ => return false,
                }
                self.contain();
                true
            }
            _ => false,
        }
    }

    fn drawer_cmd(&mut self) -> Option<DrawerCmd> {
        self.cmd.take()
    }

    fn drawer_state(&mut self, _w: &World, shown: bool, _pinned: bool) {
        if shown && !self.shown {
            wallpapers::refresh();
            self.list = wallpapers::get();
            self.current = self.selected().unwrap_or(0);
            self.contain();
        }
        self.shown = shown;
        if !shown {
            self.hover = None;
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
        self.cmd = Some(DrawerCmd::Toggle);
    }
}
