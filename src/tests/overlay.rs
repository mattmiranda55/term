//! The overlay's tabs, edges and size.

use super::desk::Desk;
use crate::app::OVERLAY;
use crate::layout::Edge;
use crate::tabs::Rect;
use rune::Key;

/// An open overlay that has the keyboard, and a window behind it.
fn overlay() -> Desk {
    let mut desk = Desk::new();
    desk.with(|window| window.window_focus(false));
    desk.key = OVERLAY.to_string();
    desk.runtime.update(|term, tx| term.toggle_overlay(tx));
    desk.runtime.window_focus(true);
    show(&mut desk);
    desk
}

/// Skips the movement.
fn show(desk: &mut Desk) {
    desk.runtime.update(|term, _| term.reveal = None);
    let Rect { width, height, .. } = frame(desk);
    desk.runtime.set_viewport((width, height), 2.0);
    desk.settle();
}

fn frame(desk: &Desk) -> Rect {
    desk.runtime.state.place.unwrap().frame
}

fn names(desk: &Desk) -> Vec<u64> {
    desk.window().tabs.iter().map(|tab| tab.id).collect()
}

#[test]
fn the_overlay_has_its_own_tabs() {
    let mut desk = overlay();
    assert_eq!((names(&desk).len(), desk.runtime.state.windows[0].tabs.len()), (1, 1));
    desk.command('t', false);
    desk.click_on("strip/new-tab");
    assert_eq!((names(&desk).len(), desk.window().selected_index()), (3, 2));
    let first = names(&desk)[0];
    desk.click_on(&format!("tab-{first}"));
    assert_eq!(desk.window().selected_index(), 0);
    desk.type_text("ls");
    assert_eq!((desk.typed(1), desk.typed(0)), ("ls".to_string(), String::new()));
    desk.command('d', false);
    assert_eq!(desk.window().tabs[0].panes().len(), 1, "it has no splits");
    desk.command('w', false);
    assert_eq!(names(&desk).len(), 2);
    assert!(!names(&desk).contains(&first));
}

#[test]
fn closing_the_last_tab_only_hides_it() {
    let mut desk = overlay();
    let tabs = names(&desk);
    desk.press(Key::Command('w'), false, false);
    assert!(!desk.runtime.state.is_overlay_open);
    assert_eq!(names(&desk), tabs);
    // Its shell ending is something else.
    let pane = desk.window().tabs[0].focused;
    desk.runtime.update(|term, tx| {
        term.toggle_overlay(tx);
        term.close_pane(pane, tx);
    });
    assert!(!desk.runtime.state.is_overlay_open && desk.window().tabs.is_empty());
    desk.runtime.update(|term, tx| term.toggle_overlay(tx));
    assert_eq!(names(&desk).len(), 1);
}

#[test]
fn a_tab_can_become_a_window() {
    let mut desk = overlay();
    desk.command('t', false);
    let moved = names(&desk)[1];
    desk.click_on("strip/pop-out");
    assert!(!desk.runtime.state.is_overlay_open);
    assert_eq!(names(&desk).len(), 1);
    let windows = &desk.runtime.state.windows;
    assert_eq!((windows.len(), windows[1].tabs[0].id), (2, moved));
}

#[test]
fn the_free_edges_resize_it() {
    let mut desk = overlay();
    assert_eq!(frame(&desk), Rect::new(395.0, 32.0, 650.0, 240.0));
    desk.drag((300.0, 238.0), (300.0, 288.0));
    assert_eq!(frame(&desk), Rect::new(395.0, 32.0, 650.0, 290.0));
    assert_eq!(desk.runtime.state.preferences.overlay_size, (650.0, 290.0));
    assert_eq!(desk.window().area, Rect::new(0.0, 34.0, 650.0, 256.0));

    desk.runtime.update(|term, _| {
        term.preferences.overlay_edge = Edge::Right;
        term.reopen_overlay();
    });
    show(&mut desk);
    assert_eq!(frame(&desk), Rect::new(960.0, 32.0, 480.0, 800.0));
    assert!(desk.has("resize-left") && !desk.has("resize-right") && !desk.has("resize-height"));
}

#[test]
fn a_movement_that_is_never_drawn_ends() {
    let mut desk = overlay();
    desk.runtime.update(|term, _| term.close_overlay());
    std::thread::sleep(std::time::Duration::from_millis(1050));
    desk.draw();
    assert!(desk.runtime.state.reveal.is_none());
}

#[test]
fn a_movement_takes_its_whole_time() {
    let mut desk = overlay();
    // At 60 frames a second, and with a few frames to appear or to leave.
    let frames = |desk: &mut Desk| {
        (0..60).position(|_| {
            desk.draw();
            desk.runtime.state.reveal.is_none()
        })
    };
    desk.runtime.update(|term, _| term.close_overlay());
    let out = frames(&mut desk).unwrap();
    assert!((8..14).contains(&out), "{out}");
    desk.runtime.update(|term, tx| term.toggle_overlay(tx));
    let back = frames(&mut desk).unwrap();
    assert!((13..19).contains(&back), "{back}");
}

#[test]
fn it_moves_out_of_the_edge_and_back() {
    let mut desk = overlay();
    let area = desk.window().area;
    desk.runtime.update(|term, _| term.close_overlay());
    desk.draw();
    desk.runtime.update(|term, tx| term.toggle_overlay(tx));
    desk.draw();
    assert!(desk.runtime.state.is_overlay_open);
    assert_eq!(desk.window().area, area, "the shell keeps its size");
    std::thread::sleep(std::time::Duration::from_millis(300));
    desk.settle();
    assert!(desk.runtime.state.is_overlay_open, "the old timer must not close it");
    assert!(desk.runtime.state.reveal.is_none());
    assert!(desk.has("resize-height"));
}

#[test]
fn a_tab_can_move_to_the_overlay() {
    let mut desk = Desk::new();
    desk.command('t', false);
    desk.command('d', false);
    desk.press(Key::Command('o'), true, false);
    // One tab stays, and the split tab became two tabs because the overlay has no splits.
    let term = &desk.runtime.state;
    let shown = |term: &crate::app::Term| term.overlay.tabs.iter().map(|tab| tab.panes()).collect::<Vec<_>>();
    assert_eq!((term.windows[0].tabs.len(), shown(term).len(), term.overlay.selected_index()), (1, 2, 1));
    assert!(shown(term).iter().all(|panes| panes.len() == 1) && term.is_overlay_open);
    desk.typed(2);
    desk.with(|window| window.window_focus(false));
    desk.key = OVERLAY.to_string();
    desk.runtime.window_focus(true);
    show(&mut desk);
    desk.type_text("ls");
    assert_eq!(desk.typed(2), "ls", "the same shell still runs");
    desk.press(Key::Command('o'), true, false);
    assert_eq!(names(&desk).len(), 2, "it is there already");
}

#[test]
fn the_last_tab_of_a_window_can_move_to_the_overlay() {
    let mut desk = Desk::new();
    let saved = {
        let term = &desk.runtime.state;
        term.save_tab(&term.windows[0].tabs[0])
    };
    desk.runtime.state.unopened_overlay = Some(crate::saved::SavedWindow {
        tabs: vec![saved],
        selected: 0,
        has_sidebar: false,
        frame: None,
    });
    desk.press(Key::Command('o'), true, false);
    let term = &desk.runtime.state;
    assert!(term.windows.is_empty() && term.unopened_overlay.is_none());
    // The tab that the overlay had the last time is still there.
    assert_eq!((term.overlay.tabs.len(), term.overlay.selected_index()), (2, 1));
}
