//! The whole app with its windows, but nothing on the real screen and no real shells.

use std::cell::RefCell;
use std::sync::mpsc::{Receiver, channel};

use rune::{Env, Key, KeyEvent, Mods, PresentedOutcome, Runtime};

use crate::app::{OVERLAY, Term, app};
use crate::overlay;
use crate::shell::{Shell, Style};
use crate::window::Window;

thread_local! {
    /// What was typed into each shell, in the order they started. None outside these tests.
    static TYPED: RefCell<Option<Vec<Receiver<Vec<u8>>>>> = const { RefCell::new(None) };
}

pub fn fake_shell((columns, rows): (u16, u16), style: Style) -> Option<Shell> {
    TYPED.with_borrow_mut(|typed| {
        let (input, sent) = channel();
        typed.as_mut()?.push(sent);
        Some(Shell::screen(columns, rows, style, input))
    })
}

pub fn use_fake_shells() {
    TYPED.set(Some(Vec::new()));
}

/// Draws the next frame, and says that it is on the screen.
fn draw(window: &mut Runtime<Term>) {
    window.frame(1.0 / 60.0);
    for waiting in window.core_mut().take_after_presented() {
        window.core_mut().answer_after_presented(waiting, PresentedOutcome::Presented(None));
    }
}

pub const COMMAND: Mods = if cfg!(target_os = "macos") {
    Mods { shift: false, cmd: true, alt: false, ctrl: false, logo: true }
} else {
    Mods { shift: true, cmd: true, alt: false, ctrl: true, logo: false }
};

pub struct Desk {
    pub runtime: Runtime<Term>,
    /// The window that input goes to.
    pub key: String,
}

impl Desk {
    /// One open window with one tab.
    pub fn new() -> Desk {
        use_fake_shells();
        Desk::with_real_shells()
    }

    pub fn with_real_shells() -> Desk {
        let mut runtime = app().headless_runtime(overlay::SIZE, Env { system_dark: true, scale: 2.0 });
        runtime.update(|term, _| term.new_window());
        let mut desk = Desk { runtime, key: String::new() };
        desk.go_to(0);
        desk
    }

    /// Sends input to another window from now on.
    pub fn go_to(&mut self, index: usize) {
        if self.runtime.shared_window_keys().contains(&self.key.as_str()) {
            self.with(|window| window.window_focus(false));
        }
        self.key = self.runtime.state.windows[index].key.clone();
        self.with(|window| window.window_focus(true));
        self.draw();
        self.draw();
    }

    pub fn with<R>(&mut self, act: impl FnOnce(&mut Runtime<Term>) -> R) -> R {
        if self.key == OVERLAY { act(&mut self.runtime) } else { self.runtime.with_window(&self.key, act).unwrap() }
    }

    pub fn draw(&mut self) {
        draw(&mut self.runtime);
        for window in self.runtime.shared_window_keys().into_iter().map(str::to_string).collect::<Vec<_>>() {
            self.runtime.with_window(&window, draw);
        }
    }

    /// Lets every movement finish.
    pub fn settle(&mut self) {
        for _ in 0..60 {
            self.draw();
        }
    }

    pub fn window(&self) -> &Window {
        self.runtime.state.window(&self.key).unwrap()
    }

    /// Presses a shortcut: Cmd on macOS, Ctrl+Shift elsewhere.
    pub fn command(&mut self, letter: char, shift: bool) {
        self.press(Key::Command(letter), shift, false);
    }

    pub fn press(&mut self, key: Key, shift: bool, option: bool) {
        let mut mods = COMMAND;
        if cfg!(target_os = "macos") {
            (mods.shift, mods.alt) = (shift, option);
        } else {
            mods.alt = shift || option;
        }
        self.with(|window| window.key(KeyEvent { key, mods }));
        self.draw();
        self.draw();
    }

    pub fn type_text(&mut self, text: &str) {
        for letter in text.chars() {
            let event = KeyEvent { key: Key::Text(letter.to_string()), mods: Mods::default() };
            self.with(|window| window.key(event));
        }
        self.draw();
    }

    /// The middle of something in the window.
    pub fn find(&mut self, key: &str) -> (f32, f32) {
        self.with(|window| window.find(key)).unwrap_or_else(|| panic!("{key} is not in the window"))
    }

    pub fn has(&mut self, key: &str) -> bool {
        self.with(|window| window.find(key).is_some())
    }

    pub fn click(&mut self, (x, y): (f32, f32)) {
        self.with(|window| {
            window.pointer_down(x, y);
            window.pointer_up(x, y);
        });
        self.draw();
        self.draw();
    }

    pub fn click_on(&mut self, key: &str) {
        let at = self.find(key);
        self.click(at);
    }

    /// Presses, moves in two steps and holds.
    pub fn start_drag(&mut self, from: (f32, f32), to: (f32, f32)) {
        self.with(|window| window.pointer_down(from.0, from.1));
        self.draw();
        self.with(|window| window.pointer_move((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0));
        self.draw();
        self.with(|window| window.pointer_move(to.0, to.1));
        self.draw();
        self.with(|window| window.pointer_move(to.0 + 0.5, to.1));
        self.draw();
    }

    pub fn drag(&mut self, from: (f32, f32), to: (f32, f32)) {
        self.start_drag(from, to);
        self.with(|window| window.pointer_up(to.0, to.1));
        self.draw();
        self.draw();
    }

    /// What was typed into the shell that started as number `index`, since the last call.
    pub fn typed(&self, index: usize) -> String {
        TYPED.with_borrow(|typed| {
            let bytes = typed.as_ref().unwrap()[index].try_iter().flatten().collect();
            String::from_utf8(bytes).unwrap()
        })
    }
}
