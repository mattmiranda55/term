//! Mouse, clipboard and input methods, through the app's own window.

use std::sync::mpsc::{Receiver, channel};

use rune::{ClipboardContent, Env, Ime, Key, KeyEvent, Mods, PhysicalInput, PointerButton, Runtime, WheelEvent};

use crate::pane::PADDING;
use crate::shell::{News, ProgramStatus, Shell, State};
use crate::system::tests::{answer_with, asked};
use crate::window::{self, Window};

struct Screen {
    runtime: Runtime<Window>,
    sent: Receiver<Vec<u8>>,
    seconds: f64,
}

impl Screen {
    fn showing(text: &str) -> Screen {
        let (input, sent) = channel();
        let mut runtime = window::app().headless_runtime(window::SIZE, Env { system_dark: true, scale: 2.0 });
        let text = text.to_string();
        runtime.update(move |window, _| {
            let (columns, rows) = window.pane.size();
            let mut shell = Shell::screen(columns, rows, window.pane.style, input);
            shell.write_to_screen(text.as_bytes());
            shell.update_rows();
            window.pane.shell = Some(shell);
        });
        let mut screen = Screen { runtime, sent, seconds: 0.0 };
        screen.draw();
        screen
    }

    fn draw(&mut self) {
        self.runtime.frame(self.seconds);
        self.seconds += 1.0 / 60.0;
    }

    /// The middle of a character, in the window.
    fn at(&self, column: u16, row: u16) -> (f32, f32) {
        let (width, height) = self.runtime.state.pane.style.cell;
        (PADDING.0 + (f32::from(column) + 0.5) * width, window::TITLE_BAR + PADDING.1 + (f32::from(row) + 0.5) * height)
    }

    fn drag(&mut self, from: (u16, u16), to: (u16, u16)) {
        let ((x, y), (to_x, to_y)) = (self.at(from.0, from.1), self.at(to.0, to.1));
        self.runtime.pointer_down(x - 3.0, y);
        self.draw();
        self.runtime.pointer_move(to_x + 3.0, to_y);
        self.draw();
        self.runtime.pointer_up(to_x + 3.0, to_y);
        self.draw();
    }

    fn click(&mut self, column: u16, row: u16) {
        let (x, y) = self.at(column, row);
        self.runtime.pointer_down(x, y);
        self.runtime.pointer_up(x, y);
        self.draw();
    }

    fn hold(&mut self, mods: Mods) {
        self.runtime.physical_input(PhysicalInput::Modifiers(mods));
    }

    fn command(&mut self, letter: char, shift: bool) {
        let mut mods = Mods { cmd: true, shift, ..Mods::default() };
        if cfg!(target_os = "macos") {
            mods.logo = true;
        } else {
            (mods.ctrl, mods.shift, mods.alt) = (true, true, shift);
        }
        self.runtime.key(KeyEvent { key: Key::Command(letter), mods });
        self.draw();
    }

    fn paste(&mut self, text: &str) {
        self.command('v', false);
        let requests = self.runtime.take_clipboard_read_requests();
        self.runtime.complete_clipboard_read(requests[0].id, ClipboardContent::new(text));
        self.draw();
    }

    fn copied(&mut self) -> Option<String> {
        self.runtime.take_copy_request().map(|copy| copy.content().text().to_string())
    }

    fn sent(&self) -> String {
        String::from_utf8(self.sent.try_iter().flatten().collect()).unwrap()
    }

    fn shell(&mut self) -> &mut Shell {
        self.runtime.state.pane.shell.as_mut().unwrap()
    }
}

const COMMAND: Mods = if cfg!(target_os = "macos") {
    Mods { shift: false, cmd: true, alt: false, ctrl: false, logo: true }
} else {
    Mods { shift: false, cmd: true, alt: false, ctrl: true, logo: false }
};

#[test]
fn dragging_selects_and_copies() {
    let mut screen = Screen::showing("hello world\r\nsecond line");
    screen.drag((6, 0), (5, 1));
    assert_eq!(screen.copied().as_deref(), Some("world\nsecond"));
    assert!(screen.shell().rows[0].fill_count() > 0);
    screen.click(0, 3);
    assert_eq!(screen.shell().selected_text(), None);
    assert_eq!(screen.shell().rows[0].fill_count(), 0);
}

#[test]
fn a_second_press_selects_a_word_and_a_third_a_line() {
    let mut screen = Screen::showing("hello brave world");
    screen.click(8, 0);
    assert_eq!(screen.copied(), None);
    screen.click(8, 0);
    assert_eq!(screen.copied().as_deref(), Some("brave"));
    screen.click(8, 0);
    assert_eq!(screen.copied().as_deref(), Some("hello brave world"));
}

#[test]
fn option_selects_a_rectangle() {
    let mut screen = Screen::showing("abcdef\r\nghijkl\r\nmnopqr");
    screen.hold(Mods { alt: true, ..Mods::default() });
    screen.drag((1, 0), (2, 2));
    assert_eq!(screen.copied().as_deref(), Some("bc\nhi\nno"));
}

#[test]
fn a_wrapped_line_copies_as_one() {
    let line = "0123456789".repeat(12);
    let mut screen = Screen::showing(&line);
    screen.command('a', false);
    screen.command('c', false);
    assert_eq!(screen.copied(), Some(line));
}

#[test]
fn typing_removes_the_selection() {
    let mut screen = Screen::showing("hello");
    screen.command('a', false);
    screen.runtime.key(KeyEvent { key: Key::Text("x".into()), mods: Mods::default() });
    screen.draw();
    assert_eq!(screen.shell().selected_text(), None);
    assert_eq!(screen.sent(), "x");
}

#[test]
fn clearing_keeps_the_line_being_typed() {
    let mut screen = Screen::showing(&("old\r\n".repeat(60) + "$ typed"));
    screen.command('k', true);
    assert_eq!(super::line(screen.shell(), 0), "$ typed");
    assert_eq!(super::line(screen.shell(), 1), "");
    screen.shell().scroll(-10);
    screen.shell().update_rows();
    assert_eq!(super::line(screen.shell(), 0), "$ typed");
}

#[test]
fn command_click_opens_links() {
    let mut screen = Screen::showing("see (https://example.com/a_(b)). \x1b]8;;file:///etc/passwd\x07secret\x1b]8;;\x07");
    screen.click(10, 0);
    assert!(screen.runtime.take_url_requests().is_empty());
    screen.hold(COMMAND);
    let (x, y) = screen.at(10, 0);
    screen.runtime.pointer_move(x, y);
    screen.draw();
    screen.click(10, 0);
    let opened: Vec<String> = screen.runtime.take_url_requests().iter().map(|url| url.to_string()).collect();
    assert_eq!(opened, ["https://example.com/a_(b)"]);
    screen.click(35, 0);
    assert!(screen.runtime.take_url_requests().is_empty());
}

#[test]
fn a_link_is_found_across_lines() {
    let mut screen = Screen::showing(&format!("{}https://example.com/long/path end", "-".repeat(80)));
    let columns = screen.shell().columns;
    let at = |column: u16, row: u16| (f32::from(column) * 8.0 + 4.0, f32::from(row) * 17.0 + 8.0);
    let link = screen.shell().url_at(at(2, 1)).unwrap();
    assert_eq!(link.address, "https://example.com/long/path");
    assert_eq!(link.cells, [(0, 80, columns - 1), (1, 0, 108 - columns)]);
    assert_eq!(screen.shell().url_at(at(2, 1)), screen.shell().url_at(at(85, 0)));
    assert_eq!(screen.shell().url_at(at(3, 0)), None);
}

#[test]
fn programs_get_the_mouse_when_they_ask() {
    let mut screen = Screen::showing("\x1b[?1002h\x1b[?1006hhello");
    screen.drag((1, 0), (3, 1));
    assert_eq!(screen.sent(), "\x1b[<0;2;1M\x1b[<32;4;2M\x1b[<0;4;2m");
    assert_eq!(screen.copied(), None);
    let (x, y) = screen.at(4, 2);
    screen.runtime.button_down(x, y, PointerButton::Middle);
    screen.runtime.button_up(x, y, PointerButton::Middle);
    screen.draw();
    assert_eq!(screen.sent(), "\x1b[<1;5;3M\x1b[<1;5;3m");
    screen.runtime.wheel_event(WheelEvent::new(0.0, 17.0).at(x, y));
    screen.draw();
    assert_eq!(screen.sent(), "\x1b[<64;5;3M\x1b[<64;5;3M");

    screen.hold(Mods { shift: true, ..Mods::default() });
    screen.drag((0, 0), (4, 0));
    assert_eq!(screen.copied().as_deref(), Some("hello"));
    assert_eq!(screen.sent(), "");
}

#[test]
fn the_wheel_moves_the_cursor_in_full_screen_programs() {
    let mut screen = Screen::showing("\x1b[?1049h");
    let (x, y) = screen.at(4, 2);
    screen.runtime.wheel_event(WheelEvent::new(0.0, -8.5).at(x, y));
    screen.draw();
    assert_eq!(screen.sent(), "\x1b[B");
}

#[test]
fn pasting_a_command_asks_first() {
    let mut screen = Screen::showing("");
    screen.paste("ls");
    assert_eq!((screen.sent(), asked().len()), ("ls".to_string(), 0));
    screen.paste("ls\nrm");
    assert_eq!(asked(), ["Paste text that may run commands? | ls\nrm | Paste"]);
    assert_eq!(screen.sent(), "");
    answer_with(true);
    screen.paste("ls\nrm");
    assert_eq!(screen.sent(), "ls\rrm");
    asked();
    screen.shell().write_to_screen(b"\x1b[?2004h");
    screen.paste("ls\nrm");
    assert_eq!((screen.sent(), asked().len()), ("\x1b[200~ls\nrm\x1b[201~".to_string(), 0));
}

#[test]
fn an_input_method_shows_what_it_is_composing() {
    let mut screen = Screen::showing("$ ");
    screen.runtime.window_focus(true);
    screen.runtime.ime(Ime::Preedit("にほ".into(), None, Vec::new()));
    screen.draw();
    assert!(screen.runtime.find("composing").is_some());
    assert_eq!(screen.sent(), "");
    screen.runtime.ime(Ime::Commit("日本".into()));
    screen.draw();
    assert!(screen.runtime.find("composing").is_none());
    assert_eq!(screen.sent(), "日本");
}

#[test]
fn programs_hear_about_focus_when_they_ask() {
    let mut screen = Screen::showing("\x1b[?1004h");
    screen.runtime.window_focus(true);
    screen.runtime.window_focus(false);
    assert!(screen.sent().ends_with("\x1b[I\x1b[O"));
}

#[test]
fn option_types_letters_or_works_as_alt() {
    let mut screen = Screen::showing("");
    let mut press = |option_is_alt, text: &str, base, shift| {
        screen.runtime.state.pane.option_is_alt = option_is_alt;
        let event = KeyEvent { key: Key::Text(text.into()), mods: Mods { alt: true, shift, ..Mods::default() } };
        let stroke = crate::keys::Stroke { action: libghostty_vt::key::Action::Press, base: Some(base), option_is_alt };
        crate::keys::send(screen.shell(), &event, stroke);
        screen.sent()
    };
    assert_eq!(press(false, "å", 'a', false), "å");
    assert_eq!(press(true, "å", 'a', false), "\x1ba");
    assert_eq!(press(true, "Å", 'a', true), "\x1bA");
    assert_eq!(press(true, "˘", '.', true), "\x1b>");
}

#[test]
fn programs_send_news() {
    let (mut shell, _sent) = super::screen();
    shell.write_to_screen(b"\x1b]2;building\x07\x07\x1b]52;c;aGVsbG8=\x07");
    shell.write_to_screen(b"\x1b]7501;state=blocked:app=claude-code:msg=QWxsb3cgdGhpcyBjb21tYW5kPw==\x1b\\");
    let news = shell.take_news();
    assert_eq!(news.title.as_deref(), Some("building"));
    assert!(news.bell);
    assert_eq!(news.copied.as_deref(), Some("hello"));
    let app = Some("claude-code".to_string());
    let message = Some("Allow this command?".to_string());
    assert_eq!(news.status, Some(Some(ProgramStatus { state: State::Blocked, app, message })));
    assert_eq!(shell.take_news(), News::default());
    shell.write_to_screen(b"\x1bc");
    assert_eq!(shell.take_news().status, Some(None));
}

#[test]
fn a_running_program_is_known_by_name_and_folder() {
    let mut shell = super::run("cd /usr/lib; echo ready; sleep 100; true");
    super::wait_until(&mut shell, |shell| super::shows(shell, "ready"));
    // sh runs its commands in its own process group, so it counts as the program itself.
    assert_eq!(shell.folder().as_deref(), Some("/usr/lib"));
    assert_eq!(shell.running_program(), None);
}

#[test]
fn a_new_look_changes_what_is_on_the_screen() {
    let mut screen = Screen::showing("hello");
    let before = screen.shell().rows[0].clone();
    let look = crate::theme::Look { theme: "light".to_string(), ..Default::default() };
    let style = crate::pane::style(&look, &look.colors());
    screen.shell().restyle(style);
    screen.shell().update_rows();
    assert!(!std::rc::Rc::ptr_eq(&screen.shell().rows[0], &before));
    assert_eq!(screen.shell().background, look.colors().background);
}
