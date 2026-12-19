// FrameNotes (specs/FrameNotes.md): notes and a to-do list in a drawer at the right end of the top border; a 160 px
// hover stretch opens it, pressing a text field pins it (takes the keyboard).

use std::collections::HashMap;
use std::time::Instant;

use super::textedit::TextEdit;
use super::ui::{font, lh, width, Ui};
use super::{DrawerCmd, Widget, World};
use crate::dates;
use crate::gfx::*;
use crate::notes::{group_of, Notes as NoteStore, Todo};
use crate::scene::{Button, Input};

const HOVER_LENGTH: f32 = 160.0;
const W: f32 = 360.0;
const LIST_MAX: f32 = 420.0;
const FIELD_H: f32 = 35.0;
const GLYPH_H: f32 = 21.0;

#[derive(Clone, PartialEq, Debug)]
enum Ed {
    Field,
    Note(String),
    Task(String),
}

#[derive(Clone, PartialEq, Debug)]
enum Hit {
    Tab(usize),
    Field,
    NoteText(String),
    Copy(String),
    Pin(String),
    NoteDel(String),
    Check(String),
    TaskText(String),
    Flag(String),
    Cal(String),
    TaskDel(String),
    DoneChip,
    ClearChip,
    Back,
    Quick(usize),
    PrevMonth,
    NextMonth,
    Day(i64),
}

pub struct NotesWidget {
    hovered_zone: bool,
    cmd: Option<DrawerCmd>,
    shown: bool,
    pinned: bool,
    notes: NoteStore,
    todo: Todo,
    tab: usize,
    show_done: bool,
    picking: Option<String>,
    picker_month: (i64, u32),
    field: TextEdit,
    note_eds: HashMap<String, TextEdit>,
    task_eds: HashMap<String, TextEdit>,
    focus: Option<Ed>,
    hover: Option<Hit>,
    pressed: Option<Hit>,
    scroll: [f32; 2],
    last_tick: Instant,
}

impl NotesWidget {
    pub fn new() -> NotesWidget {
        let mut todo = Todo::load();
        if let Some((title, text)) = todo.tick() {
            crate::toasts::push(&title, &text);
        }
        let (y, m, _) = dates::civil(dates::today());
        NotesWidget {
            hovered_zone: false,
            cmd: None,
            shown: false,
            pinned: false,
            notes: NoteStore::load(),
            todo,
            tab: 0,
            show_done: false,
            picking: None,
            picker_month: (y, m),
            field: TextEdit::new("", false),
            note_eds: HashMap::new(),
            task_eds: HashMap::new(),
            focus: None,
            hover: None,
            pressed: None,
            scroll: [0.0; 2],
            last_tick: Instant::now(),
        }
    }

    /// Editors follow the stores (except the one being typed in).
    fn sync(&mut self) {
        let focus = self.focus.clone();
        self.note_eds.retain(|k, _| self.notes.notes.iter().any(|n| &n.uid == k));
        for n in &self.notes.notes {
            let e = self.note_eds.entry(n.uid.clone()).or_insert_with(|| TextEdit::new(&n.text, true));
            if focus != Some(Ed::Note(n.uid.clone())) && e.text != n.text {
                e.set_text(&n.text);
            }
        }
        self.task_eds.retain(|k, _| self.todo.tasks.iter().any(|t| &t.uid == k));
        for t in &self.todo.tasks {
            let e = self.task_eds.entry(t.uid.clone()).or_insert_with(|| TextEdit::new(&t.text, false));
            if focus != Some(Ed::Task(t.uid.clone())) && e.text != t.text {
                e.set_text(&t.text);
            }
        }
    }

    fn editor(&mut self, e: &Ed) -> Option<&mut TextEdit> {
        match e {
            Ed::Field => Some(&mut self.field),
            Ed::Note(u) => self.note_eds.get_mut(u),
            Ed::Task(u) => self.task_eds.get_mut(u),
        }
    }

    /// Ends editing (focus lost): an emptied note or task goes away.
    fn finish(&mut self) {
        let Some(f) = self.focus.take() else { return };
        if let Some(e) = self.editor(&f) {
            e.blur();
        }
        match f {
            Ed::Note(u) => {
                let text = self.note_eds.get(&u).map(|e| e.text.clone()).unwrap_or_default();
                if text.trim().is_empty() {
                    self.notes.remove(&u);
                }
            }
            Ed::Task(u) => self.commit_task(&u),
            Ed::Field => {}
        }
    }

    fn commit_task(&mut self, u: &str) {
        let text = self.task_eds.get(u).map(|e| e.text.trim().to_string()).unwrap_or_default();
        if text.is_empty() {
            self.todo.remove(u);
        } else {
            self.todo.set_text(u, &text);
        }
    }

    fn focus_on(&mut self, e: Ed, x: f32, y: f32) {
        if self.focus.as_ref() != Some(&e) {
            self.finish();
        }
        self.cmd = Some(DrawerCmd::Open(true));
        if let Some(ed) = self.editor(&e) {
            ed.press(x, y);
        }
        self.focus = Some(e);
    }

    fn due_label(due: &str) -> String {
        let Some(z) = dates::parse(due) else { return String::new() };
        let t = dates::today();
        match z - t {
            0 => "Today".into(),
            1 => "Tomorrow".into(),
            -1 => "Yesterday".into(),
            _ => dates::format(z, "ddd, d MMM"),
        }
    }

    /// Lays everything out at (0, 0); returns the ui, the editors' rects, the list viewport and the height.
    fn layout(&self, w: &World) -> (Ui<Hit>, Vec<(Ed, Rect)>, Option<Rect>, f32) {
        let t = &w.theme;
        let mut ui = Ui::<Hit>::default();
        let mut eds = Vec::new();
        let hov = |h: &Hit| self.hover.as_ref() == Some(h);
        let icon_btn = |ui: &mut Ui<Hit>, h: Hit, glyph: u32, r: Rect, fixed: Option<Color>| {
            let col = fixed.unwrap_or(if self.hover.as_ref() == Some(&h) { t.accent } else { t.text_secondary });
            ui.icon(glyph, r, 18.0, col);
            ui.hit(h, r);
        };
        let chip = |ui: &mut Ui<Hit>, h: Hit, label: &str, x: f32, y: f32, on: bool| -> f32 {
            let cw = width(&w.g, label, &font(11.0, 400)).ceil() + 20.0;
            let r = Rect::new(x, y, cw, 28.0);
            ui.rrect(r, 14.0, if on { t.accent } else if self.hover.as_ref() == Some(&h) { t.hover } else { t.card });
            ui.text(label, r, Font::new(super::ui::RUBIK, 400, 11.0), if on { t.text_on_accent } else { t.text });
            ui.hit(h, r);
            cw
        };
        let mut y = 0.0;
        // tabs
        let tw = (W - 6.0) / 2.0;
        let counts = [self.notes.notes.len(), self.todo.open().len()];
        for (i, (glyph, name)) in [(0xf1fc, "Notes"), (0xe6b1, "Tasks")].into_iter().enumerate() {
            let r = Rect::new(i as f32 * (tw + 6.0), y, tw, 36.0);
            let cur = self.tab == i;
            ui.rrect(r, 18.0, if cur { t.accent } else if hov(&Hit::Tab(i)) { t.hover } else { t.card });
            let label = format!("{name}  {}", counts[i]);
            let lw = width(&w.g, &label, &font(12.0, 400)).ceil();
            let x0 = r.cx() - (18.0 + 6.0 + lw) / 2.0;
            let col = if cur { t.text_on_accent } else { t.text };
            ui.icon(glyph, Rect::new(x0, r.y, 18.0, 36.0), 18.0, col);
            ui.text(&label, Rect::new(x0 + 24.0, r.y, lw + 2.0, 36.0), font(12.0, 400), col);
            ui.hit(Hit::Tab(i), r);
        }
        y += 36.0 + 10.0;
        if self.picking.is_none() || self.tab == 0 {
            let r = Rect::new(0.0, y, W, FIELD_H);
            ui.rrect(r, 12.0, t.card);
            ui.hit(Hit::Field, r);
            eds.push((Ed::Field, Rect::new(12.0, y + 10.0, W - 24.0, FIELD_H - 20.0)));
            y += FIELD_H + 10.0;
        }
        let mut viewport = None;
        if self.tab == 0 {
            // note cards
            let mut items = Vec::new();
            let mut h = 0.0;
            let text_w = W - 10.0 - 62.0 - 20.0;
            for n in &self.notes.notes {
                let th = self.note_eds.get(&n.uid).map(|e| e.height(&w.g, &font(12.0, 400), text_w)).unwrap_or(lh(12.0));
                let ch = th + 14.0 + lh(11.0) + 10.0;
                items.push((n, h, th, ch));
                h += ch + 6.0;
            }
            let content = (h - 6.0).max(0.0);
            let vh = content.min(LIST_MAX);
            if vh > 0.0 {
                let vp = Rect::new(0.0, y, W, vh);
                viewport = Some(vp);
                ui.push_clip(vp);
                let base = y - self.scroll[0].clamp(0.0, (content - vh).max(0.0));
                for (n, iy, th, ch) in items {
                    let cy = base + iy;
                    let card = Rect::new(0.0, cy, W, ch);
                    ui.rrect(card, 12.0, t.card);
                    if n.pinned {
                        ui.stroke(card.inset(0.5), 11.5, t.accent, 1.0);
                    }
                    let tr = Rect::new(12.0, cy + 10.0, text_w, th);
                    ui.hit(Hit::NoteText(n.uid.clone()), Rect::new(0.0, cy, W - 72.0, th + 14.0));
                    eds.push((Ed::Note(n.uid.clone()), tr));
                    ui.text(&dates::format_ms(n.updated), Rect::new(12.0, cy + th + 14.0, W - 24.0, lh(11.0)), font(11.0, 400), t.text_tertiary);
                    let bx = W - 10.0 - 62.0;
                    let by = cy + 8.0;
                    icon_btn(&mut ui, Hit::Copy(n.uid.clone()), 0xe14d, Rect::new(bx, by, 18.0, GLYPH_H), None);
                    icon_btn(&mut ui, Hit::Pin(n.uid.clone()), 0xf10d, Rect::new(bx + 22.0, by, 18.0, GLYPH_H), Some(if n.pinned { t.accent } else { t.text_secondary }));
                    icon_btn(&mut ui, Hit::NoteDel(n.uid.clone()), 0xe872, Rect::new(bx + 44.0, by, 18.0, GLYPH_H), None);
                }
                ui.pop_clip();
                y += vh;
            } else {
                y -= 10.0;
            }
        } else if let Some(uid) = &self.picking {
            // due-date picker
            let task = self.todo.tasks.iter().find(|t| &t.uid == uid);
            icon_btn(&mut ui, Hit::Back, 0xe5c4, Rect::new(0.0, y, 18.0, GLYPH_H), None);
            let name = task.map(|t| t.text.clone()).unwrap_or_default();
            ui.text(&format!("Due date for {name}"), Rect::new(23.0, y, W - 23.0, GLYPH_H), font(12.0, 400), t.text);
            y += GLYPH_H + 8.0;
            let mut x = 0.0;
            for (k, label) in ["Today", "Tomorrow", "Next week", "No date"].into_iter().enumerate() {
                x += chip(&mut ui, Hit::Quick(k), label, x, y, false) + 6.0;
            }
            y += 28.0 + 8.0;
            let due = task.and_then(|t| dates::parse(&t.due));
            let (py, pm) = self.picker_month;
            let first = dates::from_civil(py, pm, 1);
            let fw = dates::first_weekday();
            let start = first - ((dates::weekday(first) + 7 - fw) % 7) as i64;
            let cell_h = 30.0;
            let grid_gap = 6.0;
            let card_h = 20.0 + GLYPH_H + 4.0 + lh(11.0) + 4.0 + 6.0 * cell_h + 5.0 * grid_gap;
            ui.rrect(Rect::new(0.0, y, W, card_h), 12.0, t.card);
            let mut cy = y + 10.0;
            icon_btn(&mut ui, Hit::PrevMonth, 0xe5cb, Rect::new(10.0, cy, 18.0, GLYPH_H), None);
            ui.text(&dates::format(first, "MMMM yyyy"), Rect::new(28.0, cy, W - 56.0, GLYPH_H), Font::new(super::ui::RUBIK, 400, 12.0), t.text);
            icon_btn(&mut ui, Hit::NextMonth, 0xe5cc, Rect::new(W - 28.0, cy, 18.0, GLYPH_H), None);
            cy += GLYPH_H + 4.0;
            let colw = (W - 20.0) / 7.0;
            for d in 0..7u32 {
                ui.text(&dates::day_short((fw + d) % 7), Rect::new(10.0 + d as f32 * colw, cy, colw, lh(11.0)), Font::new(super::ui::RUBIK, 400, 11.0), t.text_tertiary);
            }
            cy += lh(11.0) + 4.0;
            let today = dates::today();
            for i in 0..42i64 {
                let z = start + i;
                let (_, m, d) = dates::civil(z);
                let cx = 10.0 + (i % 7) as f32 * colw + colw / 2.0;
                let ry = cy + (i / 7) as f32 * (cell_h + grid_gap);
                let r = Rect::new(cx - 15.0, ry, 30.0, 30.0);
                let sel = due == Some(z);
                let h = Hit::Day(z);
                if sel {
                    ui.circle(cx, ry + 15.0, 15.0, t.accent);
                } else if hov(&h) {
                    ui.circle(cx, ry + 15.0, 15.0, t.hover);
                }
                if z == today && !sel {
                    ui.stroke(r.inset(0.5), 14.5, t.accent, 1.0);
                }
                let col = if sel { t.text_on_accent } else if m == pm { t.text } else { t.text_tertiary };
                ui.text(&d.to_string(), r, Font::new(super::ui::RUBIK, 400, 11.0), col);
                ui.hit(h, r);
            }
            y += card_h;
        } else {
            // tasks by group, then the done chips and done tasks
            let mut h = 0.0;
            let mut rows: Vec<(f32, Box<dyn Fn(&mut Ui<Hit>, &mut Vec<(Ed, Rect)>, f32) + '_>)> = Vec::new();
            let mut last_group = "";
            let open = self.todo.open();
            let done = self.todo.done();
            let task_row = |task: &crate::notes::Task| -> (f32, Box<dyn Fn(&mut Ui<Hit>, &mut Vec<(Ed, Rect)>, f32) + '_>) {
                let due_h = if task.due.is_empty() { 0.0 } else { lh(11.0) };
                let text_h = lh(12.0) + 6.0;
                let ch = (text_h + due_h).max(28.0) + 12.0;
                let task = task.clone();
                (
                    ch,
                    Box::new(move |ui: &mut Ui<Hit>, eds: &mut Vec<(Ed, Rect)>, cy: f32| {
                        let a = if task.done { 0.6 } else { 1.0 };
                        let fade = |c: Color| alpha(c, c.a * a);
                        ui.rrect(Rect::new(0.0, cy, W, ch), 12.0, fade(t.card));
                        if task.priority > 0 && !task.done {
                            ui.rrect(Rect::new(0.0, cy + 8.0, 3.0, ch - 16.0), 1.5, if task.priority == 2 { t.critical } else { t.warning });
                        }
                        let check = Rect::new(10.0, cy + (ch - GLYPH_H) / 2.0, 18.0, GLYPH_H);
                        let (glyph, col) = if task.done { (0xe86c, t.accent) } else { (0xe836, t.text_secondary) };
                        ui.icon(glyph, check, 18.0, fade(col));
                        ui.hit(Hit::Check(task.uid.clone()), check);
                        let bw = if task.done { 18.0 } else { 62.0 };
                        let bx = W - 10.0 - bw;
                        let tx = 10.0 + 18.0 + 4.0;
                        let tr = Rect::new(tx + 6.0, cy + 6.0 + 4.0, bx - tx - 12.0, lh(12.0));
                        ui.hit(Hit::TaskText(task.uid.clone()), Rect::new(tx, cy + 6.0, bx - tx, lh(12.0) + 6.0));
                        eds.push((Ed::Task(task.uid.clone()), tr));
                        if task.done {
                            let tw = width(&w.g, &task.text, &font(12.0, 400)).min(tr.w);
                            ui.rrect(Rect::new(tr.x, tr.cy(), tw, 1.0), 0.0, fade(t.text));
                        }
                        if !task.due.is_empty() {
                            let g = if task.done { "done" } else { group_of(&task.due) };
                            let col = match g {
                                "overdue" => t.critical,
                                "today" => t.accent,
                                _ => t.text_secondary,
                            };
                            let dy = cy + 6.0 + lh(12.0) + 6.0;
                            ui.icon(0xe878, Rect::new(tx + 6.0, dy, 13.0, lh(11.0)), 13.0, fade(col));
                            ui.text(&Self::due_label(&task.due), Rect::new(tx + 6.0 + 17.0, dy, 200.0, lh(11.0)), font(11.0, 400), fade(col));
                        }
                        let by = cy + (ch - GLYPH_H) / 2.0;
                        let mut x = bx;
                        if !task.done {
                            let flag = match task.priority {
                                2 => t.critical,
                                1 => t.warning,
                                _ => t.text_secondary,
                            };
                            ui.icon(0xe153, Rect::new(x, by, 18.0, GLYPH_H), 18.0, flag);
                            ui.hit(Hit::Flag(task.uid.clone()), Rect::new(x, by, 18.0, GLYPH_H));
                            x += 22.0;
                            let cal = if task.due.is_empty() { t.text_secondary } else { t.accent };
                            ui.icon(0xebcc, Rect::new(x, by, 18.0, GLYPH_H), 18.0, cal);
                            ui.hit(Hit::Cal(task.uid.clone()), Rect::new(x, by, 18.0, GLYPH_H));
                            x += 22.0;
                        }
                        let del = Hit::TaskDel(task.uid.clone());
                        let dc = if self.hover.as_ref() == Some(&del) { t.accent } else { t.text_secondary };
                        ui.icon(0xe872, Rect::new(x, by, 18.0, GLYPH_H), 18.0, fade(dc));
                        ui.hit(del, Rect::new(x, by, 18.0, GLYPH_H));
                    }),
                )
            };
            for task in &open {
                let g = group_of(&task.due);
                if g != last_group {
                    last_group = g;
                    let title = match g {
                        "overdue" => "Overdue",
                        "today" => "Today",
                        "upcoming" => "Upcoming",
                        _ => "No date",
                    };
                    let col = if g == "overdue" { t.critical } else { t.text_secondary };
                    // the list spacing after it stands in for 6 px of its own height: it sits right on its card
                    let hh = lh(11.0) + 2.0;
                    rows.push((
                        hh,
                        Box::new(move |ui: &mut Ui<Hit>, _: &mut Vec<(Ed, Rect)>, cy: f32| {
                            ui.text(title, Rect::new(4.0, cy + 6.0, W - 4.0, lh(11.0)), font(11.0, 400), col);
                        }),
                    ));
                }
                rows.push(task_row(task));
            }
            let mut heights: Vec<f32> = Vec::new();
            for (rh, _) in rows.iter() {
                heights.push(h);
                h += rh;
                h += 6.0;
            }
            if !rows.is_empty() {
                h -= 6.0;
            }
            // footer
            let footer_y = h;
            let done_n = done.len();
            let mut footer_h = 0.0;
            if done_n > 0 {
                footer_h = 10.0 + 28.0;
                if self.show_done {
                    for d in &done {
                        let (rh, _) = task_row(d);
                        footer_h += 6.0 + rh;
                    }
                }
            }
            let content = h + footer_h;
            let vh = content.min(LIST_MAX);
            if vh > 0.0 {
                let vp = Rect::new(0.0, y, W, vh);
                viewport = Some(vp);
                ui.push_clip(vp);
                let base = y - self.scroll[1].clamp(0.0, (content - vh).max(0.0));
                for ((_, draw), hy) in rows.iter().zip(heights) {
                    draw(&mut ui, &mut eds, base + hy);
                }
                if done_n > 0 {
                    let fy = base + footer_y + 10.0;
                    let cw = chip(&mut ui, Hit::DoneChip, &format!("Done ({done_n})"), 0.0, fy, self.show_done);
                    if self.show_done {
                        chip(&mut ui, Hit::ClearChip, "Clear", cw + 6.0, fy, false);
                        let mut dy = fy + 28.0;
                        for d in &done {
                            let (rh, draw) = task_row(d);
                            dy += 6.0;
                            draw(&mut ui, &mut eds, dy);
                            dy += rh;
                        }
                    }
                }
                ui.pop_clip();
                y += vh;
            } else {
                y -= 10.0;
            }
        }
        (ui, eds, viewport, y)
    }

    fn click(&mut self, h: Hit) {
        match h {
            Hit::Tab(i) => {
                self.tab = i;
                self.picking = None;
            }
            Hit::Copy(u) => {
                if let Some(n) = self.notes.notes.iter().find(|n| n.uid == u) {
                    crate::win::set_clipboard(&n.text.replace('\n', "\r\n"));
                }
            }
            Hit::Pin(u) => self.notes.toggle_pin(&u),
            Hit::NoteDel(u) => {
                if self.focus == Some(Ed::Note(u.clone())) {
                    self.focus = None;
                }
                self.notes.remove(&u);
            }
            Hit::Check(u) => {
                let done = self.todo.tasks.iter().find(|t| t.uid == u).is_some_and(|t| t.done);
                self.todo.set_done(&u, !done);
            }
            Hit::Flag(u) => self.todo.cycle_priority(&u),
            Hit::Cal(u) => {
                let due = self.todo.tasks.iter().find(|t| t.uid == u).and_then(|t| dates::parse(&t.due)).unwrap_or(dates::today());
                let (y, m, _) = dates::civil(due);
                self.picker_month = (y, m);
                self.picking = Some(u);
            }
            Hit::TaskDel(u) => {
                if self.focus == Some(Ed::Task(u.clone())) {
                    self.focus = None;
                }
                self.todo.remove(&u);
            }
            Hit::DoneChip => self.show_done = !self.show_done,
            Hit::ClearChip => self.todo.clear_done(),
            Hit::Back => self.picking = None,
            Hit::Quick(k) => {
                let t = dates::today();
                let key = match k {
                    0 => dates::key(t),
                    1 => dates::key(t + 1),
                    2 => dates::key(t + 7),
                    _ => String::new(),
                };
                self.set_due(&key);
            }
            Hit::PrevMonth | Hit::NextMonth => {
                let (y, m) = self.picker_month;
                let z = dates::from_civil(y, m, 1) + if h == Hit::PrevMonth { -1 } else { 32 };
                let (ny, nm, _) = dates::civil(z);
                self.picker_month = (ny, nm);
            }
            Hit::Day(z) => self.set_due(&dates::key(z)),
            Hit::Field | Hit::NoteText(_) | Hit::TaskText(_) => {}
        }
    }

    fn set_due(&mut self, key: &str) {
        if let Some(u) = self.picking.take() {
            self.todo.set_due(&u, key);
        }
    }
}

impl Widget for NotesWidget {
    fn prepare(&mut self, _w: &World) {
        self.sync();
    }

    fn length(&self, _w: &World) -> f32 {
        HOVER_LENGTH
    }

    fn draw(&mut self, _w: &World, _c: &Ctx, _r: Rect) {}

    fn input(&mut self, _w: &World, ev: &Input, r: Rect) -> bool {
        let was = self.hovered_zone;
        match *ev {
            Input::Move(x, y) => self.hovered_zone = r.contains(x, y),
            Input::Leave => self.hovered_zone = false,
            _ => {}
        }
        if self.hovered_zone && !was {
            self.cmd = Some(DrawerCmd::Open(false));
        }
        false
    }

    fn drawer(&self) -> Option<crate::drawer::Spec> {
        Some(crate::drawer::Spec { align: crate::drawer::Align::End, ..Default::default() })
    }

    fn drawer_size(&self, w: &World) -> (f32, f32) {
        let (_, _, _, h) = self.layout(w);
        (W, h)
    }

    fn draw_drawer(&mut self, w: &World, c: &Ctx, r: Rect) {
        let (ui, eds, viewport, _) = self.layout(w);
        ui.draw(c, (r.x, r.y));
        let t = &w.theme;
        for (e, er) in eds {
            let at = Rect::new(r.x + er.x, r.y + er.y, er.w, er.h);
            let (ed, placeholder, done) = match &e {
                Ed::Field => (Some(&self.field), if self.tab == 0 { "New note…" } else { "New task…" }, false),
                Ed::Note(u) => (self.note_eds.get(u), "", false),
                Ed::Task(u) => (self.task_eds.get(u), "", self.todo.tasks.iter().any(|t| &t.uid == u && t.done)),
            };
            let Some(ed) = ed else { continue };
            let clip = match (&e, viewport) {
                (Ed::Field, _) | (_, None) => at,
                (_, Some(v)) => Rect::new(r.x + v.x, r.y + v.y, v.w, v.h),
            };
            unsafe {
                c.clip(clip, || ed.draw(c, at, &font(12.0, 400), alpha(t.text, if done { 0.6 } else { 1.0 }), t.accent, (placeholder, t.text_secondary)));
            }
        }
    }

    fn drawer_input(&mut self, w: &World, ev: &Input, r: Rect) -> bool {
        let (ui, _, viewport, _) = self.layout(w);
        let at = |x: f32, y: f32| ui.at(x - r.x, y - r.y);
        match *ev {
            Input::Move(x, y) => {
                let h = at(x, y);
                let mut changed = h != self.hover;
                self.hover = h;
                if let Some(f) = self.focus.clone() {
                    if let Some(e) = self.editor(&f) {
                        changed |= e.drag(x, y);
                    }
                }
                changed
            }
            Input::Leave => {
                self.hover = None;
                true
            }
            Input::Down(x, y, Button::Left) => {
                let h = at(x, y);
                match h.clone() {
                    Some(Hit::Field) => self.focus_on(Ed::Field, x, y),
                    Some(Hit::NoteText(u)) => self.focus_on(Ed::Note(u), x, y),
                    Some(Hit::TaskText(u)) if !self.todo.tasks.iter().any(|t| t.uid == u && t.done) => self.focus_on(Ed::Task(u), x, y),
                    _ => {
                        self.finish();
                        self.pressed = h;
                    }
                }
                true
            }
            Input::Up(x, y, Button::Left) => {
                if let Some(f) = self.focus.clone() {
                    if let Some(e) = self.editor(&f) {
                        e.release();
                    }
                }
                if let Some(p) = self.pressed.take() {
                    if at(x, y).as_ref() == Some(&p) {
                        self.click(p);
                    }
                }
                true
            }
            Input::Wheel(x, y, d) => {
                let Some(v) = viewport else { return false };
                if !Rect::new(r.x + v.x, r.y + v.y, v.w, v.h).contains(x, y) {
                    return false;
                }
                let i = self.tab.min(1);
                self.scroll[i] = (self.scroll[i] - d / 120.0 * 48.0).max(0.0);
                true
            }
            Input::Key { vk, down: true } => {
                let Some(f) = self.focus.clone() else { return false };
                match (vk, &f) {
                    (0x1B, Ed::Task(u)) => {
                        // revert, drop focus; the drawer stays
                        let stored = self.todo.tasks.iter().find(|t| &t.uid == u).map(|t| t.text.clone()).unwrap_or_default();
                        if let Some(e) = self.task_eds.get_mut(u) {
                            e.set_text(&stored);
                            e.blur();
                        }
                        self.focus = None;
                        true
                    }
                    (0x1B, _) => {
                        self.finish();
                        false
                    }
                    (0x0D, Ed::Field) => {
                        let text = self.field.text.trim().to_string();
                        if !text.is_empty() {
                            if self.tab == 0 {
                                self.notes.add(&text);
                            } else {
                                self.todo.add(&text);
                            }
                            self.field.set_text("");
                            self.sync();
                        }
                        true
                    }
                    (0x0D, Ed::Task(u)) => {
                        let u = u.clone();
                        self.commit_task(&u);
                        true
                    }
                    _ => {
                        let changed = self.editor(&f).is_some_and(|e| e.input(ev));
                        if let (true, Ed::Note(u)) = (changed, &f) {
                            let text = self.note_eds.get(u).map(|e| e.text.clone()).unwrap_or_default();
                            self.notes.update(u, &text);
                        }
                        true
                    }
                }
            }
            Input::Char(_) => {
                let Some(f) = self.focus.clone() else { return false };
                let changed = self.editor(&f).is_some_and(|e| e.input(ev));
                if let (true, Ed::Note(u)) = (changed, &f) {
                    let text = self.note_eds.get(u).map(|e| e.text.clone()).unwrap_or_default();
                    self.notes.update(u, &text);
                }
                true
            }
            _ => false,
        }
    }

    fn drawer_keep_open(&self) -> bool {
        self.hovered_zone
    }

    fn drawer_cmd(&mut self) -> Option<DrawerCmd> {
        self.cmd.take()
    }

    fn drawer_state(&mut self, _w: &World, shown: bool, pinned: bool) {
        self.shown = shown;
        self.pinned = pinned;
        if !pinned || !shown {
            self.finish();
        }
        if !shown {
            self.picking = None;
            self.hover = None;
        }
    }

    fn second(&mut self, _w: &World) -> bool {
        if self.last_tick.elapsed().as_secs() >= 60 {
            self.last_tick = Instant::now();
            if let Some((title, text)) = self.todo.tick() {
                crate::toasts::push(&title, &text);
            }
        }
        false
    }

    fn animating(&self) -> bool {
        self.shown && self.focus.is_some()
    }
}
