// FrameDrawer.qml (specs/Frame-core.md 6): a panel a widget opens itself, from a hover zone, a click or a hotkey. It
// has its own window sized to the panel (the panel's along-size + fillets, 1.15 x its depth) at a fixed spot on the
// bar (start, centre or end), grows out with the spatial curve and no spring, and may be pinned (takes the keyboard,
// closes on Escape, on losing activation or on a press beside it).

use std::time::{Duration, Instant};

use crate::anim::{Easing, Tween};
use crate::gfx::*;
use crate::panel::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Align {
    Start,
    Center,
    End,
}

#[derive(Clone, Copy, Debug)]
pub struct Spec {
    pub align: Align,
    /// The pointer on the bar beside it keeps it open (false for panels not opened from the bar, e.g. toasts)
    pub bar_holds_open: bool,
    pub close_delay_ms: u64,
    /// Size changes while shown morph over 450 ms (spatial) instead of snapping (centred drawers)
    pub morph: bool,
    /// Radii and padding (the island's are smaller)
    pub shape: Shape,
}

impl Default for Spec {
    fn default() -> Spec {
        Spec { align: Align::Center, bar_holds_open: true, close_delay_ms: 80, morph: false, shape: Shape::default() }
    }
}

pub const END_MARGIN: f32 = 40.0;
const ENTER: Easing = Easing::Bezier(0.38, 1.21, 0.22, 1.0);
const FADE: Easing = Easing::Bezier(0.2, 0.0, 0.0, 1.0);
const EXIT: Easing = Easing::Bezier(0.05, 0.7, 0.1, 1.0);

pub struct Drawer {
    pub axis: BarAxis,
    pub spec: Spec,
    pub visible: bool,
    pub exiting: bool,
    pub pinned: bool,
    reveal: Tween,
    contents: Tween,
    /// Target depth and length (contents + padding), and the window's start along the bar
    depth: f32,
    length: f32,
    win_start: f32,
    close_at: Option<Instant>,
    /// The drawn length and depth while morphing
    mlen: Tween,
    mdep: Tween,
}

impl Drawer {
    pub fn new(axis: BarAxis, spec: Spec) -> Drawer {
        Drawer {
            axis,
            spec,
            visible: false,
            exiting: false,
            pinned: false,
            reveal: Tween::new(0.0),
            contents: Tween::new(0.0),
            depth: 0.0,
            length: 0.0,
            win_start: 0.0,
            close_at: None,
            mlen: Tween::new(0.0),
            mdep: Tween::new(0.0),
        }
    }

    /// shown = visible and not closing
    pub fn shown(&self) -> bool {
        self.visible && !self.exiting
    }

    /// place(): size and spot for contents of (w, h); runs on open and when the contents change size while shown.
    pub fn place(&mut self, (w, h): (f32, f32)) {
        let (cd, cl) = if self.axis.vertical() { (w, h) } else { (h, w) };
        self.depth = cd + 2.0 * self.spec.shape.padding;
        self.length = cl + 2.0 * self.spec.shape.padding;
        if self.spec.morph {
            if self.shown() {
                if (self.mlen.target() - self.length).abs() > 0.1 || (self.mdep.target() - self.depth).abs() > 0.1 {
                    self.mlen.set(self.length, 450.0, ENTER);
                    self.mdep.set(self.depth, 450.0, ENTER);
                }
            } else {
                self.mlen.jump(self.length);
                self.mdep.jump(self.depth);
            }
        }
        let along = (if self.spec.morph { self.length.max(self.mlen.value()) } else { self.length } + 2.0 * self.spec.shape.fillet).ceil();
        self.win_start = match self.spec.align {
            Align::Start => END_MARGIN - self.spec.shape.fillet,
            Align::End => self.axis.length - END_MARGIN + self.spec.shape.fillet - along,
            Align::Center => (self.axis.length - along) / 2.0,
        }
        .round();
    }

    /// open(pin): a pin upgrades a hover-opened drawer; a hover never un-pins.
    pub fn open(&mut self, pin: bool, size: (f32, f32)) {
        self.close_at = None;
        if self.shown() {
            if pin {
                self.pinned = true;
            }
            return;
        }
        self.pinned = pin;
        self.exiting = false;
        if !self.visible {
            self.reveal.jump(0.0);
            self.contents.jump(0.0);
        }
        self.place(size);
        self.visible = true;
        self.reveal.set(1.0, 450.0, ENTER);
        self.contents.set(1.0, 220.0, FADE);
    }

    pub fn close(&mut self) {
        if !self.visible || self.exiting {
            return;
        }
        if std::env::var_os("ASPIQ_TRACE").is_some() {
            eprintln!("drawer close (timer {})", self.close_at.is_some_and(|t| Instant::now() >= t));
        }
        self.close_at = None;
        self.exiting = true;
        self.reveal.set(0.0, 450.0 * 0.55, EXIT);
        self.contents.set(0.0, 220.0 * 0.6, EXIT);
    }

    pub fn toggle(&mut self, size: (f32, f32)) {
        if self.shown() {
            self.close();
        } else {
            self.open(true, size);
        }
    }

    /// The hover holders now (keepOpen, pointer on the panel, the bar beside it): starts or stops the close timer.
    pub fn hold(&mut self, held: bool) {
        if !self.shown() || self.pinned {
            self.close_at = None;
            return;
        }
        if held {
            self.close_at = None;
        } else if self.close_at.is_none() {
            self.close_at = Some(Instant::now() + Duration::from_millis(self.spec.close_delay_ms));
        }
    }

    /// Timers and the end of the exit. Returns true when something changed.
    pub fn tick(&mut self) -> bool {
        let mut changed = false;
        if self.close_at.is_some_and(|t| Instant::now() >= t) {
            self.close_at = None;
            self.close();
            changed = true;
        }
        if self.exiting && !self.reveal.running() && !self.contents.running() {
            self.visible = false;
            self.exiting = false;
            self.pinned = false;
            changed = true;
        }
        changed
    }

    pub fn animating(&self) -> bool {
        self.visible && (self.reveal.running() || self.contents.running() || self.exiting || self.mlen.running() || self.mdep.running())
    }

    pub fn waiting(&self) -> bool {
        self.close_at.is_some()
    }

    /// The window, in screen DIPs.
    pub fn window(&self) -> Option<Rect> {
        if !self.visible {
            return None;
        }
        let (len, dep) = if self.spec.morph { (self.length.max(self.mlen.value()), self.depth.max(self.mdep.value())) } else { (self.length, self.depth) };
        let along = (len + 2.0 * self.spec.shape.fillet).ceil();
        let across = (dep * 1.15).ceil();
        let ws = if self.spec.morph { ((self.axis.length - along) / 2.0).round() } else { self.win_start };
        Some(self.axis.rect(0.0, ws, across, ws + along))
    }

    fn start(&self) -> f32 {
        if self.spec.morph {
            return (self.axis.length - self.length) / 2.0;
        }
        self.win_start + self.spec.shape.fillet
    }

    /// The pointer on the panel at its full size, +16 (false once closing).
    pub fn pointer_on_panel(&self, p: Option<(f32, f32)>) -> bool {
        let Some((x, y)) = p else { return false };
        if !self.shown() {
            return false;
        }
        let (across, along) = self.axis.local(x, y);
        let s = self.start();
        across >= 0.0 && across <= self.depth + HOVER_MARGIN && along >= s - HOVER_MARGIN && along <= s + self.length + HOVER_MARGIN
    }

    /// The pointer on the bar beside the panel (only counts for the bar's last-opened drawer).
    pub fn bar_holds(&self, pointer_along: Option<f32>) -> bool {
        let Some(a) = pointer_along else { return false };
        let s = self.start();
        self.spec.bar_holds_open && self.shown() && a >= s - HOVER_MARGIN && a <= s + self.length + HOVER_MARGIN
    }

    /// The panel's body (screen) at full size.
    pub fn body(&self) -> Rect {
        self.axis.rect(0.0, self.start(), self.depth, self.start() + self.length)
    }

    pub fn frame(&self, color: Color) -> PanelFrame {
        let identity = windows::Foundation::Numerics::Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: 0.0, M32: 0.0 };
        if self.spec.morph {
            let (len, dep) = (self.mlen.value(), self.mdep.value());
            return PanelFrame { axis: self.axis, depth: (dep * self.reveal.value()).max(0.0), start: (self.axis.length - len) / 2.0, length: len, spring: identity, color, shape: self.spec.shape };
        }
        PanelFrame { axis: self.axis, depth: (self.depth * self.reveal.value()).max(0.0), start: self.start(), length: self.length, spring: identity, color, shape: self.spec.shape }
    }

    pub fn contents_rect(&self, w: f32, h: f32) -> Rect {
        self.frame(rgba(0.0, 0.0, 0.0, 0.0)).content_rect(w, h)
    }

    pub fn opacity(&self) -> f32 {
        self.contents.value()
    }

    /// Size changed while shown: place again (the window follows).
    pub fn follow(&mut self, size: (f32, f32)) {
        if self.shown() {
            self.place(size);
        }
    }
}
