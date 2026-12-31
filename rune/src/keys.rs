use libghostty_vt::key::{Action, Key, Mods};
use rune::KeyEvent;

use crate::shell::{Press, Shell};

/// How a key went down or up.
#[derive(Clone, Copy)]
pub struct Stroke {
    pub action: Action,
    /// What the key types with nothing else held.
    pub base: Option<char>,
    /// Whether Option works as Alt, not as a way to type other letters.
    pub option_is_alt: bool,
}

/// The letter of an app shortcut, and whether its second form is meant: Cmd and Cmd+Shift on macOS,
/// Ctrl+Shift and Ctrl+Shift+Alt elsewhere, where Ctrl with a letter belongs to the shell.
pub fn shortcut(event: &KeyEvent) -> Option<(char, bool)> {
    let rune::Key::Command(letter) = event.key else { return None };
    let letter = letter.to_ascii_lowercase();
    if cfg!(target_os = "macos") {
        (event.mods.logo && !event.mods.ctrl && !event.mods.alt).then_some((letter, event.mods.shift))
    } else {
        (event.mods.ctrl && event.mods.shift).then_some((letter, event.mods.alt))
    }
}

pub fn mods(held: rune::Mods) -> Mods {
    let mut mods = Mods::empty();
    mods.set(Mods::SHIFT, held.shift);
    mods.set(Mods::ALT, held.alt);
    mods.set(Mods::CTRL, held.ctrl);
    mods.set(Mods::SUPER, held.logo);
    mods
}

/// Sends a key to the shell. Returns false for keys that a terminal has no use for.
pub fn send(shell: &mut Shell, event: &KeyEvent, stroke: Stroke) -> bool {
    use rune::Key as Pressed;

    let Stroke { action, base, option_is_alt } = stroke;
    let mods = mods(event.mods);
    let press = |key, text, unshifted| Press { action, key, mods, text, unshifted, option_is_alt };
    let key = match &event.key {
        // Off macOS, Ctrl with a letter arrives as a command.
        Pressed::Command(letter) if event.mods.ctrl && !event.mods.logo => {
            shell.key(press(character(*letter), None, Some(*letter)));
            return true;
        }
        Pressed::Text(text) if !event.mods.logo => {
            let unshifted = base.or_else(|| text.chars().next()).map(|c| c.to_ascii_lowercase());
            let key = unshifted.map_or(Key::Unidentified, character);
            let mut typed = (!event.mods.ctrl).then(|| text.clone());
            if event.mods.alt && option_is_alt {
                typed = unshifted.map(|letter| if event.mods.shift { shifted(letter) } else { letter }.to_string());
            }
            shell.key(press(key, typed.as_deref(), unshifted));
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
    shell.key(press(key, None, None));
    true
}

/// What Shift types on a US keyboard, the only kind where Option works as Alt.
fn shifted(letter: char) -> char {
    const PLAIN: &str = "`1234567890-=[]\\;',./";
    const SHIFTED: &str = "~!@#$%^&*()_+{}|:\"<>?";
    match PLAIN.find(letter) {
        Some(index) => SHIFTED.as_bytes()[index].into(),
        None => letter.to_ascii_uppercase(),
    }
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
