// A single-line text field: typing, Backspace/Delete, arrows, Home/End, Ctrl+A/C/V/X/Backspace, a blinking caret
// and a selection.

use std::time::Instant;

use crate::gfx::*;
use crate::scene::Input;

const VK_BACK: u32 = 0x08;
const VK_DELETE: u32 = 0x2E;
const VK_LEFT: u32 = 0x25;
const VK_RIGHT: u32 = 0x27;
const VK_HOME: u32 = 0x24;
const VK_END: u32 = 0x23;
pub const VK_ESCAPE: u32 = 0x1B;
pub const VK_RETURN: u32 = 0x0D;

#[derive(Default)]
pub struct TextInput {
    pub text: String,
    caret: usize,
    anchor: Option<usize>,
    blink: Option<Instant>,
}

fn ctrl() -> bool {
    unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState(0x11) < 0 }
}

fn shift() -> bool {
    unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState(0x10) < 0 }
}

impl TextInput {
    fn chars(&self) -> Vec<char> {
        self.text.chars().collect()
    }

    fn byte(&self, ci: usize) -> usize {
        self.text.char_indices().nth(ci).map(|(b, _)| b).unwrap_or(self.text.len())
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

    pub fn clear(&mut self) {
        self.text.clear();
        self.caret = 0;
        self.anchor = None;
    }

    pub fn focus(&mut self) {
        self.blink = Some(Instant::now());
    }

    pub fn blur(&mut self) {
        self.blink = None;
        self.anchor = None;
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

    /// Handles a key or character; returns true when the text or caret changed. Escape and Enter are left to the
    /// caller.
    pub fn input(&mut self, ev: &Input) -> bool {
        if !self.focused() {
            return false;
        }
        let n = self.chars().len();
        let moved = |me: &mut TextInput, to: usize| {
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
                VK_BACK => {
                    if !self.delete_selection() && self.caret > 0 {
                        let to = if ctrl() { self.word_left() } else { self.caret - 1 };
                        let (a, b) = (self.byte(to), self.byte(self.caret));
                        self.text.replace_range(a..b, "");
                        self.caret = to;
                    }
                    true
                }
                VK_DELETE => {
                    if !self.delete_selection() && self.caret < n {
                        let (a, b) = (self.byte(self.caret), self.byte(self.caret + 1));
                        self.text.replace_range(a..b, "");
                    }
                    true
                }
                VK_LEFT => {
                    let to = if ctrl() { self.word_left() } else { self.caret.saturating_sub(1) };
                    moved(self, to);
                    true
                }
                VK_RIGHT => {
                    let to = if ctrl() { self.word_right() } else { self.caret + 1 };
                    moved(self, to);
                    true
                }
                VK_HOME => {
                    moved(self, 0);
                    true
                }
                VK_END => {
                    moved(self, n);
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
                        crate::win::set_clipboard(&s);
                        if vk == 0x58 {
                            self.delete_selection();
                        }
                    }
                    true
                }
                0x56 if ctrl() => {
                    if let Some(s) = crate::win::clipboard() {
                        let line: String = s.chars().filter(|c| *c != '\r' && *c != '\n').collect();
                        self.insert(&line);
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

    /// Draws the text left-aligned and vertically centred in r, with selection and caret.
    pub unsafe fn draw(&self, c: &Ctx, r: Rect, font: &Font, color: Color, selection: Color, placeholder: (&str, Color)) {
        let f = font.align(Align::Start);
        let x_at = |ci: usize| {
            let s: String = self.text.chars().take(ci).collect();
            r.x + c.g.measure(&s, &f, 10_000.0).0
        };
        c.clip(r, || {
            if let Some((a, b)) = self.selection() {
                let (xa, xb) = (x_at(a), x_at(b));
                c.fill(Rect::new(xa, r.cy() - font.size * 0.65, xb - xa, font.size * 1.3), alpha(selection, 0.45));
            }
            if self.text.is_empty() {
                c.text(placeholder.0, r, &f, placeholder.1);
            } else {
                c.text(&self.text, Rect::new(r.x, r.y, 10_000.0, r.h), &f, color);
            }
            if let Some(t) = self.blink {
                // 500 ms on, 500 ms off, restarting on every change
                if (t.elapsed().as_millis() / 500) % 2 == 0 {
                    let x = x_at(self.caret).round();
                    c.fill(Rect::new(x, r.cy() - font.size * 0.6, 1.0, font.size * 1.2), color);
                }
            }
        });
    }

    pub fn animating(&self) -> bool {
        self.blink.is_some()
    }
}
