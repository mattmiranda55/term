//! The box that searches past commands and templates, and types the one that the user picks.

use rune::{Color, El, Key, KeyEvent, ScrollSpec, TextEdit, TextStyle, Tx, col, edit_access, el, icon, row, text};
use rune_kit_core::{Kit, TextInput};

use crate::app::Term;
use crate::icons;
use crate::jump;
use crate::pane;
use crate::tabs::Rect;
use crate::templates::one_line;

const ROW: f32 = 28.0;
/// Fewer fit in the overlay.
const SHOWN_ROWS: f32 = 10.0;
/// The parts of the box around the list.
const AROUND: f32 = 100.0;
const MOST_FOUND: usize = 200;

pub struct Recall {
    query: TextEdit,
    /// Counted among what was found.
    index: usize,
    found: Vec<Entry>,
    /// How many letters before the cursor the command replaces.
    replaces: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    Template { name: String, command: String },
    Past(String),
}

impl Entry {
    fn command(&self) -> &str {
        match self {
            Entry::Template { command, .. } | Entry::Past(command) => command,
        }
    }
}

impl Term {
    pub fn toggle_recall(&mut self, key: &str, tx: &mut Tx) {
        if self.window(key).is_some_and(|window| window.recall.is_some()) {
            self.close_recall(key);
        } else {
            self.history.refresh();
            self.open_recall(key);
            tx.focus_in("recall", "input", false);
        }
    }

    /// Starts with what is already typed at the prompt.
    pub fn open_recall(&mut self, key: &str) {
        let typed = self.focused_pane(key).and_then(|pane| pane.typed()).unwrap_or_default().to_string();
        let window = self.window_mut(key).unwrap();
        window.close_boxes();
        window.recall =
            Some(Recall { query: TextEdit::new(&typed), index: 0, found: Vec::new(), replaces: typed.chars().count() });
        self.search_recall(key);
        self.settle();
    }

    fn close_recall(&mut self, key: &str) {
        if let Some(window) = self.window_mut(key) {
            window.recall = None;
        }
        self.settle();
    }

    /// Templates first, then past commands from new to old. Each has every word that was typed.
    fn search_recall(&mut self, key: &str) {
        let Some(recall) = self.window(key).and_then(|window| window.recall.as_ref()) else { return };
        let words: Vec<String> = recall.query.text.to_lowercase().split_whitespace().map(str::to_string).collect();
        let matches = |text: &str| {
            let text = text.to_lowercase();
            words.iter().all(|word| text.contains(word))
        };
        let templates = self.preferences.templates.iter().enumerate();
        let templates = templates
            .filter(|(index, template)| template.problem(&self.preferences.templates[..*index]).is_none())
            .filter(|(_, template)| matches(&format!("{} {}", template.name, template.command)))
            .map(|(_, template)| Entry::Template { name: template.name.clone(), command: template.command.clone() });
        let past = self.history.commands.iter().filter(|command| matches(command)).cloned().map(Entry::Past);
        let found = templates.chain(past).take(MOST_FOUND).collect();
        let recall = self.window_mut(key).unwrap().recall.as_mut().unwrap();
        (recall.index, recall.found) = (0, found);
    }

    fn recall_key(&mut self, key: &str, event: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(recall) = self.window_mut(key).and_then(|window| window.recall.as_mut()) else { return false };
        let count = recall.found.len();
        let chosen = recall.found.get(recall.index).cloned();
        match (&event.key, chosen) {
            (Key::Escape, _) => self.close_recall(key),
            (Key::Enter, Some(entry)) => self.use_entry(key, &entry, tx),
            (Key::Tab, Some(Entry::Past(command))) => {
                self.close_recall(key);
                self.make_template(&command, tx);
            }
            (Key::Down | Key::Up, Some(_)) => {
                let step = if event.key == Key::Down { 1 } else { count - 1 };
                recall.index = (recall.index + step) % count;
                tx.scroll_into_view(format!("recall-{}", recall.index));
            }
            (Key::Enter | Key::Tab, _) => {}
            _ => return false,
        }
        true
    }

    fn use_entry(&mut self, key: &str, entry: &Entry, tx: &mut Tx) {
        let Some(recall) = self.window_mut(key).and_then(|window| window.recall.take()) else { return };
        self.settle();
        match entry {
            Entry::Template { command, .. } => self.open_template(key, command, recall.replaces, tx),
            Entry::Past(command) => self.focused_pane(key).unwrap().type_command(recall.replaces, command),
        }
    }
}

/// The box, over terminals that take up this much room.
pub fn view(term: &Term, key: &str, recall: &Recall, area: Rect) -> El {
    let colors = &term.colors;
    let kit = Kit::neutral(colors.is_dark);
    let small = TextStyle::new(11.0, 400.0);
    let (window, field, changed, cancel) = (key.to_string(), key.to_string(), key.to_string(), key.to_string());
    let input = TextInput::new(&recall.query)
        .label("Search past commands and templates")
        .placeholder("Search past commands and templates")
        .plain()
        .text_style(TextStyle::new(14.0, 400.0))
        .height(32.0)
        .width(None)
        .on_edit(edit_access(move |term: &mut Term| {
            &mut term.window_mut(&field).unwrap().recall.as_mut().unwrap().query
        }))
        .on_change(move |term: &mut Term, _: &mut Tx| term.search_recall(&changed))
        .on_key_preview(move |term: &mut Term, event: &KeyEvent, tx: &mut Tx| term.recall_key(&window, event, tx))
        .build(&kit);
    let list = if recall.found.is_empty() {
        let nothing = if term.history.commands.is_empty() { "No past commands found" } else { "Nothing matches" };
        let nothing = text(nothing).font(TextStyle::new(12.0, 400.0)).color(colors.secondary_text);
        el().w_full().h(30.0).center().child(nothing)
    } else {
        let fits = ((area.height - AROUND) / ROW).floor().clamp(2.0, SHOWN_ROWS);
        let rows = recall.found.iter().enumerate();
        col()
            .key("recall-list")
            .w_full()
            .h(fits.min(recall.found.len() as f32) * ROW)
            .scroll(ScrollSpec::default())
            .children(rows.map(|(index, entry)| entry_row(term, key, index, entry, index == recall.index)))
    };
    let hint = match recall.found.get(recall.index) {
        Some(Entry::Template { .. }) => "Return opens the template.",
        Some(Entry::Past(_)) => "Return types it, without running it. Tab makes it a template.",
        None => "Past commands come from zsh, bash and PowerShell on this computer.",
    };
    let hint = text(hint).key("recall-hint").font(small).color(colors.secondary_text).px(4.0).pb(2.0);
    jump::wide_panel(colors, "recall", vec![input, list, hint], move |term| term.close_recall(&cancel))
}

fn entry_row(term: &Term, key: &str, index: usize, entry: &Entry, is_selected: bool) -> El {
    let colors = &term.colors;
    let fixed = pane::fixed_font(&term.preferences.look, 12.0);
    let words = |words: String, color: Color| text(words).font(fixed).color(color);
    let (marker, name) = match entry {
        Entry::Template { name, .. } => {
            let marker = icon(&icons::TEMPLATE, 11.0).color(colors.secondary_text);
            (Some(marker), Some(words(name.clone(), colors.text).shrink_by(0.0)))
        }
        Entry::Past(_) => (None, None),
    };
    let color = if name.is_some() { colors.secondary_text } else { colors.text };
    let (hovered, pressed, chosen) = (key.to_string(), key.to_string(), entry.clone());
    let view = row()
        .key(format!("recall-{index}"))
        .w_full()
        .h(ROW)
        .shrink_by(0.0)
        .px(8.0)
        .gap(8.0)
        .items_center()
        .radius(7.0)
        .role("option")
        .label(entry.command())
        .a11y_selected(is_selected)
        .on_pointer_move_local(move |term: &mut Term, _, _| {
            if let Some(recall) = term.window_mut(&hovered).and_then(|window| window.recall.as_mut()) {
                recall.index = index;
            }
        })
        .on_press(move |term: &mut Term, tx: &mut Tx| term.use_entry(&pressed, &chosen, tx))
        .children(marker)
        .children(name)
        .child(words(one_line(entry.command()), color).truncate_middle().min_w(0.0));
    if is_selected { view.fill(colors.raised) } else { view }
}

#[cfg(test)]
impl Recall {
    pub fn found(&self) -> Vec<&str> {
        self.found.iter().map(Entry::command).collect()
    }
}
