// Stand-ins for widgets not ported yet, drawn roughly where they sit so the layout can be judged. Each is replaced
// by its real module from specs/<Widget>.md.

use super::{World, Widget};
use crate::gfx::*;
use crate::komorebi;

pub enum Kind {
    Workspaces,
    Title,
    Icons(&'static [u32]),
}

pub struct Placeholder(pub Kind);

impl Widget for Placeholder {
    fn length(&self, w: &World) -> f32 {
        match &self.0 {
            Kind::Workspaces => {
                let n = w.komorebi.lock().unwrap().workspaces.len().max(5);
                44.0 + n as f32 * 30.0 + 8.0
            }
            Kind::Title => 180.0,
            Kind::Icons(i) => i.len() as f32 * 36.0 - 4.0,
        }
    }

    fn draw(&mut self, w: &World, c: &Ctx, r: Rect) {
        let t = &w.theme;
        let cx = r.cx();
        unsafe {
            match &self.0 {
                Kind::Workspaces => {
                    let state = w.komorebi.lock().unwrap().clone();
                    let mut y = r.y;
                    c.rrect(Rect::new(cx - 16.0, y, 32.0, 32.0), 16.0, t.card);
                    c.icon(0xe9b0, Rect::new(cx - 16.0, y, 32.0, 32.0), 20.0, t.accent);
                    y += 44.0;
                    let wss = if state.workspaces.is_empty() {
                        (1..=5).map(|i| komorebi::Workspace { name: i.to_string(), ..Default::default() }).collect()
                    } else {
                        state.workspaces.clone()
                    };
                    c.rrect(Rect::new(cx - 16.0, y, 32.0, wss.len() as f32 * 30.0 + 8.0), 16.0, t.card);
                    y += 4.0;
                    for (i, ws) in wss.iter().enumerate() {
                        let rr = Rect::new(cx - 12.0, y, 24.0, 26.0);
                        let here = state.connected && i == state.focused;
                        let col = if here {
                            c.rrect(rr, 12.0, t.accent);
                            t.background
                        } else {
                            alpha(t.text, if ws.windows > 0 { 0.9 } else { 0.4 })
                        };
                        let label = if ws.name.chars().count() <= 3 { ws.name.clone() } else { (i + 1).to_string() };
                        c.text(&label, rr, &Font::new("Rubik", 500, 11.0), col);
                        y += 30.0;
                    }
                }
                Kind::Title => {
                    let s = w.komorebi.lock().unwrap().title.clone();
                    let s = if s.is_empty() { "Desktop".to_string() } else { s };
                    let mid = r.cy();
                    c.with_transform(&turn_left(cx, mid), || {
                        c.text(&s, Rect::new(cx - r.h / 2.0, mid - 10.0, r.h, 20.0), &Font::new("Rubik", 400, 13.0), t.text);
                    });
                }
                Kind::Icons(icons) => {
                    let mut y = r.y;
                    for &i in icons.iter() {
                        c.icon(i, Rect::new(cx - 16.0, y, 32.0, 32.0), 20.0, t.text);
                        y += 36.0;
                    }
                }
            }
        }
    }
}
