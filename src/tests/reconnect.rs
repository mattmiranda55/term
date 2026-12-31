//! Connecting again after a connection was lost.

use rune::Key;

use super::desk::Desk;
use crate::pane::Pane;
use crate::shell::Shell;
use crate::ssh::{command_line, was_lost};
use crate::system::tests::{answer_with, asked};

fn pane(desk: &mut Desk, act: impl FnOnce(&mut Pane)) {
    desk.runtime.update(|term, _| {
        act(term.panes.values_mut().next().unwrap());
        term.refresh_sessions();
    });
    desk.settle();
}

/// A terminal where the user typed an ssh command.
fn connected() -> Desk {
    let mut desk = Desk::new();
    pane(&mut desk, |pane| pane.fake_program = Some("ssh -p 2200 deploy@web1".to_string()));
    desk
}

fn end(desk: &mut Desk, output: &str) {
    pane(desk, |pane| {
        pane.shell.as_mut().unwrap().write_to_screen(output.as_bytes());
        pane.fake_program = None;
    });
}

const LOST: &str = "$ client_loop: send disconnect: Broken pipe\r\n~/dev $ ";
const AGAIN: &str = "\x15ssh -p 2200 deploy@web1\r";

#[test]
fn a_lost_connection_opens_again_with_one_key() {
    let mut desk = connected();
    let id = desk.window().tabs[0].focused;
    // tmux had the mouse and the whole screen.
    pane(&mut desk, |pane| pane.shell.as_mut().unwrap().write_to_screen(b"\x1b[?1049h\x1b[?1000h\x1b[?1006h"));
    assert!(!desk.has(&format!("lost-{id}")));
    end(&mut desk, LOST);
    assert!(desk.has(&format!("lost-{id}")));
    assert!(!desk.runtime.state.panes[&id].shell.as_ref().unwrap().takes_mouse());
    desk.typed(0);
    desk.command('r', false);
    desk.settle();
    assert_eq!(desk.typed(0), AGAIN);
    assert!(!desk.has(&format!("lost-{id}")));
    assert!(desk.runtime.state.panes[&id].session.target.is_some(), "it counts as connected right away");
}

#[test]
fn the_bar_connects_again_and_goes_away_when_the_user_goes_on() {
    let mut desk = connected();
    let bar = format!("lost-{}", desk.window().tabs[0].focused);
    end(&mut desk, LOST);
    desk.click_on("reconnect");
    assert!(desk.typed(0).ends_with(AGAIN));

    let mut desk = connected();
    end(&mut desk, LOST);
    desk.with(|window| window.key(rune::KeyEvent { key: Key::Enter, mods: Default::default() }));
    desk.settle();
    assert!(!desk.has(&bar));
    desk.typed(0);
    desk.command('r', false);
    assert_eq!(desk.typed(0), AGAIN, "the key still works");
}

#[test]
fn logging_out_shows_no_bar() {
    let mut desk = connected();
    let bar = format!("lost-{}", desk.window().tabs[0].focused);
    end(&mut desk, "curl: (7) Connection refused\r\n$ exit\r\nlogout\r\nConnection to web1 closed.\r\n~/dev $ ");
    assert!(!desk.has(&bar));
}

#[test]
fn an_open_connection_asks_first() {
    let mut desk = connected();
    desk.command('r', false);
    let question = "Reconnect to web1? | This closes the open connection and ends what runs in it. | Reconnect";
    assert_eq!(asked(), [question]);
    assert_eq!(desk.typed(0), "");
    answer_with(true);
    desk.command('r', false);
    assert_eq!(desk.typed(0), "", "ssh has not ended yet");
    end(&mut desk, "Killed by signal 15.\r\n~/dev $ ");
    assert_eq!(desk.typed(0), AGAIN);
}

#[test]
fn there_is_nothing_to_reconnect_without_ssh() {
    let mut desk = Desk::new();
    desk.command('r', false);
    assert_eq!(desk.typed(0), "");
    let mut desk = connected();
    end(&mut desk, LOST);
    desk.typed(0);
    pane(&mut desk, |pane| pane.fake_program = Some("vim".to_string()));
    desk.command('r', false);
    assert_eq!(desk.typed(0), "", "another program has the keyboard");
}

#[test]
fn a_command_is_typed_again_as_it_was() {
    let line = |words: &[&str]| command_line(&words.iter().map(|word| word.to_string()).collect::<Vec<_>>());
    assert_eq!(line(&["ssh", "-i", "~/a key", "web1"]), "ssh -i '~/a key' web1");
    assert_eq!(line(&["ssh", "web1", "echo it's; ls", ""]), r"ssh web1 'echo it'\''s; ls' ''");
}

#[test]
fn only_messages_from_ssh_count() {
    assert!(was_lost("Connection to web1 closed by remote host.Connection to web1 closed."));
    assert!(was_lost("ssh: connect to host web1 port 22: Operation timed out"));
    assert!(!was_lost("Connection to web1 closed."));
    assert!(!was_lost("curl: (28) Connection timed out"));
}

#[test]
fn a_running_program_can_be_ended() {
    let mut command = portable_pty::CommandBuilder::new("/bin/zsh");
    command.args(["-f", "-i"]);
    let mut shell = Shell::start(80, 24, super::style(), command, std::sync::Arc::new(|| {}));
    shell.text("sleep 100\r");
    super::wait_until(&mut shell, |shell| shell.running_program().is_some());
    shell.end_program();
    super::wait_until(&mut shell, |shell| shell.running_program().is_none());
    assert!(!shell.has_ended());
}
