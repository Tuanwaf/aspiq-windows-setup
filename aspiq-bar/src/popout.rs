// Popout.qml (specs/Frame-core.md 5): one shared hover panel per bar. Hovering a widget (or a widget part) that has
// a panel opens it at once beside it; moving to another one slides and resizes the panel there while the old contents
// fade out and the new fade in; it closes 80 ms after the pointer is neither on such a widget, nor on the panel
// (+16 px), nor on the bar beside it.

use std::time::{Duration, Instant};

use crate::anim::Tween;
use crate::gfx::*;
use crate::panel::*;

/// Which widget part a panel shows: (widget index in the bar's list, part id).
pub type Target = (usize, u32);

pub struct Popout {
    pub axis: BarAxis,
    pub visible: bool,
    pub exiting: bool,
    pub front: Option<Target>,
    pub back: Option<Target>,
    pub depth: Tween,
    pub length: Tween,
    pub start: Tween,
    pub reveal: Tween,
    pub contents_shown: Tween,
    pub incoming: Tween,
    pub outgoing: Tween,
    pub reserved: f32,
    pub spring: Spring,
    close_at: Option<Instant>,
    /// Last values refresh() saw, so it runs only on changes as in QML.
    last: (Option<Target>, bool, bool),
    target_depth: f32,
    target_length: f32,
    center: f32,
}

fn reserve_for(depth: f32) -> f32 {
    (depth * 1.15).ceil()
}

impl Popout {
    pub fn new(axis: BarAxis) -> Popout {
        Popout {
            axis,
            visible: false,
            exiting: false,
            front: None,
            back: None,
            depth: Tween::new(0.0),
            length: Tween::new(0.0),
            start: Tween::new(0.0),
            reveal: Tween::new(0.0),
            contents_shown: Tween::new(0.0),
            incoming: Tween::new(0.0),
            outgoing: Tween::new(0.0),
            reserved: 0.0,
            spring: Spring::default(),
            close_at: None,
            last: (None, false, false),
            target_depth: 0.0,
            target_length: 0.0,
            center: 0.0,
        }
    }

    /// The window: `reserved` deep along the whole bar.
    pub fn window(&self) -> Option<Rect> {
        (self.visible && self.reserved > 0.0).then(|| self.axis.rect(0.0, 0.0, self.reserved, self.axis.length))
    }

    fn shown_depth(&self) -> f32 {
        (self.depth.value() * self.reveal.value()).max(0.0)
    }

    /// The pointer is on the panel at its full target size, with the hover margin.
    pub fn pointer_on_panel(&self, p: Option<(f32, f32)>) -> bool {
        let Some((x, y)) = p else { return false };
        if !self.visible || self.exiting {
            return false;
        }
        let (across, along) = self.axis.local(x, y);
        let (s, l) = (self.start.target(), self.length.target());
        across >= 0.0 && across <= self.depth.target() + HOVER_MARGIN && along >= s - HOVER_MARGIN && along <= s + l + HOVER_MARGIN
    }

    /// The pointer is on the bar beside the panel.
    pub fn bar_holds(&self, pointer_along: Option<f32>) -> bool {
        let Some(a) = pointer_along else { return false };
        let (s, l) = (self.start.target(), self.length.target());
        self.visible && !self.exiting && a >= s - HOVER_MARGIN && a <= s + l + HOVER_MARGIN
    }

    /// Feed the current hover state (Popout.refresh, run only when one of its inputs changed).
    /// `hovered` carries the target with its contents' size and the widget's centre along the bar.
    /// Returns a target whose panel was just opened (for popout_opened).
    pub fn update(&mut self, hovered: Option<(Target, (f32, f32), f32)>, on_panel: bool, bar_holds: bool) -> Option<Target> {
        let key = (hovered.map(|h| h.0), on_panel, bar_holds);
        if key == self.last {
            return None;
        }
        self.last = key;
        if let Some((t, size, center)) = hovered {
            return self.open(t, size, center);
        }
        if on_panel || bar_holds {
            self.close_at = None;
        } else if self.visible {
            self.close_at = Some(Instant::now() + Duration::from_millis(CLOSE_DELAY_MS));
        }
        None
    }

    /// The shown contents changed size: grow or shrink to fit, where it is.
    pub fn resize(&mut self, size: (f32, f32)) {
        let Some(t) = self.front else { return };
        if !self.visible || self.exiting {
            return;
        }
        let vertical = self.axis.vertical();
        let (cd, cl) = if vertical { (size.0, size.1) } else { (size.1, size.0) };
        if (cd + 2.0 * PADDING - self.target_depth).abs() > 0.01 || (cl + 2.0 * PADDING - self.target_length).abs() > 0.01 {
            self.open(t, size, self.center);
        }
    }

    fn open(&mut self, t: Target, (w, h): (f32, f32), center: f32) -> Option<Target> {
        if std::env::var_os("ASPIQ_TRACE").is_some() {
            eprintln!("open {:?} size {:?} visible {} front {:?} depth {} target {}", t, (w, h), self.visible, self.front, self.depth.value(), self.target_depth);
        }
        self.close_at = None;
        self.center = center;
        let vertical = self.axis.vertical();
        let (cd, cl) = if vertical { (w, h) } else { (h, w) };
        self.target_depth = cd + 2.0 * PADDING;
        self.target_length = cl + 2.0 * PADDING;
        let max = (self.axis.length - self.target_length - FILLET).max(FILLET);
        let start = (center - self.target_length / 2.0).clamp(FILLET, max);
        let mut opened = None;
        if !self.visible {
            self.front = Some(t);
            self.back = None;
            self.incoming.jump(1.0);
            self.outgoing.jump(0.0);
            self.depth.jump(self.target_depth);
            self.length.jump(self.target_length);
            self.start.jump(start);
            self.reveal.jump(0.0);
            self.contents_shown.jump(0.0);
            self.reserved = reserve_for(self.target_depth);
            self.spring.reset();
            self.visible = true;
            opened = Some(t);
        } else if self.front != Some(t) {
            self.back = self.front;
            self.front = Some(t);
            self.reserved = self.reserved.max(reserve_for(self.target_depth));
            let inc = self.incoming.value();
            self.outgoing.jump(inc);
            self.outgoing.set(0.0, 200.0, FADE_OUT);
            self.incoming.jump(0.0);
            self.incoming.set(1.0, 300.0, FADE_IN);
            self.depth.set(self.target_depth, 500.0, SPATIAL);
            self.length.set(self.target_length, 500.0, SPATIAL);
            self.start.set(start, 500.0, SPATIAL);
            opened = Some(t);
        } else {
            // same widget: follow size changes
            self.reserved = self.reserved.max(reserve_for(self.target_depth));
            self.depth.set(self.target_depth, 500.0, SPATIAL);
            self.length.set(self.target_length, 500.0, SPATIAL);
            self.start.set(start, 500.0, SPATIAL);
        }
        if self.exiting {
            self.exiting = false;
        }
        if self.reveal.target() < 1.0 {
            self.reveal.set(1.0, 500.0, SPATIAL);
        }
        if self.contents_shown.target() < 1.0 {
            self.contents_shown.set(1.0, 300.0, FADE_IN);
        }
        opened
    }

    pub fn close(&mut self) {
        if !self.visible || self.exiting {
            return;
        }
        self.close_at = None;
        self.exiting = true;
        self.reveal.set(0.0, 500.0, SPATIAL);
        self.contents_shown.set(0.0, 200.0, FADE_OUT);
    }

    fn finish_hiding(&mut self) {
        self.visible = false;
        self.exiting = false;
        self.front = None;
        self.back = None;
        self.reveal.jump(0.0);
        self.contents_shown.jump(0.0);
        self.reserved = 0.0;
        self.spring.reset();
        self.last = (None, false, false);
    }

    /// Timers and the end of the exit; the spring. Returns true when something changed.
    pub fn tick(&mut self) -> bool {
        let mut changed = false;
        if let Some(at) = self.close_at {
            if Instant::now() >= at {
                self.close_at = None;
                let (h, on, holds) = self.last;
                if h.is_none() && !on && !holds {
                    self.close();
                    changed = true;
                }
            }
        }
        if self.exiting && !self.reveal.running() && !self.contents_shown.running() {
            self.finish_hiding();
            changed = true;
        }
        if self.back.is_some() && !self.outgoing.running() {
            self.back = None;
        }
        if self.visible {
            let center = self.start.value() + self.length.value() / 2.0;
            self.spring.step(center, self.shown_depth() / 2.0);
        }
        changed
    }

    pub fn animating(&self) -> bool {
        self.visible
            && (self.depth.running()
                || self.length.running()
                || self.start.running()
                || self.reveal.running()
                || self.contents_shown.running()
                || self.incoming.running()
                || self.outgoing.running()
                || self.spring.active
                || self.exiting)
    }

    pub fn waiting(&self) -> bool {
        self.close_at.is_some()
    }

    /// The panel's frame as it is now.
    pub fn frame(&self, color: Color) -> PanelFrame {
        let s = self.start.value();
        let l = self.length.value();
        PanelFrame { axis: self.axis, depth: self.shown_depth(), start: s, length: l, spring: self.spring.matrix(s + l / 2.0), color, shape: Shape::default() }
    }

    /// Where the contents of size (w, h) sit right now.
    pub fn contents_rect(&self, w: f32, h: f32) -> Rect {
        self.frame(rgba(0.0, 0.0, 0.0, 0.0)).content_rect(w, h)
    }

    /// Opacity of each layer: (front, back).
    pub fn opacities(&self) -> (f32, f32) {
        let k = self.contents_shown.value();
        (self.incoming.value() * k, self.outgoing.value() * k)
    }
}
