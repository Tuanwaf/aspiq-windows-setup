// One module per YASB widget being ported (specs/<Widget>.md).
//
// A widget sits in a bar slot. On the 48-wide left bar it is given the full width and its own height; it draws itself,
// may expose hover "parts" that each open a panel in the bar's shared Popout (YASB's popoutParts), and draws that
// panel's contents when asked.

use std::sync::{Arc, Mutex};

use crate::gfx::*;
use crate::komorebi;
use crate::scene::Input;
use crate::theme::Theme;

pub mod active_window;
pub mod appinfo;
pub mod barmenu;
pub mod clock;
pub mod wallpapers;
pub mod welcome;
pub mod dashboard;
pub mod island;
pub mod komorebi_control;
pub mod textedit;
pub mod textinput;
pub mod toasts;
pub mod utilities;
pub mod ui;
pub mod whkdrc;
pub mod launcher;
pub mod notes;
pub mod osd;
pub mod placeholder;
pub mod power_menu;
pub mod session;
pub mod settings;
pub mod status;
pub mod systray;
pub mod taskbar;
pub mod workspaces;

/// A live DWM preview of a window, drawn by the compositor on top of our pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thumb {
    pub source: isize,
    /// Where (screen DIPs), already clipped
    pub rect: Rect,
    pub opacity: f32,
    /// The surface whose window it belongs to
    pub surface: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DrawerCmd {
    /// open(pin)
    Open(bool),
    Close,
    Toggle,
}

/// Data every widget may read.
pub struct World {
    /// Thumbnails asked for during this frame's drawing
    pub thumbs: std::cell::RefCell<Vec<Thumb>>,
    pub g: std::rc::Rc<Gfx>,
    pub theme: Theme,
    pub screen: Rect,
    pub komorebi: Arc<Mutex<komorebi::State>>,
    pub pointer: Option<(f32, f32)>,
}

pub trait Widget {
    /// Pull in fresh data and retarget animations; called before every layout.
    fn prepare(&mut self, _w: &World) {}

    /// Implicit size along the bar (height on a vertical bar), in DIPs.
    fn length(&self, w: &World) -> f32;

    fn draw(&mut self, w: &World, c: &Ctx, r: Rect);

    /// Hover parts with a panel of their own, as (part id, screen rect). The default: none.
    fn parts(&self, _w: &World, _r: Rect) -> Vec<(u32, Rect)> {
        Vec::new()
    }

    /// Size (width, height) of a part's panel contents.
    fn popout_size(&self, _w: &World, _part: u32) -> (f32, f32) {
        (0.0, 0.0)
    }

    fn draw_popout(&mut self, _w: &World, _c: &Ctx, _r: Rect, _part: u32) {}

    /// Its panel needs the keyboard right now (a text field in it is in use).
    fn takes_focus(&self, _part: u32) -> bool {
        false
    }

    /// It shows a full-screen overlay (over everything, taking all input).
    fn overlay(&self) -> bool {
        false
    }

    /// Where its overlay window goes (the whole screen by default).
    fn overlay_rect(&self, w: &World) -> Rect {
        w.screen
    }

    fn draw_overlay(&mut self, _w: &World, _c: &Ctx, _screen: Rect) {}

    fn overlay_input(&mut self, _w: &World, _ev: &Input, _screen: Rect) -> bool {
        false
    }

    /// Its panel must stay open for now (a menu it opened, a drag).
    fn keeps_open(&self, _part: u32) -> bool {
        false
    }

    /// Its panel closed (or moved to another part).
    fn popout_closed(&mut self, _w: &World, _part: u32) {}

    /// Its panel was just opened (YASB recreates panel contents on each open).
    fn popout_opened(&mut self, _w: &World, _part: u32) {}

    /// Pointer and keys over the widget (r = its rect). Return true when it changed how it looks.
    fn input(&mut self, _w: &World, _ev: &Input, _r: Rect) -> bool {
        false
    }

    /// Input inside its open panel (r = the contents' rect).
    fn popout_input(&mut self, _w: &World, _ev: &Input, _r: Rect, _part: u32) -> bool {
        false
    }

    /// Something is moving: keep the frame timer running.
    fn animating(&self) -> bool {
        false
    }

    /// Called once a second.
    fn second(&mut self, _w: &World) -> bool {
        false
    }

    /// Its own drawer (FrameDrawer), if it has one.
    fn drawer(&self) -> Option<crate::drawer::Spec> {
        None
    }

    /// Size (width, height) of its drawer's contents.
    fn drawer_size(&self, _w: &World) -> (f32, f32) {
        (0.0, 0.0)
    }

    fn draw_drawer(&mut self, _w: &World, _c: &Ctx, _r: Rect) {}

    /// Input in its drawer (r = the contents' rect); keys reach it while the drawer is pinned. Escape not taken
    /// here closes the drawer.
    fn drawer_input(&mut self, _w: &World, _ev: &Input, _r: Rect) -> bool {
        false
    }

    /// keepOpen: hold the drawer open (its zone hovered, cards showing)
    fn drawer_keep_open(&self) -> bool {
        false
    }

    /// What it wants done with its drawer; asked after input, timers and every second.
    fn drawer_cmd(&mut self) -> Option<DrawerCmd> {
        None
    }

    /// Its drawer was shown or hidden, pinned or not.
    fn drawer_state(&mut self, _w: &World, _shown: bool, _pinned: bool) {}

    /// Global hotkeys it wants, as (its id, "alt+space").
    fn hotkeys(&self) -> Vec<(u32, String)> {
        Vec::new()
    }

    /// A right-click on a bar outside every widget: open the bar menu there if this is the bar menu.
    fn bar_menu(&mut self, _w: &World, _x: f32, _y: f32, _edge: crate::scene::Edge) -> bool {
        false
    }

    /// One of its hotkeys was pressed.
    fn hotkey(&mut self, _w: &World, _id: u32) {}
}
