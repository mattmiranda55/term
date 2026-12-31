use libghostty_vt::key::{Key, Mods};
use rune::KeyEvent;

use crate::shell::Shell;

/// Sends a key press to the shell. Returns false for keys that a terminal has no use for.
pub fn send(shell: &mut Shell, event: &KeyEvent, base: Option<char>) -> bool {
    use rune::Key as Pressed;

    let mut mods = Mods::empty();
    mods.set(Mods::SHIFT, event.mods.shift);
    mods.set(Mods::ALT, event.mods.alt);
    mods.set(Mods::CTRL, event.mods.ctrl);
    mods.set(Mods::SUPER, event.mods.logo);

    let key = match &event.key {
        // Off macOS, Ctrl with a letter arrives as a command.
        Pressed::Command(letter) if event.mods.ctrl && !event.mods.logo => {
            shell.key(character(*letter), mods, None, Some(*letter));
            return true;
        }
        Pressed::Text(text) if !event.mods.logo => {
            let unshifted = base.or_else(|| text.chars().next()).map(|c| c.to_ascii_lowercase());
            let typed = (!event.mods.ctrl).then_some(text.as_str());
            shell.key(unshifted.map_or(Key::Unidentified, character), mods, typed, unshifted);
            return true;
        }
        Pressed::Enter => Key::Enter,
        Pressed::Backspace => Key::Backspace,
        Pressed::Delete => Key::Delete,
        Pressed::Left => Key::ArrowLeft,
        Pressed::Right => Key::ArrowRight,
        Pressed::Up => Key::ArrowUp,
        Pressed::Down => Key::ArrowDown,
        Pressed::Home => Key::Home,
        Pressed::End => Key::End,
        Pressed::PageUp => Key::PageUp,
        Pressed::PageDown => Key::PageDown,
        Pressed::Escape => Key::Escape,
        Pressed::Tab => Key::Tab,
        Pressed::Function(number @ 1..=12) => FUNCTION_KEYS[usize::from(*number) - 1],
        _ => return false,
    };
    shell.key(key, mods, None, None);
    true
}

const FUNCTION_KEYS: [Key; 12] = [
    Key::F1, Key::F2, Key::F3, Key::F4, Key::F5, Key::F6, Key::F7, Key::F8, Key::F9, Key::F10, Key::F11, Key::F12,
];

fn character(typed: char) -> Key {
    const LETTERS: [Key; 26] = [
        Key::A, Key::B, Key::C, Key::D, Key::E, Key::F, Key::G, Key::H, Key::I, Key::J, Key::K, Key::L, Key::M,
        Key::N, Key::O, Key::P, Key::Q, Key::R, Key::S, Key::T, Key::U, Key::V, Key::W, Key::X, Key::Y, Key::Z,
    ];
    const DIGITS: [Key; 10] = [
        Key::Digit0, Key::Digit1, Key::Digit2, Key::Digit3, Key::Digit4, Key::Digit5, Key::Digit6, Key::Digit7,
        Key::Digit8, Key::Digit9,
    ];
    match typed {
        'a'..='z' => LETTERS[typed as usize - 'a' as usize],
        '0'..='9' => DIGITS[typed as usize - '0' as usize],
        ' ' => Key::Space,
        '`' => Key::Backquote,
        '\\' => Key::Backslash,
        '[' => Key::BracketLeft,
        ']' => Key::BracketRight,
        ',' => Key::Comma,
        '=' => Key::Equal,
        '-' => Key::Minus,
        '.' => Key::Period,
        '\'' => Key::Quote,
        ';' => Key::Semicolon,
        '/' => Key::Slash,
        _ => Key::Unidentified,
    }
}
