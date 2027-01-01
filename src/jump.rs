//! The search box over the terminal. Type to filter, then use the arrow keys and Return.

use rune::{Color, El, Key, KeyEvent, ScrollSpec, TextEdit, TextStyle, Tx, col, edit_access, el, icon, row, text};
use rune_kit_core::{Kit, TextInput};

use crate::app::Term;
use crate::icons;
use crate::layouts;
use crate::machines::Connection;
use crate::tabs::PaneId;
use crate::theme::Colors;

const WIDTH: f32 = 420.0;
/// For commands, which are long.
const WIDE: f32 = 640.0;
const ROW: f32 = 32.0;
const SHOWN_ROWS: usize = 8;

pub struct Jump {
    query: TextEdit,
    /// Counted among the entries that match.
    index: usize,
    entries: Vec<Entry>,
}

#[derive(Clone, Debug)]
pub struct Entry {
    name: String,
    detail: String,
    place: String,
    /// None for a layout or a machine.
    color: Option<Color>,
    action: Action,
}

#[derive(Clone, Debug)]
enum Action {
    Go(PaneId),
    /// Counted from 0.
    Layout(usize),
    Connect(Connection),
}

impl Entry {
    fn matches(&self, words: &[String]) -> bool {
        let text = format!("{} {} {}", self.name, self.detail, self.place).to_lowercase();
        words.iter().all(|word| text.contains(word))
    }
}

impl Jump {
    fn matches(&self) -> Vec<&Entry> {
        let words: Vec<String> = self.query.text.to_lowercase().split_whitespace().map(str::to_string).collect();
        self.entries.iter().filter(|entry| entry.matches(&words)).collect()
    }
}

impl Term {
    pub fn toggle_jump(&mut self, key: &str, tx: &mut Tx) {
        if self.window(key).is_some_and(|window| window.jump.is_some()) {
            self.close_jump(key);
        } else {
            self.refresh_sessions();
            self.open_jump(key);
            tx.focus_in("jump", "input", false);
        }
    }

    pub fn open_jump(&mut self, key: &str) {
        let entries = self.jump_entries(key);
        if let Some(window) = self.window_mut(key) {
            window.close_boxes();
            window.jump = Some(Jump { query: TextEdit::new(""), index: 0, entries });
        }
        self.settle();
    }

    fn close_jump(&mut self, key: &str) {
        if let Some(window) = self.window_mut(key) {
            window.jump = None;
        }
        self.settle();
    }

    /// Sessions that need the user, then the ones in this window, then the rest, then layouts, then every machine.
    fn jump_entries(&self, key: &str) -> Vec<Entry> {
        let mut panes = self.waiting();
        let mut windows: Vec<_> = self.windows.iter().collect();
        windows.sort_by_key(|window| window.key != key);
        for pane in windows.into_iter().flat_map(|window| &window.tabs).flat_map(|tab| tab.panes()) {
            if !panes.contains(&pane) {
                panes.push(pane);
            }
        }
        let sessions = panes.into_iter().filter(|pane| self.windows.iter().any(|window| window.contains(*pane)));
        let sessions = sessions.map(|pane| {
            let session = &self.panes[&pane].session;
            Entry {
                name: session.name.clone(),
                detail: session.detail.clone(),
                place: session.target.as_ref().map_or(THIS_MACHINE.to_string(), |target| self.machines.name(target)),
                color: Some(session.color(&self.colors)),
                action: Action::Go(pane),
            }
        });
        let layouts = self.preferences.layouts.iter().enumerate().map(|(index, layout)| Entry {
            name: format!("Open {}", layout.name),
            detail: self.layout_places(&layout.tab),
            place: layouts::shortcut(index).unwrap_or_default(),
            color: None,
            action: Action::Layout(index),
        });
        let machines = self.machines.all.iter().flat_map(|machine| {
            machine.logins.iter().filter(|login| !login.is_hidden).map(|login| Entry {
                name: format!("Connect to {}", machine.name),
                detail: String::new(),
                place: login.label.clone(),
                color: None,
                action: Action::Connect(login.connection.clone()),
            })
        });
        sessions.chain(layouts).chain(machines).collect()
    }

    fn jump_key(&mut self, key: &str, event: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(jump) = self.window_mut(key).and_then(|window| window.jump.as_mut()) else { return false };
        let count = jump.matches().len();
        match event.key {
            Key::Escape => self.close_jump(key),
            Key::Enter => {
                if let Some(entry) = jump.matches().get(jump.index).copied().cloned() {
                    self.jump_to(key, entry, tx);
                }
            }
            Key::Down | Key::Up if count > 0 => {
                let step = if event.key == Key::Down { 1 } else { count - 1 };
                jump.index = (jump.index + step) % count;
                tx.scroll_into_view(format!("jump-{}", jump.index));
            }
            _ => return false,
        }
        true
    }

    fn jump_to(&mut self, key: &str, entry: Entry, tx: &mut Tx) {
        self.close_jump(key);
        match entry.action {
            Action::Go(pane) => self.show_pane(pane, tx),
            Action::Layout(index) => self.open_layout(key, index),
            Action::Connect(connection) => self.connect(key, connection, false),
        }
    }
}

pub const THIS_MACHINE: &str = if cfg!(target_os = "macos") { "This Mac" } else { "This PC" };

pub fn view(term: &Term, key: &str, jump: &Jump) -> El {
    let colors = &term.colors;
    let kit = Kit::neutral(colors.is_dark);
    let matches = jump.matches();
    let (window, field, cancel) = (key.to_string(), key.to_string(), key.to_string());
    let input = TextInput::new(&jump.query)
        .label("Jump to a session, layout or machine")
        .placeholder("Jump to a session, layout or machine")
        .plain()
        .text_style(TextStyle::new(14.0, 400.0))
        .height(32.0)
        .width(None)
        .on_edit(edit_access(move |term: &mut Term| {
            &mut term.window_mut(&field).unwrap().jump.as_mut().unwrap().query
        }))
        .on_change({
            let key = key.to_string();
            move |term: &mut Term, _: &mut Tx| {
                if let Some(jump) = term.window_mut(&key).and_then(|window| window.jump.as_mut()) {
                    jump.index = 0;
                }
            }
        })
        .on_key_preview(move |term: &mut Term, event: &KeyEvent, tx: &mut Tx| term.jump_key(&window, event, tx))
        .build(&kit);
    let list = if matches.is_empty() {
        let nothing = text("Nothing matches").font(TextStyle::new(12.0, 400.0)).color(colors.secondary_text);
        el().w_full().h(30.0).center().child(nothing)
    } else {
        let rows = matches.iter().enumerate().map(|(index, entry)| entry_row(term, key, index, entry, index == jump.index));
        col()
            .key("jump-list")
            .w_full()
            .h(matches.len().min(SHOWN_ROWS) as f32 * ROW)
            .scroll(ScrollSpec::default())
            .children(rows)
    };
    panel(colors, "jump", vec![input, list], move |term| term.close_jump(&cancel))
}

/// A panel near the top of the window. A press outside closes it.
pub fn panel(colors: &Colors, key: &'static str, parts: Vec<El>, close: impl Fn(&mut Term) + 'static) -> El {
    panel_of(WIDTH, colors, key, parts, close)
}

pub fn wide_panel(colors: &Colors, key: &'static str, parts: Vec<El>, close: impl Fn(&mut Term) + 'static) -> El {
    panel_of(WIDE, colors, key, parts, close)
}

fn panel_of(
    width: f32,
    colors: &Colors,
    key: &'static str,
    parts: Vec<El>,
    close: impl Fn(&mut Term) + 'static,
) -> El {
    let panel = col()
        .key(key)
        .w_full()
        .max_w(width)
        .padding(8.0)
        .gap(6.0)
        .radius(12.0)
        .fill(colors.panel)
        .border(0.5, colors.button_hover)
        .shadow(8.0, 18.0, Color::srgb(0).alpha(0.35))
        // A press in the box must not reach what closes it.
        .on_press(|_: &mut Term, _: &mut Tx| {})
        .children(parts);
    el().key(format!("{key}-back"))
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .on_press(move |term: &mut Term, _: &mut Tx| close(term))
        .child(row().w_full().padding(16.0).justify_center().items_start().child(panel))
}

fn entry_row(term: &Term, key: &str, index: usize, entry: &Entry, is_selected: bool) -> El {
    let colors = &term.colors;
    let small = TextStyle::new(11.0, 400.0);
    let marker = match (entry.color, &entry.action) {
        (Some(color), _) => el().size(6.0, 6.0).radius(3.0).fill(color),
        (None, Action::Layout(_)) => icon(&icons::LAYOUT, 11.0).color(colors.secondary_text),
        (None, _) => icon(&icons::CONNECT, 10.0).color(colors.secondary_text),
    };
    let words = |words: &str, font| text(words).font(font).color(colors.secondary_text).truncate_middle().min_w(0.0);
    let (hovered, pressed, chosen) = (key.to_string(), key.to_string(), entry.clone());
    let view = row()
        .key(format!("jump-{index}"))
        .w_full()
        .h(ROW)
        .shrink_by(0.0)
        .px(8.0)
        .gap(8.0)
        .items_center()
        .radius(7.0)
        .role("option")
        .label(format!("{} {} {}", entry.name, entry.detail, entry.place))
        .a11y_selected(is_selected)
        .on_pointer_move_local(move |term: &mut Term, _, _| {
            if let Some(jump) = term.window_mut(&hovered).and_then(|window| window.jump.as_mut()) {
                jump.index = index;
            }
        })
        .on_press(move |term: &mut Term, tx: &mut Tx| term.jump_to(&pressed, chosen.clone(), tx))
        .child(el().w(12.0).shrink_by(0.0).center().child(marker))
        .child(words(&entry.name, TextStyle::new(13.0, 400.0)).color(colors.text))
        .child(words(&entry.detail, small))
        .child(el().grow(1.0))
        .child(words(&entry.place, small));
    if is_selected { view.fill(colors.raised) } else { view }
}
