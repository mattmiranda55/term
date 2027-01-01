//! A regular window: its title bar with the tabs, and the terminals of the selected tab.

use std::collections::BTreeMap;

use rune::{Color, Cursor, Cx, Drag, El, Phase, TextEdit, Tx, WindowHandle, el};

use crate::app::Term;
use crate::drag::{self, Dragged, Spot};
use crate::find::{self, Find};
use crate::jump::{self, Jump};
use crate::layouts;
use crate::pane::{self, PADDING, Pane};
use crate::recall::{self, Recall};
use crate::reconnect;
use crate::sidebar;
use crate::tabbar;
use crate::tabs::{Divider, PaneId, Rect, Tab, TabId};
use crate::templates::{self, Fill};

pub const SIZE: (f32, f32) = (800.0, 500.0);
pub const SMALLEST: (f32, f32) = (320.0, 160.0);
pub const TITLE_BAR: f32 = 32.0;

/// Beside the sidebar, the terminal is a rounded card with this much room around it.
const CARD: (f32, f32) = (8.0, 9.0);
const GRIP: (f32, f32) = (64.0, 12.0);
/// How far from a divider the pointer can grab it.
const DIVIDER_REACH: f32 = 3.0;

/// The tabs in a window or in the overlay.
pub struct Window {
    pub key: String,
    /// None for the overlay.
    pub handle: Option<WindowHandle>,
    pub tabs: Vec<Tab>,
    pub selected: TabId,
    pub is_focused: bool,
    /// Where the terminals are, in the window.
    pub area: Rect,
    pub size: (f32, f32),
    /// The width of the row of tabs.
    pub bar_width: f32,
    /// The title that the system shows.
    pub title: String,
    /// Where a drag would land.
    pub drop: Option<Spot>,
    pub has_sidebar: bool,
    /// Whether any of it can be seen.
    pub is_visible: bool,
    pub jump: Option<Jump>,
    pub find: Option<Find>,
    /// The name for a layout that is about to be saved.
    pub layout_name: Option<TextEdit>,
    pub recall: Option<Recall>,
    /// The template whose blanks are being filled in.
    pub fill: Option<Fill>,
}

impl Window {
    pub fn new(key: String, handle: Option<WindowHandle>, area: Rect) -> Window {
        Window {
            key,
            handle,
            tabs: Vec::new(),
            selected: 0,
            is_focused: false,
            area,
            size: SIZE,
            bar_width: 0.0,
            title: "Term".to_string(),
            drop: None,
            has_sidebar: false,
            is_visible: true,
            jump: None,
            find: None,
            layout_name: None,
            recall: None,
            fill: None,
        }
    }

    pub fn selected_tab(&self) -> Option<&Tab> {
        self.tabs.iter().find(|tab| tab.id == self.selected)
    }

    /// The title that the system should show, when it shows another one.
    pub fn new_title(&self, panes: &BTreeMap<PaneId, Pane>) -> Option<String> {
        let title = panes[&self.selected_tab()?.focused].title();
        (title != self.title).then_some(title)
    }

    /// Whether a text field over the terminals has the keyboard.
    pub fn has_field(&self) -> bool {
        self.has_box() || self.find.as_ref().is_some_and(|find| find.has_keyboard)
    }

    fn has_box(&self) -> bool {
        self.jump.is_some() || self.layout_name.is_some() || self.recall.is_some() || self.fill.is_some()
    }

    /// Only one box is open at a time.
    pub fn close_boxes(&mut self) {
        self.jump = None;
        self.layout_name = None;
        self.recall = None;
        self.fill = None;
    }

    pub fn contains(&self, pane: PaneId) -> bool {
        self.tabs.iter().any(|tab| tab.contains(pane))
    }

    pub fn selected_index(&self) -> usize {
        self.tabs.iter().position(|tab| tab.id == self.selected).unwrap_or(0)
    }

    /// Adds a tab and selects it.
    pub fn insert(&mut self, tab: Tab, index: usize) {
        self.selected = tab.id;
        self.tabs.insert(index.min(self.tabs.len()), tab);
    }

    /// Takes a tab out, and selects the one after it when it was selected.
    pub fn remove(&mut self, id: TabId) -> Tab {
        let index = self.tabs.iter().position(|tab| tab.id == id).unwrap();
        let tab = self.tabs.remove(index);
        if self.selected == id && !self.tabs.is_empty() {
            self.selected = self.tabs[index.min(self.tabs.len() - 1)].id;
        }
        tab
    }

    /// Moves a tab in front of the one that is now at `to`, and selects it.
    pub fn move_tab(&mut self, from: usize, to: usize) {
        let tab = self.tabs.remove(from);
        self.insert(tab, if to > from { to - 1 } else { to });
    }
}

pub fn view(term: &Term, cx: &mut Cx<Term>) -> El {
    let key = cx.window_key().unwrap().to_string();
    // The last frame of a window that is closing.
    let Some(window) = term.window(&key) else { return el() };
    // Clicking the sidebar or a tab must not take the keyboard away from the terminal.
    cx.keyboard_focus_only();
    let accent = cx.accent();
    // Windows and Linux would pick it from the system's theme, which can be light while Term is dark.
    cx.caption_color(term.colors.text);
    let size_key = key.clone();
    let area_key = key.clone();
    let title_bar = tabbar::view(term, window, cx);
    let terminals = terminals(term, window, accent)
        .grow(1.0)
        .h_full()
        .min_w(0.0)
        .on_layout(move |term: &mut Term, [x, y, width, height]| {
            if let Some(window) = term.window_mut(&area_key) {
                window.area = Rect::new(x, y, width, height);
                term.settle();
            }
        });
    let mut content = rune::row().key("content").w_full().grow(1.0).min_h(0.0);
    content = if window.has_sidebar {
        let card = rune::row().key("card").grow(1.0).min_w(0.0).h_full().pr(CARD.0).pb(CARD.0);
        content.child(sidebar::view(term, window, accent)).child(card.child(terminals.clip_rounded(CARD.1)))
    } else {
        content.child(rune::row().key("card").grow(1.0).min_w(0.0).h_full().child(terminals))
    };
    if let Some(jump) = &window.jump {
        content = content.child(jump::view(term, &key, jump));
    }
    if let Some(name) = &window.layout_name {
        content = content.child(layouts::view(term, &key, name));
    }
    content = content.children(command_box(term, window));
    let mut layer = Vec::new();
    sidebar::editor(term, &key, &mut layer);
    let view = rune::col()
        .w_full()
        .h_full()
        .fill(term.colors.chrome)
        .on_layout(move |term: &mut Term, [_, _, width, height]| {
            if let Some(window) = term.window_mut(&size_key) {
                window.size = (width, height);
            }
        })
        .child(title_bar)
        .child(content);
    rune_kit_core::root(view, layer)
}

/// The box for past commands or a template, which the overlay has too.
pub fn command_box(term: &Term, window: &Window) -> Option<El> {
    let recall = window.recall.as_ref().map(|recall| recall::view(term, &window.key, recall, window.area));
    recall.or_else(|| window.fill.as_ref().map(|fill| templates::view(term, &window.key, fill, window.area)))
}

/// The terminals of the selected tab.
pub fn terminals(term: &Term, window: &Window, accent: Color) -> El {
    let area = window.area;
    let mut view = el().key("terminals");
    let Some(tab) = window.selected_tab() else { return view };
    let (panes, dividers) = tab.layout(area);
    let is_split = panes.len() > 1;
    for (id, rect) in panes {
        view = view.child(terminal(term, window, tab, id, rect, is_split).absolute(rect.x - area.x, rect.y - area.y));
    }
    for (id, rect) in tab.layout(area).0 {
        let place = Rect { x: rect.x - area.x, y: rect.y - area.y, ..rect };
        view = view.children(reconnect::bar(term, id, place));
    }
    for divider in dividers {
        view = view.child(divider_view(term, tab.id, divider, area));
    }
    if let Some(Spot::Pane(pane, side)) = window.drop
        && tab.contains(pane)
    {
        let half = tab.rect(pane, area).half(side);
        let place = el().key("drop").absolute(half.x - area.x, half.y - area.y).size(half.width, half.height);
        view = view.child(place.fill(accent.alpha(0.3)).a11y_hidden());
    }
    let rect = tab.rect(tab.focused, area);
    let place = Rect { x: rect.x - area.x, y: rect.y - area.y, ..rect };
    view.children(find::bar(term, window, tab.focused, place))
}

fn terminal(term: &Term, window: &Window, tab: &Tab, id: PaneId, rect: Rect, is_split: bool) -> El {
    let pane = &term.panes[&id];
    let screen = pane::mouse_input(el(), id)
        .key("input")
        .size(rect.width, rect.height)
        .px(PADDING.0)
        .py(PADDING.1)
        .opacity(if is_split && tab.focused != id { 0.7 } else { 1.0 })
        .child(pane.view());
    let view = el().key(format!("pane-{id}")).size(rect.width, rect.height).fill(pane.background()).child(screen);
    let find = move |_: &Term, x: f32, y: f32| {
        let side = Rect::new(0.0, 0.0, rect.width, rect.height).nearest_side(x, y);
        Some(Spot::Pane(id, side))
    };
    drag::target(view.child(grip(term, tab, id, rect)), &window.key, find)
}

/// A grip at the top of a terminal that appears under the pointer. Dragging it moves the terminal.
fn grip(term: &Term, tab: &Tab, id: PaneId, rect: Rect) -> El {
    let bar = el().absolute(12.0, 4.0).size(GRIP.0 - 24.0, GRIP.1 - 8.0).radius(2.0);
    let grip = el()
        .key("grip")
        .absolute(((rect.width - GRIP.0) / 2.0).round(), 0.0)
        .size(GRIP.0, GRIP.1)
        .cursor(Cursor::Grab)
        .hover_group()
        .a11y_hidden()
        .on_press(move |term: &mut Term, _: &mut Tx| term.focus_pane(id))
        .drag_preview_label(term.panes[&id].session.name.clone())
        .child(bar.fill(term.colors.text.alpha(0.5)).group_opacity(0.0, 1.0));
    drag::source(grip, Dragged { tab: tab.id, pane: Some(id) })
}

fn divider_view(term: &Term, tab: TabId, divider: Divider, area: Rect) -> El {
    let Divider { path, rect, is_side_by_side } = divider;
    let reset_path = path.clone();
    let reach = DIVIDER_REACH;
    let (place, line) = if is_side_by_side {
        (Rect::new(rect.x - reach, rect.y, rect.width + 2.0 * reach, rect.height), el().absolute(reach, 0.0))
    } else {
        (Rect::new(rect.x, rect.y - reach, rect.width, rect.height + 2.0 * reach), el().absolute(0.0, reach))
    };
    el().key(format!("divider-{path:?}"))
        .absolute(place.x - area.x, place.y - area.y)
        .size(place.width, place.height)
        .cursor(if is_side_by_side { Cursor::ResizeEw } else { Cursor::ResizeNs })
        .on_drag(move |term: &mut Term, drag: &mut Drag, _| {
            if drag.phase == Phase::Move {
                term.move_divider(tab, &path, Some(drag.window_point().into()));
            }
        })
        .on_double_press(move |term: &mut Term, _: &mut Tx| term.move_divider(tab, &reset_path, None))
        .child(line.size(rect.width, rect.height).fill(term.colors.button))
}
