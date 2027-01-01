//! Templates: their blanks, opening one with Tab, and the settings.

use rune::{Key, KeyEvent, Mods};

use super::desk::Desk;
use crate::settings;
use crate::system::tests::{answer_with, asked};
use crate::templates::{Parts, Template};

fn press_with(desk: &mut Desk, key: Key, mods: Mods) {
    desk.with(|window| window.key(KeyEvent { key, mods }));
    desk.settle();
}

fn press(desk: &mut Desk, key: Key) {
    press_with(desk, key, Mods::default());
}

fn template(name: &str, command: &str) -> Template {
    Template { name: name.to_string(), command: command.to_string() }
}

fn desk() -> Desk {
    let mut desk = Desk::new();
    desk.runtime.update(|term, _| {
        term.preferences.templates = vec![
            template("gs", "git status"),
            template("dl", "docker logs -f --tail {{lines=100}} {{container}}"),
        ];
        let past = ["docker logs -f --tail 50 web", "ls", "docker logs -f --tail 100 api", "docker logs -f --tail 100 web"];
        term.history.commands = past.map(str::to_string).to_vec();
    });
    desk
}

/// Types at the prompt, and shows it as the shell would.
fn type_at_prompt(desk: &mut Desk, text: &str) {
    desk.type_text(text);
    show(desk, &format!("\r\x1b[K$ {text}"));
}

fn show(desk: &mut Desk, text: &str) {
    desk.runtime.update(|term, _| {
        term.panes.values_mut().next().unwrap().shell.as_mut().unwrap().write_to_screen(text.as_bytes());
    });
}

fn fills(desk: &Desk) -> bool {
    desk.window().fill.is_some()
}

#[test]
fn a_command_is_split_at_its_blanks() {
    let parts = Parts::new("ssh {{user=matt}}@{{host}} -t 'cd {{ folder }}; echo {{host}}'");
    let blanks: Vec<(&str, &str)> = parts.blanks.iter().map(|blank| (&*blank.name, &*blank.standard)).collect();
    assert_eq!(blanks, [("user", "matt"), ("host", ""), ("folder", "")]);
    assert_eq!(parts.fill(&["root", "web1", "/srv"]), "ssh root@web1 -t 'cd /srv; echo web1'");
}

#[test]
fn braces_of_other_programs_stay() {
    for command in ["docker ps --format '{{.Names}}'", "docker inspect -f '{{json .State}}'", "echo ${HOME} {{", "a {{}} b"] {
        let parts = Parts::new(command);
        assert!(parts.blanks.is_empty(), "{command}");
        assert_eq!(parts.fill(&[]), command);
    }
    assert_eq!(Parts::new("echo {{{name}}}").fill(&["x"]), "echo {x}");
}

#[test]
fn earlier_values_come_from_commands_that_look_the_same() {
    let values = |command: &str, past: &str| Parts::new(command).values_in(past);
    assert_eq!(values("git checkout {{branch}}", "git checkout main"), Some(vec!["main".to_string()]));
    assert_eq!(values("cp {{a}} {{b}}", "cp x y"), Some(vec!["x".to_string(), "y".to_string()]));
    assert_eq!(values("cd {{dir}} && ls", "cd src && ls -la"), None);
    assert_eq!(values("git checkout {{branch}}", "git checkout "), None);
    assert_eq!(values("echo {{a}} {{a}}", "echo x y"), None);
    assert_eq!(values("echo {{a}}{{b}}", "echo xy"), None);
}

#[test]
fn tab_types_a_template_without_blanks() {
    let mut desk = desk();
    type_at_prompt(&mut desk, "gs");
    press(&mut desk, Key::Tab);
    assert_eq!(desk.typed(0), "gs\x7f\x7fgit status");
    assert!(!fills(&desk));
}

#[test]
fn the_blanks_are_filled_in_one_after_another() {
    let mut desk = desk();
    type_at_prompt(&mut desk, "dl");
    press(&mut desk, Key::Tab);
    assert!(fills(&desk));
    // The standard value is selected, so typing replaces it.
    desk.type_text("20");
    press(&mut desk, Key::Tab);
    desk.type_text("db");
    press(&mut desk, Key::Enter);
    assert!(!fills(&desk));
    assert_eq!(desk.typed(0), "dl\x7f\x7fdocker logs -f --tail 20 db");
}

#[test]
fn return_goes_to_the_next_empty_blank_first() {
    let mut desk = desk();
    type_at_prompt(&mut desk, "dl");
    press(&mut desk, Key::Tab);
    press(&mut desk, Key::Enter);
    assert!(fills(&desk));
    // Up goes through what was used before, and Down comes back.
    for (key, value) in [(Key::Up, "web"), (Key::Up, "api"), (Key::Up, "api"), (Key::Down, "web"), (Key::Up, "api")] {
        press(&mut desk, key);
        assert_eq!(desk.window().fill.as_ref().unwrap().shown(), ["100", value]);
    }
    press(&mut desk, Key::Enter);
    assert_eq!(desk.typed(0), "dl\x7f\x7fdocker logs -f --tail 100 api");
}

#[test]
fn escape_leaves_the_line_as_it_was() {
    let mut desk = desk();
    type_at_prompt(&mut desk, "dl");
    press(&mut desk, Key::Tab);
    press(&mut desk, Key::Escape);
    assert!(!fills(&desk));
    assert_eq!(desk.typed(0), "dl");
}

#[test]
fn tab_still_completes_everything_else() {
    let tabs = |before: &dyn Fn(&mut Desk)| {
        let mut desk = desk();
        before(&mut desk);
        desk.typed(0);
        press(&mut desk, Key::Tab);
        desk.typed(0) == "\t"
    };
    assert!(tabs(&|desk| type_at_prompt(desk, "g")), "only part of a name");
    assert!(tabs(&|desk| type_at_prompt(desk, "cd gs")), "not the first word");
    assert!(tabs(&|desk| desk.type_text("gs")), "the screen does not show it, as with a password");
    assert!(tabs(&|desk| {
        type_at_prompt(desk, "gs");
        press(desk, Key::Left);
    }), "the cursor moved");
    assert!(tabs(&|desk| {
        show(desk, "\x1b[?1049h");
        type_at_prompt(desk, "gs");
    }), "an editor is open");
    assert!(!tabs(&|desk| {
        type_at_prompt(desk, "ls");
        press(desk, Key::Enter);
        type_at_prompt(desk, "gsx");
        press(desk, Key::Backspace);
        show(desk, "\r\x1b[K$ gs");
    }), "a new line after a mistake");
}

/// A real shell echoes, erases and redraws its line in its own way.
#[cfg(unix)]
#[test]
fn a_template_opens_in_real_shells() {
    for (program, arguments) in [("/bin/zsh", ["-f", "-i"]), ("/bin/bash", ["--norc", "-i"])] {
        if !std::path::Path::new(program).exists() {
            continue;
        }
        let mut desk = desk();
        let mut command = portable_pty::CommandBuilder::new(program);
        command.args(arguments);
        command.env("TERM", "xterm-256color");
        command.env("HISTFILE", "/dev/null");
        command.env("PS1", "ready> ");
        desk.runtime.update(|term, _| {
            let style = term.style;
            term.preferences.templates[0].command = "echo one two".to_string();
            let pane = term.panes.values_mut().next().unwrap();
            pane.shell = Some(crate::shell::Shell::start(80, 20, style, command, std::sync::Arc::new(|| {})));
        });
        wait_for(&mut desk, "ready>");
        desk.type_text("gs");
        wait_for(&mut desk, "ready> gs");
        press(&mut desk, Key::Tab);
        wait_for(&mut desk, "ready> echo one two");
        press(&mut desk, Key::Enter);
        // The second prompt also shows that what was typed is forgotten after Return.
        wait_for(&mut desk, "ready>");
        desk.type_text("gs");
        wait_for(&mut desk, "ready> gs");
        press(&mut desk, Key::Tab);
        wait_for(&mut desk, "ready> echo one two");
    }
}

/// Waits until the line with the cursor shows exactly this.
#[cfg(unix)]
fn wait_for(desk: &mut Desk, line: &str) {
    let start = std::time::Instant::now();
    loop {
        let shown = desk.runtime.state.panes.values().next().unwrap().shell.as_ref().unwrap().text_before_cursor();
        if shown.replace('\0', " ").trim_end() == line {
            return;
        }
        assert!(start.elapsed().as_secs() < 10, "{line:?} did not appear, only {shown:?}");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

#[test]
fn templates_are_changed_in_the_settings_and_kept() {
    let mut desk = desk();
    desk.press(Key::Command(','), false, false);
    desk.key = settings::KEY.to_string();
    desk.runtime.update(|term, _| term.page.show_tab(3));
    desk.settle();
    desk.click_on("add-template");
    desk.settle();
    desk.type_text("gs");
    desk.settle();
    assert!(desk.has("template-problem-2"), "it has no command, and the name is taken");
    desk.type_text("x");
    press(&mut desk, Key::Tab);
    desk.type_text("git stash");
    desk.settle();
    assert!(!desk.has("template-problem-2"));
    let names = |desk: &Desk| -> Vec<String> {
        desk.runtime.state.preferences.templates.iter().map(|template| template.name.clone()).collect()
    };
    assert_eq!(desk.runtime.state.preferences.templates[2], template("gsx", "git stash"));

    answer_with(false);
    desk.click_on("remove-template-0");
    assert_eq!(asked(), ["Remove the template \"gs\"? | git status | Remove"]);
    assert_eq!(names(&desk), ["gs", "dl", "gsx"]);
    answer_with(true);
    desk.click_on("remove-template-0");
    assert_eq!(names(&desk), ["dl", "gsx"]);
}
