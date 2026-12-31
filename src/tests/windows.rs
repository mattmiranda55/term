//! Tabs, splits and windows, through the keyboard and the mouse.

use rune::{Key, QuitReason};

use super::desk::Desk;
use crate::system::tests::{answer_with, asked};

fn tabs(desk: &Desk) -> Vec<u64> {
    desk.window().tabs.iter().map(|tab| tab.id).collect()
}

fn panes(desk: &Desk) -> Vec<u64> {
    desk.window().selected_tab().unwrap().panes()
}

fn focused(desk: &Desk) -> u64 {
    desk.window().selected_tab().unwrap().focused
}

#[test]
fn new_tabs_open_after_the_selected_one() {
    let mut desk = Desk::new();
    desk.command('t', false);
    desk.command('t', false);
    let [first, second, third] = tabs(&desk)[..] else { panic!("expected 3 tabs") };
    assert_eq!(desk.window().selected, third);
    desk.press(Key::Command('1'), false, false);
    assert_eq!(desk.window().selected, first);
    desk.command('t', false);
    let selected = desk.window().selected;
    assert_eq!(tabs(&desk), [first, selected, second, third]);
    desk.command(']', true);
    assert_eq!(desk.window().selected, second);
    desk.command('[', true);
    desk.command('[', true);
    desk.command('[', true);
    assert_eq!(desk.window().selected, third);
}

#[test]
fn typing_goes_to_the_shell_in_view() {
    let mut desk = Desk::new();
    desk.type_text("a");
    desk.command('t', false);
    desk.type_text("b");
    desk.command('d', false);
    desk.type_text("c");
    desk.press(Key::Left, false, true);
    desk.type_text("d");
    assert_eq!([0, 1, 2].map(|index| desk.typed(index)), ["a", "bd", "c"]);
}

#[test]
fn clicking_selects_and_closes_tabs() {
    let mut desk = Desk::new();
    desk.command('t', false);
    desk.settle();
    let [first, second] = tabs(&desk)[..] else { panic!("expected 2 tabs") };
    desk.click_on(&format!("tab-{first}"));
    assert_eq!(desk.window().selected, first);
    desk.click_on("new-tab");
    assert_eq!(tabs(&desk).len(), 3);
    desk.settle();
    let (x, y) = desk.find(&format!("tab-{second}/close"));
    desk.with(|window| window.pointer_move(x, y));
    desk.settle();
    desk.click((x, y));
    assert_eq!(tabs(&desk).len(), 2);
    assert!(!tabs(&desk).contains(&second));
}

#[test]
fn splits_fit_their_shells() {
    let mut desk = Desk::new();
    desk.command('d', false);
    desk.command('d', true);
    let ids = panes(&desk);
    let sizes: Vec<(u16, u16)> = ids.iter().map(|id| desk.runtime.state.panes[id].size()).collect();
    assert_eq!(sizes, [(47, 26), (47, 13), (47, 13)]);
    assert_eq!(focused(&desk), ids[2]);
    desk.press(Key::Up, false, true);
    assert_eq!(focused(&desk), ids[1]);
    desk.click_on(&format!("pane-{}", ids[0]));
    assert_eq!(focused(&desk), ids[0]);

    let (x, y) = desk.find("divider-[]");
    desk.drag((x, y + 40.0), (x - 160.0, y + 40.0));
    assert_eq!(desk.runtime.state.panes[&ids[0]].size().0, 27);
    desk.click((x - 160.0, y + 40.0));
    desk.click((x - 160.0, y + 40.0));
    assert_eq!(desk.runtime.state.panes[&ids[0]].size().0, 47);

    desk.command('w', false);
    assert_eq!(panes(&desk), ids[1..]);
    assert_eq!(desk.runtime.state.panes[&ids[1]].size(), (97, 13));
}

#[test]
fn hidden_tabs_follow_the_window_size() {
    let mut desk = Desk::new();
    desk.command('t', false);
    desk.with(|window| window.set_viewport((500.0, 400.0), 2.0));
    desk.draw();
    desk.draw();
    let sizes: Vec<_> = desk.runtime.state.panes.values().map(|pane| pane.size()).collect();
    assert_eq!(sizes[0], sizes[1]);
    assert_eq!(sizes[0].0, 60);
}

#[test]
fn the_last_tab_closes_its_window() {
    let mut desk = Desk::new();
    desk.command('n', false);
    assert_eq!(desk.runtime.state.windows.len(), 2);
    desk.go_to(1);
    desk.command('w', false);
    assert_eq!(desk.runtime.state.windows.len(), 1);
    assert_eq!(desk.runtime.shared_window_keys(), [desk.runtime.state.windows[0].key.as_str()]);
    assert_eq!(desk.runtime.state.panes.len(), 1);
}

#[test]
fn dragging_a_tab_moves_it_in_the_row() {
    let mut desk = Desk::new();
    desk.command('t', false);
    desk.command('t', false);
    desk.settle();
    let [first, second, third] = tabs(&desk)[..] else { panic!("expected 3 tabs") };
    let (from, to) = (desk.find(&format!("tab-{first}")), desk.find(&format!("tab-{second}")));
    desk.start_drag(from, (to.0 + 8.0, to.1));
    assert!(desk.has("insertion"));
    desk.with(|window| window.pointer_up(to.0 + 8.0, to.1));
    desk.draw();
    assert_eq!(tabs(&desk), [second, first, third]);
    assert_eq!(desk.window().selected, first);
    assert!(!desk.has("insertion"));
}

#[test]
fn dragging_a_tab_onto_a_terminal_splits_it() {
    let mut desk = Desk::new();
    desk.command('t', false);
    desk.settle();
    let [first, second] = tabs(&desk)[..] else { panic!("expected 2 tabs") };
    let from = desk.find(&format!("tab-{second}"));
    // The dragged tab is the one in view, so the one before it shows for the drop.
    desk.start_drag(from, (760.0, 250.0));
    assert_eq!(desk.window().selected, first);
    assert!(desk.has("drop"));
    desk.with(|window| window.pointer_up(760.0, 250.0));
    desk.draw();
    desk.draw();
    assert_eq!(tabs(&desk), [first]);
    assert_eq!(panes(&desk).len(), 2);
    assert_eq!(focused(&desk), panes(&desk)[1]);
    assert!(!desk.has("drop"));
}

#[test]
fn escape_cancels_a_drag() {
    let mut desk = Desk::new();
    desk.command('t', false);
    desk.settle();
    let before = tabs(&desk);
    let from = desk.find(&format!("tab-{}", before[1]));
    desk.start_drag(from, (760.0, 250.0));
    desk.with(|window| window.key(rune::KeyEvent { key: Key::Escape, mods: Default::default() }));
    desk.with(|window| window.pointer_up(760.0, 250.0));
    desk.draw();
    assert_eq!((tabs(&desk), desk.window().selected), (before.clone(), before[1]));
    assert_eq!(desk.typed(1), "");
}

#[test]
fn dragging_the_grip_moves_a_terminal() {
    let mut desk = Desk::new();
    desk.command('d', false);
    let [left, right] = panes(&desk)[..] else { panic!("expected 2 panes") };
    let from = desk.find(&format!("pane-{left}/grip"));
    desk.drag(from, (790.0, 250.0));
    assert_eq!(panes(&desk), [right, left]);
    let from = desk.find(&format!("pane-{left}/grip"));
    let bar = desk.find("new-tab");
    desk.drag(from, bar);
    assert_eq!(tabs(&desk).len(), 2);
    assert_eq!(panes(&desk), [left]);
}

#[test]
fn dragging_out_of_every_window_opens_a_new_one() {
    let mut desk = Desk::new();
    desk.command('t', false);
    desk.settle();
    let second = tabs(&desk)[1];
    let from = desk.find(&format!("tab-{second}"));
    desk.with(|window| window.set_window_pixels(Some((400, 100))));
    desk.drag(from, (900.0, 700.0));
    assert_eq!(desk.runtime.state.windows.len(), 2);
    assert_eq!(tabs(&desk).len(), 1);
    assert_eq!(desk.runtime.state.windows[1].tabs[0].id, second);
}

#[test]
fn closing_and_quitting_ask_about_running_programs() {
    let mut desk = Desk::with_real_shells();
    let id = focused(&desk);
    let mut command = portable_pty::CommandBuilder::new("/bin/zsh");
    command.args(["-f", "-i"]);
    let style = desk.runtime.state.style;
    let shell = crate::shell::Shell::start(80, 24, style, command, std::sync::Arc::new(|| {}));
    desk.runtime.state.panes.get_mut(&id).unwrap().shell = Some(shell);
    desk.runtime.state.panes.get_mut(&id).unwrap().shell.as_mut().unwrap().paste("sleep 100\n");
    let start = std::time::Instant::now();
    while desk.runtime.state.panes[&id].shell.as_ref().unwrap().running_program().is_none() {
        assert!(start.elapsed().as_secs() < 10, "sleep did not start in 10 s");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    desk.command('w', false);
    assert_eq!(asked(), ["Close while sleep is running? | Closing ends sleep. | Close"]);
    let key = desk.key.clone();
    assert!(!desk.runtime.request_close_window(&key));
    assert_eq!(asked().len(), 1);
    desk.runtime.request_quit(QuitReason::User);
    assert_eq!(asked(), ["Quit Term while sleep is running? | Quitting ends sleep and closes every shell. | Quit"]);
    assert!(!desk.runtime.quitted());
    answer_with(true);
    desk.command('w', false);
    assert!(desk.runtime.state.windows.is_empty() && desk.runtime.state.panes.is_empty());
}

#[test]
fn new_tabs_and_splits_start_in_the_same_folder() {
    let mut desk = Desk::new();
    let folder = std::env::temp_dir().join(format!("term-folder-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.to_string_lossy().into_owned();
    let location = |desk: &Desk| desk.runtime.state.panes[&focused(desk)].session.location.clone();
    let home = location(&desk);
    let first = focused(&desk);
    desk.runtime.update(|term, _| term.panes.get_mut(&first).unwrap().session.location = path.clone());
    desk.command('t', false);
    assert_eq!(location(&desk), path);
    desk.command('d', false);
    assert_eq!(location(&desk), path);
    std::fs::remove_dir(&folder).unwrap();
    desk.command('t', false);
    assert_eq!(location(&desk), home, "the folder is gone");
}
