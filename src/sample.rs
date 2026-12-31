//! Screens for `--snap`, which draws to a file without opening a window.

use rune::TextEdit;

use crate::app::Term;
use crate::find::Find;
use crate::machines::{Machines, Profile};
use crate::pane::Pane;
use crate::saved::SavedLayout;
use crate::shell::Shell;
use crate::tabs::Direction;

/// The overlay, and a window with three tabs and a split.
pub fn sample(term: &mut Term) {
    let tab = term.make_tab();
    term.overlay.insert(tab, 0);
    let second = term.make_tab();
    term.overlay.insert(second, 0);
    term.open_overlay();
    term.reveal = None;
    term.overlay.is_focused = true;

    let mut first = term.make_tab();
    let (split, pane) = (term.make_tab(), first.focused);
    first.insert(split, pane, Direction::Right);
    let selected = first.id;
    let (second, third) = (term.make_tab(), term.make_tab());
    term.open_window(first, None, None);
    let window = &mut term.windows[0];
    window.insert(second, 1);
    window.insert(third, 2);
    window.selected = selected;
    window.is_focused = true;
    window.bar_width = 700.0;
    window.find = Some(Find { query: TextEdit::new("re"), has_keyboard: true });
    for (pane, name) in term.panes.values_mut().zip(["term", "a folder with quite a long name", "term", "~", "api", "a folder with quite a long name"]) {
        pane.session.name = name.to_string();
        fill(pane);
    }
    term.open_settings();

    let fourth = term.make_tab();
    let pane = fourth.focused;
    term.open_window(fourth, None, None);
    let pane = term.panes.get_mut(&pane).unwrap();
    pane.session.name = "term".to_string();
    pane.session.detail = "main".to_string();
    fill(pane);
    term.windows[1].is_focused = true;
    term.windows[1].has_sidebar = true;
    let profile = |name: &str, host: &str, user: &str| Profile {
        name: name.to_string(),
        host: host.to_string(),
        user: user.to_string(),
        port: String::new(),
    };
    let profiles = vec![
        profile("web1", "10.0.0.1", "deploy"),
        profile("web1-root", "10.0.0.1", "root"),
        profile("database", "db.example.com", "admin"),
    ];
    term.machines = Machines::new(profiles, Default::default());

    let tabs = [("website", &term.windows[0].tabs[0]), ("api", &term.windows[0].tabs[1])];
    let layouts = tabs.map(|(name, tab)| SavedLayout { name: name.to_string(), tab: term.save_tab(tab) });
    term.preferences.layouts = layouts.to_vec();

    let fifth = term.make_tab();
    let pane = fifth.focused;
    term.open_window(fifth, None, None);
    fill(term.panes.get_mut(&pane).unwrap());
    let key = term.windows[2].key.clone();
    term.open_jump(&key);
}

fn fill(pane: &mut Pane) {
    let (input, _) = std::sync::mpsc::channel();
    let mut shell = Shell::screen(97, 26, pane.style, input);
    shell.write_to_screen(
        "\x1b[1;32mmatt@mac\x1b[0m \x1b[34m~/dev/term\x1b[0m $ ls\r\n\
         \x1b[1;34msrc\x1b[0m  Cargo.toml  \x1b[3mREADME.md\x1b[0m  \x1b[4mlink\x1b[0m\r\n\
         \x1b[41m red \x1b[42m green \x1b[44m blue \x1b[0m \x1b[7m inverse \x1b[0m \x1b[2mfaint\x1b[0m\r\n\
         \x1b[38;2;255;136;0mtrue color\x1b[0m  \x1b[38;5;201m256 color\x1b[0m\r\n\
         ┌──────┬──────┐\r\n│ 日本 │ café │\r\n└──────┴──────┘\r\n\
         0123456789012345678901234567890123456789\r\n$ "
            .as_bytes(),
    );
    shell.update_rows();
    pane.shell = Some(shell);
}
