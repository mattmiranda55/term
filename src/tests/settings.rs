//! What the settings window changes, and what is saved.

use rune::prefs::Prefs;
use rune::{Key, WindowPlacement};

use super::desk::Desk;
use crate::preferences::Preferences;
use crate::settings;
use crate::theme::{CursorShape, THEMES};

fn open_settings(desk: &mut Desk) {
    desk.press(Key::Command(','), false, false);
    desk.key = settings::KEY.to_string();
    desk.settle();
}

#[test]
fn preferences_survive_a_restart() {
    let path = std::env::temp_dir().join(format!("term-preferences-{}.json", std::process::id()));
    let mut preferences = Preferences::load(Prefs::at(&path));
    assert_eq!((preferences.opacity, preferences.blurs, preferences.placement()), (0.8, true, None));
    preferences.look.theme = THEMES[3].id.to_string();
    preferences.look.background = Some(0x102030);
    preferences.look.font_size = 15.0;
    preferences.look.cursor_shape = CursorShape::Bar;
    preferences.opacity = 0.35;
    preferences.blurs = false;
    let place = WindowPlacement { position: (-30, 40), content_size: (900, 700), scale: 2.0, ..Default::default() };
    preferences.set_placement(&place);
    preferences.save();
    assert_eq!(preferences.error, None);

    let mut again = Preferences::load(Prefs::at(&path));
    assert_eq!(again.look, preferences.look);
    assert_eq!((again.opacity, again.blurs, again.placement()), (0.35, false, Some(place)));
    again.look.background = None;
    again.save();
    assert_eq!(Preferences::load(Prefs::at(&path)).look.background, None);
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn a_failed_save_is_shown() {
    let mut desk = Desk::new();
    // A folder cannot be made inside a file.
    desk.runtime.state.preferences = Preferences::load(Prefs::at("/dev/null/term/preferences.json"));
    open_settings(&mut desk);
    assert!(!desk.has("save-error"));
    desk.click_on("larger");
    assert!(desk.has("save-error"));
}

#[test]
fn the_settings_change_every_terminal() {
    let mut desk = Desk::new();
    let old = desk.runtime.state.style;
    let columns = |desk: &Desk| desk.runtime.state.panes.values().next().unwrap().size().0;
    assert_eq!(columns(&desk), 97);
    open_settings(&mut desk);

    let theme = &THEMES[1];
    desk.click_on(&format!("theme-{}", theme.id));
    assert_eq!(desk.runtime.state.colors.screen.background, theme.background);
    let pane = desk.runtime.state.panes.values().next().unwrap();
    assert_eq!(pane.style, desk.runtime.state.style);

    for _ in 0..3 {
        desk.click_on("larger");
    }
    assert_eq!(desk.runtime.state.preferences.look.font_size, 16.0);
    assert!(desk.runtime.state.style.cell.0 > old.cell.0);
    assert!(columns(&desk) < 97);
    for _ in 0..12 {
        desk.click_on("smaller");
    }
    assert_eq!(desk.runtime.state.preferences.look.font_size, 9.0);
}

#[test]
fn a_custom_color_can_be_dropped_again() {
    let mut desk = Desk::new();
    open_settings(&mut desk);
    assert!(!desk.has("theme-colors"));
    desk.click_on("color-Background");
    desk.settle();
    assert_eq!(desk.runtime.state.picking(), Some(settings::Part::Background));
    desk.with(|window| window.key(rune::KeyEvent { key: Key::Escape, mods: Default::default() }));
    desk.settle();
    assert_eq!(desk.runtime.state.picking(), None);
    assert_eq!(desk.runtime.state.preferences.look.background, None);
    desk.runtime.state.preferences.look.background = Some(0xffffff);
    desk.runtime.update(|term, _| term.look_changed());
    desk.draw();
    // The text has to stay readable on the new background.
    assert_eq!(desk.runtime.state.colors.screen.text, 0x1f2328);
    desk.with(|window| window.wheel_event(rune::WheelEvent::new(0.0, -300.0).at(260.0, 400.0)));
    desk.settle();
    desk.click_on("theme-colors");
    assert_eq!(desk.runtime.state.preferences.look.background, None);
}

#[test]
fn settings_open_once_and_close_with_the_keyboard() {
    let mut desk = Desk::new();
    open_settings(&mut desk);
    desk.go_to(0);
    open_settings(&mut desk);
    assert_eq!(desk.runtime.shared_window_keys().len(), 2);
    desk.command('w', false);
    assert_eq!(desk.runtime.shared_window_keys().len(), 1);
    assert_eq!(desk.runtime.state.panes.len(), 1);
    desk.go_to(0);
    open_settings(&mut desk);
    assert_eq!(desk.runtime.shared_window_keys().len(), 2);
}

#[test]
fn shortcuts_change_the_text_size() {
    let mut desk = Desk::new();
    let size = |desk: &Desk| desk.runtime.state.preferences.look.font_size;
    desk.command('=', false);
    desk.command('+', true);
    assert_eq!(size(&desk), 15.0);
    for _ in 0..3 {
        desk.command('-', false);
    }
    assert_eq!(size(&desk), 12.0);
    desk.command('0', false);
    assert_eq!(size(&desk), 13.0);
    assert_eq!(desk.typed(0), "");
}

#[test]
fn a_font_that_is_not_installed_still_has_one_width() {
    let look = crate::theme::Look { font: "No Such Font".to_string(), ..Default::default() };
    let text = crate::pane::style(&look, &look.colors(&[])).text;
    let width = |letter: &str| rune::text::advance(letter, text.clone());
    assert_eq!([width("i"), width("W")], [width("0"), width("0")]);
}

#[test]
fn the_standard_font_comes_with_term() {
    let look = crate::theme::Look::default();
    crate::pane::style(&look, &look.colors(&[]));
    for file in ["Regular", "Bold"] {
        let bytes = std::fs::read(format!("fonts/PaperMono-{file}.ttf")).unwrap();
        assert_eq!(rune::text::add_font(bytes), [look.font.as_str()]);
    }
}

/// The red, yellow and green buttons are in the top 28 points, and pictures do not show them.
#[cfg(target_os = "macos")]
#[test]
fn the_tabs_are_below_the_buttons_of_the_window() {
    let mut desk = Desk::new();
    open_settings(&mut desk);
    let (_, middle) = desk.find("tabs");
    assert!(middle - 15.0 > 28.0, "the middle of the tabs is at {middle}");
}
