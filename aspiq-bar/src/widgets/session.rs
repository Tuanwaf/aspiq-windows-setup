// FrameSession (specs/FrameSession.md): Alt+W toggles a pinned drawer in the middle of the right border with five
// 72 px buttons (lock, sign out, hibernate, restart, shut down); hover or arrows select, Enter or a click runs.

use super::{DrawerCmd, Widget, World};
use crate::anim::{ColorTween, Easing, Tween, STANDARD};
use crate::gfx::*;
use crate::scene::{Button, Input};

const SIZE: f32 = 72.0;
const SPACING: f32 = 12.0;
const BUTTONS: [(u32, &str, &str); 5] = [
    (0xe897, "Lock", "lock"),
    (0xe9ba, "Sign out", "signout"),
    (0xf001, "Hibernate", "hibernate"),
    (0xf053, "Restart", "restart"),
    (0xe8ac, "Shut down", "shutdown"),
];

pub struct Session {
    current: usize,
    cmd: Option<DrawerCmd>,
    shown: bool,
    radius: Vec<Tween>,
    fill: Vec<ColorTween>,
    hotkey: String,
    pressed: Option<usize>,
}

impl Session {
    pub fn new() -> Session {
        let hotkey = crate::system::settings()["sessionHotkey"].as_str().unwrap_or("alt+w").to_string();
        Session {
            current: 4,
            cmd: None,
            shown: false,
            radius: (0..5).map(|_| Tween::new(18.0)).collect(),
            fill: (0..5).map(|_| ColorTween::new(rgba(0.0, 0.0, 0.0, 0.0))).collect(),
            hotkey,
            pressed: None,
        }
    }

    fn button(r: Rect, i: usize) -> Rect {
        Rect::new(r.x, r.y + i as f32 * (SIZE + SPACING), SIZE, SIZE)
    }

    fn run(&mut self, i: usize) {
        self.cmd = Some(DrawerCmd::Close);
        crate::user::run(BUTTONS[i].2);
    }

    fn retarget(&mut self, w: &World, jump: bool) {
        for i in 0..5 {
            let sel = i == self.current;
            let (rad, col) = if sel { (SIZE / 2.0, w.theme.accent) } else { (18.0, w.theme.card) };
            if jump {
                self.radius[i].jump(rad);
                self.fill[i] = ColorTween::new(col);
            } else {
                self.radius[i].set(rad, 250.0, STANDARD);
                self.fill[i].set(col, 150.0, Easing::Linear);
            }
        }
    }
}

impl Widget for Session {
    fn prepare(&mut self, w: &World) {
        // the first frame: no animation from transparent
        if self.fill[0].value().a == 0.0 {
            self.retarget(w, true);
        }
    }

    fn length(&self, _w: &World) -> f32 {
        0.0
    }

    fn draw(&mut self, _w: &World, _c: &Ctx, _r: Rect) {}

    fn drawer(&self) -> Option<crate::drawer::Spec> {
        Some(crate::drawer::Spec::default())
    }

    fn drawer_size(&self, _w: &World) -> (f32, f32) {
        (SIZE, 5.0 * SIZE + 4.0 * SPACING)
    }

    fn draw_drawer(&mut self, w: &World, c: &Ctx, r: Rect) {
        for (i, (glyph, _, _)) in BUTTONS.iter().enumerate() {
            let b = Self::button(r, i);
            unsafe {
                c.rrect(b, self.radius[i].value(), self.fill[i].value());
                c.icon(*glyph, b, 26.0, if i == self.current { w.theme.text_on_accent } else { w.theme.text });
                crate::tooltip::offer(c, b, BUTTONS[i].1);
            }
        }
    }

    fn drawer_input(&mut self, w: &World, ev: &Input, r: Rect) -> bool {
        let at = |x: f32, y: f32| (0..5).find(|&i| Self::button(r, i).contains(x, y));
        let before = self.current;
        let used = match *ev {
            Input::Move(x, y) => {
                if let Some(i) = at(x, y) {
                    self.current = i;
                }
                true
            }
            Input::Down(x, y, Button::Left) => {
                self.pressed = at(x, y);
                true
            }
            Input::Up(x, y, Button::Left) => {
                if let Some(i) = self.pressed.take().filter(|&i| at(x, y) == Some(i)) {
                    self.run(i);
                }
                true
            }
            Input::Key { vk: 0x26, down: true } => {
                self.current = self.current.saturating_sub(1);
                true
            }
            Input::Key { vk: 0x28, down: true } => {
                self.current = (self.current + 1).min(4);
                true
            }
            Input::Key { vk: 0x0D, down: true } => {
                self.run(self.current);
                true
            }
            _ => false,
        };
        if self.current != before {
            self.retarget(w, false);
        }
        used
    }

    fn drawer_cmd(&mut self) -> Option<DrawerCmd> {
        self.cmd.take()
    }

    fn drawer_state(&mut self, _w: &World, shown: bool, _pinned: bool) {
        self.shown = shown;
    }

    fn hotkeys(&self) -> Vec<(u32, String)> {
        if self.hotkey.is_empty() {
            Vec::new()
        } else {
            vec![(0, self.hotkey.clone())]
        }
    }

    fn hotkey(&mut self, w: &World, _id: u32) {
        self.current = 4;
        self.retarget(w, true);
        self.cmd = Some(DrawerCmd::Toggle);
    }

    fn animating(&self) -> bool {
        self.radius.iter().any(|t| t.running()) || self.fill.iter().any(|t| t.running())
    }
}
