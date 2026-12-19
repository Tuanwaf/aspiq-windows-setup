// Drawing helpers over Direct2D/DirectWrite: factories, a cache of text formats, and a per-frame context whose
// coordinates are the screen's (in device-independent pixels), whatever window or bitmap it draws into.

use std::cell::RefCell;
use std::collections::HashMap;

use windows::core::{w, Result, HSTRING};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};

pub type Color = D2D1_COLOR_F;

pub fn rgba(r: f32, g: f32, b: f32, a: f32) -> Color {
    Color { r, g, b, a }
}

pub fn alpha(c: Color, a: f32) -> Color {
    Color { a: c.a * a, ..c }
}

/// Mix of two colours, t = 0 gives a.
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    Color { r: a.r + (b.r - a.r) * t, g: a.g + (b.g - a.g) * t, b: a.b + (b.b - a.b) * t, a: a.a + (b.a - a.a) * t }
}

pub fn pt(x: f32, y: f32) -> D2D_POINT_2F {
    D2D_POINT_2F { x, y }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w / 2.0
    }
    pub fn cy(&self) -> f32 {
        self.y + self.h / 2.0
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
    pub fn inset(&self, d: f32) -> Rect {
        Rect::new(self.x + d, self.y + d, self.w - 2.0 * d, self.h - 2.0 * d)
    }
    pub fn d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.right(), bottom: self.bottom() }
    }
    pub fn union(&self, o: &Rect) -> Rect {
        let (l, t) = (self.x.min(o.x), self.y.min(o.y));
        let (r, b) = (self.right().max(o.right()), self.bottom().max(o.bottom()));
        Rect::new(l, t, r - l, b - t)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Align {
    Start,
    Center,
    End,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct FontKey {
    family: String,
    weight: i32,
    size_x100: i32,
    align: Align,
    valign: Align,
    wrap: bool,
    trim: bool,
}

pub struct Gfx {
    pub d2d: ID2D1Factory,
    pub dw: IDWriteFactory,
    pub wic: IWICImagingFactory,
    fonts: RefCell<HashMap<FontKey, IDWriteTextFormat>>,
    measures: RefCell<HashMap<(String, FontKey, u32), (f32, f32)>>,
}

/// A text style for `Ctx::text`.
#[derive(Clone, Copy)]
pub struct Font<'a> {
    pub family: &'a str,
    pub weight: i32,
    pub size: f32,
    pub align: Align,
    pub valign: Align,
    pub wrap: bool,
    pub trim: bool,
}

impl<'a> Font<'a> {
    pub const fn new(family: &'a str, weight: i32, size: f32) -> Font<'a> {
        Font { family, weight, size, align: Align::Center, valign: Align::Center, wrap: false, trim: true }
    }
    pub const fn align(mut self, a: Align) -> Self {
        self.align = a;
        self
    }
    pub const fn valign(mut self, a: Align) -> Self {
        self.valign = a;
        self
    }
    pub const fn wrap(mut self) -> Self {
        self.wrap = true;
        self
    }
}

pub const ICONS: &str = "Material Symbols Rounded";

impl Gfx {
    pub unsafe fn new() -> Result<Gfx> {
        Ok(Gfx {
            d2d: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
            dw: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
            wic: CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?,
            fonts: RefCell::new(HashMap::new()),
            measures: RefCell::new(HashMap::new()),
        })
    }

    pub unsafe fn format(&self, f: &Font) -> Result<IDWriteTextFormat> {
        let key = FontKey {
            family: f.family.to_string(),
            weight: f.weight,
            size_x100: (f.size * 100.0) as i32,
            align: f.align,
            valign: f.valign,
            wrap: f.wrap,
            trim: f.trim,
        };
        if let Some(x) = self.fonts.borrow().get(&key) {
            return Ok(x.clone());
        }
        let fmt = self.dw.CreateTextFormat(
            &HSTRING::from(f.family),
            None,
            DWRITE_FONT_WEIGHT(f.weight),
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            f.size,
            w!("en-us"),
        )?;
        fmt.SetTextAlignment(match f.align {
            Align::Start => DWRITE_TEXT_ALIGNMENT_LEADING,
            Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
            Align::End => DWRITE_TEXT_ALIGNMENT_TRAILING,
        })?;
        fmt.SetParagraphAlignment(match f.valign {
            Align::Start => DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
            Align::Center => DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            Align::End => DWRITE_PARAGRAPH_ALIGNMENT_FAR,
        })?;
        fmt.SetWordWrapping(if f.wrap { DWRITE_WORD_WRAPPING_WRAP } else { DWRITE_WORD_WRAPPING_NO_WRAP })?;
        if f.trim {
            let sign = self.dw.CreateEllipsisTrimmingSign(&fmt)?;
            fmt.SetTrimming(
                &DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 },
                &sign,
            )?;
        }
        self.fonts.borrow_mut().insert(key, fmt.clone());
        Ok(fmt)
    }

    /// Width and height of `s` laid out on one line (or wrapped at max_w).
    pub unsafe fn measure(&self, s: &str, f: &Font, max_w: f32) -> (f32, f32) {
        let key = (s.to_string(), FontKey { family: f.family.to_string(), weight: f.weight, size_x100: (f.size * 100.0) as i32, align: f.align, valign: f.valign, wrap: f.wrap, trim: false }, max_w.to_bits());
        if let Some(v) = self.measures.borrow().get(&key) {
            return *v;
        }
        let v = self.measure_uncached(s, f, max_w);
        let mut m = self.measures.borrow_mut();
        if m.len() > 4000 {
            m.clear();
        }
        m.insert(key, v);
        v
    }

    unsafe fn measure_uncached(&self, s: &str, f: &Font, max_w: f32) -> (f32, f32) {
        let Ok(fmt) = self.format(&Font { trim: false, ..*f }) else { return (0.0, 0.0) };
        let w: Vec<u16> = s.encode_utf16().collect();
        let Ok(layout) = self.dw.CreateTextLayout(&w, &fmt, max_w, 10_000.0) else { return (0.0, 0.0) };
        let mut m = DWRITE_TEXT_METRICS::default();
        if layout.GetMetrics(&mut m).is_err() {
            return (0.0, 0.0);
        }
        (m.widthIncludingTrailingWhitespace, m.height)
    }

    /// An image file decoded to premultiplied BGRA, ready to become a bitmap of any render target.
    pub unsafe fn decode(&self, path: &str) -> Option<IWICFormatConverter> {
        let dec = self
            .wic
            .CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)
            .ok()?;
        let frame = dec.GetFrame(0).ok()?;
        let conv = self.wic.CreateFormatConverter().ok()?;
        conv.Initialize(&frame, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut)
            .ok()?;
        Some(conv)
    }
}

/// One frame's drawing context. Coordinates are screen DIPs; `base` maps them into the target.
pub struct Ctx<'a> {
    pub g: &'a Gfx,
    pub rt: &'a ID2D1RenderTarget,
    pub brush: ID2D1SolidColorBrush,
    pub base: Matrix3x2,
}

pub fn translate(x: f32, y: f32) -> Matrix3x2 {
    Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: x, M32: y }
}

pub fn scale(s: f32) -> Matrix3x2 {
    Matrix3x2 { M11: s, M12: 0.0, M21: 0.0, M22: s, M31: 0.0, M32: 0.0 }
}

pub fn mul(a: &Matrix3x2, b: &Matrix3x2) -> Matrix3x2 {
    Matrix3x2 {
        M11: a.M11 * b.M11 + a.M12 * b.M21,
        M12: a.M11 * b.M12 + a.M12 * b.M22,
        M21: a.M21 * b.M11 + a.M22 * b.M21,
        M22: a.M21 * b.M12 + a.M22 * b.M22,
        M31: a.M31 * b.M11 + a.M32 * b.M21 + b.M31,
        M32: a.M31 * b.M12 + a.M32 * b.M22 + b.M32,
    }
}

/// A quarter turn to the left (text reading upwards) about (cx, cy).
pub fn turn_left(cx: f32, cy: f32) -> Matrix3x2 {
    Matrix3x2 { M11: 0.0, M12: -1.0, M21: 1.0, M22: 0.0, M31: cx - cy, M32: cy + cx }
}

impl<'a> Ctx<'a> {
    pub unsafe fn new(g: &'a Gfx, rt: &'a ID2D1RenderTarget, base: Matrix3x2) -> Result<Ctx<'a>> {
        let brush = rt.CreateSolidColorBrush(&rgba(0.0, 0.0, 0.0, 1.0), None)?;
        rt.SetTransform(&base);
        Ok(Ctx { g, rt, brush, base })
    }

    /// Draw with `m` applied before the base transform, then restore.
    pub unsafe fn with_transform(&self, m: &Matrix3x2, f: impl FnOnce()) {
        self.rt.SetTransform(&mul(m, &self.base));
        f();
        self.rt.SetTransform(&self.base);
    }

    pub unsafe fn with_opacity(&self, opacity: f32, bounds: Rect, f: impl FnOnce()) {
        if opacity >= 0.999 {
            f();
            return;
        }
        if opacity <= 0.001 {
            return;
        }
        let params = D2D1_LAYER_PARAMETERS {
            contentBounds: bounds.d2d(),
            maskTransform: Matrix3x2 { M11: 1.0, M22: 1.0, ..Default::default() },
            opacity,
            ..Default::default()
        };
        self.rt.PushLayer(&params, None);
        f();
        self.rt.PopLayer();
    }

    pub unsafe fn clip(&self, r: Rect, f: impl FnOnce()) {
        self.rt.PushAxisAlignedClip(&r.d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        f();
        self.rt.PopAxisAlignedClip();
    }

    pub unsafe fn fill(&self, r: Rect, c: Color) {
        self.brush.SetColor(&c);
        self.rt.FillRectangle(&r.d2d(), &self.brush);
    }

    pub unsafe fn rrect(&self, r: Rect, radius: f32, c: Color) {
        self.brush.SetColor(&c);
        let rad = radius.min(r.w / 2.0).min(r.h / 2.0);
        self.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: rad, radiusY: rad }, &self.brush);
    }

    pub unsafe fn stroke_rrect(&self, r: Rect, radius: f32, c: Color, width: f32) {
        self.brush.SetColor(&c);
        let rad = radius.min(r.w / 2.0).min(r.h / 2.0);
        self.rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: rad, radiusY: rad }, &self.brush, width, None);
    }

    pub unsafe fn circle(&self, cx: f32, cy: f32, r: f32, c: Color) {
        self.brush.SetColor(&c);
        self.rt.FillEllipse(&D2D1_ELLIPSE { point: pt(cx, cy), radiusX: r, radiusY: r }, &self.brush);
    }

    pub unsafe fn line(&self, x0: f32, y0: f32, x1: f32, y1: f32, c: Color, w: f32) {
        self.brush.SetColor(&c);
        self.rt.DrawLine(pt(x0, y0), pt(x1, y1), &self.brush, w, None);
    }

    pub unsafe fn text(&self, s: &str, r: Rect, f: &Font, c: Color) {
        let Ok(fmt) = self.g.format(f) else { return };
        self.brush.SetColor(&c);
        let w: Vec<u16> = s.encode_utf16().collect();
        self.rt.DrawText(&w, &fmt, &r.d2d(), &self.brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
    }

    /// A Material Symbols glyph by codepoint, centred in r.
    pub unsafe fn icon(&self, cp: u32, r: Rect, size: f32, c: Color) {
        let s: String = char::from_u32(cp).map(String::from).unwrap_or_default();
        self.text(&s, r, &Font::new(ICONS, 400, size), c);
    }

    /// A black drop shadow (no offset) of a geometry drawn under transform `m`: Direct2D's Shadow effect on a command
    /// list of the filled shape. Skipped where the target has no device context.
    pub unsafe fn shadow(&self, geo: &ID2D1Geometry, m: &Matrix3x2, sigma: f32, opacity: f32) {
        if std::env::var_os("ASPIQ_NOSHADOW").is_some() { return; }
        let Ok(dc) = self.rt.cast::<ID2D1DeviceContext>() else { return };
        let Ok(list) = dc.CreateCommandList() else { return };
        let Ok(old) = dc.GetTarget() else { return };
        dc.SetTarget(&list);
        self.rt.SetTransform(&mul(m, &self.base));
        self.brush.SetColor(&rgba(0.0, 0.0, 0.0, opacity));
        self.rt.FillGeometry(geo, &self.brush, None);
        dc.SetTarget(&old);
        self.rt.SetTransform(&self.base);
        if list.Close().is_err() {
            return;
        }
        let Ok(fx) = dc.CreateEffect(&CLSID_D2D1Shadow) else { return };
        fx.SetInput(0, &list, true);
        let k = (self.base.M11 * self.base.M11 + self.base.M12 * self.base.M12).sqrt().max(0.01);
        let _ = fx.SetValue(
            D2D1_SHADOW_PROP_BLUR_STANDARD_DEVIATION.0 as u32,
            D2D1_PROPERTY_TYPE_FLOAT,
            &(sigma * k).to_le_bytes(),
        );
        self.rt.SetTransform(&Matrix3x2 { M11: 1.0, M22: 1.0, ..Default::default() });
        if let Ok(img) = fx.cast::<ID2D1Image>() {
            dc.DrawImage(&img, None, None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
        }
        self.rt.SetTransform(&self.base);
    }

    pub unsafe fn fill_geometry(&self, g: &ID2D1Geometry, c: Color) {
        self.brush.SetColor(&c);
        self.rt.FillGeometry(g, &self.brush, None);
    }
}

/// Builds path geometries. The smoothed corner is frame.qml's: a cubic Bézier spanning radius*(1+smoothing/2) along
/// each edge, with control points at c = 0.5523 + 0.25*smoothing.
pub struct Path {
    pub geo: ID2D1PathGeometry,
    sink: ID2D1GeometrySink,
}

impl Path {
    pub unsafe fn new(g: &Gfx, alternate: bool) -> Result<Path> {
        let geo = g.d2d.CreatePathGeometry()?;
        let sink = geo.Open()?;
        sink.SetFillMode(if alternate { D2D1_FILL_MODE_ALTERNATE } else { D2D1_FILL_MODE_WINDING });
        Ok(Path { geo, sink })
    }
    pub unsafe fn begin(&self, x: f32, y: f32) {
        self.sink.BeginFigure(pt(x, y), D2D1_FIGURE_BEGIN_FILLED);
    }
    pub unsafe fn line(&self, x: f32, y: f32) {
        self.sink.AddLine(pt(x, y));
    }
    pub unsafe fn cubic(&self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.sink.AddBezier(&D2D1_BEZIER_SEGMENT { point1: pt(x1, y1), point2: pt(x2, y2), point3: pt(x, y) });
    }
    pub unsafe fn close(&self) {
        self.sink.EndFigure(D2D1_FIGURE_END_CLOSED);
    }
    /// A circular arc of radius r to (x, y), the short way round, clockwise on screen (y down) or not.
    pub unsafe fn arc(&self, x: f32, y: f32, r: f32, clockwise: bool) {
        self.sink.AddArc(&D2D1_ARC_SEGMENT {
            point: pt(x, y),
            size: D2D_SIZE_F { width: r, height: r },
            rotationAngle: 0.0,
            sweepDirection: if clockwise { D2D1_SWEEP_DIRECTION_CLOCKWISE } else { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE },
            arcSize: D2D1_ARC_SIZE_SMALL,
        });
    }
    pub unsafe fn rect(&self, r: Rect) {
        self.begin(r.x, r.y);
        self.line(r.right(), r.y);
        self.line(r.right(), r.bottom());
        self.line(r.x, r.bottom());
        self.close();
    }
    /// A rectangle whose four corners are smoothed (radius may be 0 on some corners: tl, tr, br, bl).
    pub unsafe fn smooth_rect(&self, r: Rect, radii: [f32; 4], smoothing: f32) {
        let c = 0.5523 + 0.25 * smoothing;
        let span = |rad: f32| (rad * (1.0 + 0.5 * smoothing)).min(r.w / 2.0).min(r.h / 2.0);
        let [tl, tr, br, bl] = radii.map(span);
        let (x0, y0, x1, y1) = (r.x, r.y, r.right(), r.bottom());
        self.begin(x0, y0 + tl);
        self.cubic(x0, y0 + tl * (1.0 - c), x0 + tl * (1.0 - c), y0, x0 + tl, y0);
        self.line(x1 - tr, y0);
        self.cubic(x1 - tr * (1.0 - c), y0, x1, y0 + tr * (1.0 - c), x1, y0 + tr);
        self.line(x1, y1 - br);
        self.cubic(x1, y1 - br * (1.0 - c), x1 - br * (1.0 - c), y1, x1 - br, y1);
        self.line(x0 + bl, y1);
        self.cubic(x0 + bl * (1.0 - c), y1, x0, y1 - bl * (1.0 - c), x0, y1 - bl);
        self.close();
    }
    pub unsafe fn done(self) -> Result<ID2D1Geometry> {
        self.sink.Close()?;
        self.geo.cast()
    }
}

use windows::core::Interface;

/// Qt.lighter(c, f): HSV value times f; when it overflows 1, the overflow comes off the saturation.
pub fn lighter(c: Color, f: f32) -> Color {
    let max = c.r.max(c.g).max(c.b);
    let min = c.r.min(c.g).min(c.b);
    let (v, s) = (max, if max > 0.0 { (max - min) / max } else { 0.0 });
    let h = if (max - min).abs() < 1e-6 {
        0.0
    } else if max == c.r {
        ((c.g - c.b) / (max - min)).rem_euclid(6.0)
    } else if max == c.g {
        (c.b - c.r) / (max - min) + 2.0
    } else {
        (c.r - c.g) / (max - min) + 4.0
    };
    let mut v2 = v * f;
    let mut s2 = s;
    if v2 > 1.0 {
        s2 = (s - (v2 - 1.0)).max(0.0);
        v2 = 1.0;
    }
    let cc = v2 * s2;
    let x = cc * (1.0 - ((h % 2.0) - 1.0).abs());
    let m = v2 - cc;
    let (r, g, b) = match h as i32 {
        0 => (cc, x, 0.0),
        1 => (x, cc, 0.0),
        2 => (0.0, cc, x),
        3 => (0.0, x, cc),
        4 => (x, 0.0, cc),
        _ => (cc, 0.0, x),
    };
    Color { r: r + m, g: g + m, b: b + m, a: c.a }
}

impl<'a> Ctx<'a> {
    /// Draw clipped to a rounded rectangle (a capsule when radius is half the short side).
    pub unsafe fn clip_rrect(&self, r: Rect, radius: f32, f: impl FnOnce()) {
        let rr = D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius };
        let Ok(geo) = self.g.d2d.CreateRoundedRectangleGeometry(&rr) else {
            f();
            return;
        };
        let params = D2D1_LAYER_PARAMETERS {
            contentBounds: r.d2d(),
            geometricMask: std::mem::ManuallyDrop::new(Some(geo.cast().unwrap())),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2 { M11: 1.0, M22: 1.0, ..Default::default() },
            opacity: 1.0,
            ..Default::default()
        };
        self.rt.PushLayer(&params, None);
        f();
        self.rt.PopLayer();
        let _ = std::mem::ManuallyDrop::into_inner(params.geometricMask);
    }

    /// A device-independent image (icon) scaled into r.
    pub unsafe fn image(&self, src: &IWICBitmapSource, r: Rect, opacity: f32) {
        if let Some(bmp) = cached_bitmap(self.rt, src) {
            self.rt.DrawBitmap(&bmp, Some(&r.d2d()), opacity, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
        }
    }
}

impl<'a> Ctx<'a> {
    /// A stroked circular arc with round caps: from `start` degrees (0 = 3 o'clock, clockwise on screen) sweeping
    /// `sweep` degrees clockwise.
    pub unsafe fn arc(&self, cx: f32, cy: f32, r: f32, start: f32, sweep: f32, c: Color, width: f32) {
        let sweep = sweep.clamp(0.0, 359.99);
        let Ok(geo) = self.g.d2d.CreatePathGeometry() else { return };
        let Ok(sink) = geo.Open() else { return };
        let at = |deg: f32| {
            let a = deg.to_radians();
            pt(cx + r * a.cos(), cy + r * a.sin())
        };
        sink.BeginFigure(at(start), D2D1_FIGURE_BEGIN_HOLLOW);
        // two halves, so a sweep near 360 stays well defined
        let mid = start + sweep / 2.0;
        for end in [mid, start + sweep] {
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: at(end),
                size: D2D_SIZE_F { width: r, height: r },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
        }
        sink.EndFigure(D2D1_FIGURE_END_OPEN);
        if sink.Close().is_err() {
            return;
        }
        let props = D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, ..Default::default() };
        let style = self.g.d2d.CreateStrokeStyle(&props, None).ok();
        self.brush.SetColor(&c);
        self.rt.DrawGeometry(&geo, &self.brush, width, style.as_ref());
    }
}

thread_local! {
    static SVGS: std::cell::RefCell<std::collections::HashMap<String, Option<Vec<u8>>>> = Default::default();
    static SVG_DOCS: std::cell::RefCell<std::collections::HashMap<(usize, String, u32, u32), (ID2D1RenderTarget, ID2D1SvgDocument)>> = Default::default();
    static BITMAPS: std::cell::RefCell<std::collections::HashMap<(usize, usize), (ID2D1RenderTarget, IWICBitmapSource, ID2D1Bitmap)>> = Default::default();
}

impl<'a> Ctx<'a> {
    /// An SVG file drawn into r (scaled to fit its viewBox; needs an ID2D1DeviceContext5 target).
    pub unsafe fn svg(&self, path: &str, r: Rect) {
        let bytes = SVGS.with(|m| m.borrow_mut().entry(path.to_string()).or_insert_with(|| std::fs::read(path).ok().map(fix_svg)).clone());
        let Some(bytes) = bytes else { return };
        let Ok(dc) = self.rt.cast::<ID2D1DeviceContext5>() else { return };
        let key = (self.rt.as_raw() as usize, path.to_string(), r.w.to_bits(), r.h.to_bits());
        let doc = SVG_DOCS.with(|m| m.borrow().get(&key).map(|e| e.1.clone()));
        let doc = match doc {
            Some(d) => d,
            None => {
                let Some(stream) = windows::Win32::UI::Shell::SHCreateMemStream(Some(&bytes)) else { return };
                let Ok(d) = dc.CreateSvgDocument(&stream, D2D_SIZE_F { width: r.w, height: r.h }) else { return };
                SVG_DOCS.with(|m| {
                    let mut m = m.borrow_mut();
                    if m.len() > 64 {
                        m.clear();
                    }
                    m.insert(key, (self.rt.clone(), d.clone()));
                });
                d
            }
        };
        let mut old = Matrix3x2::default();
        self.rt.GetTransform(&mut old);
        self.rt.SetTransform(&mul(&translate(r.x, r.y), &old));
        dc.DrawSvgDocument(&doc);
        self.rt.SetTransform(&old);
    }
}

/// An encoded image in memory decoded to premultiplied BGRA and scaled to at most `max` px, cached under `key`.
pub fn decode_bytes(g: &Gfx, key: &str, bytes: &[u8], max: u32) -> Option<IWICBitmapSource> {
    thread_local! {
        static CACHE: std::cell::RefCell<Vec<(String, u32, Option<IWICBitmapSource>)>> = Default::default();
    }
    if let Some(i) = CACHE.with(|c| c.borrow().iter().find(|e| e.0 == key && e.1 == max).map(|e| e.2.clone())) {
        return i;
    }
    let img = unsafe {
        (|| -> Option<IWICBitmapSource> {
            let stream = g.wic.CreateStream().ok()?;
            stream.InitializeFromMemory(bytes).ok()?;
            let dec = g.wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnLoad).ok()?;
            let frame = dec.GetFrame(0).ok()?;
            let conv = g.wic.CreateFormatConverter().ok()?;
            conv.Initialize(&frame, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut).ok()?;
            let (mut w, mut h) = (0u32, 0u32);
            conv.GetSize(&mut w, &mut h).ok()?;
            let k = (max as f32 / w.max(h).max(1) as f32).min(1.0);
            let src: IWICBitmapSource = if k < 1.0 {
                let s = g.wic.CreateBitmapScaler().ok()?;
                s.Initialize(&conv, ((w as f32 * k).round() as u32).max(1), ((h as f32 * k).round() as u32).max(1), WICBitmapInterpolationModeFant).ok()?;
                s.cast().ok()?
            } else {
                conv.cast().ok()?
            };
            let copy = g.wic.CreateBitmapFromSource(&src, WICBitmapCacheOnLoad).ok()?;
            copy.cast().ok()
        })()
    };
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() > 8 {
            c.remove(0);
        }
        c.push((key.to_string(), max, img.clone()));
    });
    img
}

/// Direct2D's SVG parser is strict XML: declare the xlink namespace when a file uses it without declaring it.
fn fix_svg(bytes: Vec<u8>) -> Vec<u8> {
    let s = String::from_utf8_lossy(&bytes);
    if s.contains("xlink:") && !s.contains("xmlns:xlink") {
        return s.replacen("<svg ", "<svg xmlns:xlink=\"http://www.w3.org/1999/xlink\" ", 1).into_bytes();
    }
    bytes
}

/// The render target's bitmap of a WIC image, made once per (target, image): converting it is the costly part.
unsafe fn cached_bitmap(rt: &ID2D1RenderTarget, src: &IWICBitmapSource) -> Option<ID2D1Bitmap> {
    let key = (rt.as_raw() as usize, src.as_raw() as usize);
    if let Some(b) = BITMAPS.with(|m| m.borrow().get(&key).map(|e| e.2.clone())) {
        return Some(b);
    }
    let b = rt.CreateBitmapFromWicBitmap(src, None).ok()?;
    BITMAPS.with(|m| {
        let mut m = m.borrow_mut();
        if m.len() > 400 {
            m.clear();
        }
        m.insert(key, (rt.clone(), src.clone(), b.clone()));
    });
    Some(b)
}
