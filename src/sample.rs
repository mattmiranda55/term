//! Screens for `--snap`, which draws to a file without opening a window.

use rune::TextEdit;

use crate::app::Term;
use crate::find::Find;
use crate::machines::{Machines, Profile};
use crate::pane::Pane;
use crate::saved::SavedLayout;
use crate::session::{Kind, Session};
use crate::shell::{ProgramStatus, Shell, State};
use crate::ssh::Target;
use crate::tabs::{Direction, Tab};
use crate::templates::Template;
use crate::theme::MachineColor;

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
    term.panes.get_mut(&pane).unwrap().lost = Some("web1".to_string());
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
    let ask = ProgramStatus {
        state: State::Blocked,
        app: Some("claude-code".to_string()),
        message: Some("Wants to run a command".to_string()),
    };
    let splits: [&[&str]; 3] = [&["term", "api"], &["term", "api", "logs", "~"], &["a folder with quite a long name", "website", "api"]];
    for (number, names) in splits.into_iter().enumerate() {
        let mut tab = term.make_tab();
        let pose = |term: &mut Term, tab: &Tab, name: &str| {
            let pane = term.panes.get_mut(&tab.focused).unwrap();
            pane.is_posed = true;
            pane.session.name = name.to_string();
            pane.session.status = (number == 2 && name == "website").then(|| ask.clone());
        };
        pose(term, &tab, names[0]);
        for name in &names[1..] {
            let split = term.make_tab();
            pose(term, &split, name);
            tab.insert(split, tab.focused, Direction::Right);
        }
        term.windows[1].tabs.push(tab);
    }
    term.windows[1].is_focused = true;
    term.windows[1].has_sidebar = true;
    let window = &mut term.windows[1];
    window.selected = window.tabs[2].id;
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
    write(pane, SAMPLE);
}

fn write(pane: &mut Pane, output: &str) {
    let (input, _) = std::sync::mpsc::channel();
    let mut shell = Shell::screen(97, 26, pane.style, input);
    shell.write_to_screen(output.as_bytes());
    shell.update_rows();
    pane.shell = Some(shell);
}

const SAMPLE: &str = "\x1b[1;32mmatt@mac\x1b[0m \x1b[34m~/dev/term\x1b[0m $ ls\r\n\
    \x1b[1;34msrc\x1b[0m  Cargo.toml  \x1b[3mREADME.md\x1b[0m  \x1b[4mlink\x1b[0m\r\n\
    \x1b[41m red \x1b[42m green \x1b[44m blue \x1b[0m \x1b[7m inverse \x1b[0m \x1b[2mfaint\x1b[0m\r\n\
    \x1b[38;2;255;136;0mtrue color\x1b[0m  \x1b[38;5;201m256 color\x1b[0m\r\n\
    ┌──────┬──────┐\r\n│ 日本 │ café │\r\n└──────┴──────┘\r\n\
    0123456789012345678901234567890123456789\r\n$ ";

const EDITS: &str = "\x1b[34m~/dev/shop\x1b[0m \x1b[35mcheckout\x1b[0m $ git log --oneline -6\r\n\
    \x1b[33m8f2c1ab\x1b[0m Show shipping cost before payment\r\n\
    \x1b[33m41d90e7\x1b[0m Keep the cart when a session ends\r\n\
    \x1b[33mc6b7f02\x1b[0m Add gift cards to checkout\r\n\
    \x1b[33m9a3e5d4\x1b[0m Round tax once per order\r\n\
    \x1b[33me07b118\x1b[0m Load product photos on scroll\r\n\
    \x1b[33m2d5fa96\x1b[0m Move prices to their own table\r\n\
    \x1b[34m~/dev/shop\x1b[0m \x1b[35mcheckout\x1b[0m $ git diff --stat\r\n\
    \x20src/cart.ts      | 18 \x1b[32m++++++++++++\x1b[31m------\x1b[0m\r\n\
    \x20src/checkout.ts  | 42 \x1b[32m+++++++++++++++++++\x1b[31m---\x1b[0m\r\n\
    \x20tests/cart.ts    | 27 \x1b[32m+++++++++++++++\x1b[0m\r\n\
    \x203 files changed, 74 insertions(+), 13 deletions(-)\r\n\
    \x1b[34m~/dev/shop\x1b[0m \x1b[35mcheckout\x1b[0m $ ";

const TESTS: &str = "\x1b[34m~/dev/shop\x1b[0m \x1b[35mcheckout\x1b[0m $ npm test\r\n\r\n\
    \x20\x1b[32m✓\x1b[0m cart keeps its items \x1b[2m12 ms\x1b[0m\r\n\
    \x20\x1b[32m✓\x1b[0m cart totals include tax \x1b[2m4 ms\x1b[0m\r\n\
    \x20\x1b[32m✓\x1b[0m gift card covers part of an order \x1b[2m9 ms\x1b[0m\r\n\
    \x20\x1b[32m✓\x1b[0m shipping shows before payment \x1b[2m31 ms\x1b[0m\r\n\r\n\
    \x20\x1b[1mTests\x1b[0m  \x1b[32m4 passed\x1b[0m (4)\r\n\r\n\
    \x1b[34m~/dev/shop\x1b[0m \x1b[35mcheckout\x1b[0m $ ";

const LOGS: &str = "\x1b[32mdeploy@web1\x1b[0m:\x1b[34m/srv/shop\x1b[0m$ tail -4 log/access.log\r\n\
    GET /cart 200 14ms\r\nGET /products/42 200 9ms\r\nPOST /checkout 201 88ms\r\nGET /orders/1093 200 11ms\r\n\
    \x1b[32mdeploy@web1\x1b[0m:\x1b[34m/srv/shop\x1b[0m$ ";

/// The pictures in the README: a window with the sidebar, one with the jump box, the settings and the overlay.
pub fn readme(term: &mut Term) {
    let status = |state, app: &str| Some(ProgramStatus { state, app: Some(app.to_string()), message: None });
    let local = |name: &str, detail: &str, status: Option<ProgramStatus>| {
        let mut session = Session::starting_in(name);
        session.detail = detail.to_string();
        session.kind = if status.is_some() { Kind::Running } else { Kind::Ready };
        session.status = status;
        session
    };
    let web = Target { host: "10.0.0.1".to_string(), user: "deploy".to_string(), port: String::new() };
    let mut remote = Session::starting_in("shop");
    (remote.kind, remote.target) = (Kind::Remote, Some(web));
    remote.machine_color = Some(MachineColor::Red);
    let tab = |term: &mut Term, session: Session, output: &str| -> Tab {
        let tab = term.make_tab();
        let pane = term.panes.get_mut(&tab.focused).unwrap();
        pane.session = session;
        pane.is_posed = true;
        write(pane, output);
        pane.tint();
        tab
    };
    let profile = |name: &str, host: &str, user: &str| Profile {
        name: name.to_string(),
        host: host.to_string(),
        user: user.to_string(),
        port: String::new(),
    };
    let profiles = vec![profile("web1", "10.0.0.1", "deploy"), profile("database", "db.example.com", "admin")];
    term.machines = Machines::new(profiles, Default::default());
    term.machines.colors.insert(term.machines.all[0].id.clone(), MachineColor::Red);

    let mut first = tab(term, local("shop", "checkout", None), EDITS);
    let (left, selected) = (first.focused, first.id);
    first.insert(tab(term, local("shop", "checkout", None), TESTS), left, Direction::Right);
    let others = [
        tab(term, local("api", "needs you", status(State::Blocked, "claude-code")), EDITS),
        tab(term, local("docs", "working", status(State::Working, "codex")), EDITS),
        tab(term, remote.clone(), LOGS),
    ];
    let layout = SavedLayout { name: "shop".to_string(), tab: term.save_tab(&first) };
    term.preferences.layouts = vec![layout];
    term.open_window(first, None, Some((1140.0, 460.0)));
    let window = &mut term.windows[0];
    window.tabs.extend(others);
    window.selected = selected;
    window.is_focused = true;
    window.has_sidebar = true;
    window.bar_width = 700.0;

    let second = tab(term, remote, LOGS);
    term.open_window(second, None, None);
    let key = term.windows[1].key.clone();
    term.open_jump(&key);

    let quick = tab(term, local("shop", "checkout", None), TESTS);
    term.overlay.insert(quick, 0);
    term.open_overlay();
    term.reveal = None;
    term.overlay.is_focused = true;
}

/// The box with past commands and templates, in a window and in the overlay.
pub fn recall(term: &mut Term) {
    readme(term);
    let template = |name: &str, command: &str| Template { name: name.to_string(), command: command.to_string() };
    term.preferences.templates = vec![
        template("gco", "git checkout {{branch=main}}"),
        template("dl", "docker logs -f --tail {{lines=100}} {{container}}"),
        template("mig", "php artisan migrate --database={{database}}"),
    ];
    term.history.commands = [
        "git push -u origin checkout",
        "docker logs -f --tail 50 shop-web",
        "git checkout -b gift-cards",
        "php artisan migrate --database=orders",
        "composer install --no-dev --optimize-autoloader",
        "ssh deploy@10.0.0.1 -t 'cd /srv/shop && tail -f log/access.log'",
        "git rebase -i origin/main",
        "docker compose up -d",
        "git log --oneline -6",
        "npm test",
    ]
    .map(str::to_string)
    .to_vec();
    let key = term.windows[1].key.clone();
    term.open_recall(&key);
    term.open_recall(crate::app::OVERLAY);
}

/// A template with its blanks.
pub fn template(term: &mut Term) {
    recall(term);
    for key in [term.windows[1].key.clone(), crate::app::OVERLAY.to_string()] {
        term.show_template(&key, 1);
    }
}
