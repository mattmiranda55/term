//! What the menus and the keyboard shortcuts do.

use rune::{Key, KeyEvent, MenuItem, Tx};

use crate::app::Term;
use crate::overlay;
use crate::tabs::Direction;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    NewWindow,
    NewTab,
    Split(Direction),
    Close,
    Copy,
    Paste,
    SelectAll,
    Clear,
    Find,
    /// Toward older text when true.
    FindNext(bool),
    LargerText,
    SmallerText,
    NormalText,
    Minimize,
    PreviousTab,
    NextTab,
    Focus(Direction),
    /// Moves the tab out of its window.
    SendToOverlay,
    /// Counted from 0.
    Tab(usize),
    SaveLayout,
    /// Counted from 0.
    Layout(usize),
    Jump,
    /// Searches past commands and templates.
    Recall,
    Sidebar,
    Reconnect,
    /// Goes to the session that most needs the user.
    Waiting,
    Settings,
    Quit,
}

/// The command for a shortcut. `base` is what the key types with nothing else held.
///
/// On macOS shortcuts use Cmd. Elsewhere they use Ctrl+Shift, because Ctrl with a letter belongs to the shell, and
/// Alt takes the place that Shift and Option have on macOS.
pub fn find(event: &KeyEvent, base: Option<char>) -> Option<Command> {
    let mods = event.mods;
    let is_mac = cfg!(target_os = "macos");
    if is_mac && mods.logo && mods.ctrl && event.key == Key::Command('s') {
        return Some(Command::Sidebar);
    }
    let (is_held, shift, option) =
        if is_mac { (mods.logo && !mods.ctrl, mods.shift, mods.alt) } else { (mods.ctrl && mods.shift, mods.alt, mods.alt) };
    if !is_held {
        return None;
    }
    let letter = match &event.key {
        Key::Left if option => return Some(Command::Focus(Direction::Left)),
        Key::Right if option => return Some(Command::Focus(Direction::Right)),
        Key::Up if option => return Some(Command::Focus(Direction::Up)),
        Key::Down if option => return Some(Command::Focus(Direction::Down)),
        Key::Command(letter) => letter.to_ascii_lowercase(),
        _ => return None,
    };
    let number = base.or(Some(letter)).filter(|number| ('1'..='9').contains(number));
    let number = number.map(|number| number as usize - '1' as usize);
    match number {
        Some(number) if option => return Some(Command::Layout(number)),
        _ if is_mac && option => return None,
        _ => {}
    }
    // Shift can be held, because some keyboards need it for the plus sign.
    let types = |wanted: [char; 2]| wanted.contains(&letter) || base.is_some_and(|base| wanted.contains(&base));
    if types(['0', ')']) {
        return Some(Command::NormalText);
    }
    if types(['-', '_']) {
        return Some(Command::SmallerText);
    }
    if types(['=', '+']) {
        return Some(Command::LargerText);
    }
    // Outside macOS Shift is part of the shortcut, and turns the comma into something else.
    if !shift && types([',', '<']) {
        return Some(Command::Settings);
    }
    if let Some(number) = number {
        return Some(Command::Tab(number));
    }
    Some(match (letter, shift) {
        ('n', false) => Command::NewWindow,
        ('t', false) => Command::NewTab,
        ('d', false) => Command::Split(Direction::Right),
        ('d', true) => Command::Split(Direction::Down),
        ('w', false) => Command::Close,
        ('c', false) => Command::Copy,
        ('v', false) => Command::Paste,
        ('a', false) => Command::SelectAll,
        ('f', false) => Command::Find,
        ('g', false) => Command::FindNext(true),
        ('g', true) => Command::FindNext(false),
        ('k', false) => Command::Jump,
        ('k', true) => Command::Clear,
        // macOS hides the app with Cmd+H.
        ('h', _) if shift == is_mac => Command::Recall,
        ('s', true) => Command::SaveLayout,
        ('o', true) => Command::SendToOverlay,
        ('r', false) => Command::Reconnect,
        ('s', false) if !is_mac => Command::Sidebar,
        ('m', false) if is_mac => Command::Minimize,
        ('[' | '{', _) if shift || !is_mac => Command::PreviousTab,
        (']' | '}', _) if shift || !is_mac => Command::NextTab,
        ('q', false) if is_mac => Command::Quit,
        _ => return None,
    })
}

/// The commands that the macOS menu bar does not have on its own. Rune adds the standard Edit and Window items.
pub fn menu_items() -> Vec<MenuItem<Term>> {
    let item = |menu: &str, title: &str, keys: &str, command: Command| {
        let item = MenuItem::with_action(title, move |term: &mut Term, tx: &mut Tx| term.run_from_menu(command, tx));
        item.menu(menu).key_equivalent(keys.parse().unwrap()).keys_first()
    };
    let settings = MenuItem::with_action("Settings...", |term: &mut Term, tx: &mut Tx| term.show_settings(tx));
    vec![
        settings.key_equivalent("cmd+,".parse().unwrap()).keys_first(),
        MenuItem::with_action("Check for Updates...", |term: &mut Term, tx: &mut Tx| term.show_update(tx)),
        item("Shell", "New Window", "cmd+n", Command::NewWindow),
        item("Shell", "New Tab", "cmd+t", Command::NewTab),
        MenuItem::separator().menu("Shell"),
        item("Shell", "Split Right", "cmd+d", Command::Split(Direction::Right)),
        item("Shell", "Split Down", "cmd+shift+d", Command::Split(Direction::Down)),
        MenuItem::separator().menu("Shell"),
        item("Shell", "Save Tab as Layout...", "cmd+shift+s", Command::SaveLayout),
        MenuItem::separator().menu("Shell"),
        item("Shell", "Past Commands and Templates...", "cmd+shift+h", Command::Recall),
        item("Shell", "Reconnect", "cmd+r", Command::Reconnect),
        item("View", "Show or Hide Sidebar", "cmd+ctrl+s", Command::Sidebar),
        item("View", "Jump to...", "cmd+k", Command::Jump),
        MenuItem::separator().menu("View"),
        item("View", "Larger Text", "cmd+plus", Command::LargerText),
        item("View", "Smaller Text", "cmd+-", Command::SmallerText),
        item("View", "Normal Text Size", "cmd+0", Command::NormalText),
        item("Edit", "Clear", "cmd+shift+k", Command::Clear),
        item("Edit", "Find...", "cmd+f", Command::Find),
        item("Edit", "Find Next", "cmd+g", Command::FindNext(true)),
        item("Edit", "Find Previous", "cmd+shift+g", Command::FindNext(false)),
        item("Window", "Go to Waiting Session", overlay::WAITING_SHORTCUT, Command::Waiting),
        item("Window", "Send Tab to Overlay", "cmd+shift+o", Command::SendToOverlay),
        item("Window", "Show Previous Tab", "cmd+shift+[", Command::PreviousTab),
        item("Window", "Show Next Tab", "cmd+shift+]", Command::NextTab),
        item("Window", "Focus Split Left", "cmd+option+left", Command::Focus(Direction::Left)),
        item("Window", "Focus Split Right", "cmd+option+right", Command::Focus(Direction::Right)),
        item("Window", "Focus Split Above", "cmd+option+up", Command::Focus(Direction::Up)),
        item("Window", "Focus Split Below", "cmd+option+down", Command::Focus(Direction::Down)),
    ]
}
