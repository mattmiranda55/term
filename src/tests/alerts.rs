//! What programs such as AI tools say about themselves, and how the user hears about it.

use super::desk::Desk;
use crate::app::OVERLAY;
use crate::shell::State;
use crate::tabs::PaneId;

/// "wants to run a command"
const REQUEST: &str = "d2FudHMgdG8gcnVuIGEgY29tbWFuZA==";

/// Lets the program in a terminal report a status. The message is in base64.
fn report(desk: &mut Desk, pane: PaneId, state: &str, message: &str) {
    let message = if message.is_empty() { String::new() } else { format!(":msg={message}") };
    send(desk, pane, &format!("state={state}:app=claude-code{message}"));
}

fn send(desk: &mut Desk, pane: PaneId, status: &str) {
    write(desk, pane, &format!("\x1b]7501;{status}\x07"));
}

fn write(desk: &mut Desk, pane: PaneId, text: &str) {
    desk.runtime.update(|term, _| {
        let pane = term.panes.get_mut(&pane).unwrap();
        pane.fake_program = Some("some-ai".to_string());
        pane.shell.as_mut().unwrap().write_to_screen(text.as_bytes());
    });
    desk.settle();
}

fn posted(desk: &mut Desk) -> Vec<String> {
    std::mem::take(&mut desk.runtime.state.alerts.posted).iter().map(|alert| alert.text()).collect()
}

fn state(desk: &Desk, pane: PaneId) -> Option<State> {
    desk.runtime.state.panes[&pane].session.status.as_ref().map(|status| status.state)
}

/// A window with some tabs, the last one selected.
fn tabs(count: usize) -> (Desk, Vec<PaneId>) {
    let mut desk = Desk::new();
    for _ in 1..count {
        desk.command('t', false);
    }
    let panes = desk.window().tabs.iter().map(|tab| tab.focused).collect();
    (desk, panes)
}

#[test]
fn a_hidden_terminal_that_needs_the_user_sends_an_alert() {
    let (mut desk, panes) = tabs(2);
    report(&mut desk, panes[0], "working", "");
    assert_eq!(posted(&mut desk), [""; 0]);
    report(&mut desk, panes[0], "blocked", REQUEST);
    assert_eq!(posted(&mut desk), ["Claude Code needs you | ~\nWants to run a command"]);
    assert!(desk.runtime.state.alerts.shown.contains(&panes[0]));
    // Looking at it is enough.
    desk.runtime.update(|term, tx| term.show_waiting(tx));
    desk.settle();
    assert_eq!(desk.window().selected_index(), 0);
    assert!(desk.runtime.state.alerts.shown.is_empty());
    assert_eq!(state(&desk, panes[0]), Some(State::Blocked), "it still needs an answer");
}

#[test]
fn a_terminal_in_view_sends_no_alert() {
    let (mut desk, panes) = tabs(1);
    report(&mut desk, panes[0], "blocked", "");
    assert_eq!(posted(&mut desk), [""; 0]);
    desk.with(|window| window.window_focus(false));
    report(&mut desk, panes[0], "error", "");
    assert_eq!(posted(&mut desk), ["Claude Code stopped with an error | ~"], "Term is behind another app");
}

#[test]
fn finished_work_is_news_until_it_is_seen() {
    let (mut desk, panes) = tabs(2);
    report(&mut desk, panes[0], "done", "");
    assert_eq!(state(&desk, panes[0]), Some(State::Done));
    assert_eq!(posted(&mut desk), [""; 0], "off unless the user turns it on");
    desk.command('1', false);
    desk.settle();
    assert_eq!(state(&desk, panes[0]), Some(State::Idle));
    desk.command('2', false);
    desk.runtime.state.preferences.alerts_when_done = true;
    report(&mut desk, panes[0], "working", "");
    report(&mut desk, panes[0], "done", "");
    assert_eq!(posted(&mut desk), ["Claude Code is done | ~"]);
    // The program was killed.
    desk.runtime.update(|term, _| {
        term.panes.get_mut(&panes[0]).unwrap().fake_program = None;
        term.refresh_sessions();
    });
    assert_eq!(state(&desk, panes[0]), None);
    assert!(desk.runtime.state.alerts.shown.is_empty());
}

#[test]
fn going_back_to_idle_counts_as_done() {
    let (mut desk, panes) = tabs(2);
    desk.runtime.state.preferences.alerts_when_done = true;
    send(&mut desk, panes[0], "state=idle:app=opencode");
    assert_eq!(state(&desk, panes[0]), Some(State::Idle));
    send(&mut desk, panes[0], "state=working:app=opencode");
    send(&mut desk, panes[0], "state=idle:app=opencode");
    assert_eq!(state(&desk, panes[0]), Some(State::Done));
    assert_eq!(posted(&mut desk), ["OpenCode is done | ~"]);
    // The user stopped it.
    send(&mut desk, panes[1], "state=working:app=opencode");
    send(&mut desk, panes[1], "state=idle:app=opencode");
    assert_eq!(state(&desk, panes[1]), Some(State::Idle));
    assert_eq!(posted(&mut desk), [""; 0]);
}

#[test]
fn one_part_of_a_program_can_need_the_user() {
    let (mut desk, panes) = tabs(2);
    send(&mut desk, panes[0], "state=working:app=codex");
    send(&mut desk, panes[0], "state=done:id=other");
    assert_eq!(state(&desk, panes[0]), Some(State::Working));
    send(&mut desk, panes[0], "state=blocked:kind=permission:id=startup/trust");
    assert_eq!(posted(&mut desk), ["Codex needs you | ~\nWants your approval"]);
    send(&mut desk, panes[0], "state=clear:id=startup");
    assert_eq!(state(&desk, panes[0]), Some(State::Working));
    // A killed program leaves nothing behind for the next one.
    send(&mut desk, panes[0], "state=blocked:id=old");
    desk.runtime.update(|term, _| {
        term.panes.get_mut(&panes[0]).unwrap().fake_program = None;
        term.refresh_sessions();
    });
    send(&mut desk, panes[0], "state=idle:app=pi");
    assert_eq!(state(&desk, panes[0]), Some(State::Idle));
}

#[test]
fn a_notification_is_shown_until_it_is_seen() {
    let (mut desk, panes) = tabs(2);
    let gemini = "\x1b]777;notify;Gemini CLI needs your attention;Action required | Run npm test\x07";
    write(&mut desk, panes[0], gemini);
    assert_eq!(posted(&mut desk), ["~ | Gemini CLI needs your attention: Action required | Run npm test"]);
    assert_eq!(state(&desk, panes[0]), Some(State::Notice));
    assert_eq!(desk.runtime.state.panes[&panes[0]].session.detail, "message");
    // The bell says less than the message, and the message outlives its program.
    write(&mut desk, panes[0], "\x07");
    desk.runtime.update(|term, _| {
        term.panes.get_mut(&panes[0]).unwrap().fake_program = None;
        term.refresh_sessions();
    });
    assert_eq!(desk.runtime.state.panes[&panes[0]].session.detail, "message");
    desk.runtime.update(|term, tx| term.show_waiting(tx));
    desk.settle();
    assert_eq!(state(&desk, panes[0]), None);
    assert!(desk.runtime.state.alerts.shown.is_empty());
    // The user is looking at it now.
    write(&mut desk, panes[0], "\x1b]9;Finished\x07");
    assert_eq!((posted(&mut desk).len(), state(&desk, panes[0])), (0, None));
    write(&mut desk, panes[1], "\x1b]9;Finished\x07");
    assert_eq!(posted(&mut desk), ["~ | Finished"]);
    desk.runtime.state.preferences.alerts_for_messages = false;
    write(&mut desk, panes[1], "\x1b]9;Finished again\x07");
    assert_eq!(posted(&mut desk), [""; 0]);
}

#[test]
fn the_bell_marks_a_hidden_terminal_without_an_alert() {
    let (mut desk, panes) = tabs(2);
    write(&mut desk, panes[0], "\x07");
    assert_eq!(desk.runtime.state.panes[&panes[0]].session.detail, "bell");
    assert_eq!(desk.runtime.state.waiting(), [panes[0]]);
    write(&mut desk, panes[1], "\x07");
    assert_eq!(state(&desk, panes[1]), None);
    assert_eq!(posted(&mut desk), [""; 0]);
}

#[test]
fn a_status_counts_for_more_than_a_notification() {
    let (mut desk, panes) = tabs(2);
    write(&mut desk, panes[0], "\x1b]9;Hello\x07");
    posted(&mut desk);
    report(&mut desk, panes[0], "working", "");
    write(&mut desk, panes[0], "\x1b]777;notify;Claude Code;Waiting\x07\x07");
    assert_eq!(state(&desk, panes[0]), Some(State::Working));
    // Both at once, in either order.
    write(&mut desk, panes[0], "\x1b]9;Waiting\x07\x1b]7501;state=blocked:app=codex\x07");
    assert_eq!(posted(&mut desk), ["Codex needs you | ~"]);
}

#[test]
fn waiting_sessions_are_visited_in_order() {
    let (mut desk, panes) = tabs(4);
    report(&mut desk, panes[2], "done", "");
    report(&mut desk, panes[1], "blocked", "");
    report(&mut desk, panes[0], "blocked", "");
    assert_eq!(desk.runtime.state.waiting(), [panes[1], panes[0], panes[2]]);
    assert!(desk.runtime.state.tray_shows.has_waiting);
    let mut visited = Vec::new();
    for _ in 0..4 {
        desk.runtime.update(|term, tx| term.show_waiting(tx));
        desk.settle();
        visited.push(desk.window().selected_index());
    }
    // The one that was done is no longer news after the visit.
    assert_eq!(visited, [1, 0, 2, 1]);
}

#[test]
fn an_alert_from_the_overlay_opens_it() {
    let (mut desk, panes) = tabs(1);
    desk.runtime.update(|term, tx| {
        term.toggle_overlay(tx);
        term.close_overlay();
    });
    desk.settle();
    let hidden = desk.runtime.state.overlay.tabs[0].focused;
    report(&mut desk, hidden, "blocked", "");
    assert_eq!(posted(&mut desk).len(), 1);
    desk.runtime.update(|term, tx| term.show_waiting(tx));
    assert!(desk.runtime.state.is_overlay_open);
    assert_eq!(desk.runtime.state.window_of_pane(hidden).unwrap().key, OVERLAY);
    // Going to a window closes it again, because it could cover the terminal.
    desk.runtime.update(|term, tx| term.show_pane(panes[0], tx));
    assert!(!desk.runtime.state.is_overlay_open);
}
