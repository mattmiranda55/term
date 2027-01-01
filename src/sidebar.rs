//! Every session in a window, grouped by the machine it is on. The splits of a tab share a row.

use rune::{
    Color, El, KeyEvent, PopupAnchor, PopupItem, PopupMenu, ScrollSpec, TextEdit, TextStyle, Tx, col, el, icon, row, text,
};
use rune_kit_core::{Button, ButtonVariant, Dialog, Field, Kit, TextInput};

use crate::app::Term;
use crate::commands::Command;
use crate::drag::{self, Dragged, Spot};
use crate::icons;
use crate::jump::THIS_MACHINE;
use crate::machines::{Login, Machine, Profile, Source};
use crate::session::{Kind, Session};
use crate::shell::State;
use crate::system;
use crate::tabs::{PaneId, Tab, tab_widths};
use crate::theme::MachineColor;
use crate::window::Window;

pub const WIDTH: f32 = 212.0;
/// A machine with more logins than this gets a menu in place of a button for each.
const MOST_BUTTONS: usize = 3;
/// Leaves room beside the close button to click a split with a short name.
const NARROWEST_SPLIT: f32 = 36.0;

/// The form for a machine that Term saves.
pub struct Editor {
    pub window: String,
    /// The number of the profile, or None for a new one.
    index: Option<usize>,
    name: TextEdit,
    host: TextEdit,
    user: TextEdit,
    port: TextEdit,
}

impl Editor {
    fn profile(&self) -> Profile {
        let text = |edit: &TextEdit| edit.text.trim().to_string();
        Profile { name: text(&self.name), host: text(&self.host), user: text(&self.user), port: text(&self.port) }
    }
}

struct Group {
    id: String,
    name: String,
    /// The machine that a color belongs to. None for this one.
    color_id: Option<String>,
    /// None for this machine, and for a host that is not in the list.
    machine: Option<Machine>,
    panes: Vec<PaneId>,
}

impl Term {
    pub fn toggle_sidebar(&mut self, key: &str) {
        let Some(window) = self.window_mut(key) else { return };
        window.has_sidebar = !window.has_sidebar;
        self.set_up_native_windows();
        self.refresh_sessions();
        self.settle();
    }

    /// This machine, the others in their own order, then hosts that are not in the list. Nothing moves when you connect.
    fn groups(&self, window: &Window) -> Vec<Group> {
        let (local, mut remote): (Vec<PaneId>, Vec<PaneId>) = window
            .tabs
            .iter()
            .flat_map(|tab| tab.panes())
            .partition(|pane| self.panes[pane].session.target.is_none());
        let target = |pane: &PaneId| self.panes[pane].session.target.clone().unwrap();
        let mut groups =
            vec![Group { id: "local".to_string(), name: THIS_MACHINE.to_string(), color_id: None, machine: None, panes: local }];
        for machine in &self.machines.all {
            let panes: Vec<PaneId> = remote.extract_if(.., |pane| machine.matches(&target(pane))).collect();
            let mut shown = machine.clone();
            shown.logins.retain(|login| self.shows_hidden || !login.is_hidden);
            if !panes.is_empty() || !shown.logins.is_empty() {
                let (id, name) = (machine.id.clone(), machine.name.clone());
                groups.push(Group { color_id: Some(id.clone()), id, name, machine: Some(shown), panes });
            }
        }
        while let Some(first) = remote.first() {
            let host = target(first).host;
            let color_id = Some(self.machines.id(&target(first)));
            let panes = remote.extract_if(.., |pane| target(pane).host == host).collect();
            groups.push(Group { id: format!("host {host}"), name: host, color_id, machine: None, panes });
        }
        groups
    }

    /// The login for a session on another machine, or what a local one is doing.
    fn session_detail(&self, pane: PaneId) -> String {
        let session = &self.panes[&pane].session;
        match &session.target {
            Some(target) if session.status.is_none() => {
                if !target.user.is_empty() {
                    return target.user.clone();
                }
                let mut logins = self.machines.all.iter().filter_map(|machine| machine.login(target));
                logins.next().map_or(String::new(), |login| login.label.clone())
            }
            _ => session.detail.clone(),
        }
    }

    pub fn edit_profile(&mut self, key: &str, index: Option<usize>, tx: &mut Tx) {
        let profile = index.map(|index| self.machines.profiles[index].clone()).unwrap_or_default();
        self.editor = Some(Editor {
            window: key.to_string(),
            index,
            name: TextEdit::new(&profile.name),
            host: TextEdit::new(&profile.host),
            user: TextEdit::new(&profile.user),
            port: TextEdit::new(&profile.port),
        });
        tx.focus_in("edit-name", "input", false);
        self.settle();
    }

    fn save_profile(&mut self) {
        let Some(editor) = self.editor.take_if(|editor| editor.profile().problem().is_none()) else { return };
        match editor.index {
            Some(index) => self.machines.profiles[index] = editor.profile(),
            None => self.machines.profiles.push(editor.profile()),
        }
        self.machines_changed();
    }

    fn close_editor(&mut self) {
        self.editor = None;
        self.settle();
    }

    fn delete_profile(&mut self, index: usize) {
        let question = format!("Delete {}?", self.machines.profiles[index].name);
        if system::confirm(&question, "This removes the profile from Term. Open connections stay open.", "Delete") {
            self.machines.profiles.remove(index);
            self.machines_changed();
        }
    }

    fn machines_changed(&mut self) {
        self.machines.group();
        self.preferences.profiles.clone_from(&self.machines.profiles);
        self.preferences.hidden_hosts.clone_from(&self.machines.hidden);
        self.preferences.machine_colors.clone_from(&self.machines.colors);
        self.preferences.save();
        self.refresh_sessions();
        self.settle();
    }

    pub fn is_editing(&self, key: &str) -> bool {
        self.editor.as_ref().is_some_and(|editor| editor.window == key)
    }

    /// Offers the logins, and the colors when the menu is for a whole machine.
    fn login_menu(
        &mut self,
        key: &str,
        logins: Vec<Login>,
        machine: Option<String>,
        place: impl Into<PopupAnchor>,
        tx: &mut Tx,
    ) {
        let mut menu = if let [login] = &logins[..] {
            login_items(0, login)
        } else {
            let items = logins.iter().enumerate();
            items.fold(PopupMenu::new(), |menu, (index, login)| menu.submenu(&login.label, login_items(index, login)))
        };
        if let Some(machine) = &machine {
            let current = self.machines.colors.get(machine).copied();
            let none = PopupItem::new("color none", "None").checked(current.is_none());
            let colors = MachineColor::ALL.into_iter().fold(PopupMenu::new().item(none), |menu, color| {
                let item = PopupItem::new(format!("color {}", color.id()), color.name());
                menu.item(item.checked(current == Some(color)))
            });
            menu = if logins.is_empty() { colors } else { menu.separator().submenu("Color", colors) };
        }
        let key = key.to_string();
        tx.popup_menu(menu, place, move |term: &mut Term, picked, tx| {
            let Some((index, action)) = picked.and_then(|picked| picked.split_once(' ')) else { return };
            if index == "color" {
                let machine = machine.clone().unwrap();
                match MachineColor::from_id(action) {
                    Some(color) => term.machines.colors.insert(machine, color),
                    None => term.machines.colors.remove(&machine),
                };
                term.machines_changed();
                return;
            }
            let login = &logins[index.parse::<usize>().unwrap()];
            match (action, &login.source) {
                ("tab", _) => term.connect(&key, login.connection.clone(), false),
                ("split", _) => term.connect(&key, login.connection.clone(), true),
                ("edit", Source::Saved(index)) => term.edit_profile(&key, Some(*index), tx),
                ("delete", Source::Saved(index)) => term.delete_profile(*index),
                _ => {
                    let alias = &login.connection.name;
                    if !term.machines.hidden.remove(alias) {
                        term.machines.hidden.insert(alias.clone());
                    }
                    term.machines_changed();
                }
            }
        });
    }
}

fn login_items(index: usize, login: &Login) -> PopupMenu {
    let item = |action: &str, title: &str| PopupItem::new(format!("{index} {action}"), title);
    let menu = PopupMenu::new().item(item("tab", "Connect in New Tab")).item(item("split", "Connect in Split")).separator();
    match login.source {
        Source::Saved(_) => menu.item(item("edit", "Edit...")).item(item("delete", "Delete...").destructive(true)),
        Source::Config if login.is_hidden => menu.item(item("hide", "Show in Sidebar")),
        Source::Config => menu.item(item("hide", "Hide from Sidebar")),
    }
}

fn font(size: f32) -> TextStyle {
    TextStyle::new(size, 400.0)
}

fn medium(size: f32) -> TextStyle {
    TextStyle::new(size, 500.0)
}

pub fn view(term: &Term, window: &Window, accent: Color) -> El {
    let colors = &term.colors;
    let key = &window.key;
    let mut list = col().key("sessions").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default());
    for (index, group) in term.groups(window).into_iter().enumerate() {
        if index > 0 {
            list = list.child(el().h(8.0).shrink_by(0.0));
        }
        list = list.child(header(term, key, &group));
        let tab = |pane: &PaneId| window.tabs.iter().position(|tab| tab.contains(*pane));
        for panes in group.panes.chunk_by(|one, next| tab(one) == tab(next)) {
            list = list.child(match panes {
                [pane] => session_row(term, window, &group, *pane),
                _ => split_row(term, window, &group, panes),
            });
        }
    }
    let note = |words: &str, color| text(words).font(font(11.0)).color(color).w_full().wrap().padding(8.0).shrink_by(0.0);
    if let Some(error) = &term.machines.error {
        list = list.child(note(error, colors.failed));
    }
    if term.machines.all.is_empty() {
        let words = "No machines yet. Add one below, or add hosts to ~/.ssh/config.";
        list = list.child(note(words, colors.secondary_text));
    }
    if !term.machines.hidden.is_empty() {
        let title = if term.shows_hidden { "Leave out hidden logins" } else { "Show hidden logins" };
        let button = panel_button(term, "toggle-hidden", title, None);
        list = list.child(el().h(8.0).shrink_by(0.0)).child(
            button.on_press(|term: &mut Term, _: &mut Tx| term.shows_hidden = !term.shows_hidden),
        );
    }
    let add_key = key.clone();
    let add = panel_button(term, "add-machine", "Add machine", Some(&icons::PLUS))
        .on_press(move |term: &mut Term, tx: &mut Tx| term.edit_profile(&add_key, None, tx));
    let mut view = col().key("sidebar").w(WIDTH).h_full().shrink_by(0.0).padding(8.0).gap(4.0).child(list).child(add);
    if window.drop == Some(Spot::Sidebar) {
        let place = el().key("drop").absolute(4.0, 4.0).size(WIDTH - 8.0, window.size.1 - crate::window::TITLE_BAR - 8.0);
        view = view.child(place.radius(9.0).fill(accent.alpha(0.3)).a11y_hidden());
    }
    drag::target(view, key, |_, _, _| Some(Spot::Sidebar))
}

fn panel_button(term: &Term, key: &str, title: &str, symbol: Option<&'static rune::Icon>) -> El {
    let colors = &term.colors;
    row()
        .key(key)
        .px(7.0)
        .py(4.0)
        .gap(5.0)
        .items_center()
        .shrink_by(0.0)
        .radius(6.0)
        .hover_fill(colors.panel)
        .label(title)
        .children(symbol.map(|symbol| icon(symbol, 11.0).color(colors.secondary_text)))
        .child(text(title).font(font(12.0)).color(colors.secondary_text))
}

/// A machine's name. Clicking it goes to its first session, or connects when there is none.
fn header(term: &Term, key: &str, group: &Group) -> El {
    let colors = &term.colors;
    let is_open = !group.panes.is_empty();
    let is_local = group.id == "local";
    let logins = group.machine.as_ref().map(|machine| machine.logins.clone()).unwrap_or_default();
    let only = if let [only] = &logins[..] { Some(only.connection.clone()) } else { None };
    let machine_color = group.color_id.as_ref().and_then(|id| term.machines.colors.get(id)).copied();
    let color = match machine_color {
        None if !is_open || is_local => colors.secondary_text,
        color => colors.machine(color),
    };
    let name = text(&group.name).font(if is_open { medium(12.0) } else { font(12.0) }).color(color).truncate_middle();
    let (first, to_connect, window) = (group.panes.first().copied(), only.clone(), key.to_string());
    let name = row()
        .key("name")
        .grow(1.0)
        .min_w(0.0)
        .h(26.0)
        .items_center()
        .label(&group.name)
        .help(&group.name)
        .on_press(move |term: &mut Term, tx: &mut Tx| match (first, &to_connect) {
            (Some(pane), _) => term.show_pane(pane, tx),
            (None, Some(connection)) => term.connect(&window, connection.clone(), false),
            (None, None) if is_local => term.run(Command::NewTab, &window, tx),
            (None, None) => {}
        })
        .child(name.min_w(0.0).shrink());
    let row_key = format!("group-{}", group.id);
    let mut view = row().key(&row_key).w_full().h(26.0).shrink_by(0.0).pl(8.0).pr(4.0).gap(4.0);
    view = view.items_center().child(name);
    if is_local {
        let window = key.to_string();
        let add = add_button(term, format!("New tab on {THIS_MACHINE}"));
        view = view.child(add.on_press(move |term: &mut Term, tx: &mut Tx| term.run(Command::NewTab, &window, tx)));
    } else if let Some(connection) = only {
        let window = key.to_string();
        let help = format!("Connect to {} in a new tab ({})", connection.name, logins[0].address);
        let add = add_button(term, help);
        view = view.child(add.on_press(move |term: &mut Term, _: &mut Tx| {
            term.connect(&window, connection.clone(), false);
        }));
    } else if logins.len() > MOST_BUTTONS {
        let (window, all) = (key.to_string(), logins.clone());
        let anchor = format!("logins-{}", group.id);
        let button = small_button(term, &anchor, &format!("{} logins", logins.len()));
        view = view.child(button.on_press(move |term: &mut Term, tx: &mut Tx| {
            term.login_menu(&window, all.clone(), None, anchor.as_str(), tx);
        }));
    } else {
        for login in &logins {
            view = view.child(login_button(term, key, &row_key, login));
        }
    }
    let Some(machine) = group.color_id.clone() else { return view };
    let window = key.to_string();
    // A menu at a point gets an AutoFill item from macOS. One at a view does not.
    view.on_secondary_press(move |term: &mut Term, _, tx| {
        term.login_menu(&window, logins.clone(), Some(machine.clone()), row_key.as_str(), tx);
    })
}

fn add_button(term: &Term, help: String) -> El {
    el().key("add")
        .size(20.0, 20.0)
        .shrink_by(0.0)
        .center()
        .radius(5.0)
        .hover_fill(term.colors.panel)
        .label(&help)
        .help(help)
        .child(icon(&icons::PLUS, 12.0).color(term.colors.secondary_text))
}

fn small_button(term: &Term, key: &str, title: &str) -> El {
    row()
        .key(key)
        .h(19.0)
        .px(6.0)
        .shrink_by(0.0)
        .items_center()
        .radius(6.0)
        .fill(term.colors.button)
        .hover(term.colors.button_hover)
        .label(title)
        .child(text(title).font(font(11.0)).color(term.colors.text))
}

fn login_button(term: &Term, key: &str, row_key: &str, login: &Login) -> El {
    let (window, menu_window) = (key.to_string(), key.to_string());
    let (connection, menu_login) = (login.connection.clone(), login.clone());
    let button_key = format!("login-{}", login.label);
    let place = format!("{row_key}/{button_key}");
    small_button(term, &button_key, &login.label)
        .help(format!("Open {} in a new tab ({})", login.connection.name, login.address))
        .opacity(if login.is_hidden { 0.5 } else { 1.0 })
        .on_press(move |term: &mut Term, _: &mut Tx| term.connect(&window, connection.clone(), false))
        .on_secondary_press(move |term: &mut Term, _, tx| {
            term.login_menu(&menu_window, vec![menu_login.clone()], None, place.as_str(), tx);
        })
}

/// What the program is waiting for, or the message it sent.
fn request(session: &Session) -> Option<String> {
    let status = session.status.as_ref()?;
    let asks = matches!(status.state, State::Notice | State::Finished | State::Failed | State::Blocked);
    status.message.clone().filter(|_| asks)
}

fn request_line(term: &Term, request: &str) -> El {
    text(request).font(font(11.0)).color(term.colors.secondary_text).truncate().w_full().pl(14.0)
}

fn name<'a>(term: &Term, group: &Group, session: &'a Session) -> (&'a str, Color) {
    let colors = &term.colors;
    let name = if session.name == group.name { "~" } else { &session.name };
    (name, if session.kind == Kind::Remote { colors.machine(session.machine_color) } else { colors.text })
}

fn dot(term: &Term, session: &Session) -> El {
    el().size(6.0, 6.0).shrink_by(0.0).radius(3.0).fill(session.color(&term.colors))
}

fn session_row(term: &Term, window: &Window, group: &Group, id: PaneId) -> El {
    let colors = &term.colors;
    let session = &term.panes[&id].session;
    let tab = window.tabs.iter().find(|tab| tab.contains(id)).unwrap();
    let is_selected = tab.id == window.selected && tab.focused == id;
    let status = session.status.as_ref();
    let news = status.filter(|status| status.is_news());
    let request = request(session);
    let (name, name_color) = name(term, group, session);
    let (detail_font, detail_color) = match news {
        Some(news) => (medium(11.0), news.color(colors)),
        None => (font(11.0), colors.secondary_text),
    };
    let detail = text(term.session_detail(id)).font(detail_font).color(detail_color).truncate_middle().min_w(0.0);
    let first = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(dot(term, session))
        .child(text(name).font(font(12.0)).color(name_color).truncate_middle().min_w(0.0).shrink())
        .child(el().grow(1.0).min_w(4.0))
        .child(detail.shrink_by(4.0).group_opacity(1.0, 0.0));
    let height = if request.is_some() { 44.0 } else { 28.0 };
    let second = request.as_ref().map(|request| request_line(term, request));
    let words = col().w_full().h_full().justify_center().gap(1.0).px(9.0).child(first).children(second);
    let close = el()
        .key("close")
        .absolute(WIDTH - 16.0 - 28.0, (height - 28.0) / 2.0)
        .size(28.0, 28.0)
        .center()
        .group_opacity(0.0, 1.0)
        .label(format!("Close {name}"))
        .on_press(move |term: &mut Term, tx: &mut Tx| term.confirm_closing_pane(id, tx))
        .child(icon(&icons::CLOSE, 10.0).color(colors.text));
    let help = request.unwrap_or_else(|| session.location.clone());
    let mut view = el()
        .key(format!("session-{id}"))
        .w_full()
        .h(height)
        .shrink_by(0.0)
        .radius(7.0)
        .hover_group()
        .label(session.spoken_name())
        .a11y_selected(is_selected)
        .on_press(move |term: &mut Term, tx: &mut Tx| term.show_pane(id, tx))
        .drag_preview_label(session.name.clone())
        .child(words.a11y_hidden())
        .child(close);
    view = if is_selected { view.fill(colors.raised) } else { view.hover_fill(colors.panel) };
    if !help.is_empty() {
        view = view.help(help);
    }
    drag::source(view, Dragged { tab: tab.id, pane: Some(id) })
}

/// The splits of one tab beside each other.
fn split_row(term: &Term, window: &Window, group: &Group, panes: &[PaneId]) -> El {
    let colors = &term.colors;
    let tab = window.tabs.iter().find(|tab| tab.contains(panes[0])).unwrap();
    let status = |pane: &&PaneId| term.panes[pane].session.status.as_ref().map(|status| status.state);
    let urgent = *panes.iter().max_by_key(status).unwrap();
    let request_line = request(&term.panes[&urgent].session).map(|request| {
        el().w_full()
            .px(9.0)
            .pb(4.0)
            .on_press(move |term: &mut Term, tx: &mut Tx| term.show_pane(urgent, tx))
            .child(request_line(term, &request))
            .a11y_hidden()
    });
    // The dot, the gap and the space around them.
    let natural = |pane: &PaneId| {
        let name = name(term, group, &term.panes[pane].session).0;
        ((rune::text::advance(name, font(12.0)) + 21.0).ceil() + 1.0).max(NARROWEST_SPLIT)
    };
    let natural: Vec<f32> = panes.iter().map(natural).collect();
    let widths = tab_widths(&natural, WIDTH - 16.0 - 8.0);
    let cells = panes.iter().zip(widths).map(|(pane, width)| split(term, window, group, tab, *pane, width));
    let view = col()
        .key(format!("splits-{}", tab.id))
        .w_full()
        .shrink_by(0.0)
        .radius(7.0)
        .child(row().w_full().h(28.0).px(4.0).children(cells))
        .children(request_line);
    if tab.id == window.selected { view.fill(colors.raised) } else { view.hover_fill(colors.panel) }
}

fn split(term: &Term, window: &Window, group: &Group, tab: &Tab, id: PaneId, width: f32) -> El {
    let colors = &term.colors;
    let session = &term.panes[&id].session;
    let (name, name_color) = name(term, group, session);
    let is_selected = tab.id == window.selected;
    let has_keyboard = is_selected && tab.focused == id;
    let opacity = if is_selected && !has_keyboard { 0.6 } else { 1.0 };
    let words = text(name).font(font(12.0)).color(name_color.alpha(opacity)).truncate_middle();
    // The names leave no room for a button, so it takes the place of the dot. In a crowded row it would be in the way.
    let has_close = width >= NARROWEST_SPLIT;
    let close = el()
        .key("close")
        .absolute(0.0, 0.0)
        .size(16.0, 28.0)
        .center()
        .group_opacity(0.0, 1.0)
        .label(format!("Close {name}"))
        .on_press(move |term: &mut Term, tx: &mut Tx| term.confirm_closing_pane(id, tx))
        .child(icon(&icons::CLOSE, 8.0).color(colors.text));
    let view = row()
        .key(format!("session-{id}"))
        .size(width, 28.0)
        .shrink_by(0.0)
        .px(5.0)
        .gap(5.0)
        .items_center()
        .hover_group()
        .label(session.spoken_name())
        .a11y_selected(has_keyboard)
        .on_press(move |term: &mut Term, tx: &mut Tx| term.show_pane(id, tx))
        .drag_preview_label(session.name.clone())
        .child(dot(term, session).group_opacity(1.0, if has_close { 0.0 } else { 1.0 }))
        .child(words.min_w(0.0).shrink().a11y_hidden())
        .children(has_close.then_some(close));
    let help = request(session).unwrap_or_else(|| session.location.clone());
    let view = if help.is_empty() { view } else { view.help(help) };
    drag::source(view, Dragged { tab: tab.id, pane: Some(id) })
}

/// The form to add or change a machine, over the window that asked for it.
pub fn editor(term: &Term, key: &str, layer: &mut Vec<El>) {
    let Some(editor) = term.editor.as_ref().filter(|editor| editor.window == key) else { return };
    let kit = &Kit::neutral(term.colors.is_dark);
    let problem = editor.profile().problem();
    let note = problem.unwrap_or("Term does not store passwords. ssh asks for one in the terminal if it needs it.");
    let form = col()
        .w_full()
        .padding(16.0)
        .gap(10.0)
        .child(form_field(kit, "Name", "", &editor.name, |editor| &mut editor.name))
        .child(form_field(kit, "Host", "", &editor.host, |editor| &mut editor.host))
        .child(form_field(kit, "User", "Optional", &editor.user, |editor| &mut editor.user))
        .child(form_field(kit, "Port", "22", &editor.port, |editor| &mut editor.port))
        .child(text(note).key("note").font(kit.ty.small).color(kit.c.text_muted).w_full().wrap());
    let cancel = Button::new("Cancel").variant(ButtonVariant::Ghost);
    let buttons = row()
        .w_full()
        .px(16.0)
        .pb(16.0)
        .gap(8.0)
        .justify_end()
        .child(cancel.on_press(|term: &mut Term, _: &mut Tx| term.close_editor()).build(kit).key("cancel"))
        .child(
            Button::new("Save Profile")
                .disabled(problem.is_some())
                .on_press(|term: &mut Term, _: &mut Tx| term.save_profile())
                .build(kit)
                .key("save-profile"),
        );
    Dialog::new("editor", if editor.index.is_some() { "Edit machine" } else { "Add machine" })
        .width(380.0)
        .fit()
        .open(true)
        .on_close(Term::close_editor)
        .child(form)
        .child(buttons)
        .build(kit, layer);
}

fn form_field(kit: &Kit, name: &str, hint: &str, edit: &TextEdit, slot: fn(&mut Editor) -> &mut TextEdit) -> El {
    let input = TextInput::new(edit)
        .label(name)
        .placeholder(hint)
        .width(None)
        .on_edit(move |term: &mut Term| slot(term.editor.as_mut().unwrap()))
        .on_key_preview(|term: &mut Term, event: &KeyEvent, _: &mut Tx| {
            let is_return = event.key == rune::Key::Enter;
            if is_return {
                term.save_profile();
            }
            is_return
        });
    Field::new().label(name).control(input.build(kit).key(format!("edit-{}", name.to_lowercase()))).build(kit)
}
