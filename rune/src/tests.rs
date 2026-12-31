use std::rc::Rc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use portable_pty::CommandBuilder;
use rune::{Env, Key, KeyEvent, Mods};

use super::*;

fn screen() -> (Shell, Receiver<Vec<u8>>) {
    let (input, sent) = channel();
    (Shell::screen(40, 5, TextStyle::new(13.0, 400.0).mono(), input), sent)
}

fn run(script: &str) -> Shell {
    let mut command = CommandBuilder::new("/bin/sh");
    command.args(["-c", script]);
    Shell::start(40, 5, TextStyle::new(13.0, 400.0).mono(), command, Arc::new(|| {}))
}

fn read_until(shell: &mut Shell, done: impl Fn(&Shell, &Progress) -> bool) {
    let wake: Waker = Arc::new(|| {});
    let start = Instant::now();
    loop {
        let progress = shell.read_output(&wake);
        shell.update_rows();
        if done(shell, &progress) {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(10), "the shell did not get there in 10 s");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn line(shell: &Shell, row: usize) -> String {
    shell.rows[row].text().trim_end().to_string()
}

fn pressed(key: Key, mods: Mods, base: Option<char>, setup: &[u8]) -> String {
    let (mut shell, sent) = screen();
    shell.write_to_screen(setup);
    keys::send(&mut shell, &KeyEvent { key, mods }, base);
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
    assert_eq!(shell.cursor, Some((5, 2)));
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
    read_until(&mut shell, |shell, _| line(shell, 0) == "size 5 40");
    shell.paste("hello\n");
    read_until(&mut shell, |shell, progress| {
        matches!(progress, Progress::Ended) && (0..5).any(|row| line(shell, row) == "got hello")
    });
}

#[test]
fn closing_the_screen_ends_its_shell() {
    let mut shell = run("echo $$; exec sleep 100");
    read_until(&mut shell, |shell, _| !line(shell, 0).is_empty());
    let pid = line(&shell, 0);
    drop(shell);
    assert_ends(&pid);
}

#[test]
fn closing_during_a_flood_ends_its_shell() {
    let mut shell = run("echo $$; sleep 0.2; exec yes");
    read_until(&mut shell, |shell, _| !line(shell, 0).is_empty());
    let pid = line(&shell, 0);
    while shell.waiting() < shell::MOST_WAITING {
        std::thread::sleep(Duration::from_millis(1));
    }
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
fn a_flood_stops_at_the_limit_until_it_is_read() {
    let mut shell = run("head -c 20000000 /dev/zero | tr '\\0' x; echo; echo done");
    read_until(&mut shell, |shell, progress| {
        matches!(progress, Progress::Ended) && (0..5).any(|row| line(shell, row) == "done")
    });
}

#[test]
fn typing_reaches_the_shell_through_the_overlay() {
    let mut runtime = overlay().headless_runtime(SIZE, Env { system_dark: true, scale: 2.0 });
    let (input, sent) = channel();
    runtime.update(move |overlay, _| {
        let (columns, rows) = overlay.columns_and_rows();
        overlay.shell = Some(Shell::screen(columns, rows, overlay.text, input));
    });
    runtime.frame(0.0);
    assert!(runtime.find("screen").is_some());
    runtime.key(KeyEvent { key: Key::Text("l".into()), mods: Mods::default() });
    runtime.key(KeyEvent { key: Key::Enter, mods: Mods::default() });
    runtime.frame(1.0 / 60.0);
    assert_eq!(sent.try_iter().flatten().collect::<Vec<_>>(), b"l\r");
}

/// Run with: cargo test --release flood_speed -- --ignored --nocapture
#[test]
#[ignore]
fn flood_speed() {
    let mut shell = run("yes 'The quick brown fox jumps over the lazy dog 0123456789' | head -c 100000000");
    let start = Instant::now();
    read_until(&mut shell, |_, progress| matches!(progress, Progress::Ended));
    println!("100 MB in {:.2} s", start.elapsed().as_secs_f64());
}
