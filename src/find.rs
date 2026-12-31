//! The bar that finds text in the terminal with the keyboard.

use rune::{Color, El, Icon, Key, KeyEvent, TextEdit, TextStyle, Tx, edit_access, el, icon, row, text};
use rune_kit_core::{Kit, TextInput};

use crate::app::Term;
use crate::icons;
use crate::search::Finder;
use crate::tabs::{PaneId, Rect};
use crate::window::Window;

const WIDTH: f32 = 330.0;
const MARGIN: f32 = 8.0;

pub struct Find {
    pub query: TextEdit,
    /// Clicking the terminal gives the keyboard back to it, and the bar stays.
    pub has_keyboard: bool,
}

impl Term {
    /// Opens the bar with the last text, all of it selected, so that typing replaces it.
    pub fn open_find(&mut self, key: &str, tx: &mut Tx) {
        let last = self.last_find.clone();
        let window = self.window_mut(key).unwrap();
        window.jump = None;
        window.layout_name = None;
        let mut query = window.find.take().map_or_else(|| TextEdit::new(&last), |find| find.query);
        (query.anchor, query.focus) = (0, query.text.len());
        window.find = Some(Find { query, has_keyboard: true });
        tx.focus_in("find", "input", false);
        self.settle();
    }

    pub fn close_find(&mut self, key: &str) {
        if let Some(find) = self.window_mut(key).and_then(|window| window.find.take()) {
            self.last_find.clone_from(&find.query.text);
        }
        self.settle();
    }

    /// Goes to the next older or newer match.
    pub fn find_next(&mut self, key: &str, is_older: bool, tx: &mut Tx) {
        if self.window(key).is_some_and(|window| window.find.is_none()) {
            self.open_find(key, tx);
        } else if let Some(pane) = self.focused_pane(key) {
            pane.find_next(is_older);
        }
    }

    /// Gives the keyboard back to a terminal that was clicked.
    pub fn leave_find(&mut self, pane: PaneId, tx: &mut Tx) {
        let key = self.window_of_pane(pane).map(|window| window.key.clone());
        if let Some(find) = key.and_then(|key| self.window_mut(&key)).and_then(|window| window.find.as_mut())
            && find.has_keyboard
        {
            find.has_keyboard = false;
            tx.blur();
        }
    }

    fn find_key(&mut self, key: &str, event: &KeyEvent, tx: &mut Tx) -> bool {
        match event.key {
            Key::Escape => self.close_find(key),
            Key::Enter => self.find_next(key, !event.mods.shift, tx),
            _ => return false,
        }
        true
    }
}

fn count(finder: &Finder) -> String {
    match finder.selected {
        Some(index) => format!("{} of {}", index + 1, finder.total),
        None if finder.total > 0 => finder.total.to_string(),
        None if finder.is_done => "No matches".to_string(),
        None => String::new(),
    }
}

/// The bar in the corner of a terminal. The rectangle is that terminal's place in the view around it.
pub fn bar(term: &Term, window: &Window, pane: PaneId, rect: Rect) -> Option<El> {
    let find = window.find.as_ref()?;
    let colors = &term.colors;
    let key = &window.key;
    let small = TextStyle::new(11.0, 400.0);
    let (field, focus_key, preview) = (key.clone(), key.clone(), key.clone());
    let input = TextInput::new(&find.query)
        .label("Find")
        .placeholder("Find")
        .plain()
        .text_style(TextStyle::new(13.0, 400.0))
        .height(26.0)
        .width(None)
        .on_edit(edit_access(move |term: &mut Term| {
            &mut term.window_mut(&field).unwrap().find.as_mut().unwrap().query
        }))
        .on_change(|term: &mut Term, _: &mut Tx| term.settle())
        .on_focus_change(move |term: &mut Term, is_focused, _: &mut Tx| {
            if let Some(find) = term.window_mut(&focus_key).and_then(|window| window.find.as_mut()) {
                find.has_keyboard = is_focused;
                term.settle();
            }
        })
        .on_key_preview(move |term: &mut Term, event: &KeyEvent, tx: &mut Tx| term.find_key(&preview, event, tx))
        .build(&Kit::neutral(colors.is_dark));
    let count = term.panes[&pane].finder().map_or(String::new(), count);
    let button = |id: &'static str, name: &'static str, symbol: &'static Icon, act: fn(&mut Term, &str, &mut Tx)| {
        let key = key.clone();
        el().key(id)
            .size(22.0, 22.0)
            .shrink_by(0.0)
            .center()
            .radius(5.0)
            .hover_fill(colors.row_hover)
            .label(name)
            .help(name)
            .on_press(move |term: &mut Term, tx: &mut Tx| act(term, &key, tx))
            .child(icon(symbol, 11.0).color(colors.secondary_text))
    };
    let width = WIDTH.min(rect.width - 2.0 * MARGIN);
    let bar = row()
        .key("find")
        .absolute(rect.right() - width - MARGIN, rect.y + MARGIN)
        .w(width)
        .h(34.0)
        .px(6.0)
        .gap(2.0)
        .items_center()
        .radius(9.0)
        .fill(colors.panel)
        .border(0.5, colors.button_hover)
        .shadow(4.0, 12.0, Color::srgb(0).alpha(0.3))
        // A press here must not reach the terminal below.
        .on_press(|_: &mut Term, _: &mut Tx| {})
        .child(el().grow(1.0).min_w(0.0).child(input))
        .child(text(count).key("count").font(small).color(colors.secondary_text).shrink_by(0.0).px(4.0))
        .child(button("find-older", "Older Match", &icons::UP, |term, key, tx| term.find_next(key, true, tx)))
        .child(button("find-newer", "Newer Match", &icons::DOWN, |term, key, tx| term.find_next(key, false, tx)))
        .child(button("find-close", "Close", &icons::CLOSE, |term, key, _| term.close_find(key)));
    Some(bar)
}
