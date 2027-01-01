//! The panel that opens over other apps from an edge of the screen. It has its own tabs.

use std::time::{Duration, Instant};

use rune::{Cursor, Cx, DisplayTarget, Drag, El, OverlayPlacement, Phase, PresentedOutcome, SystemMaterial, TextStyle, Tx, el, icon, row, text};

use crate::app::{OVERLAY, Term};
use crate::commands::Command;
use crate::find;
use crate::icons;
use crate::layout::{Edge, Layout, SMALLEST_OVERLAY};
use crate::reconnect;
use crate::pane::{self, PADDING};
use crate::session::Kind;
use crate::system;
use crate::tabs::{Rect, Tab, TabId};
use crate::window;

/// Until the user resizes it.
pub const SIZE: (f32, f32) = (650.0, 240.0);
pub const SIDE_WIDTH: f32 = 480.0;
/// The height of the row of tabs.
pub const STRIP: f32 = 34.0;
const CORNER: f32 = 14.0;
/// How far from an edge the pointer can grab it, and from a corner.
const REACH: f32 = 5.0;
const CORNER_REACH: f32 = 14.0;
/// Term Dev has others, because only one app can have a shortcut that works everywhere.
pub const SHORTCUT: &str = match (cfg!(target_os = "macos"), system::IS_DEV) {
    (true, false) => "cmd+`",
    (true, true) => "cmd+option+`",
    (false, false) => "ctrl+`",
    (false, true) => "ctrl+alt+`",
};
pub const WAITING_SHORTCUT: &str = match (cfg!(target_os = "macos"), system::IS_DEV) {
    (true, false) => "cmd+shift+`",
    (true, true) => "cmd+option+shift+`",
    (false, false) => "ctrl+shift+`",
    (false, true) => "ctrl+alt+shift+`",
};

const SHOW: Duration = Duration::from_millis(220);
const HIDE: Duration = Duration::from_millis(140);
const LONGEST: Duration = Duration::from_secs(1);

/// Where the open overlay is.
#[derive(Clone, Copy)]
pub struct Place {
    pub layout: Layout,
    pub frame: Rect,
}

/// A movement in or out. The panel has its full size all the time, so the shell is not resized on every frame.
pub struct Reveal {
    is_showing: bool,
    /// How much was in view before.
    from: f32,
    /// How much is in view now, from 0 to 1.
    part: f32,
    created: Instant,
    stage: Stage,
}

/// The system takes a while to show a panel, and the movement must not start or end out of sight.
#[derive(Clone, Copy, PartialEq)]
enum Stage {
    /// The next frame is the first one.
    New,
    /// The first frame is on its way to the screen.
    Appearing,
    /// Since this time, on the clock of the overlay's window. None until the next frame.
    Moving(Option<f64>),
    /// The last frame of a movement out is on its way to the screen.
    Leaving,
}

impl Reveal {
    fn new(is_showing: bool, from: f32) -> Reveal {
        let stage = if is_showing && from == 0.0 { Stage::New } else { Stage::Moving(None) };
        Reveal { is_showing, from, part: from, created: Instant::now(), stage }
    }

    /// Returns whether it has arrived.
    fn move_to(&mut self, clock: f64, started: f64) -> bool {
        let length = if self.is_showing { SHOW } else { HIDE };
        let time = ((clock - started) as f32 / length.as_secs_f32()).clamp(0.0, 1.0);
        self.part = if self.is_showing {
            self.from + (1.0 - self.from) * (1.0 - (1.0 - time).powi(2))
        } else {
            self.from * (1.0 - time * time)
        };
        time == 1.0
    }
}

/// A drag of an edge or a corner.
#[derive(Clone, Copy)]
pub struct Resizing {
    pointer: (f32, f32),
    size: (f32, f32),
}

impl Term {
    /// Opens the overlay, focuses it when another app has the keyboard, or hides it.
    pub fn toggle_overlay(&mut self, tx: &mut Tx) {
        if self.is_overlay_open && self.overlay.is_focused {
            self.close_overlay();
        } else {
            self.show_overlay(tx);
        }
    }

    /// Opens the overlay when it is closed, and gives it the keyboard.
    pub fn show_overlay(&mut self, tx: &mut Tx) {
        if !self.is_overlay_open {
            if self.overlay.tabs.is_empty() {
                self.fill_overlay();
            }
            self.open_overlay();
        }
        match tx.activation_token() {
            Some(token) => self.app.activate(token),
            None => self.app.open(),
        }
    }

    /// Puts the overlay in its place and starts its movement.
    pub fn open_overlay(&mut self) {
        let moves_windows = self.preferences.makes_room && system::can_move_windows();
        let front = if moves_windows { self.make_room.front_window() } else { None };
        let beside = front.as_ref().map(|(_, frame)| *frame);
        let beside_screen =
            beside.and_then(|frame| system::screens().into_iter().find(|screen| screen.frame.contains_middle(frame)));
        let layout = Layout {
            edge: self.preferences.overlay_edge,
            gap: self.preferences.room_gap,
            screen: beside_screen.unwrap_or_else(system::active_screen),
            anchor: beside,
        };
        let part = self.reveal.as_ref().map_or(0.0, |reveal| reveal.part);
        self.is_overlay_open = true;
        self.reveal = Some(Reveal::new(true, part));
        self.place_overlay(layout, self.saved_size(layout.edge));
        if !moves_windows {
            return;
        }
        // After the overlay is on its way, because a slow app would hold it up.
        self.after(Duration::ZERO, move |term| {
            if let Some(Place { layout, frame }) = term.place.filter(|_| term.is_overlay_open) {
                let first = term.make_room.front_window().filter(|_| layout.anchor.is_some());
                term.make_room.open(layout, frame, first);
                term.after_making_room();
            }
        });
    }

    pub fn close_overlay(&mut self) {
        if !self.is_overlay_open {
            return;
        }
        let part = self.reveal.as_ref().map_or(1.0, |reveal| reveal.part);
        self.is_overlay_open = false;
        self.reveal = Some(Reveal::new(false, part));
        self.app.wake();
        // The movement ends first, most of the time. A delayed frame must not leave an invisible panel with the keyboard.
        let created = self.reveal.as_ref().unwrap().created;
        self.after(2 * HIDE, move |term| {
            if term.reveal.as_ref().is_some_and(|reveal| reveal.created == created) {
                term.end_reveal();
            }
        });
    }

    fn end_reveal(&mut self) {
        self.reveal = None;
        if !self.is_overlay_open {
            self.app.close();
            self.make_room.close();
            self.after_making_room();
        }
    }

    /// Moves the overlay for the next frame of its window. Returns whether it has to be drawn again.
    pub fn move_overlay(&mut self, clock: f64, tx: &mut Tx) -> bool {
        // Every window has its own clock.
        let Some(reveal) = self.reveal.as_mut().filter(|_| tx.window_key() == Some(OVERLAY)) else { return false };
        // A panel that is not drawn must not keep Term awake.
        if reveal.created.elapsed() >= LONGEST {
            self.end_reveal();
            return true;
        }
        match reveal.stage {
            Stage::New => reveal.stage = Stage::Appearing,
            Stage::Appearing | Stage::Leaving => {
                tx.wake_after(LONGEST);
                return false;
            }
            Stage::Moving(started) => {
                let started = started.unwrap_or(clock);
                reveal.stage = Stage::Moving(Some(started));
                if !reveal.move_to(clock, started) {
                    // At the next frame of the display.
                    tx.wake_after(Duration::ZERO);
                    return true;
                }
                if reveal.is_showing {
                    self.end_reveal();
                    return true;
                }
                reveal.stage = Stage::Leaving;
            }
        }
        let created = reveal.created;
        tx.after_presented(move |term: &mut Term, outcome, tx| {
            let Some(reveal) = term.reveal.as_mut().filter(|reveal| reveal.created == created) else { return };
            if reveal.stage == Stage::Leaving {
                term.end_reveal();
                return;
            }
            let is_seen = matches!(outcome, PresentedOutcome::Presented(_));
            reveal.stage = if is_seen { Stage::Moving(Some(tx.clock())) } else { Stage::New };
            tx.wake_after(Duration::ZERO);
        });
        true
    }

    /// Applies a new edge, or make room being turned on or off, to an overlay that is already open.
    pub fn reopen_overlay(&mut self) {
        if self.is_overlay_open {
            self.make_room.close();
            self.after_making_room();
            self.reveal = Some(Reveal::new(false, 0.0));
            self.open_overlay();
        }
    }

    /// The height is not used on the sides, where the overlay is as tall as the screen allows.
    fn saved_size(&self, edge: Edge) -> (f32, f32) {
        let (width, height) = self.preferences.overlay_size;
        (if edge.is_side() { self.preferences.side_width } else { width }, height)
    }

    fn place_overlay(&mut self, layout: Layout, size: (f32, f32)) {
        let frame = layout.overlay(size);
        self.place = Some(Place { layout, frame });
        self.overlay.size = (frame.width, frame.height);
        self.overlay.area = Rect::new(0.0, STRIP, frame.width, (frame.height - STRIP).max(1.0));
        let Rect { x, y, width, height } = frame;
        self.app.place(DisplayTarget::Primary, OverlayPlacement::Rect { x, y, width, height });
        self.settle();
    }

    pub fn gap_changed(&mut self) {
        if let Some(Place { mut layout, .. }) = self.place.filter(|_| self.is_overlay_open) {
            layout.gap = self.preferences.room_gap;
            self.place_overlay(layout, self.saved_size(layout.edge));
            self.fit_room();
        }
    }

    fn fit_room(&mut self) {
        let Some(Place { layout, frame }) = self.place else { return };
        self.make_room.refit(layout, frame);
        self.after_making_room();
    }

    /// Does what make room put off, and saves what it moved.
    pub fn after_making_room(&mut self) {
        for (wait, step) in self.make_room.take_later() {
            self.after(wait, move |term| {
                term.make_room.step(step);
                term.after_making_room();
            });
        }
        let changes = self.make_room.saved();
        if changes != self.preferences.room_changes {
            self.preferences.room_changes = changes;
            self.preferences.save();
        }
    }

    /// Puts back windows that Term left out of place, for example because it was killed.
    pub fn recover_windows(&mut self) {
        if system::can_move_windows() {
            self.make_room.recover(&self.preferences.room_changes);
            self.after_making_room();
        }
    }

    /// Closes the overlay when its screen is gone.
    pub fn screens_changed(&mut self) {
        let Some(Place { layout, .. }) = self.place else { return };
        if !system::screens().iter().any(|screen| screen.frame == layout.screen.frame) {
            self.close_overlay();
        }
    }

    /// Turns the selected tab into a window. Its shell keeps running.
    fn pop_out(&mut self, tx: &mut Tx) {
        if let Some(tab) = self.take_tab(self.overlay.selected, tx) {
            self.close_overlay();
            let position = self.next_position();
            self.open_window(tab, position, None);
        }
    }

    /// Moves a tab out of its window. Its shells keep running. The overlay has no splits, so each becomes a tab.
    pub fn send_to_overlay(&mut self, id: TabId, tx: &mut Tx) {
        // The tabs from the last time come first, as if the overlay had been open.
        if self.unopened_overlay.is_some() {
            self.fill_overlay();
        }
        let Some(tab) = self.take_tab(id, tx) else { return };
        for pane in tab.panes() {
            let id = self.id();
            self.overlay.tabs.push(Tab::new(id, pane));
            if pane == tab.focused {
                self.overlay.selected = id;
            }
        }
        self.settle();
        self.show_overlay(tx);
    }

    /// Drags an edge or a corner. `side` tells which way is outward: 0, 1 or -1 for each direction.
    fn resize_overlay(&mut self, side: (f32, f32), drag: &Drag, scale: f32) {
        let Some(Place { layout, frame }) = self.place else { return };
        // The panel moves while it resizes, so a point in it would not do.
        let pointer = match drag.screen_point() {
            Some((x, y)) => (x as f32 / scale, y as f32 / scale),
            None => (frame.x + drag.window_point()[0], frame.y + drag.window_point()[1]),
        };
        if drag.phase == Phase::Down {
            self.resizing = Some(Resizing { pointer, size: (frame.width, frame.height) });
        }
        let Some(start) = self.resizing else { return };
        let moved = ((pointer.0 - start.pointer.0) * side.0, (pointer.1 - start.pointer.1) * side.1);
        // It stays centered along the top and the bottom, so both of its sides move.
        let width = start.size.0 + if layout.edge.is_side() { moved.0 } else { 2.0 * moved.0 };
        let size = (width.max(SMALLEST_OVERLAY.0), (start.size.1 + moved.1).max(SMALLEST_OVERLAY.1));
        if drag.phase != Phase::Up {
            self.place_overlay(layout, size);
            return;
        }
        self.resizing = None;
        let Rect { width, height, .. } = frame;
        if layout.edge.is_side() {
            self.preferences.side_width = width;
        } else if layout.matches_window() {
            self.preferences.overlay_size.1 = height;
        } else {
            self.preferences.overlay_size = (width, height);
        }
        self.preferences.save();
        self.fit_room();
    }
}

pub fn view(term: &Term, cx: &mut Cx<Term>) -> El {
    let Some(Place { layout, frame }) = term.place else { return el() };
    // Clicking a tab must not take the keyboard away from the terminal.
    cx.keyboard_focus_only();
    let part = match &term.reveal {
        Some(reveal) if !cx.is_reduced_motion() => reveal.part,
        _ => f32::from(term.is_overlay_open),
    };
    let hidden = layout.hidden_part(frame);
    let mix = |hidden: f32, full: f32| hidden + (full - hidden) * part;
    let (x, y) = (mix(hidden.x, 0.0), mix(hidden.y, 0.0));
    let (width, height) = (mix(hidden.width, frame.width), mix(hidden.height, frame.height));
    if width < 1.0 || height < 1.0 {
        return el();
    }
    let opacity = term.preferences.opacity;
    let (tl, tr, br, bl) = match layout.edge {
        Edge::Top => (0.0, 0.0, CORNER, CORNER),
        Edge::Bottom => (CORNER, CORNER, 0.0, 0.0),
        Edge::Left => (0.0, CORNER, CORNER, 0.0),
        Edge::Right => (CORNER, 0.0, 0.0, CORNER),
    };
    let corners = [tl, tr, br, bl];
    let mut content = el()
        .key("content")
        .absolute(-x, -y)
        .size(frame.width, frame.height)
        .child(strip(term, frame.width).fill(term.colors.background.alpha(opacity)));
    if let Some(tab) = term.overlay.selected_tab() {
        let pane = &term.panes[&tab.focused];
        let area = term.overlay.area;
        let screen = pane::mouse_input(el().key("input").w_full().h_full(), tab.focused).px(PADDING.0).py(PADDING.1);
        let terminal = el().key(format!("pane-{}", tab.focused)).absolute(area.x, area.y).size(area.width, area.height);
        content = content.child(terminal.fill(pane.background().alpha(opacity)).child(screen.child(pane.view())));
        content = content.children(find::bar(term, &term.overlay, tab.focused, area));
        content = content.children(reconnect::bar(term, tab.focused, area));
        let place = el().key("box").absolute(area.x, area.y).size(area.width, area.height);
        content = content.children(window::command_box(term, &term.overlay).map(|command_box| place.child(command_box)));
    }
    let mut panel = el().key("panel").absolute(x, y).size(width, height).corners(corners).clip_corners(corners);
    if term.preferences.blurs && opacity < 1.0 {
        panel = panel.system_material(SystemMaterial::Popover);
    }
    let border = el()
        .key("border")
        .absolute(0.0, 0.0)
        .size(width, height)
        .corners(corners)
        .border(1.0, term.colors.text.alpha(0.15))
        .inert();
    let mut view = el().w_full().h_full().child(panel.child(content).child(border));
    if part == 1.0 {
        view = grips(view, &layout, frame);
    }
    view
}

/// Adds the edges and corners that the user can drag. The edge at the side of the screen stays where it is.
fn grips(mut view: El, layout: &Layout, frame: Rect) -> El {
    let (width, height) = (frame.width, frame.height);
    let mut add = |key: &'static str, place: Rect, side: (f32, f32), cursor| {
        let grip = el().key(key).absolute(place.x, place.y).size(place.width, place.height).cursor(cursor).a11y_hidden();
        let grip = grip.on_drag(move |term: &mut Term, drag: &mut Drag, tx: &mut Tx| {
            let scale = tx.scale();
            term.resize_overlay(side, drag, scale);
        });
        view = std::mem::replace(&mut view, el()).child(grip);
    };
    let across = |x: f32| Rect::new(x, 0.0, REACH, height);
    if layout.edge != Edge::Right && !layout.matches_window() {
        add("resize-right", across(width - REACH), (1.0, 0.0), Cursor::ResizeEw);
    }
    if layout.edge != Edge::Left && !layout.matches_window() {
        add("resize-left", across(0.0), (-1.0, 0.0), Cursor::ResizeEw);
    }
    if layout.edge.is_side() {
        return view;
    }
    let is_top = layout.edge == Edge::Top;
    let (outward, y) = if is_top { (1.0, height - REACH) } else { (-1.0, 0.0) };
    add("resize-height", Rect::new(0.0, y, width, REACH), (0.0, outward), Cursor::ResizeNs);
    if !layout.matches_window() {
        let y = if is_top { height - CORNER_REACH } else { 0.0 };
        let corner = |x: f32| Rect::new(x, y, CORNER_REACH, CORNER_REACH);
        let (left, right) = if is_top {
            (Cursor::ResizeNesw, Cursor::ResizeNwse)
        } else {
            (Cursor::ResizeNwse, Cursor::ResizeNesw)
        };
        add("resize-left-corner", corner(0.0), (-1.0, outward), left);
        add("resize-right-corner", corner(width - CORNER_REACH), (1.0, outward), right);
    }
    view
}

/// The tabs, a button for a new one, and one that turns a tab into a window.
fn strip(term: &Term, width: f32) -> El {
    let mut strip = row().key("strip").absolute(0.0, 0.0).size(width, STRIP).px(10.0).gap(4.0).center();
    for tab in &term.overlay.tabs {
        strip = strip.child(pill(term, tab));
    }
    let button = |key: &'static str, name: &'static str, symbol: El| {
        el().key(key)
            .size(26.0, 24.0)
            .shrink_by(0.0)
            .center()
            .radius(6.0)
            .hover_fill(term.colors.row_hover)
            .label(name)
            .help(name)
            .child(symbol.color(term.colors.secondary_text))
    };
    let add = button("new-tab", "New Tab", icon(&icons::PLUS, 13.0))
        .on_press(|term: &mut Term, tx: &mut Tx| term.run(Command::NewTab, OVERLAY, tx));
    let pop_out = button("pop-out", "Open as a Window", icon(&icons::POP_OUT, 14.0))
        .on_press(|term: &mut Term, tx: &mut Tx| term.pop_out(tx));
    strip.child(add).child(pop_out)
}

fn pill(term: &Term, tab: &Tab) -> El {
    let (id, colors) = (tab.id, &term.colors);
    let session = &term.panes[&tab.focused].session;
    let is_selected = id == term.overlay.selected;
    let name_color = match (session.kind == Kind::Remote, is_selected) {
        (true, _) => colors.machine(session.machine_color),
        (false, true) => colors.text,
        (false, false) => colors.secondary_text,
    };
    let name = text(session.name.clone()).font(TextStyle::new(12.0, 400.0)).color(name_color);
    let mut words = row().h_full().min_w(0.0).pl(24.0).pr(11.0).gap(6.0).items_center();
    words = words.child(name.truncate_middle().min_w(0.0).shrink());
    if let Some(news) = session.status.as_ref().filter(|status| status.is_news()) {
        let news = text(news.label().to_string()).font(TextStyle::new(11.0, 500.0)).color(news.color(colors));
        words = words.child(news.shrink_by(0.0));
    }
    let message = session.status.as_ref().and_then(|status| status.message.clone());
    let help = message.unwrap_or_else(|| session.location.clone());
    let mut pill = el()
        .key(format!("tab-{id}"))
        .h(24.0)
        .min_w(44.0)
        .shrink()
        .radius(7.0)
        .hover_group()
        .role("tab")
        .label(session.spoken_name())
        .a11y_selected(is_selected)
        .on_press(move |term: &mut Term, _: &mut Tx| term.select(id))
        .child(words.a11y_hidden())
        // The close button takes the dot's place under the pointer, so the tab keeps its width.
        .child(el().absolute(10.0, 9.0).size(6.0, 6.0).radius(3.0).fill(session.color(colors)).group_opacity(1.0, 0.0))
        .child(
            el().key("close")
                .absolute(4.0, 0.0)
                .size(18.0, 24.0)
                .center()
                .group_opacity(0.0, 1.0)
                .label(format!("Close {}", session.name))
                .on_press(move |term: &mut Term, tx: &mut Tx| term.confirm_closing_tab(id, tx))
                .child(icon(&icons::CLOSE, 9.0).color(colors.text)),
        );
    pill = if is_selected { pill.fill(colors.raised) } else { pill.hover_fill(colors.row_hover.alpha(0.7)) };
    if help.is_empty() { pill } else { pill.help(help) }
}
