// FrameClock (specs/FrameClock.md): the time stacked in a capsule at the bottom of the left bar; hovering it opens the
// shared panel with the weekday, the date, a month calendar with month arrows, and the month's public holidays.

use windows::Win32::Globalization::*;
use windows::Win32::System::SystemInformation::GetLocalTime;

use super::{World, Widget};
use crate::gfx::*;
use crate::scene::{Button, Input};

const PILL_W: f32 = 38.0;
const PILL_PAD: f32 = 10.0;
const GRID_W: f32 = 238.0;
const GRID_H: f32 = 180.0;

/// Rubik's line height (specs: 1.185 em)
fn line(size: f32) -> f32 {
    size * 1.185
}

fn locale(lc: u32) -> String {
    unsafe {
        let mut buf = [0u16; 128];
        let n = GetLocaleInfoEx(windows::core::PCWSTR::null(), lc, Some(&mut buf));
        if n > 1 {
            String::from_utf16_lossy(&buf[..(n - 1) as usize])
        } else {
            String::new()
        }
    }
}

fn days_in_month(y: i32, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        _ => 28,
    }
}

/// 0 = Sunday
fn weekday(y: i32, m: u32, d: u32) -> u32 {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if m < 3 { y - 1 } else { y };
    ((y + y / 4 - y / 100 + y / 400 + T[(m - 1) as usize] + d as i32).rem_euclid(7)) as u32
}

pub struct Clock {
    use24: bool,
    first_dow: u32, // 0 = Sunday
    day_long: [String; 7],  // Sunday first
    day_short: [String; 7], // Sunday first
    months: [String; 12],
    shown: (i32, u32),
    hover_chevron: Option<i32>,
}

impl Clock {
    pub fn new() -> Clock {
        let setting = super::settings::string("clock").unwrap_or_else(|| "auto".into());
        let use24 = match setting.as_str() {
            "24h" => true,
            "12h" => false,
            _ => locale(LOCALE_SSHORTTIME).contains('H'),
        };
        // LOCALE_IFIRSTDAYOFWEEK: 0 = Monday .. 6 = Sunday
        let first = locale(LOCALE_IFIRSTDAYOFWEEK).parse::<u32>().unwrap_or(6);
        let long = [LOCALE_SDAYNAME7, LOCALE_SDAYNAME1, LOCALE_SDAYNAME2, LOCALE_SDAYNAME3, LOCALE_SDAYNAME4, LOCALE_SDAYNAME5, LOCALE_SDAYNAME6];
        let short = [
            LOCALE_SABBREVDAYNAME7,
            LOCALE_SABBREVDAYNAME1,
            LOCALE_SABBREVDAYNAME2,
            LOCALE_SABBREVDAYNAME3,
            LOCALE_SABBREVDAYNAME4,
            LOCALE_SABBREVDAYNAME5,
            LOCALE_SABBREVDAYNAME6,
        ];
        let months = [
            LOCALE_SMONTHNAME1,
            LOCALE_SMONTHNAME2,
            LOCALE_SMONTHNAME3,
            LOCALE_SMONTHNAME4,
            LOCALE_SMONTHNAME5,
            LOCALE_SMONTHNAME6,
            LOCALE_SMONTHNAME7,
            LOCALE_SMONTHNAME8,
            LOCALE_SMONTHNAME9,
            LOCALE_SMONTHNAME10,
            LOCALE_SMONTHNAME11,
            LOCALE_SMONTHNAME12,
        ];
        let st = unsafe { GetLocalTime() };
        Clock {
            use24,
            first_dow: (first + 1) % 7,
            day_long: long.map(locale),
            day_short: short.map(locale),
            months: months.map(locale),
            shown: (st.wYear as i32, st.wMonth as u32),
            hover_chevron: None,
        }
    }

    fn lines(&self) -> Vec<(String, f32)> {
        let st = unsafe { GetLocalTime() };
        if self.use24 {
            vec![(format!("{:02}", st.wHour), 13.0), (format!("{:02}", st.wMinute), 13.0)]
        } else {
            let h12 = match st.wHour % 12 {
                0 => 12,
                h => h,
            };
            vec![
                (format!("{:02}", h12), 13.0),
                (format!("{:02}", st.wMinute), 13.0),
                ((if st.wHour < 12 { "AM" } else { "PM" }).into(), 12.0),
            ]
        }
    }

    // ---- panel layout (contents coordinates, 238 wide) ----
    fn header_y(&self) -> f32 {
        line(12.0) + 8.0 + line(20.0) + 8.0 + 6.0
    }
    fn header_h(&self) -> f32 {
        line(13.0).max(16.0)
    }
    fn dow_y(&self) -> f32 {
        self.header_y() + self.header_h() + 8.0
    }
    fn grid_y(&self) -> f32 {
        self.dow_y() + 6.0 + line(11.0) + 6.0 + 8.0
    }
    /// The two chevrons' rects (relative): glyph 12 px + 8 px padding each side.
    fn chevrons(&self) -> [Rect; 2] {
        let w = 12.0 + 16.0;
        let y = self.header_y();
        [Rect::new(GRID_W - 2.0 * w - 5.0, y, w, self.header_h()), Rect::new(GRID_W - w, y, w, self.header_h())]
    }
}

impl Widget for Clock {
    fn length(&self, _w: &World) -> f32 {
        let col: f32 = self.lines().iter().map(|(_, s)| line(*s)).sum();
        (col + 2.0 * PILL_PAD).ceil()
    }

    fn draw(&mut self, w: &World, c: &Ctx, r: Rect) {
        let t = &w.theme;
        unsafe {
            let pill = Rect::new(r.cx() - PILL_W / 2.0, r.y, PILL_W, r.h);
            c.rrect(pill, PILL_W / 2.0, t.card);
            let mut y = r.y + PILL_PAD;
            for (i, (s, size)) in self.lines().iter().enumerate() {
                let h = line(*size);
                let col = if i == 2 { t.text_secondary } else { t.text };
                c.text(s, Rect::new(pill.x, y, pill.w, h), &Font::new("Rubik", 600, *size), col);
                y += h;
            }
        }
    }

    fn parts(&self, _w: &World, r: Rect) -> Vec<(u32, Rect)> {
        vec![(0, r)]
    }

    fn popout_size(&self, _w: &World, _part: u32) -> (f32, f32) {
        (GRID_W, self.grid_y() + GRID_H)
    }

    fn draw_popout(&mut self, w: &World, c: &Ctx, r: Rect, _part: u32) {
        let t = &w.theme;
        let st = unsafe { GetLocalTime() };
        let today = (st.wYear as i32, st.wMonth as u32, st.wDay as u32);
        let left = Font::new("Rubik", 400, 12.0).align(Align::Start);
        unsafe {
            let mut y = r.y;
            let wd = weekday(today.0, today.1, today.2) as usize;
            c.text(&self.day_long[wd], Rect::new(r.x, y, r.w, line(12.0)), &left, t.text_secondary);
            y += line(12.0) + 8.0;
            let date = format!("{} {}, {}", self.months[(today.1 - 1) as usize], today.2, today.0);
            c.text(&date, Rect::new(r.x, y, r.w, line(20.0)), &Font::new("Rubik", 600, 20.0).align(Align::Start), t.text);

            // month header with arrows
            let (sy, sm) = self.shown;
            let hy = r.y + self.header_y();
            let title = format!("{} {}", self.months[(sm - 1) as usize], sy);
            c.text(&title, Rect::new(r.x, hy, r.w - 61.0, self.header_h()), &Font::new("Rubik", 600, 13.0).align(Align::Start), t.text);
            for (i, (ch, cp)) in self.chevrons().iter().zip([0xe5cbu32, 0xe5cc]).enumerate() {
                let rr = Rect::new(r.x + ch.x, r.y + ch.y, ch.w, ch.h);
                let _ = i;
                c.icon(cp, rr, 12.0, t.text_secondary); // no hover colour in YASB
            }

            // day-of-week row: 7 cells with 6 px spacing
            let cell_w = (GRID_W - 36.0) / 7.0;
            let dy = r.y + self.dow_y() + 6.0;
            for i in 0..7 {
                let d = ((self.first_dow + i) % 7) as usize;
                let x = r.x + i as f32 * (cell_w + 6.0);
                c.text(&self.day_short[d], Rect::new(x, dy, cell_w, line(11.0)), &Font::new("Rubik", 400, 11.0), t.text_tertiary);
            }

            // 6x7 grid from the week containing the 1st
            let gy = r.y + self.grid_y();
            let cell_h = (GRID_H - 30.0) / 6.0;
            let lead = (weekday(sy, sm, 1) + 7 - self.first_dow) % 7;
            let (py, pm) = if sm == 1 { (sy - 1, 12) } else { (sy, sm - 1) };
            let (ny, nm) = if sm == 12 { (sy + 1, 1) } else { (sy, sm + 1) };
            let prev_days = days_in_month(py, pm);
            for k in 0..42u32 {
                let (row, col) = (k / 7, k % 7);
                let (yy, mm, dd) = if k < lead {
                    (py, pm, prev_days - lead + k + 1)
                } else if k - lead < days_in_month(sy, sm) {
                    (sy, sm, k - lead + 1)
                } else {
                    (ny, nm, k - lead - days_in_month(sy, sm) + 1)
                };
                let cell = Rect::new(r.x + col as f32 * (cell_w + 6.0), gy + row as f32 * (cell_h + 6.0), cell_w, cell_h);
                let is_today = (yy, mm, dd) == today;
                let other = mm != sm;
                let (color, weight) = if is_today {
                    c.circle(cell.cx(), cell.cy(), 13.0, t.accent);
                    (t.text_on_accent, 600)
                } else if other {
                    (t.text_tertiary, 400)
                } else {
                    (t.text, 400)
                };
                c.text(&dd.to_string(), cell, &Font::new("Rubik", weight, 12.0), color);
            }
        }
    }

    fn popout_input(&mut self, _w: &World, ev: &Input, r: Rect, _part: u32) -> bool {
        let hit = |x: f32, y: f32| self.chevrons().iter().position(|ch| Rect::new(r.x + ch.x, r.y + ch.y, ch.w, ch.h).contains(x, y));
        match *ev {
            Input::Move(x, y) => {
                let h = hit(x, y).map(|i| i as i32);
                let changed = h != self.hover_chevron;
                self.hover_chevron = h;
                changed && false // YASB shows no hover colour on the arrows
            }
            Input::Down(x, y, Button::Left) => {
                if let Some(i) = hit(x, y) {
                    let (y0, m0) = self.shown;
                    let idx = y0 * 12 + m0 as i32 - 1 + if i == 0 { -1 } else { 1 };
                    self.shown = (idx.div_euclid(12), (idx.rem_euclid(12) + 1) as u32);
                    return true;
                }
                false
            }
            _ => false,
        }
    }

    fn popout_opened(&mut self, _w: &World, _part: u32) {
        // the content is recreated on each open in YASB: back to the current month
        let st = unsafe { GetLocalTime() };
        self.shown = (st.wYear as i32, st.wMonth as u32);
        self.hover_chevron = None;
    }

    fn second(&mut self, _w: &World) -> bool {
        true
    }
}
