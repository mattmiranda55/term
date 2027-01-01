//! The user's own themes.

use std::path::PathBuf;

use rune::prefs::Prefs;
use rune::{Key, Tx};

use super::desk::Desk;
use crate::preferences::Preferences;
use crate::settings;
use crate::system;
use crate::theme::{THEMES, Theme};

fn settings() -> Desk {
    let mut desk = Desk::new();
    desk.press(Key::Command(','), false, false);
    desk.key = settings::KEY.to_string();
    desk.settle();
    desk
}

fn own(desk: &Desk) -> &[Theme] {
    &desk.runtime.state.preferences.themes
}

/// Writes a theme file and imports it.
fn import(desk: &mut Desk, name: &str, text: &str) {
    let folder = std::env::temp_dir().join(format!("term-theme-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file: PathBuf = folder.join(name);
    std::fs::write(&file, text).unwrap();
    desk.runtime.update(|term, tx: &mut Tx| term.import_theme(&file, tx));
    std::fs::remove_dir_all(&folder).unwrap();
    desk.settle();
}

#[test]
fn the_colors_in_use_can_be_saved_as_a_theme() {
    let mut desk = settings();
    desk.click_on("theme-tokyo-night");
    // Too close to the background to read, but it is what the user picked.
    desk.runtime.state.preferences.look.background = Some(0x1b2a24);
    desk.runtime.state.preferences.look.text = Some(0x2b3a34);
    desk.runtime.update(|term, _| term.look_changed());
    let before = desk.runtime.state.colors;
    desk.settle();
    desk.with(|window| window.wheel_event(rune::WheelEvent::new(0.0, -300.0).at(260.0, 400.0)));
    desk.settle();
    desk.click_on("save-theme");
    desk.settle();
    assert_eq!(desk.runtime.state.colors, before);
    assert!(!desk.runtime.state.preferences.look.has_custom_colors());
    assert_eq!((own(&desk).len(), own(&desk)[0].name.as_ref()), (1, "Tokyo Night 2"));

    // The keyboard is in the name, with all of it selected.
    desk.type_text("Moss");
    assert_eq!(own(&desk)[0].name, "Moss");
    desk.click_on("theme-nord");
    desk.settle();
    assert!(!desk.has("delete-theme"));
    desk.click_on("theme-own-1");
    desk.settle();
    assert_eq!(desk.runtime.state.colors, before);
    system::tests::answer_with(true);
    desk.click_on("delete-theme");
    assert_eq!(system::tests::asked(), ["Delete Moss? | Term goes back to its default theme. | Delete"]);
    assert_eq!((own(&desk).len(), desk.runtime.state.preferences.look.theme.as_str()), (0, "default"));
}

#[test]
fn own_themes_survive_a_restart() {
    let path = std::env::temp_dir().join(format!("term-themes-{}.json", std::process::id()));
    let mut preferences = Preferences::load(Prefs::at(&path));
    assert_eq!(preferences.themes, []);
    preferences.themes = vec![
        Theme { id: "own-1".into(), name: "Mine".into(), ..THEMES[2].clone() },
        Theme { id: "own-2".into(), name: "Other".into(), ..THEMES[3].clone() },
    ];
    preferences.save();
    assert_eq!(preferences.error, None);
    assert_eq!(Preferences::load(Prefs::at(&path)).themes, preferences.themes);
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn a_ghostty_theme_can_be_imported() {
    let mut desk = settings();
    let text = "# Mocha\npalette = 0=#45475a\npalette = 4 = 89b4fa\npalette = 200=#010203\nbackground = #1e1e2e\n\
                foreground = cdd6f4\ncursor-color = #fff\nselection-background = #585b70\n";
    import(&mut desk, "Mocha", text);
    let [theme] = own(&desk) else { panic!() };
    assert_eq!((theme.name.as_ref(), theme.background, theme.text, theme.cursor), ("Mocha", 0x1e1e2e, 0xcdd6f4, 0xffffff));
    assert_eq!((theme.selection, theme.selected_text), (0x585b70, 0xcdd6f4));
    assert_eq!((theme.palette[0], theme.palette[4]), (0x45475a, 0x89b4fa));
    assert_eq!(theme.palette[1], THEMES[0].palette[1], "the file does not have this one");
    assert_eq!(desk.runtime.state.colors.screen.background, 0x1e1e2e, "it is in use right away");
    import(&mut desk, "Mocha", text);
    assert_eq!(own(&desk)[1].name, "Mocha 2");
}

#[test]
fn an_iterm_theme_can_be_imported() {
    let color = |name: &str, [r, g, b]: [f32; 3], space: &str| {
        format!(
            "\t<key>{name}</key>\n\t<dict>\n\t\t<key>Alpha Component</key>\n\t\t<real>1</real>\n\
             \t\t<key>Blue Component</key>\n\t\t<real>{b}</real>\n\t\t<key>Color Space</key>\n\t\t<string>{space}</string>\n\
             \t\t<key>Green Component</key>\n\t\t<real>{g}</real>\n\t\t<key>Red Component</key>\n\t\t<real>{r}</real>\n\t</dict>\n"
        )
    };
    let colors = [
        color("Ansi 1 Color", [0.5, 0.25, 0.0], "sRGB"),
        color("Background Color", [1.0, 1.0, 1.0], "P3"),
        color("Foreground Color", [0.0, 0.0, 0.0], "sRGB"),
        color("Ansi 2 Color", [0.4, 0.7, 0.4], "P3"),
        color("Background Color (Dark)", [0.0, 0.0, 0.0], "sRGB"),
    ];
    let text = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n{}</dict>\n</plist>\n",
        colors.concat()
    );
    let mut desk = settings();
    import(&mut desk, "Paper.itermcolors", &text);
    let [theme] = own(&desk) else { panic!() };
    assert_eq!((theme.name.as_ref(), theme.background, theme.text), ("Paper", 0xffffff, 0x000000));
    // The same green is further out in sRGB, which is narrower.
    assert_eq!((theme.palette[1], theme.palette[2]), (0x804000, 0x46b55c));
    assert_eq!(theme.palette[3], THEMES[1].palette[3], "from the light theme, because the background is light");
}

#[test]
fn a_file_that_is_no_theme_is_left_out() {
    let mut desk = settings();
    import(&mut desk, "notes.txt", "a = b\nshopping list\n");
    assert!(desk.has("theme-error") && own(&desk).is_empty());
    desk.click_on("theme-light");
    desk.settle();
    assert!(!desk.has("theme-error"));
}
