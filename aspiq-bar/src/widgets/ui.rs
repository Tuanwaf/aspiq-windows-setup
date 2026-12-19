// A small retained display list for panel contents: a panel lays itself out into ops (what to draw) and hot spots
// (what can be hovered or clicked), with its current hover/press state already applied. Drawing plays the ops;
// input asks which hot spot is under the pointer. Both use the same layout, so they never disagree.

use std::cell::RefCell;
use std::collections::HashMap;

use windows::Win32::Graphics::Imaging::*;

use crate::gfx::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Fit {
    /// Fill the rect, cropping the image's overflow (QML PreserveAspectCrop)
    Cover,
    /// Stretch to the rect (the rect already has the image's proportions)
    Stretch,
}

pub enum Op {
    RRect(Rect, f32, Color),
    Stroke(Rect, f32, Color, f32),
    Circle(f32, f32, f32, Color),
    Text(String, Rect, Font<'static>, Color),
    Icon(u32, Rect, f32, Color),
    Image(IWICBitmapSource, Rect, f32, Fit, Option<f32>),
    /// (cx, cy, r, start deg, sweep deg, colour, width)
    Arc(f32, f32, f32, f32, f32, Color, f32),
    Svg(String, Rect),
    Clip(Rect),
    Unclip,
    /// An area with a tooltip (draws nothing; offered to the scene's tooltip)
    Tip(String, Rect),
}

pub struct Ui<Id: Clone + PartialEq> {
    pub ops: Vec<Op>,
    pub hits: Vec<(Id, Rect)>,
    clip: Vec<Rect>,
}

impl<Id: Clone + PartialEq> Default for Ui<Id> {
    fn default() -> Self {
        Ui { ops: Vec::new(), hits: Vec::new(), clip: Vec::new() }
    }
}

fn intersect(a: Rect, b: Rect) -> Rect {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    Rect::new(x, y, (a.right().min(b.right()) - x).max(0.0), (a.bottom().min(b.bottom()) - y).max(0.0))
}

impl<Id: Clone + PartialEq> Ui<Id> {
    pub fn hit(&mut self, id: Id, r: Rect) {
        let r = self.clip.last().map(|c| intersect(*c, r)).unwrap_or(r);
        if r.w > 0.0 && r.h > 0.0 {
            self.hits.push((id, r));
        }
    }
    pub fn rrect(&mut self, r: Rect, radius: f32, c: Color) {
        if c.a > 0.0 {
            self.ops.push(Op::RRect(r, radius, c));
        }
    }
    pub fn stroke(&mut self, r: Rect, radius: f32, c: Color, w: f32) {
        self.ops.push(Op::Stroke(r, radius, c, w));
    }
    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, c: Color) {
        if c.a > 0.0 {
            self.ops.push(Op::Circle(cx, cy, r, c));
        }
    }
    pub fn text(&mut self, s: &str, r: Rect, f: Font<'static>, c: Color) {
        self.ops.push(Op::Text(s.to_string(), r, f, c));
    }
    pub fn icon(&mut self, cp: u32, r: Rect, size: f32, c: Color) {
        self.ops.push(Op::Icon(cp, r, size, c));
    }
    /// An image; `round` masks it to a rounded rect of that radius.
    pub fn image(&mut self, img: IWICBitmapSource, r: Rect, opacity: f32, fit: Fit, round: Option<f32>) {
        self.ops.push(Op::Image(img, r, opacity, fit, round));
    }
    pub fn arc(&mut self, cx: f32, cy: f32, r: f32, start: f32, sweep: f32, c: Color, w: f32) {
        self.ops.push(Op::Arc(cx, cy, r, start, sweep, c, w));
    }
    pub fn svg(&mut self, path: &str, r: Rect) {
        self.ops.push(Op::Svg(path.to_string(), r));
    }

    /// `text` shows as a tooltip when the pointer rests on `r` (clipped like a hot spot).
    pub fn tip(&mut self, r: Rect, text: &str) {
        let r = match self.clip.last() {
            Some(c) => intersect(r, *c),
            None => r,
        };
        if r.w > 0.0 && r.h > 0.0 {
            self.ops.push(Op::Tip(text.to_string(), r));
        }
    }

    pub fn push_clip(&mut self, r: Rect) {
        let r = self.clip.last().map(|c| intersect(*c, r)).unwrap_or(r);
        self.clip.push(r);
        self.ops.push(Op::Clip(r));
    }
    pub fn pop_clip(&mut self) {
        self.clip.pop();
        self.ops.push(Op::Unclip);
    }

    /// The topmost hot spot under a point (relative to the layout's origin).
    pub fn at(&self, x: f32, y: f32) -> Option<Id> {
        self.hits.iter().rev().find(|(_, r)| r.contains(x, y)).map(|h| h.0.clone())
    }

    pub fn rect_of(&self, id: Id) -> Option<Rect> {
        self.hits.iter().find(|h| h.0 == id).map(|h| h.1)
    }

    /// Plays the ops, shifted to `origin`.
    pub fn draw(&self, c: &Ctx, origin: (f32, f32)) {
        let at = |r: &Rect| Rect::new(r.x + origin.0, r.y + origin.1, r.w, r.h);
        unsafe {
            let mut depth = 0;
            for op in &self.ops {
                match op {
                    Op::RRect(r, rad, col) => c.rrect(at(r), *rad, *col),
                    Op::Stroke(r, rad, col, w) => c.stroke_rrect(at(r), *rad, *col, *w),
                    Op::Circle(x, y, r, col) => c.circle(x + origin.0, y + origin.1, *r, *col),
                    Op::Arc(x, y, r, s, sw, col, w) => c.arc(x + origin.0, y + origin.1, *r, *s, *sw, *col, *w),
                    Op::Svg(p, r) => c.svg(p, at(r)),
                    Op::Text(s, r, f, col) => c.text(s, at(r), f, *col),
                    Op::Icon(cp, r, size, col) => c.icon(*cp, at(r), *size, *col),
                    Op::Image(img, r, o, fit, round) => {
                        let r = at(r);
                        let paint = || match fit {
                            Fit::Cover => image_cover(c, img, r, *o),
                            Fit::Stretch => c.image(img, r, *o),
                        };
                        match round {
                            Some(rad) => c.clip_rrect(r, *rad, paint),
                            None => {
                                c.rt.PushAxisAlignedClip(&r.d2d(), windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                                paint();
                                c.rt.PopAxisAlignedClip();
                            }
                        }
                    }
                    Op::Tip(s, r) => crate::tooltip::offer(c, at(r), s),
                    Op::Clip(r) => {
                        c.rt.PushAxisAlignedClip(&at(r).d2d(), windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                        depth += 1;
                    }
                    Op::Unclip => {
                        if depth > 0 {
                            c.rt.PopAxisAlignedClip();
                            depth -= 1;
                        }
                    }
                }
            }
            for _ in 0..depth {
                c.rt.PopAxisAlignedClip();
            }
        }
    }
}

/// Draws an image filling r, centred and cropped.
pub unsafe fn image_cover(c: &Ctx, img: &IWICBitmapSource, r: Rect, opacity: f32) {
    let (mut w, mut h) = (0u32, 0u32);
    if img.GetSize(&mut w, &mut h).is_err() || w == 0 || h == 0 {
        return;
    }
    let k = (r.w / w as f32).max(r.h / h as f32);
    let (dw, dh) = (w as f32 * k, h as f32 * k);
    c.image(img, Rect::new(r.cx() - dw / 2.0, r.cy() - dh / 2.0, dw, dh), opacity);
}

/// The natural size of an image.
pub fn image_size(img: &IWICBitmapSource) -> (f32, f32) {
    let (mut w, mut h) = (0u32, 0u32);
    unsafe {
        let _ = img.GetSize(&mut w, &mut h);
    }
    (w as f32, h as f32)
}

thread_local! {
    static IMAGES: RefCell<HashMap<(String, u32), Option<IWICBitmapSource>>> = RefCell::new(HashMap::new());
}

/// An image file, decoded once and scaled down to at most `max` px on its long side, cached.
pub fn load(g: &Gfx, path: &str, max: u32) -> Option<IWICBitmapSource> {
    if path.is_empty() {
        return None;
    }
    let key = (path.to_string(), max);
    if let Some(i) = IMAGES.with(|m| m.borrow().get(&key).cloned()) {
        return i;
    }
    let img = unsafe {
        (|| -> Option<IWICBitmapSource> {
            let conv = g.decode(path)?;
            let src: IWICBitmapSource = windows::core::Interface::cast(&conv).ok()?;
            let (w, h) = image_size(&src);
            let k = (max as f32 / w.max(h)).min(1.0);
            let src: IWICBitmapSource = if k < 1.0 {
                let s = g.wic.CreateBitmapScaler().ok()?;
                s.Initialize(&src, ((w * k).round() as u32).max(1), ((h * k).round() as u32).max(1), WICBitmapInterpolationModeFant).ok()?;
                windows::core::Interface::cast(&s).ok()?
            } else {
                src
            };
            let copy = g.wic.CreateBitmapFromSource(&src, WICBitmapCacheOnLoad).ok()?;
            windows::core::Interface::cast(&copy).ok()
        })()
    };
    IMAGES.with(|m| {
        let mut m = m.borrow_mut();
        if m.len() > 200 {
            m.clear();
        }
        m.insert(key, img.clone());
    });
    img
}

pub fn lh(size: f32) -> f32 {
    size * 1.185
}

pub const RUBIK: &str = "Rubik";

pub fn font(size: f32, weight: i32) -> Font<'static> {
    Font::new(RUBIK, weight, size).align(Align::Start)
}

pub fn width(g: &Gfx, s: &str, f: &Font) -> f32 {
    unsafe { g.measure(s, f, 100_000.0).0 }
}

/// An op moved by (dx, dy).
pub fn moved(op: Op, dx: f32, dy: f32) -> Op {
    let m = |r: Rect| Rect::new(r.x + dx, r.y + dy, r.w, r.h);
    match op {
        Op::RRect(r, a, c) => Op::RRect(m(r), a, c),
        Op::Stroke(r, a, c, w) => Op::Stroke(m(r), a, c, w),
        Op::Circle(x, y, r, c) => Op::Circle(x + dx, y + dy, r, c),
        Op::Arc(x, y, r, a, b, c, w) => Op::Arc(x + dx, y + dy, r, a, b, c, w),
        Op::Svg(p, r) => Op::Svg(p, m(r)),
        Op::Text(t, r, f, c) => Op::Text(t, m(r), f, c),
        Op::Icon(cp, r, s, c) => Op::Icon(cp, m(r), s, c),
        Op::Image(i, r, o, f, round) => Op::Image(i, m(r), o, f, round),
        Op::Clip(r) => Op::Clip(m(r)),
        Op::Unclip => Op::Unclip,
        Op::Tip(s, r) => Op::Tip(s, m(r)),
    }
}

impl<Id: Clone + PartialEq> Ui<Id> {
    /// Appends another list (its hits clipped by the current clip).
    pub fn extend(&mut self, o: Ui<Id>) {
        self.extend_at(o, (0.0, 0.0));
    }

    /// Appends another list moved by (dx, dy).
    pub fn extend_at(&mut self, o: Ui<Id>, (dx, dy): (f32, f32)) {
        for op in o.ops {
            self.ops.push(moved(op, dx, dy));
        }
        for (id, r) in o.hits {
            self.hit(id, Rect::new(r.x + dx, r.y + dy, r.w, r.h));
        }
    }
}
