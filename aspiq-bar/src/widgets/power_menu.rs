// FramePowerMenu (specs/FramePowerMenu.md): a power glyph that opens a full-screen "solar system": the user's
// picture, name and account type as the sun, each power action a planet orbiting it on its own ellipse.

use std::time::Instant;

use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

use super::ui::{self, lh};
use super::{World, Widget};
use crate::anim::{Easing, Tween, STANDARD};
use crate::gfx::*;
use crate::scene::{Button, Input};

const ICON: f32 = 16.0;
const AVATAR: f32 = 96.0;
const DIM: f32 = 0.60;
const ORBIT_PERIOD: f64 = 30.0;
const EXIT: Easing = Easing::Bezier(0.3, 0.0, 0.8, 0.15);

const BUTTONS: [(&str, &str, u32); 5] =
    [("lock", "Lock", 0xe897), ("signout", "Sign out", 0xe9ba), ("sleep", "Sleep", 0xef44), ("restart", "Restart", 0xf053), ("shutdown", "Shut down", 0xe8ac)];

fn orbit(i: usize) -> (f32, f32) {
    (300.0 + i as f32 * 105.0, 175.0 + i as f32 * 62.0)
}

fn white(a: f32) -> Color {
    rgba(1.0, 1.0, 1.0, a)
}

pub struct PowerMenu {
    open: bool,
    reveal: Tween,
    leaving: Option<String>,
    time: f64,
    time_scale: Tween,
    last: Instant,
    hover: Option<usize>,
    pressed: Option<usize>,
    focus: usize,
    visual_focus: bool,
}

impl PowerMenu {
    pub fn new() -> PowerMenu {
        PowerMenu {
            open: false,
            reveal: Tween::new(0.0),
            leaving: None,
            time: 0.0,
            time_scale: Tween::new(1.0),
            last: Instant::now(),
            hover: None,
            pressed: None,
            focus: 0,
            visual_focus: false,
        }
    }

    fn fit(s: Rect) -> f32 {
        let (ox, oy) = orbit(BUTTONS.len() - 1);
        1.0f32.min(s.w * 0.92 / (2.0 * (ox + 60.0))).min(s.h * 0.92 / (2.0 * (oy + 80.0)))
    }

    /// Each planet: (its disc's centre relative to the sun, depth -1..1).
    fn planets(&self) -> Vec<(f32, f32, f32)> {
        let r = self.reveal.value();
        (0..BUTTONS.len())
            .map(|i| {
                let period = ORBIT_PERIOD * (1.0 + 0.35 * i as f64).powf(1.5);
                let angle = i as f64 * 2.399 + self.time * std::f64::consts::TAU / period;
                let (ox, oy) = orbit(i);
                let depth = angle.sin() as f32;
                (r * ox * angle.cos() as f32, r * oy * depth, depth)
            })
            .collect()
    }

    /// The overlay's whole-system transform: about the screen centre, by fit and reveal.
    fn system(&self, s: Rect) -> Matrix3x2 {
        let k = Self::fit(s) * (0.86 + 0.14 * self.reveal.value());
        Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: s.cx(), M32: s.cy() }
    }

    /// A planet's transform (on top of the system's) and its 88x100 item rect, in sun coordinates.
    fn planet(&self, i: usize, p: (f32, f32, f32)) -> (Matrix3x2, Rect, f32) {
        let (x, y, depth) = p;
        let near = (depth + 1.0) / 2.0;
        let sc = 0.85 + 0.2 * near;
        let item = Rect::new(x - 44.0, y - 44.0, 88.0, 100.0);
        let (cx, cy) = (item.cx(), item.cy());
        let _ = i;
        (Matrix3x2 { M11: sc, M12: 0.0, M21: 0.0, M22: sc, M31: cx * (1.0 - sc), M32: cy * (1.0 - sc) }, item, 0.8 + 0.2 * near)
    }

    fn planet_at(&self, s: Rect, x: f32, y: f32) -> Option<usize> {
        let sys = self.system(s);
        let planets = self.planets();
        // front-most first
        let mut order: Vec<usize> = (0..planets.len()).collect();
        order.sort_by(|a, b| planets[*b].2.partial_cmp(&planets[*a].2).unwrap());
        order.into_iter().find(|&i| {
            let (m, item, _) = self.planet(i, planets[i]);
            let full = mul(&m, &sys);
            // map the point back into the item's space
            let det = full.M11 * full.M22 - full.M12 * full.M21;
            if det.abs() < 1e-6 {
                return false;
            }
            let px = x - full.M31;
            let py = y - full.M32;
            let lx = (px * full.M22 - py * full.M21) / det;
            let ly = (py * full.M11 - px * full.M12) / det;
            item.contains(lx, ly)
        })
    }

    fn dismiss(&mut self, action: &str) {
        if self.leaving.is_some() || !self.open {
            return;
        }
        self.leaving = Some(action.to_string());
        self.reveal.set(0.0, 200.0, EXIT);
    }

    unsafe fn draw_planet(&self, w: &World, c: &Ctx, sys: &Matrix3x2, i: usize, p: (f32, f32, f32)) {
        let (m, item, opacity) = self.planet(i, p);
        let (_, label, glyph) = BUTTONS[i];
        let focused = self.visual_focus && self.focus == i;
        let a = if self.pressed == Some(i) {
            0.90
        } else if self.hover == Some(i) || focused {
            0.70
        } else {
            0.50
        };
        let full = mul(&m, sys);
        c.with_transform(&full, || {
            c.with_opacity(opacity, Rect::new(item.x - 4.0, item.y - 4.0, item.w + 8.0, item.h + 30.0), || {
                let disc = Rect::new(item.x, item.y, 88.0, 88.0);
                c.circle(disc.cx(), disc.cy(), 44.0, alpha(w.theme.accent, 0.0f32.max(a)));
                if focused {
                    c.brush.SetColor(&white(0.28));
                    c.rt.DrawEllipse(&D2D1_ELLIPSE { point: pt(disc.cx(), disc.cy()), radiusX: 43.0, radiusY: 43.0 }, &c.brush, 2.0, None);
                } else {
                    c.brush.SetColor(&white(0.014));
                    c.rt.DrawEllipse(&D2D1_ELLIPSE { point: pt(disc.cx(), disc.cy()), radiusX: 43.5, radiusY: 43.5 }, &c.brush, 1.0, None);
                }
                c.icon(glyph, disc, 24.0, white(1.0));
                c.text(label, Rect::new(item.x - 40.0, disc.bottom() + 10.0, item.w + 80.0, lh(13.0)), &Font::new(ui::RUBIK, 600, 13.0), white(1.0));
            });
        });
    }

    unsafe fn draw_sun(&self, w: &World, c: &Ctx, sys: &Matrix3x2) {
        let user = crate::user::get();
        let name_h = lh(32.0);
        let pill_h = lh(11.0) + 6.0;
        let total = AVATAR + 6.0 + 8.0 + 6.0 + name_h + 6.0 + pill_h;
        let top = -total / 2.0;
        c.with_transform(sys, || {
            let av = Rect::new(-AVATAR / 2.0, top, AVATAR, AVATAR);
            match ui::load(&w.g, &user.picture, 192) {
                Some(img) => c.clip_rrect(av, AVATAR / 2.0, || ui::image_cover(c, &img, av, 1.0)),
                None => {
                    c.circle(0.0, av.cy(), AVATAR / 2.0, white(0.1));
                    c.brush.SetColor(&white(0.2));
                    c.rt.DrawEllipse(&D2D1_ELLIPSE { point: pt(0.0, av.cy()), radiusX: AVATAR / 2.0 - 0.5, radiusY: AVATAR / 2.0 - 0.5 }, &c.brush, 1.0, None);
                    c.icon(0xe7fd, av, (AVATAR * 0.4).round(), white(1.0));
                }
            }
            let ny = av.bottom() + 6.0 + 8.0 + 6.0;
            c.text(&user.name, Rect::new(-400.0, ny, 800.0, name_h), &Font::new(ui::RUBIK, 600, 32.0), white(1.0));
            let f = Font::new(ui::RUBIK, 600, 11.0);
            let lw = ui::width(&w.g, &user.account_type, &f);
            let pill = Rect::new(-(lw + 16.0) / 2.0, ny + name_h + 6.0, lw + 16.0, pill_h);
            c.rrect(pill, pill_h / 2.0, white(0.12));
            c.text(&user.account_type, pill, &f, white(0.85));
        });
    }

    fn holds(&self) -> bool {
        self.hover.is_some() || self.visual_focus
    }

    fn retime(&mut self) {
        let target = if self.holds() { 0.0 } else { 1.0 };
        self.time_scale.set(target, 250.0, STANDARD);
    }
}

impl Widget for PowerMenu {
    fn prepare(&mut self, _w: &World) {
        // the fade-out ended: close, then act
        if let Some(action) = self.leaving.clone() {
            if !self.reveal.running() {
                self.leaving = None;
                self.open = false;
                self.hover = None;
                self.pressed = None;
                if !action.is_empty() {
                    crate::user::run(&action);
                }
            }
        }
    }

    fn length(&self, _w: &World) -> f32 {
        ICON
    }

    fn draw(&mut self, w: &World, c: &Ctx, r: Rect) {
        unsafe { c.icon(0xe8ac, Rect::new(r.cx() - 12.0, r.y, 24.0, ICON), ICON, w.theme.text) };
    }

    fn input(&mut self, _w: &World, ev: &Input, r: Rect) -> bool {
        let item = Rect::new(r.cx() - 12.0, r.y, 24.0, ICON);
        if let Input::Up(x, y, Button::Left) = *ev {
            if item.contains(x, y) && !self.open {
                self.open = true;
                self.leaving = None;
                self.reveal.jump(0.0);
                self.reveal.set(1.0, 200.0, STANDARD);
                self.time_scale.jump(1.0);
                self.last = Instant::now();
                self.focus = 0;
                self.visual_focus = false;
                self.hover = None;
                return true;
            }
        }
        false
    }

    fn overlay(&self) -> bool {
        self.open
    }

    fn draw_overlay(&mut self, w: &World, c: &Ctx, s: Rect) {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f64().min(0.1);
        self.last = now;
        self.time += dt * self.time_scale.value() as f64;
        let reveal = self.reveal.value();
        unsafe {
            c.fill(s, rgba(0.0, 0.0, 0.0, DIM * reveal));
            let sys = self.system(s);
            c.with_opacity(reveal, s, || {
                // rings
                c.with_transform(&sys, || {
                    c.brush.SetColor(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.08 });
                    for i in 0..BUTTONS.len() {
                        let (ox, oy) = orbit(i);
                        c.rt.DrawEllipse(&D2D1_ELLIPSE { point: pt(0.0, 0.0), radiusX: (reveal * ox).max(0.1), radiusY: (reveal * oy).max(0.1) }, &c.brush, 1.0, None);
                    }
                });
                let planets = self.planets();
                let mut order: Vec<usize> = (0..planets.len()).collect();
                order.sort_by(|a, b| planets[*a].2.partial_cmp(&planets[*b].2).unwrap());
                for &i in order.iter().filter(|&&i| planets[i].2 < 0.0) {
                    self.draw_planet(w, c, &sys, i, planets[i]);
                }
                self.draw_sun(w, c, &sys);
                for &i in order.iter().filter(|&&i| planets[i].2 >= 0.0) {
                    self.draw_planet(w, c, &sys, i, planets[i]);
                }
            });
        }
    }

    fn overlay_input(&mut self, _w: &World, ev: &Input, s: Rect) -> bool {
        match *ev {
            Input::Move(x, y) => {
                let h = self.planet_at(s, x, y);
                if h != self.hover {
                    self.hover = h;
                    self.retime();
                }
                true
            }
            Input::Leave => {
                self.hover = None;
                self.retime();
                true
            }
            Input::Down(x, y, Button::Left) => {
                self.pressed = self.planet_at(s, x, y);
                true
            }
            Input::Up(x, y, _) => {
                let h = self.planet_at(s, x, y);
                match (self.pressed.take(), h) {
                    (Some(p), Some(h)) if p == h => self.dismiss(BUTTONS[h].0),
                    (_, None) => self.dismiss(""),
                    _ => {}
                }
                true
            }
            Input::Key { vk, down: true } => {
                let n = BUTTONS.len();
                let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
                match VIRTUAL_KEY(vk as u16) {
                    VK_ESCAPE => self.dismiss(""),
                    VK_RIGHT => {
                        self.focus = (self.focus + 1) % n;
                        self.visual_focus = true;
                    }
                    VK_LEFT => {
                        self.focus = (self.focus + n - 1) % n;
                        self.visual_focus = true;
                    }
                    VK_TAB => {
                        self.focus = if shift { (self.focus + n - 1) % n } else { (self.focus + 1) % n };
                        self.visual_focus = true;
                    }
                    VK_RETURN | VK_SPACE => self.dismiss(BUTTONS[self.focus].0),
                    _ => {}
                }
                self.retime();
                true
            }
            Input::Blur => {
                self.dismiss("");
                true
            }
            _ => false,
        }
    }

    fn animating(&self) -> bool {
        self.open
    }
}
