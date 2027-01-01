//! The machines, the sidebar and the jump box.

use rune::{Key, KeyEvent, Mods};

use super::desk::Desk;
use crate::machines::{ConfigHost, Machines, Profile, parse_config};
use crate::ssh::Target;
use crate::system;
use crate::tabs::PaneId;
use crate::theme::MachineColor;

const CONFIG: &str = r#"
Host *
  User nobody
Host web1 web1-alt
  HostName 10.0.0.1
  User deploy
Host web1user
  HostName=10.0.0.1
  User "someone"
  User ignored
# Host commented
Host github.com
  User git
Match host web1
  Port 99
Host db
  HostName db.%h.example.com
  Port 2200
Host web1
  User later
"#;

fn host(alias: &str, name: Option<&str>, user: Option<&str>, port: Option<&str>) -> ConfigHost {
    let text = |value: Option<&str>| value.map(str::to_string);
    ConfigHost { alias: alias.to_string(), host_name: text(name), user: text(user), port: text(port) }
}

fn profile(name: &str, host: &str, user: &str, port: &str) -> Profile {
    let [name, host, user, port] = [name, host, user, port].map(str::to_string);
    Profile { name, host, user, port }
}

#[test]
fn the_config_is_read() {
    assert_eq!(
        parse_config(CONFIG),
        [
            host("web1", Some("10.0.0.1"), Some("deploy"), None),
            host("web1-alt", Some("10.0.0.1"), Some("deploy"), None),
            host("web1user", Some("10.0.0.1"), Some("someone"), None),
            host("github.com", None, Some("git"), None),
            host("db", Some("db.%h.example.com"), None, Some("2200")),
        ]
    );
}

fn machines() -> Machines {
    let mut machines = Machines::new(vec![profile("web1-root", "10.0.0.1", "root", "")], Default::default());
    machines.set_config(parse_config(CONFIG));
    machines
}

#[test]
fn logins_to_one_server_make_one_machine() {
    let machines = machines();
    let names: Vec<&str> = machines.all.iter().map(|machine| machine.name.as_str()).collect();
    assert_eq!(names, ["web1", "db"], "a git host is left out");
    let labels: Vec<&str> = machines.all[0].logins.iter().map(|login| login.label.as_str()).collect();
    assert_eq!(labels, ["root", "deploy", "alt", "user"]);
    let commands: Vec<&str> = machines.all[0].logins.iter().map(|login| login.connection.command.as_str()).collect();
    assert_eq!(commands, ["ssh root@10.0.0.1", "ssh web1", "ssh web1-alt", "ssh web1user"]);
    assert_eq!(machines.all[1].logins[0].address, "db.db.example.com");
}

#[test]
fn a_running_ssh_finds_its_machine_and_login() {
    let machines = machines();
    let target = |command: &str| {
        Target::from_command(&command.split(' ').map(str::to_string).collect::<Vec<_>>()).unwrap()
    };
    assert_eq!(machines.name(&target("ssh web1user")), "web1");
    assert_eq!(machines.name(&target("ssh deploy@10.0.0.1")), "web1");
    assert_eq!(machines.name(&target("ssh -p 2200 db.db.example.com")), "db");
    assert_eq!(machines.name(&target("ssh elsewhere")), "elsewhere");
    let login = |command: &str| machines.all[0].login(&target(command)).map(|login| login.label.clone());
    assert_eq!(login("ssh web1user").as_deref(), Some("user"));
    assert_eq!(login("ssh root@10.0.0.1").as_deref(), Some("root"));
    assert_eq!(login("ssh other@10.0.0.1"), None);
}

#[test]
fn an_unsafe_login_is_refused() {
    let problem = |name, host, user, port| profile(name, host, user, port).problem();
    assert_eq!(problem("a", "10.0.0.1", "", ""), None);
    assert_eq!(problem("a", "::1", "me.too", "22"), None);
    assert_eq!(problem(" ", "b", "", ""), Some("Enter a name."));
    for host in ["", "a b", "a;ls", "-oProxyCommand=x", "$(ls)"] {
        assert_eq!(problem("a", host, "", ""), Some("Enter a host name or IP address."), "{host}");
    }
    for user in ["a b", "-l", "a`ls`", "a@b"] {
        assert!(problem("a", "b", user, "").is_some(), "{user}");
    }
    for port in ["0", "65536", "+22", "x"] {
        assert_eq!(problem("a", "b", "", port), Some("Enter a port from 1 to 65535."), "{port}");
    }
}

#[test]
fn an_unusual_alias_is_quoted() {
    let mut machines = Machines::default();
    machines.set_config(vec![host("it's;ls", None, None, None), host("-v", None, None, None)]);
    let commands: Vec<&str> = machines.all.iter().map(|machine| machine.logins[0].connection.command.as_str()).collect();
    assert_eq!(commands, [r"ssh -- 'it'\''s;ls'", "ssh -- '-v'"]);
}

/// A window with its sidebar open, and the machines above.
fn desk() -> Desk {
    let mut desk = Desk::new();
    desk.runtime.update(|term, _| term.machines = machines());
    desk.click_on("toggle-sidebar");
    desk.settle();
    desk
}

fn panes(desk: &Desk) -> Vec<PaneId> {
    desk.window().tabs.iter().flat_map(|tab| tab.panes()).collect()
}

fn escape(desk: &mut Desk) {
    desk.with(|window| window.key(KeyEvent { key: Key::Escape, mods: Mods::default() }));
    desk.settle();
}

fn enter(desk: &mut Desk) {
    desk.with(|window| window.key(KeyEvent { key: Key::Enter, mods: Mods::default() }));
    desk.settle();
}

/// Picks from the menu that is open.
fn pick(desk: &mut Desk, id: &str) {
    desk.with(|window| window.resolve_popup(Some(id))).unwrap();
    desk.settle();
}

#[test]
fn the_sidebar_takes_the_place_of_the_tabs() {
    let mut desk = Desk::new();
    assert!(desk.has("tabs"));
    let width = desk.window().area.width;
    desk.click_on("toggle-sidebar");
    desk.settle();
    assert!(!desk.has("tabs") && desk.has("sidebar"));
    let area = desk.window().area;
    assert_eq!((area.x, area.width), (212.0, width - 220.0));
    assert_eq!(area.y + area.height, desk.window().size.1 - 8.0);
    desk.type_text("ls");
    assert_eq!(desk.typed(0), "ls", "the terminal keeps the keyboard");
    desk.click_on("toggle-sidebar");
    desk.settle();
    assert!(desk.has("tabs"));
    assert_eq!(desk.window().area.width, width);
}

#[test]
fn a_session_in_the_sidebar_can_be_shown_and_closed() {
    let mut desk = desk();
    desk.command('t', false);
    desk.command('d', false);
    desk.settle();
    let ids = panes(&desk);
    assert_eq!(ids.len(), 3);
    desk.click_on(&format!("session-{}", ids[0]));
    assert_eq!(desk.window().selected_index(), 0);
    desk.click_on(&format!("session-{}", ids[1]));
    assert_eq!(desk.window().selected_tab().unwrap().focused, ids[1]);
    desk.type_text("x");
    assert_eq!(desk.typed(1), "x");
    desk.click_on(&format!("session-{}/close", ids[1]));
    desk.settle();
    assert_eq!(panes(&desk), [ids[0], ids[2]]);
}

#[test]
fn the_splits_of_a_tab_share_a_row_on_each_machine() {
    let mut desk = desk();
    desk.command('d', false);
    desk.command('d', false);
    desk.command('t', false);
    desk.settle();
    let ids = panes(&desk);
    let place = |desk: &mut Desk, pane: PaneId| desk.find(&format!("session-{pane}"));
    let places = [0, 1, 2, 3].map(|index| place(&mut desk, ids[index]));
    assert!(places[0].1 == places[1].1 && places[1].1 == places[2].1 && places[2].1 < places[3].1);
    assert!(places[0].0 < places[1].0 && places[1].0 < places[2].0);
    let target = Target { host: "db".to_string(), user: String::new(), port: String::new() };
    desk.runtime.update(|term, _| {
        let pane = term.panes.get_mut(&ids[1]).unwrap();
        pane.is_posed = true;
        pane.session.target = Some(target);
    });
    desk.settle();
    let places = [0, 1, 2, 3].map(|index| place(&mut desk, ids[index]));
    assert!(places[0].1 == places[2].1 && places[2].1 < places[3].1 && places[3].1 < places[1].1);
    desk.click(places[1]);
    assert_eq!(desk.window().selected_tab().unwrap().focused, ids[1]);
}

#[test]
fn a_login_connects_in_a_new_tab() {
    let mut desk = desk();
    // Four logins do not fit as buttons.
    let web1 = desk.runtime.state.machines.all[0].id.clone();
    let db = desk.runtime.state.machines.all[1].id.clone();
    desk.click_on(&format!("group-{db}/add"));
    desk.settle();
    assert_eq!(desk.typed(1), "ssh db\r");
    let session = &desk.runtime.state.panes[&panes(&desk)[1]].session;
    assert_eq!(session.name, "db", "a host that was just picked counts right away");
    desk.command('d', false);
    assert_eq!(desk.typed(2), "ssh db\r", "a split connects to the same machine");
    desk.command('t', false);
    assert_eq!(desk.typed(3), "", "a new tab does not");
    desk.command('w', false);
    desk.command('w', false);

    desk.click_on(&format!("logins-{web1}"));
    pick(&mut desk, "3 split");
    assert_eq!(desk.typed(4), "ssh web1user\r");
    assert_eq!(desk.window().tabs.len(), 2);

    // Its name goes to the session that is open.
    desk.click_on(&format!("group-{db}/name"));
    assert_eq!(desk.window().selected_tab().unwrap().focused, panes(&desk)[1]);
    assert_eq!(panes(&desk).len(), 3);
}

fn open_menu(desk: &mut Desk, key: &str) {
    let (x, y) = desk.find(key);
    desk.with(|window| {
        window.secondary_down(x, y);
        window.secondary_up(x, y);
    });
    desk.draw();
}

#[test]
fn a_machine_colors_its_terminals() {
    let mut desk = desk();
    let db = desk.runtime.state.machines.all[1].id.clone();
    let plain = desk.runtime.state.panes[&panes(&desk)[0]].background();
    let is_tinted = |desk: &Desk, index: usize| {
        desk.runtime.state.panes[&panes(desk)[index]].background() != plain
    };
    desk.click_on(&format!("group-{db}/add"));
    desk.settle();
    assert!(!is_tinted(&desk, 1));
    open_menu(&mut desk, &format!("group-{db}/name"));
    pick(&mut desk, "color red");
    assert!(is_tinted(&desk, 1) && !is_tinted(&desk, 0));
    assert_eq!(desk.runtime.state.preferences.machine_colors[&db], MachineColor::Red);
    // Changing the look keeps it.
    desk.runtime.update(|term, _| term.look_changed());
    desk.settle();
    assert!(is_tinted(&desk, 1) && !is_tinted(&desk, 0));
    // The next terminal on that machine has it from the start.
    desk.command('d', false);
    desk.settle();
    assert!(is_tinted(&desk, 2));
    open_menu(&mut desk, &format!("group-{db}/name"));
    pick(&mut desk, "color none");
    assert!(!is_tinted(&desk, 1) && !is_tinted(&desk, 2));
    assert!(desk.runtime.state.preferences.machine_colors.is_empty());
}

#[test]
fn every_way_to_a_machine_has_its_color() {
    let mut machines = machines();
    machines.colors.insert(machines.all[0].id.clone(), MachineColor::Red);
    machines.colors.insert("elsewhere:22".to_string(), MachineColor::Blue);
    let color = |host: &str| machines.color(&Target { host: host.to_string(), ..Target::default() });
    assert_eq!(["web1", "web1user", "10.0.0.1"].map(color), [Some(MachineColor::Red); 3]);
    assert_eq!((color("db"), color("elsewhere")), (None, Some(MachineColor::Blue)));
}

#[test]
fn a_login_can_be_hidden() {
    let mut desk = desk();
    let db = desk.runtime.state.machines.all[1].id.clone();
    let hide = |desk: &mut Desk| {
        open_menu(desk, &format!("group-{db}/name"));
        pick(desk, "0 hide");
    };
    hide(&mut desk);
    assert!(!desk.has(&format!("group-{db}")));
    assert!(desk.runtime.state.preferences.hidden_hosts.contains("db"));
    desk.click_on("toggle-hidden");
    desk.settle();
    assert!(desk.has(&format!("group-{db}")));
    hide(&mut desk);
    assert!(desk.runtime.state.preferences.hidden_hosts.is_empty());
    assert!(!desk.has("toggle-hidden"));
}

#[test]
fn a_machine_can_be_added_changed_and_deleted() {
    let mut desk = desk();
    desk.click_on("add-machine");
    desk.settle();
    desk.type_text("box");
    enter(&mut desk);
    assert!(desk.runtime.state.editor.is_some(), "a machine without a host is not saved");
    desk.click_on("edit-host");
    desk.type_text("example.com");
    enter(&mut desk);
    assert!(desk.runtime.state.editor.is_none());
    assert_eq!(desk.runtime.state.preferences.profiles[1], profile("box", "example.com", "", ""));
    desk.type_text("k");
    assert_eq!(desk.typed(0), "k", "only what is typed after the form closes goes to the shell");

    let menu = |desk: &mut Desk, id: &str| {
        let (x, y) = desk.find("group-example.com:22/name");
        desk.with(|window| {
            window.secondary_down(x, y);
            window.secondary_up(x, y);
        });
        desk.draw();
        pick(desk, id);
    };
    menu(&mut desk, "0 edit");
    desk.type_text("es");
    escape(&mut desk);
    assert_eq!(desk.runtime.state.preferences.profiles[1].name, "box", "Escape changes nothing");
    system::tests::answer_with(true);
    menu(&mut desk, "0 delete");
    assert_eq!(desk.runtime.state.preferences.profiles.len(), 1);
    assert_eq!(
        system::tests::asked(),
        ["Delete box? | This removes the profile from Term. Open connections stay open. | Delete"]
    );
}

#[test]
fn a_split_dropped_on_the_sidebar_gets_its_own_tab() {
    let mut desk = desk();
    desk.command('d', false);
    desk.settle();
    let ids = panes(&desk);
    let from = desk.find(&format!("session-{}", ids[1]));
    desk.drag(from, (100.0, 400.0));
    assert_eq!(desk.window().tabs.len(), 2);
    let from = desk.find(&format!("session-{}", ids[1]));
    desk.drag(from, (100.0, 400.0));
    assert_eq!(desk.window().tabs.len(), 2, "a whole tab stays");
}

#[test]
fn the_jump_box_finds_sessions_and_machines() {
    let mut desk = desk();
    desk.command('t', false);
    let ids = panes(&desk);
    desk.runtime.update(|term, _| term.panes.get_mut(&ids[0]).unwrap().session.location = "/tmp/website".to_string());
    desk.command('k', false);
    desk.settle();
    assert!(desk.has("jump-0"));
    desk.type_text("site this");
    desk.settle();
    enter(&mut desk);
    assert!(!desk.has("jump"));
    assert_eq!(desk.window().selected_index(), 0);

    desk.command('k', false);
    desk.settle();
    desk.type_text("connect web1");
    desk.settle();
    for key in [Key::Down, Key::Down, Key::Up, Key::Up, Key::Up] {
        desk.with(|window| window.key(KeyEvent { key, mods: Mods::default() }));
        desk.draw();
    }
    enter(&mut desk);
    assert_eq!(desk.typed(2), "ssh web1user\r", "Up from the first one goes to the last");
    assert_eq!(desk.typed(0), "", "nothing typed in the box reaches a shell");
    assert_eq!(desk.typed(1), "");
}

#[test]
fn the_jump_box_closes() {
    let mut desk = desk();
    desk.command('k', false);
    desk.settle();
    desk.type_text("zzz");
    desk.settle();
    assert!(!desk.has("jump-0"));
    escape(&mut desk);
    assert!(!desk.has("jump"));
    desk.command('k', false);
    desk.settle();
    desk.command('k', false);
    desk.settle();
    assert!(!desk.has("jump"));
    desk.command('k', false);
    desk.settle();
    desk.click((400.0, 450.0));
    desk.settle();
    assert!(!desk.has("jump"));
    desk.type_text("a");
    assert_eq!(desk.typed(0), "a");
}

#[test]
fn a_place_can_be_connected_to_again() {
    let machines = machines();
    let command = |host: &str, user: &str, port: &str| {
        let target = Target { host: host.to_string(), user: user.to_string(), port: port.to_string() };
        machines.connection(&target).map(|connection| connection.command)
    };
    assert_eq!(command("db", "", "").as_deref(), Some("ssh db"));
    assert_eq!(command("elsewhere.example.com", "me", "2222").as_deref(), Some("ssh -p 2222 me@elsewhere.example.com"));
    assert_eq!(command("a;b", "", ""), None);
}
