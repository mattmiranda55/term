//! What was open comes back after a restart.

use rune::QuitReason;
use rune::prefs::Prefs;

use super::desk::Desk;
use crate::app::OVERLAY;
use crate::preferences::Preferences;
use crate::saved::{Place, SavedTab, SavedWindow};
use crate::ssh::Target;
use crate::tabs::{Node, Split};

fn target(host: &str) -> Target {
    Target { host: host.to_string(), ..Target::default() }
}

fn place(folder: &str) -> Node<Place> {
    Node::Pane(Place { folder: Some(folder.to_string()), target: None, program: None })
}

fn split(is_side_by_side: bool, fraction: f32, first: Node<Place>, second: Node<Place>) -> Node<Place> {
    Node::Split(Box::new(Split { is_side_by_side, fraction, first, second }))
}

/// A window with a plain tab, and one with three terminals, one of them on another machine.
fn window() -> SavedWindow {
    // The shells in these tests cannot tell their folder while they are connected.
    let remote = Node::Pane(Place { folder: None, target: Some(target("db")), program: None });
    let root = split(true, 0.25, place("/usr/bin"), split(false, 0.5, remote, place("/")));
    SavedWindow {
        tabs: vec![SavedTab { root: place("/usr/lib"), focused: 0 }, SavedTab { root, focused: 2 }],
        selected: 1,
        has_sidebar: true,
        frame: None,
    }
}

/// Without where the windows are, which the system decides.
fn saved(desk: &mut Desk) -> Vec<SavedWindow> {
    desk.runtime.update(|term, _| term.remember_windows());
    let windows = desk.runtime.state.preferences.open_windows.clone();
    windows.into_iter().map(|window| SavedWindow { frame: None, ..window }).collect()
}

fn restore(windows: Vec<SavedWindow>) -> Desk {
    let mut desk = Desk::new();
    desk.runtime.update(|term, _| {
        term.unopened = windows;
        term.restore_windows();
    });
    desk
}

#[test]
fn open_windows_are_saved_to_the_file() {
    let path = std::env::temp_dir().join(format!("term-windows-{}.json", std::process::id()));
    let mut preferences = Preferences::load(Prefs::at(&path));
    let windows = vec![SavedWindow { frame: Some((-30, 40, 1600, 1000, 2.0)), ..window() }];
    preferences.open_windows = windows.clone();
    preferences.overlay_tabs = Some(window());
    preferences.save();
    assert_eq!(preferences.error, None);
    let again = Preferences::load(Prefs::at(&path));
    assert_eq!((again.open_windows, again.overlay_tabs), (windows, Some(window())));
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn windows_open_again_in_the_same_places() {
    let mut desk = restore(vec![window()]);
    // The focused window is saved last, so that it opens in front.
    assert_eq!(saved(&mut desk)[0], window());
    // The window that every test starts with has shell 0, and the last tab has shells 2 to 4.
    assert_eq!([1, 2, 3, 4].map(|index| desk.typed(index)), ["", "", "ssh db\r", ""]);
}

#[test]
fn a_change_is_saved_without_quitting() {
    let mut desk = Desk::new();
    let count = |desk: &Desk| {
        let windows = &desk.runtime.state.preferences.open_windows;
        windows.iter().map(|window| window.tabs.len()).collect::<Vec<_>>()
    };
    desk.command('t', false);
    std::thread::sleep(std::time::Duration::from_millis(250));
    desk.command('w', false);
    std::thread::sleep(std::time::Duration::from_millis(250));
    desk.draw();
    assert_eq!(count(&desk), [1]);
    desk.command('t', false);
    desk.runtime.request_quit(QuitReason::User);
    assert_eq!(count(&desk), [2]);
}

#[test]
fn the_overlay_keeps_its_tabs_until_it_opens() {
    let mut desk = Desk::new();
    desk.runtime.update(|term, _| term.unopened_overlay = Some(window()));
    saved(&mut desk);
    assert_eq!(desk.runtime.state.preferences.overlay_tabs, Some(window()));
    desk.runtime.update(|term, tx| term.toggle_overlay(tx));
    assert_eq!(desk.runtime.state.window(OVERLAY).unwrap().tabs.len(), 2);
    let ids: Vec<u64> = desk.runtime.state.overlay.tabs.iter().map(|tab| tab.id).collect();
    for id in ids {
        desk.runtime.update(|term, tx| term.close_tab(id, tx));
    }
    saved(&mut desk);
    assert_eq!(desk.runtime.state.preferences.overlay_tabs, None);
}
