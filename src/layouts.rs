//! Tabs that the user saved, with their splits and folders, to open again with a shortcut.

use rune::{El, Key, KeyEvent, TextEdit, TextStyle, Tx, edit_access, text};
use rune_kit_core::{Kit, TextInput};

use crate::app::{OVERLAY, Term};
use crate::jump;
use crate::saved::{SavedLayout, SavedTab};
use crate::session::folder_name;
use crate::system;

/// Only the first nine have one.
pub fn shortcut(index: usize) -> Option<String> {
    let keys = if cfg!(target_os = "macos") { "⌥⌘" } else { "Ctrl+Shift+Alt+" };
    (index < 9).then(|| format!("{keys}{}", index + 1))
}

impl Term {
    /// Asks for a name for the selected tab's layout.
    pub fn name_layout(&mut self, key: &str, tx: &mut Tx) {
        let name = self.focused_pane(key).unwrap().session.name.clone();
        let mut name = TextEdit::new(&name);
        (name.anchor, name.focus) = (0, name.text.len());
        let window = self.window_mut(key).unwrap();
        window.jump = None;
        window.layout_name = Some(name);
        tx.focus_in("layout", "input", false);
        self.settle();
    }

    fn close_layout_name(&mut self, key: &str) {
        if let Some(window) = self.window_mut(key) {
            window.layout_name = None;
        }
        self.settle();
    }

    /// The place in the list for a layout with this name. An old one with the same name is replaced.
    fn layout_index(&self, name: &str) -> usize {
        let layouts = &self.preferences.layouts;
        layouts.iter().position(|layout| layout.name == name).unwrap_or(layouts.len())
    }

    fn save_layout(&mut self, key: &str) {
        let window = self.window(key).unwrap();
        let name = window.layout_name.as_ref().unwrap().text.trim().to_string();
        if name.is_empty() {
            system::beep();
            return;
        }
        let layout = SavedLayout { tab: self.save_tab(window.selected_tab().unwrap()), name };
        let index = self.layout_index(&layout.name);
        let layouts = &mut self.preferences.layouts;
        if index == layouts.len() { layouts.push(layout) } else { layouts[index] = layout }
        self.preferences.save();
        self.close_layout_name(key);
    }

    /// Opens a layout in a new tab. The overlay does not show splits, so from there it opens in a window.
    pub fn open_layout(&mut self, key: &str, index: usize) {
        let Some(layout) = self.preferences.layouts.get(index).cloned() else {
            system::beep();
            return;
        };
        let tab = self.restore_tab(&layout.tab);
        if key == OVERLAY {
            let position = self.next_position();
            self.open_window(tab, position, None);
        } else {
            let window = self.window_mut(key).unwrap();
            window.insert(tab, window.selected_index() + 1);
            self.settle();
        }
        self.follow_connection();
    }

    pub fn remove_layout(&mut self, index: usize) {
        let question = format!("Remove the layout \"{}\"?", self.preferences.layouts[index].name);
        if system::confirm(&question, "Tabs that are open stay open.", "Remove") {
            self.preferences.layouts.remove(index);
            self.preferences.save();
        }
    }

    /// The folder or machine of each terminal in a layout.
    pub fn layout_places(&self, tab: &SavedTab) -> String {
        let mut places = Vec::new();
        tab.root.map(&mut |place| {
            places.push(match (&place.target, &place.folder) {
                (Some(target), _) => self.machines.name(target),
                (None, Some(folder)) => folder_name(folder),
                (None, None) => folder_name(&std::env::home_dir().unwrap().to_string_lossy()),
            });
        });
        places.join(", ")
    }

    fn layout_key(&mut self, key: &str, event: &KeyEvent) -> bool {
        match event.key {
            Key::Escape => self.close_layout_name(key),
            Key::Enter => self.save_layout(key),
            _ => return false,
        }
        true
    }
}

/// The box that asks for the name.
pub fn view(term: &Term, key: &str, name: &TextEdit) -> El {
    let colors = &term.colors;
    let (field, preview, cancel) = (key.to_string(), key.to_string(), key.to_string());
    let input = TextInput::new(name)
        .label("Layout name")
        .placeholder("Layout name")
        .plain()
        .text_style(TextStyle::new(14.0, 400.0))
        .height(32.0)
        .width(None)
        .on_edit(edit_access(move |term: &mut Term| {
            term.window_mut(&field).unwrap().layout_name.as_mut().unwrap()
        }))
        .on_key_preview(move |term: &mut Term, event: &KeyEvent, _: &mut Tx| term.layout_key(&preview, event))
        .build(&Kit::neutral(colors.is_dark));
    let index = term.layout_index(name.text.trim());
    let replaces = index < term.preferences.layouts.len();
    let hint = match (replaces, shortcut(index)) {
        (true, _) => "Return replaces the layout with this name.".to_string(),
        (false, Some(keys)) => format!("Return saves this tab's splits and folders. {keys} opens them again."),
        (false, None) => "Return saves this tab's splits and folders. Jump to... opens them again.".to_string(),
    };
    let hint = text(hint).key("layout-hint").font(TextStyle::new(11.0, 400.0)).color(colors.secondary_text);
    jump::panel(colors, "layout", vec![input, hint.w_full().wrap().px(4.0).pb(2.0)], move |term| {
        term.close_layout_name(&cancel);
    })
}
