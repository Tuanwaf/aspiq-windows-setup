// Animations: easing curves matching Qt's (QEasingCurve) and a small tween that is sampled on each frame.

use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(dead_code)]
pub enum Easing {
    Linear,
    OutQuad,
    InOutQuad,
    OutCubic,
    InCubic,
    InOutCubic,
    OutQuart,
    OutQuint,
    OutExpo,
    InOutSine,
    OutBack(f32),
    /// A CSS/QML BezierSpline segment from (0,0) to (1,1) with these control points
    Bezier(f32, f32, f32, f32),
}

impl Easing {
    pub fn at(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Easing::Linear => t,
            Easing::OutQuad => 1.0 - (1.0 - t) * (1.0 - t),
            Easing::InOutQuad => {
                if t < 0.5 {
                    2.0 * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(2) / 2.0
                }
            }
            Easing::OutCubic => 1.0 - (1.0 - t).powi(3),
            Easing::InCubic => t * t * t,
            Easing::InOutCubic => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
                }
            }
            Easing::OutQuart => 1.0 - (1.0 - t).powi(4),
            Easing::OutQuint => 1.0 - (1.0 - t).powi(5),
            Easing::OutExpo => {
                if t >= 1.0 {
                    1.0
                } else {
                    1.0 - 2f32.powf(-10.0 * t)
                }
            }
            Easing::InOutSine => -((std::f32::consts::PI * t).cos() - 1.0) / 2.0,
            Easing::OutBack(s) => {
                let u = t - 1.0;
                1.0 + (s + 1.0) * u * u * u + s * u * u
            }
            Easing::Bezier(x1, y1, x2, y2) => bezier(x1, y1, x2, y2, t),
        }
    }
}

/// y at x on the cubic Bézier (0,0) (x1,y1) (x2,y2) (1,1), found by Newton steps then bisection.
fn bezier(x1: f32, y1: f32, x2: f32, y2: f32, x: f32) -> f32 {
    let cx = 3.0 * x1;
    let bx = 3.0 * (x2 - x1) - cx;
    let ax = 1.0 - cx - bx;
    let cy = 3.0 * y1;
    let by = 3.0 * (y2 - y1) - cy;
    let ay = 1.0 - cy - by;
    let fx = |s: f32| ((ax * s + bx) * s + cx) * s;
    let dfx = |s: f32| (3.0 * ax * s + 2.0 * bx) * s + cx;
    let mut s = x;
    for _ in 0..8 {
        let e = fx(s) - x;
        if e.abs() < 1e-5 {
            return ((ay * s + by) * s + cy) * s;
        }
        let d = dfx(s);
        if d.abs() < 1e-6 {
            break;
        }
        s -= e / d;
    }
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    s = x;
    for _ in 0..30 {
        let v = fx(s);
        if (v - x).abs() < 1e-5 {
            break;
        }
        if v < x {
            lo = s
        } else {
            hi = s
        }
        s = (lo + hi) / 2.0;
    }
    ((ay * s + by) * s + cy) * s
}

/// A value that moves to its target over `ms` with an easing curve. Setting a new target starts from wherever it
/// is now, as a QML Behavior does.
#[derive(Clone, Debug)]
pub struct Tween {
    from: f32,
    to: f32,
    start: Instant,
    ms: f32,
    easing: Easing,
}

impl Tween {
    pub fn new(v: f32) -> Tween {
        Tween { from: v, to: v, start: Instant::now(), ms: 0.0, easing: Easing::Linear }
    }

    pub fn value(&self) -> f32 {
        if self.ms <= 0.0 {
            return self.to;
        }
        let t = self.start.elapsed().as_secs_f32() * 1000.0 / self.ms;
        if t >= 1.0 {
            self.to
        } else {
            self.from + (self.to - self.from) * self.easing.at(t)
        }
    }

    pub fn target(&self) -> f32 {
        self.to
    }

    pub fn running(&self) -> bool {
        self.ms > 0.0 && self.start.elapsed().as_secs_f32() * 1000.0 < self.ms && self.from != self.to
    }

    /// Animate to `to`; does nothing when already heading there.
    pub fn set(&mut self, to: f32, ms: f32, easing: Easing) {
        if to == self.to {
            return;
        }
        self.from = self.value();
        self.to = to;
        self.start = Instant::now();
        self.ms = ms;
        self.easing = easing;
    }

    pub fn jump(&mut self, to: f32) {
        self.from = to;
        self.to = to;
        self.ms = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ends() {
        for e in [Easing::OutCubic, Easing::Bezier(0.2, 0.0, 0.0, 1.0), Easing::OutBack(1.70158), Easing::InOutSine] {
            assert!((e.at(0.0)).abs() < 1e-3, "{:?}", e);
            assert!((e.at(1.0) - 1.0).abs() < 1e-3, "{:?}", e);
        }
        // linear bezier
        assert!((Easing::Bezier(0.25, 0.25, 0.75, 0.75).at(0.3) - 0.3).abs() < 1e-3);
    }
}

/// A colour that eases from wherever it is to a new colour, as a QML ColorAnimation Behavior.
#[derive(Clone, Debug)]
pub struct ColorTween {
    from: crate::gfx::Color,
    to: crate::gfx::Color,
    t: Tween,
}

impl ColorTween {
    pub fn new(c: crate::gfx::Color) -> ColorTween {
        ColorTween { from: c, to: c, t: Tween::new(1.0) }
    }
    pub fn value(&self) -> crate::gfx::Color {
        crate::gfx::mix(self.from, self.to, self.t.value())
    }
    pub fn running(&self) -> bool {
        self.t.running()
    }
    pub fn set(&mut self, c: crate::gfx::Color, ms: f32, easing: Easing) {
        let same = |a: crate::gfx::Color, b: crate::gfx::Color| {
            (a.r - b.r).abs() < 1e-4 && (a.g - b.g).abs() < 1e-4 && (a.b - b.b).abs() < 1e-4 && (a.a - b.a).abs() < 1e-4
        };
        if same(c, self.to) {
            return;
        }
        self.from = self.value();
        self.to = c;
        self.t.jump(0.0);
        self.t.set(1.0, ms, easing);
    }
}

/// Material's standard easing, cubic-bezier(0.2, 0, 0, 1), used all over the theme.
pub const STANDARD: Easing = Easing::Bezier(0.2, 0.0, 0.0, 1.0);
