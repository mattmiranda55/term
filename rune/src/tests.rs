use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use portable_pty::CommandBuilder;
use rune::{Env, Key, KeyEvent, Mods};

use libghostty_vt::key::Action;

use crate::keys::{self, Stroke};
use crate::shell::{MOST_WAITING, Shell, Style};
use crate::theme::Look;
use crate::{overlay, pane, window};

mod input;

fn style() -> Style {
    let look = Look::default();
    pane::style(&look, &look.colors())
}

fn screen() -> (Shell, Receiver<Vec<u8>>) {
    let (input, sent) = channel();
    (Shell::screen(40, 5, style(), input), sent)
}

fn run(script: &str) -> Shell {
    let mut command = CommandBuilder::new("/bin/sh");
    command.args(["-c", script]);
    Shell::start(40, 5, style(), command, Arc::new(|| {}))
}

fn wait_until(shell: &mut Shell, done: impl Fn(&Shell) -> bool) {
    let start = Instant::now();
    loop {
        if shell.take_changed() {
            shell.update_rows();
        }
        if done(shell) {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(10), "the shell did not get there in 10 s");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn shows(shell: &Shell, text: &str) -> bool {
    (0..shell.rows.len()).any(|row| line(shell, row) == text)
}

fn line(shell: &Shell, row: usize) -> String {
    shell.rows[row].text().trim_end().to_string()
}

fn pressed(key: Key, mods: Mods, base: Option<char>, setup: &[u8]) -> String {
    let (mut shell, sent) = screen();
    shell.write_to_screen(setup);
    keys::send(&mut shell, &KeyEvent { key, mods }, Stroke { action: Action::Press, base, option_is_alt: false });
    String::from_utf8(sent.try_iter().flatten().collect()).unwrap()
}

#[test]
fn keys_send_what_a_terminal_sends() {
    let none = Mods::default();
    let ctrl = Mods { ctrl: true, ..none };
    let shift = Mods { shift: true, ..none };
    assert_eq!(pressed(Key::Text("a".into()), none, Some('a'), b""), "a");
    assert_eq!(pressed(Key::Text("A".into()), shift, Some('a'), b""), "A");
    assert_eq!(pressed(Key::Text("é".into()), none, Some('é'), b""), "é");
    assert_eq!(pressed(Key::Text("c".into()), ctrl, Some('c'), b""), "\x03");
    assert_eq!(pressed(Key::Command('c'), Mods { cmd: true, ..ctrl }, Some('c'), b""), "\x03");
    assert_eq!(pressed(Key::Enter, none, None, b""), "\r");
    assert_eq!(pressed(Key::Backspace, none, None, b""), "\x7f");
    assert_eq!(pressed(Key::Tab, shift, None, b""), "\x1b[Z");
    assert_eq!(pressed(Key::Up, none, None, b""), "\x1b[A");
    assert_eq!(pressed(Key::Up, none, None, b"\x1b[?1h"), "\x1bOA");
}

#[test]
fn command_shortcuts_stay_out_of_the_shell() {
    let command = Mods { cmd: true, logo: true, ..Mods::default() };
    assert_eq!(pressed(Key::Command('t'), command, Some('t'), b""), "");
}

#[test]
fn paste_is_marked_when_the_program_asks() {
    let (mut shell, sent) = screen();
    shell.paste("ls\n");
    assert_eq!(sent.recv().unwrap(), b"ls\r");
    shell.write_to_screen(b"\x1b[?2004h");
    shell.paste("ls\n");
    assert_eq!(sent.recv().unwrap(), b"\x1b[200~ls\n\x1b[201~");
}

#[test]
fn the_screen_answers_programs() {
    let (mut shell, sent) = screen();
    shell.write_to_screen(b"ab\x1b[6n");
    assert_eq!(sent.recv().unwrap(), b"\x1b[1;3R");
}

#[test]
fn only_changed_rows_are_rebuilt() {
    let (mut shell, _sent) = screen();
    shell.write_to_screen(b"one\r\ntwo\r\n");
    shell.update_rows();
    let before = shell.rows.clone();
    shell.write_to_screen(b"three");
    shell.update_rows();
    let kept = |row: usize| Rc::ptr_eq(&before[row], &shell.rows[row]);
    assert!(kept(0) && kept(1) && kept(4));
    assert_eq!(line(&shell, 2), "three");
    let cursor = shell.cursor.as_ref().unwrap();
    assert_eq!((cursor.column, cursor.row), (5, 2));
}

#[test]
fn scrolling_shows_earlier_lines() {
    let (mut shell, _sent) = screen();
    for number in 1..=20 {
        shell.write_to_screen(format!("line {number}\r\n").as_bytes());
    }
    shell.update_rows();
    assert_eq!(line(&shell, 0), "line 17");
    shell.scroll(-3);
    shell.update_rows();
    assert_eq!(line(&shell, 0), "line 14");
}

#[test]
fn a_shell_runs_and_ends() {
    let mut shell = run("printf 'size '; stty size; read word; echo got $word");
    wait_until(&mut shell, |shell| shows(shell, "size 5 40"));
    assert!(!shell.has_ended());
    shell.paste("hello\n");
    wait_until(&mut shell, |shell| shell.has_ended() && shows(shell, "got hello"));
}

#[test]
fn programs_learn_the_new_size() {
    let mut shell = run("trap 'stty size' WINCH; echo ready; while true; do sleep 0.05; done");
    wait_until(&mut shell, |shell| shows(shell, "ready"));
    shell.resize(60, 9);
    wait_until(&mut shell, |shell| shows(shell, "9 60"));
    assert_eq!((shell.columns, shell.rows.len()), (60, 9));
}

#[test]
fn a_long_paste_arrives_whole() {
    let mut shell = run("stty raw -echo; echo ready; sleep 0.3; head -c 300000 | wc -c");
    wait_until(&mut shell, |shell| shows(shell, "ready"));
    shell.paste(&"x".repeat(300_000));
    wait_until(&mut shell, |shell| (0..5).any(|row| line(shell, row).trim() == "300000"));
}

#[test]
fn closing_the_screen_ends_its_shell() {
    let mut shell = run("echo $$; exec sleep 100");
    wait_until(&mut shell, |shell| !line(shell, 0).is_empty());
    let pid = line(&shell, 0);
    drop(shell);
    assert_ends(&pid);
}

#[test]
fn closing_during_a_flood_ends_its_shell() {
    let mut shell = run("echo $$; sleep 0.2; exec yes");
    wait_until(&mut shell, |shell| !line(shell, 0).is_empty());
    let pid = line(&shell, 0);
    wait_until(&mut shell, |shell| line(shell, 0) == "y");
    let start = Instant::now();
    drop(shell);
    assert!(start.elapsed() < Duration::from_millis(50));
    assert_ends(&pid);
}

fn assert_ends(pid: &str) {
    let start = Instant::now();
    while std::process::Command::new("ps").args(["-p", pid]).output().unwrap().status.success() {
        assert!(start.elapsed() < Duration::from_secs(5), "process {pid} is still running");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_flood_arrives_whole_and_never_fills_memory() {
    let mut shell = run("seq 1 999999; echo done");
    wait_until(&mut shell, |shell| {
        assert!(shell.waiting() <= MOST_WAITING + (64 << 10));
        shell.has_ended() && shows(shell, "done")
    });
    assert_eq!(line(&shell, 2), "999999");
}

#[test]
fn a_busy_shell_wakes_the_app_once_until_it_looks() {
    let wakes = Arc::new(AtomicUsize::new(0));
    let counter = wakes.clone();
    let mut command = CommandBuilder::new("/bin/sh");
    command.args(["-c", "seq 1 200000; sleep 100"]);
    let mut shell = Shell::start(40, 5, style(), command, Arc::new(move || _ = counter.fetch_add(1, Ordering::Relaxed)));
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(wakes.load(Ordering::Relaxed), 1);
    assert!(shell.take_changed());
    shell.update_rows();
    assert_eq!(line(&shell, 3), "200000");
}

#[test]
fn typing_reaches_the_shell_in_both_windows() {
    let env = || Env { system_dark: true, scale: 2.0 };
    let screen = |pane: &mut crate::pane::Pane, input| {
        let (columns, rows) = pane.size();
        pane.shell = Some(Shell::screen(columns, rows, pane.style, input));
    };
    let letter = KeyEvent { key: Key::Text("l".into()), mods: Mods::default() };
    let enter = KeyEvent { key: Key::Enter, mods: Mods::default() };

    let (input, sent) = channel();
    let mut runtime = overlay::app().headless_runtime(overlay::SIZE, env());
    runtime.update(move |overlay, _| screen(&mut overlay.pane, input));
    runtime.frame(0.0);
    assert!(runtime.find("screen").is_some());
    runtime.key(letter.clone());
    runtime.key(enter.clone());
    runtime.frame(1.0 / 60.0);
    assert_eq!(sent.try_iter().flatten().collect::<Vec<_>>(), b"l\r");

    let (input, sent) = channel();
    let mut runtime = window::app().headless_runtime(window::SIZE, env());
    runtime.update(move |window, _| screen(&mut window.pane, input));
    runtime.frame(0.0);
    runtime.key(letter);
    runtime.key(enter);
    runtime.frame(1.0 / 60.0);
    assert_eq!(sent.try_iter().flatten().collect::<Vec<_>>(), b"l\r");
}

#[test]
fn the_window_starts_a_shell_that_fits_and_follows_its_size() {
    let mut runtime = window::app().headless_runtime(window::SIZE, Env { system_dark: true, scale: 2.0 });
    runtime.frame(0.0);
    runtime.frame(1.0 / 60.0);
    let shell = runtime.state.pane.shell.as_ref().unwrap();
    assert_eq!((shell.columns, shell.rows.len()), (97, 27));
    runtime.set_viewport((400.0, 300.0), 2.0);
    runtime.frame(2.0 / 60.0);
    runtime.frame(3.0 / 60.0);
    let shell = runtime.state.pane.shell.as_ref().unwrap();
    assert_eq!((shell.columns, shell.rows.len()), (47, 15));
}

const FLOOD: &str = r#"
import os
block = "".join(f"\033[3{n % 7 + 1}m{n:06d}\033[0m The quick brown fox jumps over the lazy dog 0123456789 /usr/local/bin\n" for n in range(10000)).encode()
for _ in range(100000000 // len(block)):
    view = memoryview(block)
    while view:
        view = view[os.write(1, view):]
"#;

fn flood_command() -> CommandBuilder {
    let mut command = CommandBuilder::new("/usr/bin/python3");
    command.args(["-c", FLOOD]);
    command
}

/// The same output as `scripts/benchmark.py flood`. Run with: cargo test --release speed -- --ignored --nocapture --test-threads=1
#[test]
#[ignore]
fn speed_of_everything() {
    let mut shell = Shell::start(97, 28, style(), flood_command(), Arc::new(|| {}));
    let start = Instant::now();
    wait_until(&mut shell, Shell::has_ended);
    println!("everything: {:.2} s", start.elapsed().as_secs_f64());
}
