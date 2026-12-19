// FrameKomorebi (specs/FrameKomorebi.md): komorebi's workspaces as pills in a card. The active one is a long, thick
// accent pill holding its windows' icons; populated ones are short pills, empty ones hidden (hideEmptyWorkspaces).
// Click a pill to switch, an icon to focus its window, scroll to step through. Sizes animate with an overshoot.

use std::time::{Duration, Instant};

use super::{World, Widget};
use crate::anim::{ColorTween, Easing, Tween, STANDARD};
use crate::gfx::*;
use crate::komorebi;
use crate::scene::{Button, Input};

const ACTIVE_LEN: f32 = 32.0;
const SHORT_LEN: f32 = 12.0;
const THICK: f32 = 12.0;
const ICON: f32 = 16.0;
const ICON_SPACING: f32 = 6.0;
const ICON_END: f32 = 8.0;
const SPACING: f32 = 6.0;
const PRESS_SCALE: f32 = 0.85;
const DURATION: f32 = 320.0;
const OVERSHOOT: Easing = Easing::Bezier(0.42, 1.67, 0.21, 0.9);

#[derive(Default)]
struct Pill {
    len: Option<Tween>,
    thick: Option<Tween>,
    color: Option<ColorTween>,
    scale: Option<Tween>,
    icons_opacity: Option<Tween>,
}

pub struct Workspaces {
    show_icons: bool,
    hide_empty: bool,
    pills: Vec<Pill>,
    switching: Option<(usize, Instant)>,
    hovered: Option<usize>,
    pressed: Option<usize>,
    scrolled: f32,
    state: komorebi::State,
}

impl Workspaces {
    pub fn new() -> Workspaces {
        Workspaces {
            show_icons: super::settings::bool("workspaceIcons").unwrap_or(true),
            hide_empty: super::settings::bool("hideEmptyWorkspaces").unwrap_or(true),
            pills: Vec::new(),
            switching: None,
            hovered: None,
            pressed: None,
            scrolled: 0.0,
            state: komorebi::State::default(),
        }
    }

    fn active_index(&self) -> usize {
        match self.switching {
            Some((i, _)) => i,
            None => self.state.focused,
        }
    }

    fn active_thick(&self) -> f32 {
        if self.show_icons {
            ICON + 4.0
        } else {
            THICK
        }
    }

    fn icon_count(&self, i: usize) -> usize {
        if i == self.active_index() && self.show_icons {
            self.state.workspaces.get(i).map(|w| w.hwnds.len()).unwrap_or(0)
        } else {
            0
        }
    }

    fn visible(&self, i: usize) -> bool {
        let ws = &self.state.workspaces[i];
        !self.hide_empty || i == self.active_index() || ws.windows > 0
    }

    fn targets(&self, i: usize, w: &World) -> (f32, f32, Color) {
        let t = &w.theme;
        let active = i == self.active_index();
        let n = self.icon_count(i) as f32;
        let extent = if n == 0.0 { 0.0 } else { n * ICON + (n - 1.0) * ICON_SPACING + 2.0 * ICON_END };
        let len = if active { ACTIVE_LEN.max(extent) } else { SHORT_LEN };
        let thick = if active { self.active_thick() } else { THICK };
        let hovered = self.hovered == Some(i);
        let color = if active {
            if hovered {
                lighter(t.accent, 1.2)
            } else {
                t.accent
            }
        } else if hovered {
            t.accent
        } else if self.state.workspaces[i].windows > 0 {
            alpha(t.accent, 0.85)
        } else {
            t.border
        };
        (len, thick, color)
    }

    /// Pills' current (animated) sizes, as (index, length, thickness).
    fn sizes(&self) -> Vec<(usize, f32, f32)> {
        (0..self.state.workspaces.len())
            .filter(|&i| self.visible(i))
            .map(|i| {
                let p = &self.pills[i];
                (i, p.len.as_ref().map(|t| t.value()).unwrap_or(SHORT_LEN), p.thick.as_ref().map(|t| t.value()).unwrap_or(THICK))
            })
            .collect()
    }

    /// Each visible pill's button rect and body rect inside the widget rect r.
    fn rects(&self, r: Rect) -> Vec<(usize, Rect, Rect)> {
        let cx = r.cx();
        let mut y = r.y + 6.0 - SPACING / 2.0; // flow padding: crossPadding - spacing/2 = 3
        let mut out = Vec::new();
        for (i, len, thick) in self.sizes() {
            let button = Rect::new(cx - 16.0, y, 32.0, len + SPACING);
            let body = Rect::new(cx - thick / 2.0, y + SPACING / 2.0, thick, len);
            out.push((i, button, body));
            y += len + SPACING;
        }
        out
    }

    fn switch_to(&mut self, i: usize) {
        if i == self.active_index() {
            return;
        }
        self.switching = Some((i, Instant::now()));
        komorebi::command(&["focus-monitor-workspace", &self.state.monitor.to_string(), &i.to_string()]);
    }

    fn icon_rects(&self, body: Rect, n: usize) -> Vec<Rect> {
        let total = n as f32 * ICON + (n as f32 - 1.0).max(0.0) * ICON_SPACING;
        let mut y = body.cy() - total / 2.0;
        (0..n)
            .map(|_| {
                let r = Rect::new(body.cx() - ICON / 2.0, y, ICON, ICON);
                y += ICON + ICON_SPACING;
                r
            })
            .collect()
    }
}

impl Widget for Workspaces {
    fn prepare(&mut self, w: &World) {
        self.state = w.komorebi.lock().unwrap().clone();
        if let Some((i, at)) = self.switching {
            let done = !self.state.connected || self.state.focused == i;
            if done || at.elapsed() > Duration::from_millis(1500) {
                self.switching = None;
            }
        }
        let n = self.state.workspaces.len();
        self.pills.resize_with(n, Pill::default);
        for i in 0..n {
            let (len, thick, color) = self.targets(i, w);
            let icons = if self.icon_count(i) > 0 { 1.0 } else { 0.0 };
            let pressed = if self.pressed == Some(i) { PRESS_SCALE } else { 1.0 };
            let p = &mut self.pills[i];
            // the first value jumps; changes animate. Pills shown again appear at once (not animated).
            match &mut p.len {
                Some(t) => t.set(len, DURATION, OVERSHOOT),
                None => p.len = Some(Tween::new(len)),
            }
            match &mut p.thick {
                Some(t) => t.set(thick, DURATION, OVERSHOOT),
                None => p.thick = Some(Tween::new(thick)),
            }
            match &mut p.color {
                Some(t) => t.set(color, DURATION * 0.6, STANDARD),
                None => p.color = Some(ColorTween::new(color)),
            }
            match &mut p.scale {
                Some(t) => t.set(pressed, 140.0, STANDARD),
                None => p.scale = Some(Tween::new(pressed)),
            }
            match &mut p.icons_opacity {
                Some(t) => t.set(icons, DURATION, STANDARD),
                None => p.icons_opacity = Some(Tween::new(icons)),
            }
        }
    }

    fn length(&self, _w: &World) -> f32 {
        if !self.state.connected || self.state.workspaces.is_empty() {
            return 0.0;
        }
        let pills: f32 = self.sizes().iter().map(|(_, l, _)| l + SPACING).sum();
        3.0 + pills + 3.0
    }

    fn draw(&mut self, w: &World, c: &Ctx, r: Rect) {
        if r.h <= 0.0 {
            return;
        }
        let t = &w.theme;
        unsafe {
            let container = Rect::new(r.cx() - 16.0, r.y, 32.0, r.h);
            c.rrect(container, 16.0, t.card);
            for (i, _button, body) in self.rects(r) {
                let p = &self.pills[i];
                let scale = p.scale.as_ref().map(|s| s.value()).unwrap_or(1.0);
                let color = p.color.as_ref().map(|c| c.value()).unwrap_or(t.border);
                let m = Matrix3x2Ext::scale_about(scale, body.cx(), body.cy());
                let radius = body.w.min(body.h) / 2.0;
                c.with_transform(&m, || {
                    c.rrect(body, radius, color);
                    let a = p.icons_opacity.as_ref().map(|o| o.value()).unwrap_or(0.0);
                    let hwnds = &self.state.workspaces[i].hwnds;
                    if a > 0.001 && i == self.active_index() && self.show_icons {
                        c.clip_rrect(body, radius, || {
                            for (k, ir) in self.icon_rects(body, hwnds.len()).iter().enumerate() {
                                if let Some(img) = crate::win::icon(&w.g.wic, hwnds[k]) {
                                    c.image(&img, *ir, a);
                                }
                            }
                        });
                    }
                });
            }
        }
    }

    fn input(&mut self, _w: &World, ev: &Input, r: Rect) -> bool {
        let hit = |x: f32, y: f32| self.rects(r).into_iter().find(|(_, b, _)| b.contains(x, y));
        match *ev {
            Input::Move(x, y) => {
                let h = if r.contains(x, y) { hit(x, y).map(|(i, _, _)| i) } else { None };
                let changed = h != self.hovered;
                self.hovered = h;
                changed
            }
            Input::Leave => {
                let changed = self.hovered.is_some() || self.pressed.is_some();
                self.hovered = None;
                self.pressed = None;
                changed
            }
            Input::Down(x, y, Button::Left) if r.contains(x, y) => {
                self.pressed = hit(x, y).map(|(i, _, _)| i);
                true
            }
            Input::Up(x, y, Button::Left) => {
                let found = hit(x, y);
                let was = self.pressed.take();
                if let (Some(i), Some((j, _, body))) = (was, found) {
                    if i == j {
                        // an icon in the active pill focuses its window
                        let hwnds = self.state.workspaces[i].hwnds.clone();
                        if i == self.active_index() && self.show_icons {
                            if let Some(k) = self.icon_rects(body, hwnds.len()).iter().position(|ir| ir.contains(x, y)) {
                                crate::win::focus(hwnds[k]);
                            }
                        }
                        self.switch_to(i);
                    }
                }
                was.is_some()
            }
            Input::Wheel(x, y, delta) if r.contains(x, y) => {
                let count = self.state.workspaces.len();
                if count == 0 {
                    return false;
                }
                self.scrolled += delta;
                if self.scrolled.abs() >= 120.0 {
                    let a = self.active_index();
                    let next = (a + if self.scrolled > 0.0 { count - 1 } else { 1 }) % count;
                    self.scrolled = 0.0;
                    self.switch_to(next);
                    return true;
                }
                false
            }
            _ => false,
        }
    }

    fn animating(&self) -> bool {
        self.switching.is_some()
            || self.pills.iter().any(|p| {
                p.len.as_ref().is_some_and(|t| t.running())
                    || p.thick.as_ref().is_some_and(|t| t.running())
                    || p.color.as_ref().is_some_and(|t| t.running())
                    || p.scale.as_ref().is_some_and(|t| t.running())
                    || p.icons_opacity.as_ref().is_some_and(|t| t.running())
            })
    }
}

/// Scaling about a point.
pub struct Matrix3x2Ext;
impl Matrix3x2Ext {
    pub fn scale_about(s: f32, cx: f32, cy: f32) -> windows::Foundation::Numerics::Matrix3x2 {
        windows::Foundation::Numerics::Matrix3x2 { M11: s, M12: 0.0, M21: 0.0, M22: s, M31: cx * (1.0 - s), M32: cy * (1.0 - s) }
    }
}
