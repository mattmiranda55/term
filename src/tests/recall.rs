//! Reading the files with past commands, and searching them.

use rune::{Key, KeyEvent, Mods};

use super::desk::Desk;
use crate::app::OVERLAY;
use crate::history::{merge, read, unescape};
use crate::settings;
use crate::templates::Template;

fn press(desk: &mut Desk, key: Key) {
    desk.with(|window| window.key(KeyEvent { key, mods: Mods::default() }));
    desk.settle();
}

fn desk() -> Desk {
    let mut desk = Desk::new();
    desk.runtime.update(|term, _| {
        let past = ["git push", "docker compose up -d", "git checkout main", "php artisan migrate"];
        term.history.commands = past.map(str::to_string).to_vec();
        let template = Template { name: "gco".to_string(), command: "git checkout {{branch}}".to_string() };
        term.preferences.templates = vec![template];
    });
    desk
}

fn open(desk: &mut Desk) {
    desk.command('h', cfg!(target_os = "macos"));
    desk.settle();
}

fn found(desk: &Desk) -> Vec<&str> {
    desk.window().recall.as_ref().unwrap().found()
}

/// What the shell would show.
fn echo(desk: &mut Desk, text: &str) {
    desk.runtime.update(|term, _| {
        let shell = term.panes.values_mut().next().unwrap().shell.as_mut().unwrap();
        shell.write_to_screen(text.as_bytes());
    });
}

#[test]
fn zsh_history_is_read_with_its_times() {
    let past = read(": 1700000000:0;ls -la\n: 1700000005:12;for a in 1 2; do\\\n  echo $a\\\ndone\nplain; command\n");
    let expected = [
        (Some(1_700_000_000), "ls -la".to_string()),
        (Some(1_700_000_005), "for a in 1 2; do\n  echo $a\ndone".to_string()),
        (None, "plain; command".to_string()),
    ];
    assert_eq!(past, expected);
    // A backslash of the user's own stays.
    assert_eq!(read(": 1700000000:0;two \\\\\n  lines\n")[0].1, "two \\\n  lines");
}

#[test]
fn letters_that_zsh_changes_are_read_back() {
    // "à", "ă" and "日", as zsh 5.9 wrote them.
    let file = [b"echo \xc3\x83\x80 \xc4\x83\xa3 \xe6\x83\xb7\xa5".as_slice()].concat();
    assert_eq!(String::from_utf8(unescape(&file)).unwrap(), "echo à ă 日");
}

#[test]
fn bash_times_are_lines_of_their_own() {
    let past = read("#1700000000\nls\n# a comment\nmake\n");
    assert_eq!(past, [(Some(1_700_000_000), "ls".into()), (None, "# a comment".into()), (None, "make".into())]);
}

#[test]
fn the_newest_commands_come_first_and_only_once() {
    let zsh = read(": 10:0;ls\n: 20:0;make\n: 30:0;ls\n");
    let bash = read("old\nnewer\n#25\ntimed\n");
    assert_eq!(merge([zsh, bash].into_iter()), ["ls", "timed", "make", "newer", "old"]);
}

#[test]
fn a_past_command_is_found_and_typed_but_not_run() {
    let mut desk = desk();
    open(&mut desk);
    assert_eq!(found(&desk).len(), 5);
    desk.type_text("check git");
    desk.settle();
    assert_eq!(found(&desk), ["git checkout {{branch}}", "git checkout main"]);
    press(&mut desk, Key::Down);
    press(&mut desk, Key::Enter);
    assert!(desk.window().recall.is_none());
    assert_eq!(desk.typed(0), "git checkout main");
}

#[test]
fn the_search_starts_with_what_is_already_typed() {
    let mut desk = desk();
    desk.type_text("dock");
    echo(&mut desk, "$ dock");
    open(&mut desk);
    assert_eq!(found(&desk), ["docker compose up -d"]);
    press(&mut desk, Key::Enter);
    assert_eq!(desk.typed(0), "dock\x7f\x7f\x7f\x7fdocker compose up -d");
}

#[test]
fn escape_and_the_same_shortcut_close_the_search() {
    let mut desk = desk();
    open(&mut desk);
    press(&mut desk, Key::Escape);
    assert!(desk.window().recall.is_none());
    open(&mut desk);
    open(&mut desk);
    assert!(desk.window().recall.is_none());
    desk.type_text("x");
    assert_eq!(desk.typed(0), "x");
}

#[test]
fn tab_makes_a_past_command_a_template() {
    let mut desk = desk();
    open(&mut desk);
    desk.type_text("artisan");
    desk.settle();
    press(&mut desk, Key::Tab);
    assert!(desk.window().recall.is_none());
    desk.key = settings::KEY.to_string();
    desk.settle();
    desk.type_text("mig");
    desk.settle();
    let templates = &desk.runtime.state.preferences.templates;
    assert_eq!(templates[1], Template { name: "mig".into(), command: "php artisan migrate".into() });
}

#[test]
fn the_overlay_has_the_search_too() {
    let mut desk = desk();
    desk.runtime.update(|term, tx| term.toggle_overlay(tx));
    desk.with(|window| window.window_focus(false));
    desk.key = OVERLAY.to_string();
    desk.runtime.window_focus(true);
    desk.settle();
    open(&mut desk);
    assert!(desk.has("recall-list"));
    desk.type_text("push");
    desk.settle();
    press(&mut desk, Key::Enter);
    assert_eq!([desk.typed(0), desk.typed(1)], ["", "git push"]);
}
