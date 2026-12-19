// Tooltips (Qt's ToolTip in YASB: a small dark rounded box above a hovered icon button after ~500 ms). Widgets offer
// the areas that have one while they draw, in screen coordinates; the scene shows one tooltip window for the area under
// a pointer that has rested there, and hides it on a press or when the pointer leaves.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use crate::gfx::*;

/// How long the pointer must rest on a button.
const DELAY: Duration = Duration::from_millis(500);

thread_local! {
    /// (surface, screen rect, text) of every tip offered by the latest drawing of each surface
    static TIPS: RefCell<Vec<(&'static str, Rect, String)>> = const { RefCell::new(Vec::new()) };
    static SURFACE: std::cell::Cell<&'static str> = const { std::cell::Cell::new("") };
}

/// A surface is about to be drawn again: its old tips go, and new offers belong to it.
pub fn begin_surface(id: &'static str) {
    SURFACE.with(|s| s.set(id));
    TIPS.with(|t| t.borrow_mut().retain(|e| e.0 != id));
}

/// Forget the tips of surfaces that no longer exist.
pub fn keep_surfaces(ids: &[&'static str]) {
    TIPS.with(|t| t.borrow_mut().retain(|e| ids.contains(&e.0)));
}

/// While drawing: `r` (in the drawing's current coordinates) shows `text` when the pointer rests on it.
pub fn offer(c: &Ctx, r: Rect, text: &str) {
    if text.is_empty() || r.w <= 0.0 || r.h <= 0.0 {
        return;
    }
    let mut m = windows::Foundation::Numerics::Matrix3x2::default();
    unsafe { c.rt.GetTransform(&mut m) };
    // device pixels of this surface, then screen: the base transform's translation is minus the surface's origin
    let p = |x: f32, y: f32| (x * m.M11 + y * m.M21 + m.M31 - c.base.M31, x * m.M12 + y * m.M22 + m.M32 - c.base.M32);
    let (a, b) = (p(r.x, r.y), p(r.right(), r.bottom()));
    let s = Rect::new(a.0.min(b.0), a.1.min(b.1), (b.0 - a.0).abs(), (b.1 - a.1).abs());
    let id = SURFACE.with(|s| s.get());
    TIPS.with(|t| t.borrow_mut().push((id, s, text.to_string())));
}

/// The last-offered tip under a screen point (later drawing is on top).
fn under(x: f32, y: f32) -> Option<(Rect, String)> {
    TIPS.with(|t| t.borrow().iter().rev().find(|e| e.0 != "tooltip" && e.1.contains(x, y)).map(|e| (e.1, e.2.clone())))
}

#[derive(Default)]
pub struct Tooltip {
    /// The area under the pointer, its text, and since when
    at: Option<(Rect, String, Instant)>,
    pub shown: bool,
    /// Pressed: stays hidden until the pointer leaves the area
    suppressed: bool,
}

const FONT_SIZE: f32 = 12.0;
const PAD_X: f32 = 8.0;
const PAD_Y: f32 = 5.0;
const GAP: f32 = 6.0;

impl Tooltip {
    /// Follows the pointer; true when what is shown changed.
    pub fn update(&mut self, pointer: Option<(f32, f32)>) -> bool {
        let was = self.shown;
        let now = pointer.and_then(|(x, y)| under(x, y));
        match (&self.at, now) {
            (Some((r, t, _)), Some((nr, nt))) if *r == nr && *t == nt => {}
            (_, Some((nr, nt))) => {
                self.at = Some((nr, nt, Instant::now()));
                self.shown = false;
                self.suppressed = false;
            }
            (_, None) => {
                self.at = None;
                self.shown = false;
                self.suppressed = false;
            }
        }
        if let Some((_, _, since)) = &self.at {
            if !self.shown && !self.suppressed && since.elapsed() >= DELAY {
                self.shown = true;
            }
        }
        was != self.shown
    }

    /// A press hides it until the pointer moves to another area.
    pub fn press(&mut self) -> bool {
        let was = self.shown;
        self.shown = false;
        self.suppressed = true;
        was
    }

    /// Waiting for the delay to pass.
    pub fn waiting(&self) -> bool {
        self.at.is_some() && !self.shown && !self.suppressed
    }

    fn font() -> Font<'static> {
        crate::widgets::ui::font(FONT_SIZE, 400)
    }

    /// Its window: above the area, centred (beside it for the left bar's buttons), kept on the screen.
    pub fn rect(&self, g: &Gfx, screen: Rect, left_bar: f32) -> Option<Rect> {
        let (r, text, _) = self.at.as_ref().filter(|_| self.shown)?;
        let (tw, th) = unsafe { g.measure(text, &Self::font(), 10_000.0) };
        let (w, h) = ((tw + 2.0 * PAD_X).ceil(), (th + 2.0 * PAD_Y).ceil());
        let (mut x, mut y) = if r.right() <= screen.x + left_bar + 1.0 {
            (r.right() + GAP, r.cy() - h / 2.0)
        } else {
            (r.cx() - w / 2.0, r.y - GAP - h)
        };
        if y < screen.y {
            y = r.bottom() + GAP; // no room above: below
        }
        x = x.clamp(screen.x + 2.0, screen.right() - w - 2.0);
        y = y.clamp(screen.y + 2.0, screen.bottom() - h - 2.0);
        Some(Rect::new(x.round(), y.round(), w, h))
    }

    pub unsafe fn draw(&self, c: &Ctx, r: Rect, theme: &crate::theme::Theme) {
        let Some((_, text, _)) = &self.at else { return };
        let inner = Rect::new(r.x + 0.5, r.y + 0.5, r.w - 1.0, r.h - 1.0);
        c.rrect(inner, 4.0, theme.background_secondary);
        c.stroke_rrect(inner, 4.0, theme.border, 1.0);
        let mut f = Self::font();
        f.align = Align::Center;
        f.valign = Align::Center;
        c.text(text, r, &f, theme.text);
    }
}
