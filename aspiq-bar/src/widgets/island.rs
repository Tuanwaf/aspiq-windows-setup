// The mini player island ("Frame Media", specs/FrameDashboard.md 7): while media is pinned (the Media tab's Pin pill,
// mediaPinned in settings.json) and something is playing, a small panel hangs from the top bar's middle with the cover,
// "title · artist" and six bass bars. Opening the dashboard (from the same spot) hides it; closing it brings it back.
// A click plays or pauses.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::ui::{font, lh, width, RUBIK};
use super::{DrawerCmd, Widget, World};
use crate::gfx::*;
use crate::media;
use crate::panel::Shape;
use crate::scene::{Button, Input};

/// The dashboard is open (set by it): the island makes way.
pub static DASHBOARD_SHOWN: AtomicBool = AtomicBool::new(false);
/// mediaPinned, read at start and kept current by the dashboard's Pin pill.
static PINNED: AtomicBool = AtomicBool::new(false);

pub fn set_pinned(on: bool) {
    PINNED.store(on, Ordering::Relaxed);
}

/// mediaPinned from settings.json (ASPIQ_PIN_MEDIA set: pinned, for shots that mustn't change the real setting).
fn pinned_setting() -> bool {
    std::env::var_os("ASPIQ_PIN_MEDIA").is_some() || super::settings::bool("mediaPinned").unwrap_or(false)
}

const COVER: f32 = 24.0;
const LABEL_W: f32 = 260.0;
const GAP: f32 = 10.0;
const BANDS: usize = 6;
const BAR_W: f32 = 2.0;
const BAR_GAP: f32 = 2.0;
/// Its opening waits this long after start (YASB's one-shot timer), so it doesn't pop up mid-login.
const START_DELAY: Duration = Duration::from_millis(1500);

pub struct MediaIsland {
    started: Instant,
    want: bool,
    cmd: Option<DrawerCmd>,
    media: media::Media,
    shown: bool,
}

impl MediaIsland {
    pub fn new() -> MediaIsland {
        set_pinned(pinned_setting());
        MediaIsland { started: Instant::now(), want: false, cmd: None, media: media::Media::default(), shown: false }
    }

    fn bars_w() -> f32 {
        BANDS as f32 * BAR_W + (BANDS - 1) as f32 * BAR_GAP
    }

    fn playing(&self) -> bool {
        self.media.available && self.media.playing
    }
}

impl Widget for MediaIsland {
    fn prepare(&mut self, _w: &World) {
        self.media = media::get();
        let want = PINNED.load(Ordering::Relaxed)
            && self.media.available
            && !DASHBOARD_SHOWN.load(Ordering::Relaxed)
            && self.started.elapsed() >= START_DELAY;
        if want != self.want {
            self.want = want;
            self.cmd = Some(if want { DrawerCmd::Open(false) } else { DrawerCmd::Close });
        }
        if self.shown && self.playing() {
            crate::levels::want(BANDS);
        }
    }

    fn second(&mut self, _w: &World) -> bool {
        // a change made elsewhere (the welcome guide, YASB) shows up within a second
        let on = pinned_setting();
        let changed = on != PINNED.load(Ordering::Relaxed);
        set_pinned(on);
        changed
    }

    fn length(&self, _w: &World) -> f32 {
        0.0
    }

    fn draw(&mut self, _w: &World, _c: &Ctx, _r: Rect) {}

    fn drawer(&self) -> Option<crate::drawer::Spec> {
        Some(crate::drawer::Spec {
            align: crate::drawer::Align::Center,
            bar_holds_open: false,
            shape: Shape { fillet: 12.0, corner: 18.0, padding: 6.0 },
            ..Default::default()
        })
    }

    fn drawer_cmd(&mut self) -> Option<DrawerCmd> {
        self.cmd.take()
    }

    fn drawer_keep_open(&self) -> bool {
        self.want
    }

    fn drawer_state(&mut self, _w: &World, shown: bool, _pinned: bool) {
        self.shown = shown;
        crate::media::set_fast(shown || DASHBOARD_SHOWN.load(Ordering::Relaxed));
    }

    fn drawer_size(&self, _w: &World) -> (f32, f32) {
        (COVER + GAP + LABEL_W + GAP + Self::bars_w() + 4.0, COVER)
    }

    fn draw_drawer(&mut self, w: &World, c: &Ctx, r: Rect) {
        let t = &w.theme;
        let m = &self.media;
        unsafe {
            // cover: rounded 12 (corner 18 - padding 6), a card-coloured placeholder until the picture is decoded
            let cover = Rect::new(r.x, r.y + (r.h - COVER) / 2.0, COVER, COVER);
            let img = m.art.as_ref().and_then(|a| decode_bytes(&w.g, &format!("art{}", m.art_rev), a, 48));
            match img {
                Some(img) => c.clip_rrect(cover, 12.0, || super::ui::image_cover(c, &img, cover, 1.0)),
                None => c.rrect(cover, 12.0, t.card),
            }
            // "title · artist", centred in a fixed width; cut with … when too long
            let label = Rect::new(cover.right() + GAP, r.y, LABEL_W, r.h);
            let f = Font::new(RUBIK, 600, 12.0);
            let title = if m.title.is_empty() { "Unknown".to_string() } else { m.title.clone() };
            let rest = if m.artist.is_empty() { String::new() } else { format!(" · {}", m.artist) };
            let (tw, rw) = (width(&w.g, &title, &f), width(&w.g, &rest, &f));
            let lt = Rect::new(label.x, label.cy() - lh(12.0) / 2.0, label.w, lh(12.0));
            if tw + rw <= LABEL_W {
                let x = lt.x + (LABEL_W - tw - rw) / 2.0;
                c.text(&title, Rect::new(x, lt.y, tw + 1.0, lt.h), &f, t.text);
                c.text(&rest, Rect::new(x + tw, lt.y, rw + 1.0, lt.h), &f, t.text_secondary);
            } else if tw < LABEL_W - 40.0 {
                c.text(&title, Rect::new(lt.x, lt.y, tw + 1.0, lt.h), &f, t.text);
                c.text(&rest, Rect::new(lt.x + tw, lt.y, LABEL_W - tw, lt.h), &Font { trim: true, ..f }, t.text_secondary);
            } else {
                c.text(&title, lt, &Font { trim: true, ..f }, t.text);
            }
            // six bass bars growing both ways from the middle
            let lv = if self.playing() { crate::levels::levels(BANDS) } else { vec![0.0; BANDS] };
            let x0 = label.right() + GAP;
            for (i, l) in lv.iter().enumerate() {
                let h = 2.0 + l.clamp(0.0, 1.0) * 14.0;
                let x = x0 + i as f32 * (BAR_W + BAR_GAP);
                c.rrect(Rect::new(x, r.cy() - h / 2.0, BAR_W, h), 1.0, t.accent);
            }
        }
        let _ = font;
    }

    fn drawer_input(&mut self, _w: &World, ev: &Input, r: Rect) -> bool {
        if let Input::Up(x, y, Button::Left) = *ev {
            // the panel's padding counts too
            if Rect::new(r.x - 6.0, r.y - 6.0, r.w + 12.0, r.h + 12.0).contains(x, y) {
                media::play_pause();
                return true;
            }
        }
        false
    }

    fn animating(&self) -> bool {
        self.shown && self.playing()
    }
}
