//! Commands with blanks. Typing a template's short name and Tab opens it, and the blanks are filled in a small box.

use rune::{El, Key, KeyEvent, ScrollSpec, Span, TextEdit, TextStyle, Tx, col, edit_access, el, rich, row, text};
use rune_kit_core::{Kit, TextInput};

use crate::app::Term;
use crate::jump;
use crate::pane;
use crate::tabs::Rect;

/// The height of a blank's field.
const FIELD: f32 = 30.0;
/// The parts of the box around the fields.
const AROUND: f32 = 110.0;
/// A blank offers this many values from the history.
const EARLIER: usize = 20;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Template {
    /// What the user types to get it.
    pub name: String,
    pub command: String,
}

impl Template {
    /// Why it cannot be used. `others` are the templates before it in the list.
    pub fn problem(&self, others: &[Template]) -> Option<&'static str> {
        if self.name.is_empty() || self.command.trim().is_empty() {
            Some("A template needs a short name and a command.")
        } else if self.name.contains(char::is_whitespace) {
            Some("The short name cannot have spaces.")
        } else if others.iter().any(|other| other.name == self.name) {
            Some("Another template already has this short name.")
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    Text(String),
    /// Counted from 0. The same name again is the same blank.
    Blank(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Blank {
    pub name: String,
    pub standard: String,
}

/// A command split at its blanks, such as `git checkout {{branch=main}}`.
#[derive(Clone, Debug, PartialEq)]
pub struct Parts {
    pub pieces: Vec<Piece>,
    pub blanks: Vec<Blank>,
}

impl Parts {
    pub fn new(command: &str) -> Parts {
        let mut parts = Parts { pieces: Vec::new(), blanks: Vec::new() };
        let mut words = String::new();
        let mut rest = command;
        while let Some(letter) = rest.chars().next() {
            let found = rest.strip_prefix("{{").and_then(|rest| rest.split_once("}}"));
            let Some((blank, after)) = found.and_then(|(inside, after)| Some((blank(inside)?, after))) else {
                words.push(letter);
                rest = &rest[letter.len_utf8()..];
                continue;
            };
            if !words.is_empty() {
                parts.pieces.push(Piece::Text(std::mem::take(&mut words)));
            }
            let index = parts.blanks.iter().position(|known| known.name == blank.name).unwrap_or_else(|| {
                parts.blanks.push(blank);
                parts.blanks.len() - 1
            });
            parts.pieces.push(Piece::Blank(index));
            rest = after;
        }
        if !words.is_empty() {
            parts.pieces.push(Piece::Text(words));
        }
        parts
    }

    pub fn fill(&self, values: &[&str]) -> String {
        let pieces = self.pieces.iter().map(|piece| match piece {
            Piece::Text(words) => words,
            Piece::Blank(index) => values[*index],
        });
        pieces.collect()
    }

    /// What the blanks were in a command that looks like this template.
    pub fn values_in(&self, command: &str) -> Option<Vec<String>> {
        let mut values: Vec<Option<&str>> = vec![None; self.blanks.len()];
        let mut rest = command;
        let mut set = |index: usize, value| {
            let is_new = values[index].is_none_or(|known| known == value);
            values[index] = Some(value);
            (is_new && !str::is_empty(value)).then_some(())
        };
        let mut open = None;
        for piece in &self.pieces {
            match (piece, open.take()) {
                (Piece::Text(words), None) => rest = rest.strip_prefix(words.as_str())?,
                (Piece::Text(words), Some(index)) => {
                    let (value, after) = rest.split_once(words.as_str())?;
                    set(index, value)?;
                    rest = after;
                }
                (Piece::Blank(index), None) => open = Some(*index),
                // Nothing tells where one ends and the next starts.
                (Piece::Blank(_), Some(_)) => return None,
            }
        }
        if let Some(index) = open {
            set(index, rest)?;
        } else if !rest.is_empty() {
            return None;
        }
        values.into_iter().map(|value| value.map(str::to_string)).collect()
    }
}

/// Programs such as Docker have their own braces, like `{{.Names}}`, and those stay as they are.
fn blank(inside: &str) -> Option<Blank> {
    let (name, standard) = inside.split_once('=').unwrap_or((inside, ""));
    let name = name.trim();
    let is_name = name.starts_with(char::is_alphabetic)
        && name.chars().all(|letter| letter.is_alphanumeric() || [' ', '-', '_'].contains(&letter));
    is_name.then(|| Blank { name: name.to_string(), standard: standard.to_string() })
}

/// The box that fills in a template.
pub struct Fill {
    parts: Parts,
    values: Vec<TextEdit>,
    /// The values that each blank had in the history, newest first.
    earlier: Vec<Vec<String>>,
    /// How many letters before the cursor the command replaces.
    replaces: usize,
}

impl Term {
    /// Opens the template whose short name was just typed. Returns false when there is none.
    pub fn expand(&mut self, key: &str, tx: &mut Tx) -> bool {
        let Some(typed) = self.focused_pane(key).and_then(|pane| pane.typed()).map(str::to_string) else { return false };
        let templates = &self.preferences.templates;
        let Some(template) = templates.iter().find(|template| template.name == typed) else { return false };
        if template.command.trim().is_empty() {
            return false;
        }
        self.open_template(key, &template.command.clone(), typed.chars().count(), tx);
        true
    }

    /// Asks for the blanks, or types the command right away when it has none.
    pub fn open_template(&mut self, key: &str, command: &str, replaces: usize, tx: &mut Tx) {
        let parts = Parts::new(command);
        if parts.blanks.is_empty() {
            self.focused_pane(key).unwrap().type_command(replaces, command);
            return;
        }
        self.history.refresh();
        self.open_fill(key, parts, replaces);
        tx.focus_in("blank-0", "input", false);
    }

    #[cfg(debug_assertions)]
    pub fn show_template(&mut self, key: &str, index: usize) {
        self.open_fill(key, Parts::new(&self.preferences.templates[index].command), 0);
    }

    fn open_fill(&mut self, key: &str, parts: Parts, replaces: usize) {
        let mut earlier = vec![Vec::new(); parts.blanks.len()];
        for values in self.history.commands.iter().filter_map(|command| parts.values_in(command)) {
            for (known, value) in earlier.iter_mut().zip(values) {
                if known.len() < EARLIER && !known.contains(&value) {
                    known.push(value);
                }
            }
        }
        let values = parts.blanks.iter().map(|blank| selected(&blank.standard)).collect();
        let window = self.window_mut(key).unwrap();
        window.close_boxes();
        window.fill = Some(Fill { parts, values, earlier, replaces });
        self.settle();
    }

    fn close_fill(&mut self, key: &str) {
        if let Some(window) = self.window_mut(key) {
            window.fill = None;
        }
        self.settle();
    }

    fn fill_key(&mut self, key: &str, index: usize, event: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(fill) = self.window_mut(key).and_then(|window| window.fill.as_mut()) else { return false };
        let count = fill.values.len();
        let mut go_to = |index: usize| {
            tx.scroll_into_view(format!("blank-{index}"));
            tx.focus_in(format!("blank-{index}"), "input", false);
        };
        match event.key {
            Key::Escape => self.close_fill(key),
            Key::Tab => go_to((index + if event.mods.shift { count - 1 } else { 1 }) % count),
            Key::Enter => match (index + 1..count).find(|next| fill.values[*next].text.is_empty()) {
                Some(empty) => go_to(empty),
                None => {
                    let values: Vec<&str> = fill.values.iter().map(|value| value.text.as_str()).collect();
                    let (command, replaces) = (fill.parts.fill(&values), fill.replaces);
                    self.close_fill(key);
                    self.focused_pane(key).unwrap().type_command(replaces, &command);
                }
            },
            Key::Up | Key::Down => {
                let (earlier, value) = (&fill.earlier[index], &mut fill.values[index]);
                let now = earlier.iter().position(|known| *known == value.text);
                let next = match (now, event.key == Key::Up) {
                    (None, true) => Some(0),
                    (Some(now), true) => Some((now + 1).min(earlier.len() - 1)),
                    (now, false) => now.and_then(|now| now.checked_sub(1)),
                };
                if let Some(next) = next.and_then(|next| earlier.get(next)) {
                    // A new one would lose the keyboard.
                    value.replace_text(next);
                    (value.anchor, value.focus) = (0, value.text.len());
                }
            }
            _ => return false,
        }
        true
    }
}

/// All of it is selected, so that typing replaces it.
pub fn selected(words: &str) -> TextEdit {
    let mut edit = TextEdit::new(words);
    (edit.anchor, edit.focus) = (0, edit.text.len());
    edit
}

/// The box, over terminals that take up this much room.
pub fn view(term: &Term, key: &str, fill: &Fill, area: Rect) -> El {
    let colors = &term.colors;
    let kit = Kit::neutral(colors.is_dark);
    let small = TextStyle::new(11.0, 400.0);
    let fixed = pane::fixed_font(&term.preferences.look, 13.0);
    let (mut command, mut spans) = (String::new(), Vec::new());
    for piece in &fill.parts.pieces {
        let start = command.len();
        let color = match piece {
            Piece::Text(plain) => {
                command.push_str(&one_line(plain));
                colors.secondary_text
            }
            Piece::Blank(index) if fill.values[*index].text.is_empty() => {
                command.push_str(&format!("‹{}›", fill.parts.blanks[*index].name));
                colors.attention
            }
            Piece::Blank(index) => {
                command.push_str(&fill.values[*index].text);
                colors.text
            }
        };
        spans.push(Span::new(start, command.len()).color(color));
    }
    let command = rich(command, spans).key("fill-command").font(fixed).w_full().px(4.0).pt(4.0);
    let fields = fill.parts.blanks.iter().enumerate().map(|(index, blank)| {
        let (field, preview) = (key.to_string(), key.to_string());
        let hint = fill.earlier[index].first().map_or("", String::as_str);
        let input = TextInput::new(&fill.values[index])
            .label(blank.name.clone())
            .placeholder(hint)
            .plain()
            .text_style(fixed)
            .height(FIELD)
            .width(None)
            .on_edit(edit_access(move |term: &mut Term| {
                &mut term.window_mut(&field).unwrap().fill.as_mut().unwrap().values[index]
            }))
            .on_key_preview(move |term: &mut Term, event: &KeyEvent, tx: &mut Tx| term.fill_key(&preview, index, event, tx))
            .build(&kit);
        let name = text(blank.name.clone()).font(TextStyle::new(12.0, 400.0)).color(colors.secondary_text).truncate();
        row()
            .key(format!("blank-{index}"))
            .w_full()
            .h(FIELD)
            .shrink_by(0.0)
            .gap(8.0)
            .items_center()
            .radius(7.0)
            .fill(colors.raised)
            .child(el().w(90.0).pl(8.0).shrink_by(0.0).child(name))
            .child(el().grow(1.0).min_w(0.0).child(input))
    });
    let has_earlier = fill.earlier.iter().any(|values| !values.is_empty());
    let hint = if has_earlier {
        "Return types it, Tab goes on, and Up brings back earlier values."
    } else {
        "Return types it, and Tab goes on."
    };
    let hint = text(hint).key("fill-hint").font(small).color(colors.secondary_text).w_full().wrap().px(4.0).pb(2.0);
    let height = (fill.values.len() as f32 * (FIELD + 4.0) - 4.0).min((area.height - AROUND).max(FIELD));
    let fields = col().key("fill-fields").w_full().h(height).scroll(ScrollSpec::default()).gap(4.0).children(fields);
    let cancel = key.to_string();
    jump::panel(colors, "fill", vec![command, fields, hint], move |term| term.close_fill(&cancel))
}

/// A command of several lines, as one.
pub fn one_line(command: &str) -> String {
    command.replace('\n', " ↵ ")
}

#[cfg(test)]
impl Fill {
    pub fn shown(&self) -> Vec<&str> {
        self.values.iter().map(|value| value.text.as_str()).collect()
    }
}
