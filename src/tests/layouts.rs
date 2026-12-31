//! Saving a tab as a layout and opening it again.

use rune::{Key, KeyEvent, Mods};

use super::desk::Desk;
use crate::app::OVERLAY;
use crate::saved::SavedTab;
use crate::settings;
use crate::system::tests::{answer_with, asked};

fn press(desk: &mut Desk, key: Key) {
    desk.with(|window| window.key(KeyEvent { key, mods: Mods::default() }));
    desk.settle();
}

fn save_as(desk: &mut Desk, name: &str) {
    desk.command('s', true);
    desk.settle();
    desk.type_text(name);
    desk.settle();
    press(desk, Key::Enter);
}

fn names(desk: &Desk) -> Vec<&str> {
    desk.runtime.state.preferences.layouts.iter().map(|layout| layout.name.as_str()).collect()
}

fn shown(desk: &Desk) -> SavedTab {
    desk.runtime.state.save_tab(desk.window().selected_tab().unwrap())
}

/// A tab with two terminals side by side, in different folders.
fn desk() -> Desk {
    let mut desk = Desk::new();
    desk.command('d', false);
    let ids: Vec<u64> = desk.window().tabs[0].panes();
    desk.runtime.update(|term, _| {
        for (id, folder) in ids.iter().zip(["/usr/lib", "/usr/bin"]) {
            term.panes.get_mut(id).unwrap().session.location = folder.to_string();
        }
    });
    desk
}

#[test]
fn a_layout_opens_with_its_shortcut() {
    let mut desk = desk();
    let old = shown(&desk);
    save_as(&mut desk, "web");
    assert!(!desk.has("layout"));
    assert_eq!(names(&desk), ["web"]);
    assert_eq!(desk.typed(1), "", "nothing typed in the box reaches the shell");
    desk.command('t', false);
    desk.press(Key::Command('1'), false, true);
    assert_eq!(desk.window().tabs.len(), 3);
    assert_eq!(shown(&desk), old);
    desk.press(Key::Command('2'), false, true);
    assert_eq!(desk.window().tabs.len(), 3, "there is no second layout");

    // Saving with the same name replaces it.
    desk.command('d', true);
    let new = shown(&desk);
    save_as(&mut desk, "web");
    assert_eq!(names(&desk), ["web"]);
    assert_eq!(desk.runtime.state.preferences.layouts[0].tab, new);
}

#[test]
fn a_layout_needs_a_name() {
    let mut desk = desk();
    save_as(&mut desk, " ");
    assert!(desk.has("layout"));
    press(&mut desk, Key::Escape);
    assert!(!desk.has("layout"));
    assert!(names(&desk).is_empty());
    desk.type_text("x");
    assert_eq!(desk.typed(1), "x");
}

#[test]
fn layouts_open_from_the_jump_box_and_the_overlay() {
    let mut desk = desk();
    let old = shown(&desk);
    save_as(&mut desk, "web");
    desk.command('k', false);
    desk.settle();
    desk.type_text("open web");
    desk.settle();
    press(&mut desk, Key::Enter);
    assert_eq!((desk.window().tabs.len(), shown(&desk)), (2, old.clone()));

    desk.runtime.update(|term, tx| term.toggle_overlay(tx));
    desk.runtime.update(|term, _| term.open_layout(OVERLAY, 0));
    assert_eq!(desk.runtime.state.windows.len(), 2);
    desk.go_to(1);
    assert_eq!(shown(&desk), old);
}

#[test]
fn a_layout_can_be_removed_in_the_settings() {
    let mut desk = desk();
    save_as(&mut desk, "web");
    save_as(&mut desk, "api");
    desk.press(Key::Command(','), false, false);
    desk.key = settings::KEY.to_string();
    desk.runtime.update(|term, _| term.page.show_tab(2));
    desk.settle();
    desk.click_on("remove-layout-0");
    assert_eq!(asked(), ["Remove the layout \"web\"? | Tabs that are open stay open. | Remove"]);
    assert_eq!(names(&desk).len(), 2);
    answer_with(true);
    desk.click_on("remove-layout-0");
    assert_eq!(names(&desk), ["api"]);
}
