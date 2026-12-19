// A wrapped, multi-line (or single-line) text editor drawn with a DirectWrite layout: typing, Enter for new lines,
// Backspace/Delete, arrows incl. Up/Down by line, Home/End per line, Ctrl+A/C/V/X/Backspace, mouse placement and drag
// selection, a blinking caret.

use std::cell::RefCell;
use std::time::Instant;

use windows::Win32::Graphics::DirectWrite::*;

use crate::gfx::*;
use crate::scene::Input;

fn ctrl() -> bool {
    unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState(0x11) < 0 }
}

fn shift() -> bool {
    unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState(0x10) < 0 }
}

#[derive(Default)]
pub struct TextEdit {
    pub text: String,
    pub multiline: bool,
    caret: usize,
    anchor: Option<usize>,
    blink: Option<Instant>,
    dragging: bool,
    /// The last drawn layout and its origin, for hit tests
    layout: RefCell<Option<(IDWriteTextLayout, f32, f32)>>,
}

impl TextEdit {
    pub fn new(text: &str, multiline: bool) -> TextEdit {
        TextEdit { text: text.into(), multiline, ..Default::default() }
    }

    fn chars(&self) -> Vec<char> {
        self.text.chars().collect()
    }

    fn byte(&self, ci: usize) -> usize {
        self.text.char_indices().nth(ci).map(|(b, _)| b).unwrap_or(self.text.len())
    }

    fn u16_of(&self, ci: usize) -> u32 {
        self.text.chars().take(ci).map(|c| c.len_utf16() as u32).sum()
    }

    fn ci_of(&self, u: u32) -> usize {
        let mut n = 0u32;
        for (i, c) in self.text.chars().enumerate() {
            if n >= u {
                return i;
            }
            n += c.len_utf16() as u32;
        }
        self.text.chars().count()
    }

    fn selection(&self) -> Option<(usize, usize)> {
        let a = self.anchor?;
        (a != self.caret).then(|| (a.min(self.caret), a.max(self.caret)))
    }

    fn delete_selection(&mut self) -> bool {
        let Some((a, b)) = self.selection() else { return false };
        let (ba, bb) = (self.byte(a), self.byte(b));
        self.text.replace_range(ba..bb, "");
        self.caret = a;
        self.anchor = None;
        true
    }

    pub fn set_text(&mut self, s: &str) {
        self.text = s.into();
        self.caret = self.caret.min(self.text.chars().count());
        self.anchor = None;
    }

    pub fn focus(&mut self) {
        self.blink = Some(Instant::now());
    }

    pub fn blur(&mut self) {
        self.blink = None;
        self.anchor = None;
        self.dragging = false;
    }

    pub fn focused(&self) -> bool {
        self.blink.is_some()
    }

    fn insert(&mut self, s: &str) {
        self.delete_selection();
        let b = self.byte(self.caret);
        self.text.insert_str(b, s);
        self.caret += s.chars().count();
    }

    fn word_left(&self) -> usize {
        let c = self.chars();
        let mut i = self.caret;
        while i > 0 && c[i - 1].is_whitespace() {
            i -= 1;
        }
        while i > 0 && !c[i - 1].is_whitespace() {
            i -= 1;
        }
        i
    }

    fn word_right(&self) -> usize {
        let c = self.chars();
        let mut i = self.caret;
        while i < c.len() && !c[i].is_whitespace() {
            i += 1;
        }
        while i < c.len() && c[i].is_whitespace() {
            i += 1;
        }
        i
    }

    /// The caret's point (layout coordinates) and line height.
    fn caret_point(&self) -> Option<(f32, f32, f32)> {
        let l = self.layout.borrow();
        let (layout, _, _) = l.as_ref()?;
        let (mut x, mut y) = (0.0f32, 0.0f32);
        let mut m = DWRITE_HIT_TEST_METRICS::default();
        unsafe { layout.HitTestTextPosition(self.u16_of(self.caret), false, &mut x, &mut y, &mut m).ok()? };
        Some((x, y, m.height))
    }

    /// The character index at a point of the layout (layout coordinates).
    fn index_at(&self, x: f32, y: f32) -> Option<usize> {
        let l = self.layout.borrow();
        let (layout, _, _) = l.as_ref()?;
        let (mut trailing, mut inside) = (Default::default(), Default::default());
        let mut m = DWRITE_HIT_TEST_METRICS::default();
        unsafe { layout.HitTestPoint(x, y, &mut trailing, &mut inside, &mut m).ok()? };
        let pos = m.textPosition + if trailing.as_bool() { m.length } else { 0 };
        Some(self.ci_of(pos))
    }

    /// A press (screen point) puts the caret there; Shift extends the selection; a drag selects.
    pub fn press(&mut self, x: f32, y: f32) {
        let origin = self.layout.borrow().as_ref().map(|l| (l.1, l.2));
        let Some((ox, oy)) = origin else {
            // not drawn yet: the caret goes to the end
            self.caret = self.text.chars().count();
            self.focus();
            return;
        };
        if let Some(i) = self.index_at(x - ox, y - oy) {
            if shift() {
                self.anchor.get_or_insert(self.caret);
            } else {
                self.anchor = Some(i);
            }
            self.caret = i;
            self.dragging = true;
        }
        self.focus();
    }

    pub fn drag(&mut self, x: f32, y: f32) -> bool {
        if !self.dragging {
            return false;
        }
        let origin = self.layout.borrow().as_ref().map(|l| (l.1, l.2));
        let Some((ox, oy)) = origin else { return false };
        if let Some(i) = self.index_at(x - ox, y - oy) {
            self.caret = i;
        }
        true
    }

    pub fn release(&mut self) {
        self.dragging = false;
    }

    /// Handles a key or character; returns true when the text or caret changed. Escape (and Enter in a single-line
    /// editor) are left to the caller.
    pub fn input(&mut self, ev: &Input) -> bool {
        if !self.focused() {
            return false;
        }
        let n = self.chars().len();
        let moved = |me: &mut TextEdit, to: usize| {
            if shift() {
                me.anchor.get_or_insert(me.caret);
            } else {
                me.anchor = None;
            }
            me.caret = to.min(n);
        };
        let changed = match *ev {
            Input::Char(ch) if !ch.is_control() => {
                self.insert(&ch.to_string());
                true
            }
            Input::Key { vk, down: true } => match vk {
                0x0D if self.multiline => {
                    self.insert("\n");
                    true
                }
                0x08 => {
                    if !self.delete_selection() && self.caret > 0 {
                        let to = if ctrl() { self.word_left() } else { self.caret - 1 };
                        let (a, b) = (self.byte(to), self.byte(self.caret));
                        self.text.replace_range(a..b, "");
                        self.caret = to;
                    }
                    true
                }
                0x2E => {
                    if !self.delete_selection() && self.caret < n {
                        let (a, b) = (self.byte(self.caret), self.byte(self.caret + 1));
                        self.text.replace_range(a..b, "");
                    }
                    true
                }
                0x25 => {
                    let to = if ctrl() { self.word_left() } else { self.caret.saturating_sub(1) };
                    moved(self, to);
                    true
                }
                0x27 => {
                    let to = if ctrl() { self.word_right() } else { self.caret + 1 };
                    moved(self, to);
                    true
                }
                0x26 | 0x28 if self.multiline => {
                    if let Some((x, y, h)) = self.caret_point() {
                        let ty = if vk == 0x26 { y - h / 2.0 } else { y + h * 1.5 };
                        if ty >= 0.0 {
                            if let Some(i) = self.index_at(x, ty) {
                                moved(self, i);
                            }
                        } else {
                            moved(self, 0);
                        }
                    }
                    true
                }
                0x24 | 0x23 => {
                    // the line's start/end (the whole text with Ctrl or on one line)
                    let c = self.chars();
                    let to = if ctrl() || !self.multiline {
                        if vk == 0x24 { 0 } else { n }
                    } else if vk == 0x24 {
                        let mut i = self.caret;
                        while i > 0 && c[i - 1] != '\n' {
                            i -= 1;
                        }
                        i
                    } else {
                        let mut i = self.caret;
                        while i < n && c[i] != '\n' {
                            i += 1;
                        }
                        i
                    };
                    moved(self, to);
                    true
                }
                0x41 if ctrl() => {
                    self.anchor = Some(0);
                    self.caret = n;
                    true
                }
                0x43 | 0x58 if ctrl() => {
                    if let Some((a, b)) = self.selection() {
                        let s: String = self.chars()[a..b].iter().collect();
                        crate::win::set_clipboard(&s.replace('\n', "\r\n"));
                        if vk == 0x58 {
                            self.delete_selection();
                        }
                    }
                    true
                }
                0x56 if ctrl() => {
                    if let Some(s) = crate::win::clipboard() {
                        let s = s.replace("\r\n", "\n");
                        let s: String = if self.multiline { s } else { s.chars().filter(|c| *c != '\r' && *c != '\n').collect() };
                        self.insert(&s);
                    }
                    true
                }
                _ => false,
            },
            _ => false,
        };
        if changed {
            self.blink = Some(Instant::now());
        }
        changed
    }

    /// Height of the text wrapped at `width` (one line when empty).
    pub fn height(&self, g: &Gfx, font: &Font, width: f32) -> f32 {
        let f = if self.multiline { font.align(Align::Start).valign(Align::Start).wrap() } else { font.align(Align::Start) };
        let s = if self.text.is_empty() { "X" } else { &self.text };
        // a trailing new line still makes a line
        let s = if s.ends_with('\n') { format!("{s}X") } else { s.to_string() };
        unsafe { g.measure(&s, &f, width).1 }
    }

    /// Draws the text in r (top-left aligned, wrapped when multi-line), with selection and caret.
    pub unsafe fn draw(&self, c: &Ctx, r: Rect, font: &Font, color: Color, selection: Color, placeholder: (&str, Color)) {
        let f = if self.multiline { font.align(Align::Start).valign(Align::Start).wrap() } else { font.align(Align::Start).valign(Align::Center) };
        let Ok(fmt) = c.g.format(&Font { trim: false, ..f }) else { return };
        let w: Vec<u16> = self.text.encode_utf16().collect();
        let width = if self.multiline { r.w } else { 100_000.0 };
        let Ok(layout) = c.g.dw.CreateTextLayout(&w, &fmt, width, r.h) else { return };
        *self.layout.borrow_mut() = Some((layout.clone(), r.x, r.y));
        c.clip(r, || {
            if let Some((a, b)) = self.selection() {
                let (ua, ub) = (self.u16_of(a), self.u16_of(b));
                let mut count = 0u32;
                let _ = layout.HitTestTextRange(ua, ub - ua, 0.0, 0.0, None, &mut count);
                let mut v = vec![DWRITE_HIT_TEST_METRICS::default(); count as usize];
                if layout.HitTestTextRange(ua, ub - ua, 0.0, 0.0, Some(&mut v), &mut count).is_ok() {
                    for m in v {
                        c.fill(Rect::new(r.x + m.left, r.y + m.top, m.width.max(3.0), m.height), alpha(selection, 0.45));
                    }
                }
            }
            if self.text.is_empty() {
                c.text(placeholder.0, r, &f, placeholder.1);
            } else {
                c.brush.SetColor(&color);
                c.rt.DrawTextLayout(pt(r.x, r.y), &layout, &c.brush, windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_NONE);
            }
            if let Some(t) = self.blink {
                if (t.elapsed().as_millis() / 500) % 2 == 0 {
                    let (mut x, mut y) = (0.0f32, 0.0f32);
                    let mut m = DWRITE_HIT_TEST_METRICS::default();
                    if layout.HitTestTextPosition(self.u16_of(self.caret), false, &mut x, &mut y, &mut m).is_ok() {
                        let h = if m.height > 0.0 { m.height } else { font.size * 1.2 };
                        c.fill(Rect::new((r.x + x).round(), r.y + y, 1.0, h), color);
                    }
                }
            }
        });
    }

    pub fn animating(&self) -> bool {
        self.blink.is_some()
    }
}
