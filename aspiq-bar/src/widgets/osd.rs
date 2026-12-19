// FrameOsd (specs/FrameOsd.md): volume and brightness as two tall sliders in a drawer in the middle of the right
// border; opens while its 200 px stretch is hovered and for 1.5 s after the volume or mute changes.

use std::time::{Duration, Instant};

use super::{DrawerCmd, Widget, World};
use crate::anim::{Tween, STANDARD};
use crate::gfx::*;
use crate::scene::{Button, Input};
use crate::{audio, brightness};

const HOVER_LENGTH: f32 = 200.0;
const FLASH_MS: u64 = 1500;
const W: f32 = 40.0;
const H: f32 = 180.0;

pub struct Osd {
    started: Instant,
    hovered: bool,
    cmd: Option<DrawerCmd>,
    flash_until: Option<Instant>,
    last: Option<(i32, bool)>,
    out: audio::Flow,
    bright: (bool, i32),
    /// fill heights (volume, brightness), eased unless dragging
    fill: [Tween; 2],
    drag: Option<usize>,
}

impl Osd {
    pub fn new() -> Osd {
        Osd {
            started: Instant::now(),
            hovered: false,
            cmd: None,
            flash_until: None,
            last: None,
            out: Default::default(),
            bright: (false, -1),
            fill: [Tween::new(W), Tween::new(W)],
            drag: None,
        }
    }

    /// The sliders shown: (which, rect) with 0 = volume, 1 = brightness.
    fn sliders(&self, r: Rect) -> Vec<(usize, Rect)> {
        let mut v = Vec::new();
        let mut x = r.x;
        if self.out.available {
            v.push((0, Rect::new(x, r.y, W, H)));
            x += W + 12.0;
        }
        if self.bright.0 {
            v.push((1, Rect::new(x, r.y, W, H)));
        }
        v
    }

    fn value(&self, i: usize) -> i32 {
        if i == 0 {
            self.out.volume
        } else {
            self.bright.1.max(0)
        }
    }

    fn set(&mut self, i: usize, v: i32) {
        let v = v.clamp(0, 100);
        if i == 0 {
            audio::set_volume(false, v);
            self.out.volume = v;
        } else {
            brightness::set(v);
            self.bright.1 = v;
        }
        self.retarget(true);
    }

    fn retarget(&mut self, now: bool) {
        for i in 0..2 {
            let h = W.max(H * self.value(i) as f32 / 100.0);
            if now || self.drag == Some(i) {
                self.fill[i].jump(h);
            } else {
                self.fill[i].set(h, 150.0, STANDARD);
            }
        }
    }

    fn flash(&mut self) {
        if self.started.elapsed() < Duration::from_millis(2000) {
            return;
        }
        self.cmd = Some(DrawerCmd::Open(false));
        self.flash_until = Some(Instant::now() + Duration::from_millis(FLASH_MS));
    }
}

impl Widget for Osd {
    fn prepare(&mut self, _w: &World) {
        self.out = audio::output();
        self.bright = brightness::get();
        let now = (self.out.volume, self.out.muted);
        if self.last.is_some_and(|l| l != now) {
            self.flash();
        }
        if self.last.is_none() {
            self.retarget(true);
        }
        self.last = Some(now);
        self.retarget(false);
        if self.flash_until.is_some_and(|t| Instant::now() >= t) {
            self.flash_until = None;
        }
    }

    fn length(&self, _w: &World) -> f32 {
        HOVER_LENGTH
    }

    fn draw(&mut self, _w: &World, _c: &Ctx, _r: Rect) {}

    fn input(&mut self, _w: &World, ev: &Input, r: Rect) -> bool {
        let was = self.hovered;
        match *ev {
            Input::Move(x, y) => self.hovered = r.contains(x, y),
            Input::Leave => self.hovered = false,
            _ => {}
        }
        if self.hovered && !was {
            self.cmd = Some(DrawerCmd::Open(false));
        }
        false
    }

    fn drawer(&self) -> Option<crate::drawer::Spec> {
        Some(crate::drawer::Spec::default())
    }

    fn drawer_size(&self, _w: &World) -> (f32, f32) {
        let n = self.out.available as i32 + self.bright.0 as i32;
        match n {
            0 => (0.0, H),
            1 => (W, H),
            _ => (2.0 * W + 12.0, H),
        }
    }

    fn draw_drawer(&mut self, w: &World, c: &Ctx, r: Rect) {
        let t = &w.theme;
        for (i, s) in self.sliders(r) {
            let fh = self.fill[i].value();
            let dimmed = i == 0 && self.out.muted;
            let glyph = if i == 1 {
                0xe3ab
            } else if self.out.muted {
                0xe04f
            } else {
                0xe050
            };
            unsafe {
                c.rrect(s, W / 2.0, t.card);
                c.rrect(Rect::new(s.x, s.bottom() - fh, W, fh), W / 2.0, if dimmed { t.text_tertiary } else { t.accent });
                c.icon(glyph, Rect::new(s.x, s.bottom() - W, W, W), 16.0, t.text_on_accent);
            }
        }
    }

    fn drawer_input(&mut self, _w: &World, ev: &Input, r: Rect) -> bool {
        let sliders = self.sliders(r);
        let at = |x: f32, y: f32| sliders.iter().find(|(_, s)| s.contains(x, y)).copied();
        let level = |s: Rect, y: f32| (((1.0 - (y - s.y) / s.h).clamp(0.0, 1.0)) * 100.0).round() as i32;
        match *ev {
            Input::Down(x, y, Button::Left) => {
                let Some((i, s)) = at(x, y) else { return false };
                // the volume icon only toggles mute
                if i == 0 && y >= s.bottom() - W {
                    audio::toggle_mute(false);
                    return true;
                }
                self.drag = Some(i);
                self.set(i, level(s, y));
                true
            }
            Input::Move(_, y) => {
                let Some(i) = self.drag else { return false };
                if let Some((_, s)) = sliders.iter().find(|(k, _)| *k == i) {
                    self.set(i, level(*s, y));
                }
                true
            }
            Input::Up(..) => self.drag.take().is_some(),
            Input::Wheel(x, y, d) => {
                let Some((i, _)) = at(x, y) else { return false };
                let v = self.value(i) + if d > 0.0 { 2 } else { -2 };
                self.set(i, v);
                true
            }
            _ => false,
        }
    }

    fn drawer_keep_open(&self) -> bool {
        self.hovered || self.flash_until.is_some() || self.drag.is_some()
    }

    fn drawer_cmd(&mut self) -> Option<DrawerCmd> {
        self.cmd.take()
    }

    fn animating(&self) -> bool {
        self.fill.iter().any(|f| f.running()) || self.flash_until.is_some()
    }
}
