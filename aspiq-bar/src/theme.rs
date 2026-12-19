// The yasbelestia colours (specs/Theme.md): everything follows one seed P, matugen's primary_container for the
// wallpaper. FRAME = P's hue and saturation with lightness capped (0.26, 0.21 for grey seeds); INK = a light tint of
// the same hue. Read from themes/matugen.qml for now (the seed is the first `Qt.darker("#rrggbb"`).

use crate::gfx::{rgba, Color};

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub seed: Color,
    pub text: Color,
    pub text_secondary: Color,
    pub text_tertiary: Color,
    pub text_disabled: Color,
    pub text_on_accent: Color,
    pub background: Color,
    pub background_secondary: Color,
    pub card: Color,
    pub card_border: Color,
    pub border: Color,
    pub divider: Color,
    pub hover: Color,
    pub pressed: Color,
    pub selected: Color,
    pub control: Color,
    pub control_hover: Color,
    pub control_pressed: Color,
    pub control_border: Color,
    pub accent: Color,
    pub success: Color,
    pub warning: Color,
    pub critical: Color,
    pub smoke: Color,
}

pub fn hex(s: &str) -> Option<Color> {
    let s = s.trim().trim_start_matches('#');
    let v = u32::from_str_radix(s.get(..6)?, 16).ok()?;
    Some(rgba(((v >> 16) & 255) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0, 1.0))
}

fn rgb_to_hsl(c: Color) -> (f32, f32, f32) {
    let (r, g, b) = (c.r, c.g, c.b);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    if (max - min).abs() < 1e-6 {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if max == r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    } / 6.0;
    (h, s, l)
}

fn hsl(h: f32, s: f32, l: f32) -> Color {
    let hue = |p: f32, q: f32, mut t: f32| {
        if t < 0.0 {
            t += 1.0
        }
        if t > 1.0 {
            t -= 1.0
        }
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    if s == 0.0 {
        return rgba(l, l, l, 1.0);
    }
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    rgba(hue(p, q, h + 1.0 / 3.0), hue(p, q, h), hue(p, q, h - 1.0 / 3.0), 1.0)
}

/// Qt.darker(c, f): HSV value divided by f, i.e. each channel divided by f.
fn darker(c: Color, f: f32) -> Color {
    rgba(c.r / f, c.g / f, c.b / f, c.a)
}

fn a(c: Color, alpha: f32) -> Color {
    Color { a: alpha, ..c }
}

fn matugen_qml() -> String {
    let path = std::path::PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default())
        .join(r".config\yasb\themes\matugen.qml");
    std::fs::read_to_string(path).unwrap_or_default()
}

pub fn from_seed(seed: Color, critical: Color) -> Theme {
    let (h, s, l) = rgb_to_hsl(seed);
    let frame = hsl(h, s, l.min(if s < 0.08 { 0.21 } else { 0.26 }));
    let ink = hsl(h, s * 0.55, 0.90);
    Theme {
        seed,
        text: ink,
        text_secondary: a(ink, 0.78),
        text_tertiary: a(ink, 0.58),
        text_disabled: a(ink, 0.38),
        text_on_accent: frame,
        background: frame,
        background_secondary: darker(frame, 1.18),
        card: darker(frame, 1.45),
        card_border: a(ink, 0.12),
        border: a(ink, 0.16),
        divider: a(ink, 0.14),
        hover: a(ink, 0.10),
        pressed: a(ink, 0.14),
        selected: a(ink, 0.12),
        control: darker(frame, 1.25),
        control_hover: darker(frame, 1.12),
        control_pressed: darker(frame, 1.60),
        control_border: a(ink, 0.12),
        accent: ink,
        success: hex("#78e278").unwrap(),
        warning: hex("#eccf79").unwrap(),
        critical,
        smoke: rgba(0.0, 0.0, 0.0, 0.3),
    }
}

pub fn load() -> Theme {
    let text = matugen_qml();
    let seed = text
        .find("Qt.darker(\"#")
        .and_then(|i| hex(&text[i + 11..]))
        .unwrap_or_else(|| hex("#93b7dd").unwrap());
    // critical: the colour on the `critical:` line
    let critical = text
        .lines()
        .find(|l| l.trim_start().starts_with("critical"))
        .and_then(|l| l.find('#').and_then(|i| hex(&l[i..])))
        .unwrap_or_else(|| hex("#ffb4ab").unwrap());
    from_seed(seed, critical)
}
