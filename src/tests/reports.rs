//! Alerts for long commands, and the lines in the shell's setup that they need.

use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use portable_pty::CommandBuilder;
use rune::Key;

use super::desk::Desk;
use crate::reports::{Setup, Support, Watch, support};
use crate::settings;
use crate::shell::{Finished, Shell, State};
use crate::system;
use crate::tabs::PaneId;

/// An empty home folder that is gone after the test.
struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Home {
        let folder = std::env::temp_dir().join(format!("term-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        Home(folder.canonicalize().unwrap())
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn setup(shell: &str, home: &Home) -> Setup {
    match support(shell, &home.0) {
        Support::Lines(setup) => setup,
        other => panic!("{other:?}"),
    }
}

fn write(desk: &mut Desk, pane: PaneId, text: &str) {
    desk.runtime.update(|term, _| {
        term.panes.get_mut(&pane).unwrap().shell.as_mut().unwrap().write_to_screen(text.as_bytes());
    });
    desk.settle();
}

/// Runs a command that takes long enough to count.
fn finish(desk: &mut Desk, pane: PaneId, command: &str, code: &str) {
    write(desk, pane, &format!("\x1b]133;C;cmdline={command}\x07"));
    std::thread::sleep(Duration::from_millis(30));
    write(desk, pane, &format!("\x1b]133;D{code}\x07"));
}

fn posted(desk: &mut Desk) -> Vec<String> {
    std::mem::take(&mut desk.runtime.state.alerts.posted).iter().map(|alert| alert.text()).collect()
}

fn state(desk: &Desk, pane: PaneId) -> Option<State> {
    desk.runtime.state.panes[&pane].session.status.as_ref().map(|status| status.state)
}

/// Two tabs, with the second one in view.
fn desk() -> (Desk, Vec<PaneId>) {
    let mut desk = Desk::new();
    desk.command('t', false);
    desk.runtime.state.preferences.alerts_for_commands = true;
    let panes = desk.window().tabs.iter().map(|tab| tab.focused).collect();
    (desk, panes)
}

#[test]
fn a_long_command_out_of_view_sends_an_alert() {
    let (mut desk, panes) = desk();
    finish(&mut desk, panes[0], "npm\\ test", ";1");
    assert_eq!(posted(&mut desk), ["Command failed | ~\nnpm test, 0 s"]);
    assert_eq!((state(&desk, panes[0]), desk.runtime.state.waiting()), (Some(State::Failed), vec![panes[0]]));
    finish(&mut desk, panes[0], "make", ";0");
    assert_eq!(posted(&mut desk), ["Command finished | ~\nmake, 0 s"]);
    desk.command('1', false);
    desk.settle();
    assert_eq!(state(&desk, panes[0]), None);
    finish(&mut desk, panes[0], "make", ";0");
    assert_eq!((posted(&mut desk), state(&desk, panes[0])), (vec![], None), "the user is looking at it");
    finish(&mut desk, panes[1], "", "");
    assert_eq!(posted(&mut desk), ["Command finished | ~\nA command, 0 s"]);
}

#[test]
fn short_commands_and_empty_lines_are_not_news() {
    let (mut desk, panes) = desk();
    write(&mut desk, panes[0], "\x1b]133;D;0\x07");
    write(&mut desk, panes[0], "\x1b]133;C;cmdline=ls\x07\x1b]133;D;1\x07");
    assert_eq!((posted(&mut desk), state(&desk, panes[0])), (vec![], None));
    desk.runtime.state.preferences.alerts_for_commands = false;
    finish(&mut desk, panes[0], "make", ";0");
    assert_eq!((posted(&mut desk), state(&desk, panes[0])), (vec![], None));
}

#[test]
fn the_users_file_changes_only_after_asking() {
    let home = Home::new("ask");
    let setup = setup("/bin/zsh", &home);
    fs::write(&setup.file, "alias a=b").unwrap();
    let mut desk = Desk::new();
    desk.press(Key::Command(','), false, false);
    desk.key = settings::KEY.to_string();
    desk.runtime.state.page.show_tab(4);
    let toggle = |desk: &mut Desk, buttons: &[&str]| {
        let support = Support::Lines(setup.clone());
        desk.runtime.update(|term, _| term.change_command_alerts(support).unwrap());
        for button in buttons {
            desk.settle();
            desk.click_on(button);
        }
        desk.settle();
        assert!(!desk.has("add-lines"));
        desk.runtime.state.preferences.alerts_for_commands
    };
    let read = || fs::read_to_string(&setup.file).unwrap();
    assert!(!toggle(&mut desk, &["show-lines", "cancel"]));
    assert_eq!(read(), "alias a=b");
    assert!(toggle(&mut desk, &["add-lines"]));
    assert_eq!(read(), format!("alias a=b\n\n{}", setup.lines));
    // Turned off, and the lines stay.
    system::tests::answer_with(false);
    assert_eq!((toggle(&mut desk, &[]), setup.is_done()), (false, Ok(true)));
    assert!(toggle(&mut desk, &[]), "there is nothing to add");
    fs::write(&setup.file, format!("{}\nalias c=d\n", read())).unwrap();
    system::tests::answer_with(true);
    assert!(!toggle(&mut desk, &[]));
    assert_eq!(read(), "alias a=b\n\nalias c=d\n");
    assert_eq!(system::tests::asked().len(), 2);
}

#[test]
fn a_linked_file_stays_a_link() {
    let home = Home::new("link");
    let setup = setup("/bin/zsh", &home);
    let real = home.0.join("dotfiles");
    fs::write(&real, "alias a=b\n").unwrap();
    std::os::unix::fs::symlink(&real, &setup.file).unwrap();
    setup.add().unwrap();
    assert!(fs::read_to_string(&real).unwrap().contains("Term"));
    setup.remove().unwrap();
    assert!(setup.file.is_symlink());
    assert_eq!(fs::read_to_string(&real).unwrap(), "alias a=b\n");
}

#[test]
fn each_shell_has_its_own_file() {
    let home = Home::new("files");
    assert_eq!(setup("/bin/zsh", &home).file, home.0.join(".zshrc"));
    fs::write(home.0.join(".zshenv"), "ZDOTDIR=$HOME/zsh").unwrap();
    assert_eq!(setup("/bin/zsh", &home).file, home.0.join("zsh/.zshrc"));
    assert_eq!(support("/opt/homebrew/bin/fish", &home.0), Support::Nothing);
    assert_eq!(support("/bin/csh", &home.0), Support::Nothing);
    // macOS has version 3.2.
    #[cfg(target_os = "macos")]
    assert_eq!(support("/bin/bash", &home.0), Support::Nothing);
}

fn next_finished(shell: &mut Shell) -> Finished {
    let found = RefCell::new(None);
    super::wait_until(shell, |shell| {
        found.replace(shell.take_news().finished);
        found.borrow().is_some()
    });
    found.into_inner().unwrap()
}

#[test]
fn zsh_reports_its_commands() {
    let home = Home::new("zsh");
    let setup = setup("/bin/zsh", &home);
    // The prompt still sees the code of the command.
    fs::write(&setup.file, "PS1='<%?>'\n").unwrap();
    setup.add().unwrap();
    let mut command = CommandBuilder::new("/bin/zsh");
    command.args(["-i"]);
    command.env("HOME", &home.0);
    command.env("TERM_PROGRAM", "term");
    let mut shell = Shell::start(80, 10, super::style(), command, Arc::new(|| {}));
    shell.text("(sleep 0.1; exit 3); true 'é;x' \\\\ 5%; (exit 3)\r");
    let finished = next_finished(&mut shell);
    assert_eq!((finished.command.as_str(), finished.has_failed), (r"(sleep 0.1; exit 3); true 'é;x' \\ 5%; (exit 3)", true));
    assert!(finished.took >= Duration::from_millis(100));
    super::wait_until(&mut shell, |shell| super::shows(shell, "<3>"));
    shell.text("sleep 0.1\r");
    let finished = next_finished(&mut shell);
    assert_eq!((finished.command.as_str(), finished.has_failed), ("sleep 0.1", false));
    // It can still write to its home folder until then.
    shell.text("exit\r");
    super::wait_until(&mut shell, Shell::has_ended);
}

/// As in Command Prompt, PowerShell and the bash that comes with macOS.
#[test]
fn a_shell_that_says_nothing_is_watched() {
    let mut command = CommandBuilder::new("/bin/sh");
    command.args(["-i"]);
    command.env("PS1", "ready> ");
    let mut shell = Shell::start(80, 10, super::style(), command, Arc::new(|| {}));
    super::wait_until(&mut shell, |shell| super::shows(shell, "ready>"));
    let watch = RefCell::new(None);
    let mut next = |line: &str| {
        let found = RefCell::new(None);
        shell.text(line);
        super::wait_until(&mut shell, |shell| {
            found.replace(Watch::look(&mut watch.borrow_mut(), shell));
            found.borrow().is_some()
        });
        found.into_inner().unwrap()
    };
    let finished = next("sleep 0.2\r");
    assert_eq!((finished.command.as_str(), finished.has_failed), ("sleep 0.2", false));
    assert!(finished.took >= Duration::from_millis(100));
    // A stopped program has not ended, so only the second one counts.
    assert_eq!(next("sleep 5\r\x1asleep 0.3\r").command, "sleep 0.3");
    shell.write_to_screen(b"\x1b]133;A\x07");
    assert!(shell.tells_commands());
}
