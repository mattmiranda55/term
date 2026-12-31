//! Picking the shell and the folder of new terminals.

use std::path::PathBuf;
use std::sync::Arc;

use rune::Key;
use rune::prefs::Prefs;

use super::desk::Desk;
use crate::preferences::Preferences;
use crate::settings;
use crate::shell::Shell;
use crate::shells;

fn open_settings(desk: &mut Desk) {
    desk.press(Key::Command(','), false, false);
    desk.key = settings::KEY.to_string();
    desk.settle();
    desk.runtime.update(|term, _| term.page.show_tab(3));
    desk.settle();
}

fn pick(desk: &mut Desk, button: &str, id: &str) {
    desk.click_on(button);
    desk.with(|window| window.resolve_popup(Some(id))).unwrap();
    desk.settle();
}

fn choose(desk: &mut Desk, button: &str, path: &str) {
    pick(desk, button, "choose");
    desk.with(|window| window.resolve_file_dialog(Some(PathBuf::from(path)))).unwrap();
    desk.settle();
}

/// The folder of the newest terminal.
fn folder(desk: &Desk) -> String {
    desk.runtime.state.panes.values().last().unwrap().session.location.clone()
}

#[test]
fn new_windows_start_in_the_start_folder() {
    let mut desk = Desk::new();
    let home = std::env::home_dir().unwrap().to_string_lossy().into_owned();
    assert_eq!(folder(&desk), home);
    open_settings(&mut desk);
    choose(&mut desk, "start-folder", "/usr/lib");
    desk.runtime.update(|term, _| term.new_window());
    assert_eq!(folder(&desk), "/usr/lib");

    desk.runtime.state.preferences.start_folder = Some("/usr/gone".to_string());
    desk.settle();
    assert!(desk.has("folder-gone"));
    desk.runtime.update(|term, _| term.new_window());
    assert_eq!(folder(&desk), home);

    pick(&mut desk, "start-folder", "home");
    assert_eq!(desk.runtime.state.preferences.start_folder, None);
    assert!(!desk.has("folder-gone"));
}

#[test]
fn only_a_program_can_be_the_shell() {
    let mut desk = Desk::new();
    open_settings(&mut desk);
    choose(&mut desk, "shell", "/bin/bash");
    assert_eq!(desk.runtime.state.preferences.shell.as_deref(), Some("/bin/bash"));
    choose(&mut desk, "shell", "/etc/hosts");
    assert!(desk.has("start-error"));
    assert_eq!(desk.runtime.state.preferences.shell.as_deref(), Some("/bin/bash"));
    pick(&mut desk, "shell", "default");
    assert_eq!(desk.runtime.state.preferences.shell, None);
    assert!(!desk.has("start-error"));
}

#[test]
fn the_shell_and_the_folder_are_saved() {
    let path = std::env::temp_dir().join(format!("term-shells-{}.json", std::process::id()));
    let mut preferences = Preferences::load(Prefs::at(&path));
    assert_eq!((&preferences.shell, &preferences.start_folder), (&None, &None));
    preferences.shell = Some("/bin/bash".to_string());
    preferences.start_folder = Some("/usr/lib".to_string());
    preferences.save();
    let again = Preferences::load(Prefs::at(&path));
    std::fs::remove_file(&path).unwrap();
    assert_eq!((again.shell, again.start_folder), (preferences.shell, preferences.start_folder));
}

#[test]
#[cfg(unix)]
fn the_picked_shell_starts_as_a_login_shell_in_its_folder() {
    let folder = std::env::temp_dir().join(format!("term-shell-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    // Bash reads its login files from here, so the user's own are left alone.
    let mut command = shells::command(Some("/bin/bash"));
    command.env("HOME", &folder);
    command.cwd("/usr/lib");
    let mut shell = Shell::start(80, 24, super::style(), command, Arc::new(|| {}));
    shell.text("echo \"$0 $PWD $SHELL\"\r");
    super::wait_until(&mut shell, |shell| super::shows(shell, "-bash /usr/lib /bin/bash"));
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_shell_that_is_gone_is_not_started() {
    assert_eq!(shells::command(Some("/bin/gone")), shells::command(None));
    assert!(!shells::can_start("/bin"));
}
