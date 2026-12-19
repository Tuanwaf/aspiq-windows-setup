// The panels that grow out of the frame (specs/Frame-core.md 5 and 6): the outline with concave fillets into the
// bar and convex outer corners, the shallow "mound" while it grows, the spring squash/stretch, the shadow.
//
// Geometry is built in a canonical frame per bar: x = across (0 on the bar's inner edge, growing into the screen),
// y = along the bar. `BarAxis::matrix` maps it to the screen for each edge (a reflection or a swap of axes), so one
// outline serves all four bars.

use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;

use crate::anim::{Easing, Tween};
use crate::gfx::*;
use crate::scene::Edge;

pub const FILLET: f32 = 18.0;
pub const CORNER: f32 = 24.0;
pub const PADDING: f32 = 16.0;
/// A panel's radii and inner padding (FrameDrawer's fillet, cornerRadius and padding).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub fillet: f32,
    pub corner: f32,
    pub padding: f32,
}

impl Default for Shape {
    fn default() -> Shape {
        Shape { fillet: FILLET, corner: CORNER, padding: PADDING }
    }
}

pub const HOVER_MARGIN: f32 = 16.0;
pub const CLOSE_DELAY_MS: u64 = 80;

pub const SPATIAL: Easing = Easing::Bezier(0.38, 1.21, 0.22, 1.0);
pub const FADE_IN: Easing = Easing::Bezier(0.34, 0.88, 0.34, 1.0);
pub const FADE_OUT: Easing = Easing::Bezier(0.34, 0.80, 0.34, 1.0);

/// A bar's inner edge as an axis: where it is and which way is "across".
#[derive(Clone, Copy, Debug)]
pub struct BarAxis {
    pub edge: Edge,
    /// Screen coordinate of the inner edge line (x for left/right bars, y for top/bottom).
    pub edge_pos: f32,
    /// Screen coordinate where "along" = 0 (y for left/right bars, x for top/bottom).
    pub along0: f32,
    pub length: f32,
}

impl BarAxis {
    pub fn vertical(&self) -> bool {
        matches!(self.edge, Edge::Left | Edge::Right)
    }

    /// canonical (across, along) -> screen
    pub fn matrix(&self) -> Matrix3x2 {
        let (e, a) = (self.edge_pos, self.along0);
        match self.edge {
            Edge::Left => Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: e, M32: a },
            Edge::Right => Matrix3x2 { M11: -1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: e, M32: a },
            Edge::Top => Matrix3x2 { M11: 0.0, M12: 1.0, M21: 1.0, M22: 0.0, M31: a, M32: e },
            Edge::Bottom => Matrix3x2 { M11: 0.0, M12: -1.0, M21: 1.0, M22: 0.0, M31: a, M32: e },
        }
    }

    pub fn point(&self, across: f32, along: f32) -> (f32, f32) {
        let m = self.matrix();
        (across * m.M11 + along * m.M21 + m.M31, across * m.M12 + along * m.M22 + m.M32)
    }

    /// A canonical rectangle (across x0..x1, along y0..y1) on the screen.
    pub fn rect(&self, across0: f32, along0: f32, across1: f32, along1: f32) -> Rect {
        let (ax, ay) = self.point(across0, along0);
        let (bx, by) = self.point(across1, along1);
        Rect::new(ax.min(bx), ay.min(by), (ax - bx).abs(), (ay - by).abs())
    }

    /// screen -> (across, along)
    pub fn local(&self, x: f32, y: f32) -> (f32, f32) {
        match self.edge {
            Edge::Left => (x - self.edge_pos, y - self.along0),
            Edge::Right => (self.edge_pos - x, y - self.along0),
            Edge::Top => (y - self.edge_pos, x - self.along0),
            Edge::Bottom => (self.edge_pos - y, x - self.along0),
        }
    }

    /// The pointer's position along the bar if it is on the bar itself (within `thickness` behind the edge).
    pub fn along_on_bar(&self, x: f32, y: f32, thickness: f32) -> Option<f32> {
        let (across, along) = self.local(x, y);
        (across < 0.0 && across >= -thickness && along >= 0.0 && along < self.length).then_some(along)
    }
}

pub fn invert(m: &Matrix3x2) -> Matrix3x2 {
    let det = m.M11 * m.M22 - m.M12 * m.M21;
    let d = if det.abs() < 1e-9 { 1.0 } else { 1.0 / det };
    let (a, b, c, e) = (m.M22 * d, -m.M12 * d, -m.M21 * d, m.M11 * d);
    Matrix3x2 { M11: a, M12: b, M21: c, M22: e, M31: -(m.M31 * a + m.M32 * c), M32: -(m.M31 * b + m.M32 * e) }
}

/// The outline (canonical coordinates) of a panel of depth d at along s..s+l, per Frame-core 5.3.
pub unsafe fn outline(g: &Gfx, d: f32, s: f32, l: f32, shape: Shape) -> windows::core::Result<ID2D1Geometry> {
    let f = shape.fillet;
    let c = shape.corner.min(l / 2.0);
    let reach = f + c;
    let p = Path::new(g, false)?;
    let arc = |x: f32, y: f32, r: f32, cw: bool| {
        p.arc(x, y, r, cw);
    };
    if d >= reach {
        p.begin(0.0, s - f);
        arc(f, s, f, false);
        p.line(d - c, s);
        arc(d, s + c, c, true);
        p.line(d, s + l - c);
        arc(d - c, s + l, c, true);
        p.line(f, s + l);
        arc(0.0, s + l + f, f, false);
    } else {
        let run = (reach * reach - (reach - d) * (reach - d)).max(0.0).sqrt();
        let meet_along = s + c - run + run * f / reach;
        let meet_across = f + (d - c - f) * f / reach;
        let mid = s + l / 2.0;
        p.begin(0.0, s + c - run);
        arc(meet_across, meet_along, f, false);
        arc(d, s + c, c, true);
        p.line(d, s + l - c);
        arc(meet_across, 2.0 * mid - meet_along, c, true);
        arc(0.0, 2.0 * mid - (s + c - run), f, false);
    }
    p.close();
    p.done()
}

/// Spring squash/stretch (Frame-core 5.6), sampled once per frame.
#[derive(Clone, Debug)]
pub struct Spring {
    last: Option<(f32, f32)>,
    last_t: Option<std::time::Instant>,
    pub along: f32,
    pub across: f32,
    v_along: f32,
    v_across: f32,
    pub active: bool,
}

impl Default for Spring {
    fn default() -> Self {
        Spring { last: None, last_t: None, along: 1.0, across: 1.0, v_along: 0.0, v_across: 0.0, active: false }
    }
}

impl Spring {
    pub fn reset(&mut self) {
        *self = Spring::default();
    }

    pub fn step(&mut self, center_along: f32, center_across: f32) {
        let now = std::time::Instant::now();
        let (Some(last), Some(t0)) = (self.last, self.last_t) else {
            self.last = Some((center_along, center_across));
            self.last_t = Some(now);
            return;
        };
        let dt = now.duration_since(t0).as_secs_f32();
        if dt < 0.001 {
            return;
        }
        self.last = Some((center_along, center_across));
        self.last_t = Some(now);
        if dt > 0.1 {
            return;
        }
        let (va, vx) = ((center_along - last.0) / dt, (center_across - last.1) / dt);
        let speed = va.hypot(vx);
        if !self.active {
            if speed < 5.0 {
                return;
            }
            self.active = true;
        }
        let (mut at, mut xt) = (1.0, 1.0);
        if speed > 5.0 {
            let stretch = 1.0 + (speed * 0.000015).min(0.35);
            let squash = 1.0 / stretch;
            let (cos2, sin2) = ((va / speed).powi(2), (vx / speed).powi(2));
            at = stretch * cos2 + squash * sin2;
            xt = stretch * sin2 + squash * cos2;
        }
        let inv = 1.0 / (1.0 + 16.0 * dt);
        self.v_along = (self.v_along - 200.0 * (self.along - at) * dt) * inv;
        self.v_across = (self.v_across - 200.0 * (self.across - xt) * dt) * inv;
        self.along += self.v_along * dt;
        self.across += self.v_across * dt;
        if (self.along - 1.0).abs() < 0.002
            && (self.across - 1.0).abs() < 0.002
            && self.v_along.abs() < 0.002
            && self.v_across.abs() < 0.002
            && speed < 5.0
        {
            self.along = 1.0;
            self.across = 1.0;
            self.v_along = 0.0;
            self.v_across = 0.0;
            self.active = false;
        }
    }

    /// Scale across from the bar edge and along from the panel's centre (canonical frame).
    pub fn matrix(&self, center_along: f32) -> Matrix3x2 {
        let (sx, sy) = (self.across, self.along);
        Matrix3x2 { M11: sx, M12: 0.0, M21: 0.0, M22: sy, M31: 0.0, M32: center_along * (1.0 - sy) }
    }
}

/// What a panel shows: the outline at (depth, start, length) and up to two content layers with opacities.
pub struct PanelFrame {
    pub axis: BarAxis,
    pub depth: f32,
    pub start: f32,
    pub length: f32,
    pub spring: Matrix3x2,
    pub color: Color,
    pub shape: Shape,
}

impl PanelFrame {
    /// Draws the panel's shadow and fill; returns the screen transform for its contents and the body's screen rect.
    pub unsafe fn draw_shape(&self, c: &Ctx) -> Option<(Matrix3x2, Rect)> {
        if self.depth <= 0.0 {
            return None;
        }
        let geo = outline(c.g, self.depth, self.start, self.length, self.shape).ok()?;
        let bar = self.axis.matrix();
        let world = mul(&self.spring, &bar);
        c.shadow(&geo, &world, 9.5, 0.5);
        c.with_transform(&world, || c.fill_geometry(&geo, self.color));
        // contents: the spring in screen space
        let content_m = mul(&mul(&invert(&bar), &self.spring), &bar);
        let body = self.axis.rect(0.0, self.start, self.depth, self.start + self.length);
        Some((content_m, body))
    }

    /// The content rectangle (screen) for contents of size (w, h), anchored at the body's outer edge with padding and
    /// centred along, so it slides out from behind the bar as the body grows.
    pub fn content_rect(&self, w: f32, h: f32) -> Rect {
        let (cw_across, ch_along) = if self.axis.vertical() { (w, h) } else { (h, w) };
        let across1 = self.depth - self.shape.padding;
        let across0 = across1 - cw_across;
        let along0 = self.start + (self.length - ch_along) / 2.0;
        let r = self.axis.rect(across0, along0, across1, along0 + ch_along);
        Rect::new(r.x, r.y, w, h)
    }
}

/// Fade a content layer: draw with opacity inside the body clip, under the content transform.
pub unsafe fn draw_layer(c: &Ctx, m: &Matrix3x2, body: Rect, opacity: f32, f: impl FnOnce()) {
    if opacity <= 0.001 {
        return;
    }
    c.with_transform(m, || {
        c.clip(body, || c.with_opacity(opacity, body, f));
    });
}
