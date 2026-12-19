// The whole shell as one scene in screen coordinates: the frame, the left bar's widgets and the panels that grow out
// of the frame. It doesn't know about windows: a host asks it which screen rectangles must be windows (`surfaces`),
// draws each surface's part of it (`draw`), and feeds it the pointer and keys.

use std::sync::{Arc, Mutex};

use crate::gfx::*;
use crate::komorebi;
use crate::panel::BarAxis;
use crate::drawer::Drawer;
use crate::popout::Popout;
use crate::theme::Theme;
use crate::widgets::{self, DrawerCmd, Widget, World};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Left,
    Top,
    Right,
    Bottom,
}

/// A window the host keeps on screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Surface {
    /// Stable id: the host reuses a window while its id stays listed.
    pub id: &'static str,
    /// Where, in screen DIPs.
    pub rect: Rect,
    /// Reserve this many DIPs along this edge (a docked app bar), so maximised windows and komorebi leave it free.
    pub reserve: Option<(Edge, f32)>,
    /// Takes the keyboard while shown (launcher search, notes).
    pub keyboard: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Input {
    Move(f32, f32),
    /// The pointer left every surface.
    Leave,
    Down(f32, f32, Button),
    Up(f32, f32, Button),
    /// Wheel notches (120 = one), positive away from the user.
    Wheel(f32, f32, f32),
    Key { vk: u32, down: bool },
    Char(char),
    Hotkey(u32),
    /// A window that took the keyboard lost activation.
    Blur,
}

// The frame's measures (layouts/frame.qml, config.yaml)
pub const LEFT: f32 = 48.0;
pub const EDGE: f32 = 10.0;
pub const RADIUS: f32 = 18.0;
pub const SMOOTHING: f32 = 1.0;
const BAR_PADDING: f32 = 12.0;
const SPACING: f32 = 14.0;

/// The left bar's three slots, each a list of widgets.
struct Slots {
    widgets: Vec<Box<dyn Widget>>,
    /// slot of each widget: 0 top, 1 center, 2 bottom
    slot: Vec<usize>,
}

/// A widget on one of the thin bars (top, right, bottom): mostly an invisible zone with a drawer.
struct Thin {
    edge: Edge,
    /// 0 start (top/left), 1 center, 2 end (bottom/right)
    slot: usize,
    widget: Box<dyn Widget>,
    drawer: Option<Drawer>,
    /// (shown, pinned) last told to the widget
    told: (bool, bool),
}

const DRAWER_IDS: [&str; 12] = ["drawer-0", "drawer-1", "drawer-2", "drawer-3", "drawer-4", "drawer-5", "drawer-6", "drawer-7", "drawer-8", "drawer-9", "drawer-10", "drawer-11"];

fn edge_index(e: Edge) -> usize {
    match e {
        Edge::Left => 0,
        Edge::Top => 1,
        Edge::Right => 2,
        Edge::Bottom => 3,
    }
}

/// YASB's slot layout (Frame-core 2): each item's offset along the bar from its slot's start, the slots sharing
/// `available`; returns the offsets (from the bar's padded start).
fn stack(lens: &[f32], slots: &[usize], available: f32) -> Vec<f32> {
    let mut content = [0.0f32; 3];
    let mut count = [0usize; 3];
    for (i, l) in lens.iter().enumerate() {
        let sl = slots[i];
        if *l <= 0.0 {
            continue;
        }
        content[sl] += l + if count[sl] > 0 { SPACING } else { 0.0 };
        count[sl] += 1;
    }
    // the longest slots that don't fit an equal share keep their length
    let mut slot_len = [0.0f32; 3];
    let mut flexible: Vec<usize> = (0..3).collect();
    flexible.sort_by(|a, b| content[*a].partial_cmp(&content[*b]).unwrap());
    let mut rest = available;
    while !flexible.is_empty() {
        let share = rest / flexible.len() as f32;
        let longest = *flexible.last().unwrap();
        if content[longest] <= share {
            let whole = share.floor();
            let remainder = (rest - whole * flexible.len() as f32).round() as usize;
            for (k, &i) in flexible.iter().enumerate() {
                slot_len[i] = whole + if k < remainder { 1.0 } else { 0.0 };
            }
            break;
        }
        slot_len[longest] = content[longest];
        rest -= content[longest];
        flexible.pop();
    }
    let slot_at = [0.0, slot_len[0], slot_len[0] + slot_len[1]];
    let mut y = [0.0f32; 3];
    for sl in 0..3 {
        let free = slot_len[sl] - content[sl];
        y[sl] = slot_at[sl]
            + match sl {
                0 => 0.0,
                1 => (free / 2.0).round(),
                _ => free,
            };
    }
    let mut out = Vec::new();
    for (i, l) in lens.iter().enumerate() {
        let sl = slots[i];
        out.push(y[sl]);
        if *l > 0.0 {
            y[sl] += l + SPACING;
        }
    }
    out
}

pub struct Scene {
    pub w: World,
    pub wallpaper: Option<String>,
    left: Slots,
    popout: Popout,
    thin: Vec<Thin>,
    /// The drawer each bar opened last (barHolds counts only for it)
    last_opened: [Option<usize>; 4],
    dirty: bool,
    /// Surfaces to redraw when not all of them are (dirty is false): pointer moves touch only what's under the pointer.
    dirty_ids: Vec<&'static str>,
    tooltip: crate::tooltip::Tooltip,
    /// The panel last seen open, to tell its widget when it closes
    shown: Option<(usize, u32)>,
    theme_stamp: Option<std::time::SystemTime>,
}

impl Scene {
    pub fn new(g: Gfx, screen: Rect, theme: Theme) -> Scene {

        let mut left = Slots { widgets: Vec::new(), slot: Vec::new() };
        let mut add = |s: usize, w: Box<dyn Widget>| {
            left.widgets.push(w);
            left.slot.push(s);
        };
        add(0, Box::new(widgets::komorebi_control::KomorebiControl::new()));
        add(0, Box::new(widgets::workspaces::Workspaces::new()));
        add(0, Box::new(widgets::taskbar::Taskbar::new()));
        add(1, Box::new(widgets::active_window::ActiveWindow::new()));
        add(2, Box::new(widgets::systray::Systray::new()));
        add(2, Box::new(widgets::status::Status::new()));
        add(2, Box::new(widgets::power_menu::PowerMenu::new()));
        add(2, Box::new(widgets::clock::Clock::new()));
        let axis = BarAxis { edge: Edge::Left, edge_pos: screen.x + LEFT, along0: screen.y, length: screen.h };
        let mut scene = Scene {
            w: World { thumbs: Default::default(), g: std::rc::Rc::new(g), theme, screen, komorebi: Arc::new(Mutex::new(komorebi::State::default())), pointer: None },
            wallpaper: None,
            left,
            popout: Popout::new(axis),
            thin: Vec::new(),
            last_opened: [None; 4],
            dirty: true,
            dirty_ids: Vec::new(),
            tooltip: Default::default(),
            shown: None,
            theme_stamp: crate::wallpapers::theme_stamp(),
        };
        scene.add_thin(Edge::Top, 1, Box::new(widgets::dashboard::Dashboard::new()));
        scene.add_thin(Edge::Top, 1, Box::new(widgets::wallpapers::Wallpapers::new()));
        scene.add_thin(Edge::Top, 1, Box::new(widgets::welcome::Welcome::new()));
        scene.add_thin(Edge::Top, 2, Box::new(widgets::notes::NotesWidget::new()));
        scene.add_thin(Edge::Left, 0, Box::new(widgets::barmenu::BarMenu::new()));
        scene.add_thin(Edge::Bottom, 1, Box::new(widgets::launcher::Launcher::new()));
        scene.add_thin(Edge::Right, 0, Box::new(widgets::toasts::Toasts::new()));
        scene.add_thin(Edge::Right, 1, Box::new(widgets::osd::Osd::new()));
        scene.add_thin(Edge::Right, 1, Box::new(widgets::session::Session::new()));
        scene.add_thin(Edge::Right, 2, Box::new(widgets::utilities::Utilities::new()));
        // (last, so the hotkey ids of the others stay as they are)
        scene.add_thin(Edge::Top, 1, Box::new(widgets::island::MediaIsland::new()));
        scene
    }

    fn add_thin(&mut self, edge: Edge, slot: usize, widget: Box<dyn Widget>) {
        let drawer = widget.drawer().map(|spec| Drawer::new(self.thin_axis(edge), spec));
        self.thin.push(Thin { edge, slot, widget, drawer, told: (false, false) });
    }

    /// A thin bar's inner edge as an axis (along runs the whole screen side).
    fn thin_axis(&self, edge: Edge) -> BarAxis {
        let s = self.w.screen;
        match edge {
            Edge::Top => BarAxis { edge, edge_pos: s.y + EDGE, along0: s.x, length: s.w },
            Edge::Bottom => BarAxis { edge, edge_pos: s.bottom() - EDGE, along0: s.x, length: s.w },
            Edge::Right => BarAxis { edge, edge_pos: s.right() - EDGE, along0: s.y, length: s.h },
            Edge::Left => BarAxis { edge, edge_pos: s.x + LEFT, along0: s.y, length: s.h },
        }
    }

    /// The thin bars' widget rects.
    fn thin_layout(&self) -> Vec<Rect> {
        let s = self.w.screen;
        let mut out = vec![Rect::default(); self.thin.len()];
        for edge in [Edge::Top, Edge::Right, Edge::Bottom] {
            let idx: Vec<usize> = (0..self.thin.len()).filter(|&i| self.thin[i].edge == edge).collect();
            let lens: Vec<f32> = idx.iter().map(|&i| self.thin[i].widget.length(&self.w).ceil()).collect();
            let slots: Vec<usize> = idx.iter().map(|&i| self.thin[i].slot).collect();
            let bar_len = if edge == Edge::Right { s.h } else { s.w };
            let at = stack(&lens, &slots, bar_len - 2.0 * BAR_PADDING);
            for (k, &i) in idx.iter().enumerate() {
                let a = BAR_PADDING + at[k];
                out[i] = match edge {
                    Edge::Top => Rect::new(s.x + a, s.y, lens[k], EDGE),
                    Edge::Bottom => Rect::new(s.x + a, s.bottom() - EDGE, lens[k], EDGE),
                    _ => Rect::new(s.right() - EDGE, s.y + a, EDGE, lens[k]),
                };
            }
        }
        out
    }

    /// Carries out what the thin widgets ask of their drawers, follows their sizes and the hover holders, and tells
    /// each widget when its drawer shows or hides.
    fn update_drawers(&mut self) {
        let p = self.w.pointer;
        for i in 0..self.thin.len() {
            let t = &mut self.thin[i];
            let Some(d) = t.drawer.as_mut() else { continue };
            let size = t.widget.drawer_size(&self.w);
            let e = edge_index(t.edge);
            match t.widget.drawer_cmd() {
                Some(DrawerCmd::Open(pin)) => {
                    d.open(pin, size);
                    if d.spec.bar_holds_open {
                        self.last_opened[e] = Some(i);
                    }
                }
                Some(DrawerCmd::Toggle) => {
                    d.toggle(size);
                    if d.shown() && d.spec.bar_holds_open {
                        self.last_opened[e] = Some(i);
                    }
                }
                Some(DrawerCmd::Close) => d.close(),
                None => {}
            }
            d.follow(size);
            let along = p.and_then(|(x, y)| d.axis.along_on_bar(x, y, EDGE));
            let held = t.widget.drawer_keep_open() || d.pointer_on_panel(p) || (self.last_opened[e] == Some(i) && d.bar_holds(along));
            if !held && d.shown() && !d.pinned && std::env::var_os("ASPIQ_TRACE").is_some() {
                eprintln!("drawer {i} not held: pointer {p:?} body {:?}", d.body());
            }
            d.hold(held);
            let now = (d.shown(), d.pinned);
            if now != t.told {
                t.told = now;
                t.widget.drawer_state(&self.w, now.0, now.1);
                self.dirty = true;
            }
        }
    }

    /// The thin widget whose drawer is pinned (it gets the keys).
    fn pinned_drawer(&self) -> Option<usize> {
        self.thin.iter().position(|t| t.drawer.as_ref().is_some_and(|d| d.shown() && d.pinned))
    }

    fn drawer_contents(&self, i: usize) -> Option<Rect> {
        let t = &self.thin[i];
        let d = t.drawer.as_ref().filter(|d| d.visible)?;
        let (w, h) = t.widget.drawer_size(&self.w);
        Some(d.contents_rect(w, h))
    }

    /// Hotkeys every widget wants, with global ids (widget number * 64 + its id; thin widgets after the left bar's).
    pub fn hotkeys(&self) -> Vec<(u32, String)> {
        let mut v = Vec::new();
        for (n, w) in self.left.widgets.iter().enumerate() {
            v.extend(w.hotkeys().into_iter().map(|(id, k)| (n as u32 * 64 + id, k)));
        }
        let base = self.left.widgets.len();
        for (n, t) in self.thin.iter().enumerate() {
            v.extend(t.widget.hotkeys().into_iter().map(|(id, k)| ((base + n) as u32 * 64 + id, k)));
        }
        v
    }

    /// The live previews to show, from the last draw.
    pub fn thumbs(&self) -> Vec<widgets::Thumb> {
        self.w.thumbs.borrow().clone()
    }

    pub fn screen(&self) -> Rect {
        self.w.screen
    }

    /// The work area: the screen inside the frame.
    pub fn inner(&self) -> Rect {
        let s = self.w.screen;
        Rect::new(s.x + LEFT, s.y + EDGE, s.w - LEFT - EDGE, s.h - 2.0 * EDGE)
    }

    pub fn corner_span() -> f32 {
        RADIUS * (1.0 + 0.5 * SMOOTHING)
    }

    pub fn surfaces(&self) -> Vec<Surface> {
        let s = self.w.screen;
        let reach = EDGE + Self::corner_span(); // the corners' overhang past the side bars (37)
        let mut v = vec![
            Surface { id: "left", rect: Rect::new(s.x, s.y, LEFT + reach, s.h), reserve: Some((Edge::Left, LEFT)), keyboard: false },
            Surface { id: "right", rect: Rect::new(s.right() - EDGE - reach, s.y, EDGE + reach, s.h), reserve: Some((Edge::Right, EDGE)), keyboard: false },
            // the top and bottom borders between the side bars' windows, so no pixel belongs to two windows
            Surface { id: "top", rect: Rect::new(s.x + LEFT + reach, s.y, s.w - LEFT - EDGE - 2.0 * reach, EDGE), reserve: Some((Edge::Top, EDGE)), keyboard: false },
            Surface { id: "bottom", rect: Rect::new(s.x + LEFT + reach, s.bottom() - EDGE, s.w - LEFT - EDGE - 2.0 * reach, EDGE), reserve: Some((Edge::Bottom, EDGE)), keyboard: false },
        ];
        // (the overlay, if any, is added last: it is made last, so it lies on top)
        if let Some(r) = self.popout.window() {
            let keyboard = self.popout.front.is_some_and(|(i, part)| self.left.widgets[i].takes_focus(part));
            v.push(Surface { id: "popout-left", rect: r, reserve: None, keyboard });
        }
        for (i, t) in self.thin.iter().enumerate() {
            if let Some(r) = t.drawer.as_ref().and_then(|d| d.window()) {
                let keyboard = t.drawer.as_ref().is_some_and(|d| d.pinned);
                v.push(Surface { id: DRAWER_IDS[i.min(DRAWER_IDS.len() - 1)], rect: r, reserve: None, keyboard });
            }
        }
        if self.overlay().is_some() {
            let k = self.overlay().unwrap();
            v.push(Surface { id: "overlay", rect: self.widget(k).overlay_rect(&self.w), reserve: None, keyboard: true });
        }
        if let Some(r) = self.tooltip.rect(&self.w.g, s, LEFT) {
            v.push(Surface { id: "tooltip", rect: r, reserve: None, keyboard: false });
        }
        v
    }

    /// The left bar's widget rects (YASB's slot layout, Frame-core 2).
    fn prepare(&mut self) {
        for w in self.left.widgets.iter_mut() {
            w.prepare(&self.w);
        }
        for t in self.thin.iter_mut() {
            t.widget.prepare(&self.w);
        }
        // a panel follows its contents when they change size by themselves (data arriving)
        self.follow_size();
    }

    fn layout(&self) -> Vec<Rect> {
        let s = self.w.screen;
        let lens: Vec<f32> = self.left.widgets.iter().map(|w| w.length(&self.w).ceil()).collect();
        let at = stack(&lens, &self.left.slot, s.h - 2.0 * BAR_PADDING);
        lens.iter().zip(at).map(|(l, a)| Rect::new(s.x, s.y + BAR_PADDING + a, LEFT, *l)).collect()
    }

    pub fn invalidate(&mut self) {
        self.dirty = true;
    }

    /// Something must be redrawn.
    pub fn needs_frame(&self) -> bool {
        self.dirty || !self.dirty_ids.is_empty() || self.animating()
    }

    pub fn animating(&self) -> bool {
        self.popout.animating()
            || self.left.widgets.iter().any(|w| w.animating())
            || self.thin.iter().any(|t| t.widget.animating() || t.drawer.as_ref().is_some_and(|d| d.animating()))
    }

    /// The host should keep calling tick(): animations, or timers waiting to fire.
    pub fn wants_ticks(&self) -> bool {
        self.animating() || self.tooltip.waiting() || self.popout.waiting() || self.thin.iter().any(|t| t.drawer.as_ref().is_some_and(|d| d.waiting()))
    }

    /// A panel is open: the host should follow the pointer itself, since parts of a panel's window are see-through.
    pub fn tracking_pointer(&self) -> bool {
        self.popout.visible || self.thin.iter().any(|t| t.drawer.as_ref().is_some_and(|d| d.visible))
    }

    pub fn tick(&mut self) {
        self.prepare();
        if self.tooltip.update(self.w.pointer) {
            self.dirty = true;
        }
        let ids: Vec<&'static str> = self.surfaces().iter().map(|s| s.id).collect();
        crate::tooltip::keep_surfaces(&ids);
        if self.popout.tick() {
            self.dirty = true;
        }
        for t in self.thin.iter_mut() {
            if t.drawer.as_mut().is_some_and(|d| d.tick()) {
                self.dirty = true;
            }
        }
        self.update_drawers();
        self.check_closed();
    }

    /// Called once a second.
    pub fn second(&mut self) {
        // the theme file was regenerated (the wallpaper changed): new colours
        let stamp = crate::wallpapers::theme_stamp();
        if stamp != self.theme_stamp {
            if self.theme_stamp.is_some() {
                self.w.theme = crate::theme::load();
                self.dirty = true;
            }
            self.theme_stamp = stamp;
        }
        for w in self.left.widgets.iter_mut() {
            if w.second(&self.w) {
                self.dirty = true;
            }
        }
        for t in self.thin.iter_mut() {
            if t.widget.second(&self.w) {
                self.dirty = true;
            }
        }
        self.update_drawers();
    }

    /// A registered hotkey was pressed (an id from hotkeys()).
    pub fn hotkey(&mut self, id: u32) {
        self.prepare();
        let (n, local) = ((id / 64) as usize, id % 64);
        if n < self.left.widgets.len() {
            self.left.widgets[n].hotkey(&self.w, local);
        } else if let Some(t) = self.thin.get_mut(n - self.left.widgets.len()) {
            t.widget.hotkey(&self.w, local);
        }
        self.update_drawers();
        self.dirty = true;
    }

    /// The popout part under a point on the left bar.
    fn part_at(&self, x: f32, y: f32, rects: &[Rect]) -> Option<((usize, u32), Rect)> {
        for (i, r) in rects.iter().enumerate() {
            if !r.contains(x, y) {
                continue;
            }
            for (part, pr) in self.left.widgets[i].parts(&self.w, *r) {
                if pr.contains(x, y) {
                    return Some(((i, part), pr));
                }
            }
        }
        None
    }

    fn popout_contents(&self) -> Option<((usize, u32), Rect)> {
        let t = self.popout.front?;
        let (w, h) = self.left.widgets[t.0].popout_size(&self.w, t.1);
        Some((t, self.popout.contents_rect(w, h)))
    }

    pub fn input(&mut self, ev: Input) {
        if matches!(ev, Input::Down(..) | Input::Wheel(..)) && self.tooltip.press() {
            self.dirty = true;
        }
        // a pointer move redraws only the surfaces under where the pointer was and is now (hover states); anything that
        // moves by itself afterwards is redrawn by its animation
        let was = (self.dirty, self.w.pointer);
        self.input_inner(ev);
        if let (Input::Move(x, y), (false, before)) = (ev, was) {
            if self.dirty {
                self.dirty = false;
                for s in self.surfaces() {
                    let hit = |p: Option<(f32, f32)>| p.is_some_and(|(px, py)| s.rect.contains(px, py));
                    if (hit(Some((x, y))) || hit(before)) && !self.dirty_ids.contains(&s.id) {
                        self.dirty_ids.push(s.id);
                    }
                }
            }
        }
    }

    /// The surfaces this frame must redraw: None for all of them.
    pub fn frame_surfaces(&mut self) -> Option<Vec<&'static str>> {
        if self.dirty {
            self.dirty_ids.clear();
            return None;
        }
        let mut v = std::mem::take(&mut self.dirty_ids);
        let mut add = |id: &'static str| {
            if !v.contains(&id) {
                v.push(id);
            }
        };
        if self.popout.animating() {
            add("popout-left");
        }
        let overlay = self.overlay();
        for (k, w) in self.left.widgets.iter().enumerate() {
            if !w.animating() {
                continue;
            }
            add("overlay");
            // the widget showing the overlay animates it, not its button
            if overlay != Some(k) {
                add("left");
                add("popout-left");
            }
        }
        for (i, t) in self.thin.iter().enumerate() {
            let id = DRAWER_IDS[i.min(DRAWER_IDS.len() - 1)];
            if t.drawer.as_ref().is_some_and(|d| d.animating()) {
                add(id);
            }
            if t.widget.animating() {
                add(id);
                add("overlay");
                add(match t.edge {
                    Edge::Top => "top",
                    Edge::Bottom => "bottom",
                    Edge::Right => "right",
                    Edge::Left => "left",
                });
            }
        }
        Some(v)
    }

    fn input_inner(&mut self, ev: Input) {
        if let Input::Hotkey(id) = ev {
            self.hotkey(id);
            return;
        }
        self.prepare();
        let rects = self.layout();
        match ev {
            Input::Move(x, y) => self.w.pointer = Some((x, y)),
            Input::Leave => self.w.pointer = None,
            _ => {}
        }
        // an overlay takes the keys and the pointer over it (all of the screen for the power menu)
        if let Some(k) = self.overlay() {
            let r = self.widget(k).overlay_rect(&self.w);
            let outside = match ev {
                Input::Move(x, y) | Input::Down(x, y, _) | Input::Up(x, y, _) | Input::Wheel(x, y, _) => !r.contains(x, y),
                _ => false,
            };
            if !outside {
                let s = self.w.screen;
                let w = &self.w;
                let widget = if k < self.left.widgets.len() { &mut self.left.widgets[k] } else { &mut self.thin[k - self.left.widgets.len()].widget };
                widget.overlay_input(w, &ev, s);
                self.dirty = true;
                return;
            }
            // a press beside a small overlay (on a bar, which never takes activation) closes it too
            if matches!(ev, Input::Down(..)) {
                let s = self.w.screen;
                let w = &self.w;
                let widget = if k < self.left.widgets.len() { &mut self.left.widgets[k] } else { &mut self.thin[k - self.left.widgets.len()].widget };
                widget.overlay_input(w, &Input::Blur, s);
                self.dirty = true;
            }
        }
        // a right-click on a bar but not on a widget opens the bar menu (after the release, as Windows does)
        if let Input::Up(x, y, Button::Right) = ev {
            if let Some(edge) = self.bar_at(x, y) {
                let on_widget = self.layout().iter().any(|r| r.h > 0.0 && r.contains(x, y)) || self.thin_layout().iter().any(|r| r.w > 0.0 && r.h > 0.0 && r.contains(x, y));
                if !on_widget {
                    let w = &self.w;
                    for t in self.thin.iter_mut() {
                        if t.widget.bar_menu(w, x, y, edge) {
                            break;
                        }
                    }
                    self.dirty = true;
                    return;
                }
            }
        }
        // a pinned drawer takes the keys; Escape it doesn't use closes it; losing activation closes it
        if let Some(i) = self.pinned_drawer() {
            match ev {
                Input::Key { .. } | Input::Char(_) => {
                    let r = self.drawer_contents(i).unwrap_or_default();
                    let t = &mut self.thin[i];
                    let used = t.widget.drawer_input(&self.w, &ev, r);
                    if !used && ev == (Input::Key { vk: 0x1B, down: true }) {
                        if let Some(d) = t.drawer.as_mut() {
                            d.close();
                        }
                    }
                    self.dirty = true;
                    self.update_drawers();
                    return;
                }
                Input::Blur => {
                    if let Some(d) = self.thin[i].drawer.as_mut() {
                        d.close();
                    }
                    self.update_drawers();
                    self.dirty = true;
                    return;
                }
                _ => {}
            }
        }
        // drawers: their contents, and a press in a drawer's window beside its panel closes it
        let mut used = false;
        for i in 0..self.thin.len() {
            let Some(r) = self.drawer_contents(i) else { continue };
            let t = &mut self.thin[i];
            let d = t.drawer.as_ref().unwrap();
            let (window, body) = (d.window().unwrap_or_default(), d.body());
            if let Input::Move(x, y) | Input::Down(x, y, _) | Input::Up(x, y, _) | Input::Wheel(x, y, _) = ev {
                if matches!(ev, Input::Down(..)) && window.contains(x, y) && !body.contains(x, y) {
                    if std::env::var_os("ASPIQ_TRACE").is_some() {
                        eprintln!("press beside drawer {i} at {x},{y} window {window:?} body {body:?}");
                    }
                    t.drawer.as_mut().unwrap().close();
                    used = true;
                    continue;
                }
                if body.contains(x, y) || matches!(ev, Input::Move(..) | Input::Up(..)) {
                    if t.widget.drawer_input(&self.w, &ev, r) {
                        self.dirty = true;
                    }
                    if body.contains(x, y) && !matches!(ev, Input::Move(..)) {
                        used = true;
                    }
                }
            } else if matches!(ev, Input::Leave) && t.widget.drawer_input(&self.w, &ev, r) {
                self.dirty = true;
            }
        }
        // the thin bars' zones
        let thin_rects = self.thin_layout();
        for (i, r) in thin_rects.iter().enumerate() {
            if self.thin[i].widget.input(&self.w, &ev, *r) {
                self.dirty = true;
            }
        }
        self.update_drawers();
        if used {
            return;
        }
        // keys go to the open panel's widget
        if let (Input::Key { .. } | Input::Char(_), Some(((i, part), r))) = (ev, self.popout_contents()) {
            if self.left.widgets[i].popout_input(&self.w, &ev, r, part) {
                self.dirty = true;
            }
            self.follow_size();
            return;
        }
        // panel contents first, then the bar's widgets
        let mut used = false;
        if let Some(((i, part), r)) = self.popout_contents() {
            if let Input::Move(x, y) | Input::Down(x, y, _) | Input::Up(x, y, _) | Input::Wheel(x, y, _) = ev {
                if r.contains(x, y) || matches!(ev, Input::Move(..)) {
                    if self.left.widgets[i].popout_input(&self.w, &ev, r, part) {
                        self.dirty = true;
                    }
                    used = !matches!(ev, Input::Move(..));
                }
            }
        }
        if !used {
            for (i, r) in rects.iter().enumerate() {
                if self.left.widgets[i].input(&self.w, &ev, *r) {
                    self.dirty = true;
                }
            }
        }
        self.follow_size();
        self.refresh_hover(&rects);
    }

    /// The widget showing a full-screen overlay.
    fn overlay(&self) -> Option<usize> {
        self.left.widgets.iter().position(|w| w.overlay()).or_else(|| self.thin.iter().position(|t| t.widget.overlay()).map(|i| i + self.left.widgets.len()))
    }

    /// A widget by its flat number (the left bar's, then the thin bars').
    fn widget(&self, k: usize) -> &dyn Widget {
        if k < self.left.widgets.len() {
            self.left.widgets[k].as_ref()
        } else {
            self.thin[k - self.left.widgets.len()].widget.as_ref()
        }
    }

    fn check_closed(&mut self) {
        let now = if self.popout.visible { self.popout.front } else { None };
        if now != self.shown {
            if let Some((i, part)) = self.shown {
                self.left.widgets[i].popout_closed(&self.w, part);
            }
            self.shown = now;
        }
    }

    fn follow_size(&mut self) {
        if let Some((i, part)) = self.popout.front {
            let size = self.left.widgets[i].popout_size(&self.w, part);
            self.popout.resize(size);
        }
    }

    fn refresh_hover(&mut self, rects: &[Rect]) {
        let p = self.w.pointer;
        let along = p.and_then(|(x, y)| self.popout.axis.along_on_bar(x, y, LEFT));
        let hovered = p.and_then(|(x, y)| self.part_at(x, y, rects)).map(|(t, pr)| {
            let size = self.left.widgets[t.0].popout_size(&self.w, t.1);
            let (_, center) = self.popout.axis.local(pr.cx(), pr.cy());
            (t, size, center)
        });
        let on_panel = self.popout.pointer_on_panel(p);
        let holds = self.popout.bar_holds(along) || self.popout.front.is_some_and(|(i, part)| self.left.widgets[i].keeps_open(part));
        if let Some((i, part)) = self.popout.update(hovered, on_panel, holds) {
            self.left.widgets[i].popout_opened(&self.w, part);
        }
        self.check_closed();
        self.dirty = true;
    }

    /// Draws one surface's part of the scene, or everything (preview, shots) when `only` is None. The wallpaper is
    /// drawn underneath only in the preview and shots.
    pub unsafe fn draw(&mut self, c: &Ctx, only: Option<&str>, wallpaper: Option<&windows::Win32::Graphics::Direct2D::ID2D1Bitmap>) {
        self.dirty = false;
        // thumbnails are collected afresh by the drawing of their surface
        self.w.thumbs.borrow_mut().retain(|t| only.is_some_and(|o| o != t.surface));
        if let Some(bmp) = wallpaper {
            let s = bmp.GetSize();
            let sc = self.w.screen;
            let k = (sc.w / s.width).max(sc.h / s.height);
            let (w, h) = (s.width * k, s.height * k);
            let r = Rect::new(sc.x + (sc.w - w) / 2.0, sc.y + (sc.h - h) / 2.0, w, h);
            c.rt.DrawBitmap(bmp, Some(&r.d2d()), 1.0, windows::Win32::Graphics::Direct2D::D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
        }
        self.prepare();
        let rects = self.layout();
        let thin_rects = self.thin_layout();
        for s in self.surfaces() {
            if only.is_some_and(|o| o != s.id) {
                continue;
            }
            crate::tooltip::begin_surface(s.id);
            c.clip(s.rect, || match s.id {
                "tooltip" => unsafe { self.tooltip.draw(c, s.rect, &self.w.theme) },
                "left" => {
                    self.draw_frame(c);
                    for (i, r) in rects.iter().enumerate() {
                        self.left.widgets[i].draw(&self.w, c, *r);
                    }
                }
                "popout-left" => self.draw_popout(c),
                id if id.starts_with("drawer-") => {
                    if let Some(i) = DRAWER_IDS.iter().position(|d| *d == id) {
                        self.draw_drawer(c, i);
                    }
                }
                "overlay" => {
                    if let Some(i) = self.overlay() {
                        let s = self.w.screen;
                        let w = &self.w;
                        let widget = if i < self.left.widgets.len() { &mut self.left.widgets[i] } else { &mut self.thin[i - self.left.widgets.len()].widget };
                        widget.draw_overlay(w, c, s);
                    }
                }
                _ => {
                    self.draw_frame(c);
                    let edge = match s.id {
                        "top" => Edge::Top,
                        "bottom" => Edge::Bottom,
                        _ => Edge::Right,
                    };
                    for (i, r) in thin_rects.iter().enumerate() {
                        if self.thin[i].edge == edge {
                            self.thin[i].widget.draw(&self.w, c, *r);
                        }
                    }
                }
            });
        }
    }

    /// The frame: the screen minus the work area, whose corners are smoothed.
    unsafe fn draw_frame(&self, c: &Ctx) {
        let Ok(p) = Path::new(&self.w.g, true) else { return };
        p.rect(self.w.screen);
        p.smooth_rect(self.inner(), [RADIUS; 4], SMOOTHING);
        if let Ok(g) = p.done() {
            c.fill_geometry(&g, self.w.theme.background);
        }
    }

    unsafe fn draw_popout(&mut self, c: &Ctx) {
        let frame = self.popout.frame(self.w.theme.background);
        let Some((m, body)) = frame.draw_shape(c) else { return };
        let (front_a, back_a) = self.popout.opacities();
        for (t, a) in [(self.popout.back, back_a), (self.popout.front, front_a)] {
            let Some((i, part)) = t else { continue };
            let (w, h) = self.left.widgets[i].popout_size(&self.w, part);
            let r = frame.content_rect(w, h);
            let widget = &mut self.left.widgets[i];
            let world = &self.w;
            let before = world.thumbs.borrow().len();
            crate::panel::draw_layer(c, &m, body, a, || widget.draw_popout(world, c, r, part));
            // thumbnails follow the panel: its spring, its clip, its fade
            let mut thumbs = world.thumbs.borrow_mut();
            for th in thumbs.iter_mut().skip(before) {
                let p0 = (th.rect.x * m.M11 + th.rect.y * m.M21 + m.M31, th.rect.x * m.M12 + th.rect.y * m.M22 + m.M32);
                let p1 = (th.rect.right() * m.M11 + th.rect.bottom() * m.M21 + m.M31, th.rect.right() * m.M12 + th.rect.bottom() * m.M22 + m.M32);
                let (x0, y0) = (p0.0.min(p1.0).max(body.x), p0.1.min(p1.1).max(body.y));
                let (x1, y1) = (p0.0.max(p1.0).min(body.right()), p0.1.max(p1.1).min(body.bottom()));
                th.rect = Rect::new(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0));
                th.opacity *= a;
                th.surface = "popout-left";
            }
        }
    }
}

impl Scene {
    unsafe fn draw_drawer(&mut self, c: &Ctx, i: usize) {
        let color = self.w.theme.background;
        let t = &mut self.thin[i];
        let Some(d) = t.drawer.as_ref().filter(|d| d.visible) else { return };
        let frame = d.frame(color);
        let Some((m, body)) = frame.draw_shape(c) else { return };
        let (w, h) = t.widget.drawer_size(&self.w);
        let r = frame.content_rect(w, h);
        let a = d.opacity();
        let world = &self.w;
        let widget = &mut t.widget;
        crate::panel::draw_layer(c, &m, body, a, || widget.draw_drawer(world, c, r));
    }
}

impl Scene {
    /// The bar (strip) a point is on.
    fn bar_at(&self, x: f32, y: f32) -> Option<Edge> {
        let s = self.w.screen;
        if !s.contains(x, y) {
            return None;
        }
        if x < s.x + LEFT {
            Some(Edge::Left)
        } else if x >= s.right() - EDGE {
            Some(Edge::Right)
        } else if y < s.y + EDGE {
            Some(Edge::Top)
        } else if y >= s.bottom() - EDGE {
            Some(Edge::Bottom)
        } else {
            None
        }
    }
}
