//! Everything that is open, and what the user can do with it.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rune::{
    App, AppHandle, AppSpec, CloseResponse, Ime, Key, KeyEvent, Mods, QuitResponse, SharedWindowSpec, Titlebar, Tray, Tx,
    WindowHandle, WindowOptions,
};

use crate::alerts::{Alert, Alerts};
use crate::commands::{self, Command};
use crate::drag::{Dragged, Spot};
use crate::history::History;
use crate::machines::{Connection, Machines};
use crate::make_room::MakeRoom;
use crate::overlay::{self, Place, Resizing, Reveal};
use crate::pane::{self, Pane, Start};
use crate::preferences::{self, Preferences};
use crate::resume::{self, Programs};
use crate::saved::{Place as SavedPlace, SavedTab, SavedWindow};
use crate::settings;
use crate::shell::Style;
use crate::sidebar::{self, Editor};
use crate::system;
use crate::tabs::{Direction, PaneId, Rect, Tab, TabId};
use crate::theme::Colors;
use crate::tray;
use crate::update::Updates;
use crate::window::{self, Window};

/// The overlay is the app's first window, which Rune calls this.
pub const OVERLAY: &str = "main";

/// Sessions are looked up again this long after a terminal in view changes, and after a hidden one does.
const REFRESH: Duration = Duration::from_millis(200);
const HIDDEN_REFRESH: Duration = Duration::from_secs(1);
/// Nothing tells when a program starts or ends, so a sidebar in view looks this often.
const SIDEBAR_REFRESH: Duration = Duration::from_secs(1);

/// How soon to look again at something that is about to change.
const FRAME: Duration = Duration::from_millis(8);

pub struct Term {
    pub app: AppHandle<Term>,
    pub preferences: Preferences,
    pub page: settings::Page,
    pub is_settings_open: bool,
    pub colors: Colors,
    pub style: Style,
    pub panes: BTreeMap<PaneId, Pane>,
    pub overlay: Window,
    pub is_overlay_open: bool,
    /// None until the overlay first opens.
    pub place: Option<Place>,
    /// The overlay's movement in or out.
    pub reveal: Option<Reveal>,
    pub resizing: Option<Resizing>,
    pub make_room: MakeRoom<system::OtherApps>,
    overlay_handle: Arc<Mutex<Option<WindowHandle>>>,
    /// In the order they were opened.
    pub windows: Vec<Window>,
    pub machines: Machines,
    /// The sidebar lists the logins that are hidden too.
    pub shows_hidden: bool,
    pub editor: Option<Editor>,
    pub alerts: Alerts,
    pub tray: Option<Tray>,
    /// What the tray menu was last told.
    pub tray_shows: tray::Shown,
    pub updates: Updates,
    option_is_alt: bool,
    /// The tab that was selected when a drag of it began, while another one shows in its window.
    pub stepped_aside: Option<TabId>,
    /// The windows from the last time that have not been opened again yet.
    pub unopened: Vec<SavedWindow>,
    pub unopened_overlay: Option<SavedWindow>,
    /// What the find bar last looked for.
    pub last_find: String,
    pub history: History,
    next_id: u64,
    refresh_at: Option<Instant>,
}

impl Term {
    pub fn new(app: AppHandle<Term>, overlay_handle: Arc<Mutex<Option<WindowHandle>>>) -> Term {
        let preferences = Preferences::open();
        let colors = preferences.look.colors(&preferences.themes);
        let mut machines = Machines::new(preferences.profiles.clone(), preferences.hidden_hosts.clone());
        machines.colors.clone_from(&preferences.machine_colors);
        machines.read_config();
        let (width, height) = overlay::SIZE;
        Term {
            app,
            style: pane::style(&preferences.look, &colors),
            colors,
            unopened: preferences.open_windows.clone(),
            unopened_overlay: preferences.overlay_tabs.clone(),
            preferences,
            page: settings::Page::default(),
            is_settings_open: false,
            panes: BTreeMap::new(),
            overlay: Window::new(OVERLAY.to_string(), None, Rect::new(0.0, 0.0, width, height)),
            is_overlay_open: false,
            place: None,
            reveal: None,
            resizing: None,
            make_room: MakeRoom::new(system::OtherApps),
            overlay_handle,
            windows: Vec::new(),
            machines,
            shows_hidden: false,
            editor: None,
            alerts: Alerts::default(),
            tray: None,
            tray_shows: tray::Shown::default(),
            updates: Updates::default(),
            option_is_alt: false,
            stepped_aside: None,
            last_find: String::new(),
            history: History::new(),
            next_id: 1,
            refresh_at: None,
        }
    }

    pub fn id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    // Finding things

    pub fn window(&self, key: &str) -> Option<&Window> {
        if key == OVERLAY { Some(&self.overlay) } else { self.windows.iter().find(|window| window.key == key) }
    }

    pub fn window_mut(&mut self, key: &str) -> Option<&mut Window> {
        if key == OVERLAY { Some(&mut self.overlay) } else { self.windows.iter_mut().find(|window| window.key == key) }
    }

    fn all_windows(&self) -> impl Iterator<Item = &Window> {
        std::iter::once(&self.overlay).chain(&self.windows)
    }

    pub fn window_of_tab(&self, tab: TabId) -> Option<&Window> {
        self.all_windows().find(|window| window.tabs.iter().any(|open| open.id == tab))
    }

    pub fn window_of_pane(&self, pane: PaneId) -> Option<&Window> {
        self.all_windows().find(|window| window.tabs.iter().any(|tab| tab.contains(pane)))
    }

    /// The window with the keyboard.
    fn focused_window(&self) -> Option<&Window> {
        self.all_windows().find(|window| window.is_focused)
    }

    pub fn focused_pane(&mut self, key: &str) -> Option<&mut Pane> {
        let pane = self.window(key)?.selected_tab()?.focused;
        self.panes.get_mut(&pane)
    }

    fn is_shown(&self, window: &Window) -> bool {
        window.key != OVERLAY || self.is_overlay_open
    }

    // Opening and closing

    /// A tab with a new shell in it.
    pub fn make_tab(&mut self) -> Tab {
        self.start_tab(Start::default())
    }

    fn start_tab(&mut self, start: Start) -> Tab {
        let (tab, pane) = (self.id(), self.start_pane(start));
        Tab::new(tab, pane)
    }

    fn start_pane(&mut self, start: Start) -> PaneId {
        let pane = self.id();
        let app = self.app.clone();
        let wake = Arc::new(move || app.wake());
        // The folder can be gone by now, and a shell cannot start in it then.
        let folder = start.folder.filter(|folder| Path::new(folder).is_dir()).unwrap_or_else(|| self.start_folder());
        let shell = self.preferences.shell.clone();
        let mut new = Pane::new(wake, self.style, self.option_is_alt, shell, &folder, start.connection);
        // Elsewhere Term cannot tell which processes belong to a terminal.
        if cfg!(target_os = "macos") && self.preferences.continues_programs {
            new.resumes = start.resumes.filter(|program| Path::new(&program.folder).is_dir());
            new.programs = Some(Programs::new());
        }
        self.panes.insert(pane, new);
        pane
    }

    /// Where a terminal starts when nothing else says so.
    pub fn start_folder(&self) -> String {
        let folder = self.preferences.start_folder.clone().filter(|folder| Path::new(folder).is_dir());
        folder.unwrap_or_else(|| std::env::home_dir().unwrap().to_string_lossy().into_owned())
    }

    /// Does something after a while, even when no window is open.
    pub fn after(&self, wait: Duration, act: impl FnOnce(&mut Term) + Send + 'static) {
        let app = self.app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(wait);
            app.update(|term, _| act(term));
        });
    }

    pub fn new_window(&mut self) {
        let tab = self.make_tab();
        let position = self.next_position();
        self.open_window(tab, position, None);
    }

    /// Below and beside the last window. None without one.
    pub fn next_position(&self) -> Option<(f64, f64)> {
        let last = self.windows.last().and_then(|window| window.handle.as_ref()?.placement());
        last.map(|last| {
            let (x, y) = last.position;
            (f64::from(x) / last.scale + 24.0, f64::from(y) / last.scale + 24.0)
        })
    }

    /// The position is the top left corner, in points.
    pub fn open_window(&mut self, tab: Tab, position: Option<(f64, f64)>, size: Option<(f32, f32)>) {
        let last = self.preferences.placement();
        self.open_window_at(tab, size.unwrap_or(window::SIZE), |spec| match (position, last) {
            (Some(position), _) => spec.logical_position(position),
            (None, Some(last)) => spec.window_placement(last),
            (None, None) => spec.centered(),
        });
    }

    fn open_window_at(
        &mut self,
        tab: Tab,
        (width, height): (f32, f32),
        place: impl FnOnce(SharedWindowSpec<Term>) -> SharedWindowSpec<Term>,
    ) {
        let key = format!("window-{}", self.id());
        let spec = place(window_spec(&key, (width, height)));
        let handle = self.app.open_shared_window(spec);
        // The first layout corrects these. Without them, the first picture of the window would be empty.
        let area = Rect::new(0.0, window::TITLE_BAR, width, height - window::TITLE_BAR);
        let mut window = Window::new(key, Some(handle), area);
        window.bar_width = width;
        window.selected = tab.id;
        window.tabs.push(tab);
        self.windows.push(window);
        self.settle();
    }

    // Opening again what was open

    pub fn save_tab(&self, tab: &Tab) -> SavedTab {
        let place = |pane: &PaneId| {
            let pane = &self.panes[pane];
            let target = pane.session.target.clone();
            let program = pane.program_to_continue().filter(|_| target.is_none());
            SavedPlace { folder: pane.folder(), target, program }
        };
        let focused = tab.panes().iter().position(|pane| *pane == tab.focused).unwrap();
        SavedTab { root: tab.root.map(&mut |pane| place(pane)), focused }
    }

    /// Starts new shells in the same places, and continues the programs that told how.
    pub fn restore_tab(&mut self, saved: &SavedTab) -> Tab {
        let root = saved.root.map(&mut |place| {
            let connection = place.target.as_ref().and_then(|target| self.machines.connection(target));
            self.start_pane(Start { folder: place.folder.clone(), connection, resumes: place.program.clone() })
        });
        let mut tab = Tab { id: self.id(), root, focused: 0 };
        let panes = tab.panes();
        tab.focused = panes[saved.focused.min(panes.len() - 1)];
        tab
    }

    fn save_window(&self, window: &Window) -> SavedWindow {
        let place = window.handle.as_ref().and_then(WindowHandle::placement);
        SavedWindow {
            tabs: window.tabs.iter().map(|tab| self.save_tab(tab)).collect(),
            selected: window.selected_index(),
            has_sidebar: window.has_sidebar,
            // A full screen would come back as a window of that size.
            frame: place.filter(|place| !place.full_screen).map(|place| preferences::frame(&place)),
        }
    }

    /// Saves what is open, when that changed.
    pub fn remember_windows(&mut self) {
        let mut open: Vec<&Window> = self.windows.iter().collect();
        // The last one to open again ends up in front.
        open.sort_by_key(|window| window.is_focused);
        let open: Vec<SavedWindow> = open.into_iter().map(|window| self.save_window(window)).collect();
        let windows: Vec<SavedWindow> = self.unopened.iter().cloned().chain(open).collect();
        let overlay = (!self.overlay.tabs.is_empty()).then(|| self.save_window(&self.overlay));
        let overlay = self.unopened_overlay.clone().or(overlay);
        if windows != self.preferences.open_windows || overlay != self.preferences.overlay_tabs {
            (self.preferences.open_windows, self.preferences.overlay_tabs) = (windows, overlay);
            self.preferences.save();
        }
    }

    /// Opens the windows from the last time, or a new one when there were none.
    pub fn restore_windows(&mut self) {
        let saved = std::mem::take(&mut self.unopened);
        for window in &saved {
            let mut tabs: Vec<Tab> = window.tabs.iter().map(|tab| self.restore_tab(tab)).collect();
            if tabs.is_empty() {
                continue;
            }
            let selected = tabs[window.selected.min(tabs.len() - 1)].id;
            let first = tabs.remove(0);
            match window.frame {
                Some(frame) => {
                    let place = preferences::placement(frame);
                    let (width, height) = place.content_size;
                    let size = ((f64::from(width) / place.scale) as f32, (f64::from(height) / place.scale) as f32);
                    self.open_window_at(first, size, |spec| spec.window_placement(place));
                }
                None => self.open_window(first, None, None),
            }
            let opened = self.windows.last_mut().unwrap();
            opened.tabs.extend(tabs);
            opened.selected = selected;
            opened.has_sidebar = window.has_sidebar;
        }
        if self.windows.is_empty() {
            self.new_window();
        }
        self.settle();
        self.follow_connection();
    }

    /// Gives the overlay its tabs from the last time, or a new one.
    pub fn fill_overlay(&mut self) {
        let Some(saved) = self.unopened_overlay.take().filter(|saved| !saved.tabs.is_empty()) else {
            let tab = self.make_tab();
            self.overlay.insert(tab, 0);
            return;
        };
        self.overlay.tabs = saved.tabs.iter().map(|tab| self.restore_tab(tab)).collect();
        self.overlay.selected = self.overlay.tabs[saved.selected.min(saved.tabs.len() - 1)].id;
        self.follow_connection();
    }

    /// Shows the look that is in the preferences.
    pub fn look_changed(&mut self) {
        self.colors = self.preferences.look.colors(&self.preferences.themes);
        self.style = pane::style(&self.preferences.look, &self.colors);
        for pane in self.panes.values_mut() {
            pane.restyle(self.style);
        }
        self.settle();
        self.set_up_native_windows();
    }

    /// Opens a shell that connects, in a new tab or beside the terminal in use.
    pub fn connect(&mut self, key: &str, connection: Connection, in_split: bool) {
        let start = Start { connection: Some(connection), ..Start::default() };
        if in_split {
            self.split(key, Direction::Right, start);
        } else {
            self.new_tab(key, start);
        }
        self.follow_connection();
    }

    pub fn follow_connection(&mut self) {
        self.refresh_sessions();
        self.refresh_after(pane::CONNECTING);
        self.app.wake();
    }

    fn new_tab(&mut self, key: &str, start: Start) {
        let tab = self.start_tab(start);
        let window = self.window_mut(key).unwrap();
        window.insert(tab, window.selected_index() + 1);
        self.settle();
    }

    fn split(&mut self, key: &str, side: Direction, start: Start) {
        let window = self.window(key).unwrap();
        let Some(tab) = window.selected_tab() else { return };
        let (id, pane) = (tab.id, tab.focused);
        if !tab.can_split(pane, side, window.area) {
            system::beep();
            return;
        }
        let new = self.start_tab(start);
        self.tab_mut(id).unwrap().insert(new, pane, side);
        self.settle();
    }

    pub fn tab_mut(&mut self, id: TabId) -> Option<&mut Tab> {
        let windows = std::iter::once(&mut self.overlay).chain(&mut self.windows);
        windows.flat_map(|window| &mut window.tabs).find(|tab| tab.id == id)
    }

    /// Takes a tab out of its window. Its shells keep running. An empty window closes.
    pub fn take_tab(&mut self, id: TabId, tx: &mut Tx) -> Option<Tab> {
        let key = self.window_of_tab(id)?.key.clone();
        let window = self.window_mut(&key).unwrap();
        let tab = window.remove(id);
        if window.tabs.is_empty() {
            self.close_window(&key, tx);
        }
        Some(tab)
    }

    /// The next window opens where the last one closed.
    fn remember_place(&mut self, key: &str) {
        let window = self.window(key).and_then(|window| window.handle.as_ref());
        if let Some(place) = window.and_then(WindowHandle::placement) {
            self.preferences.set_placement(&place);
            self.preferences.save();
        }
    }

    fn close_window(&mut self, key: &str, tx: &mut Tx) {
        if key == OVERLAY {
            self.close_overlay();
            return;
        }
        self.remember_place(key);
        self.windows.retain(|window| window.key != key);
        tx.in_window(key, |tx| tx.close_window());
    }

    /// Ends every shell in a tab.
    pub fn close_tab(&mut self, id: TabId, tx: &mut Tx) {
        if let Some(tab) = self.take_tab(id, tx) {
            self.end(&tab);
        }
        self.settle();
    }

    fn end(&mut self, tab: &Tab) {
        for pane in tab.panes() {
            self.end_pane(pane);
        }
    }

    fn end_pane(&mut self, pane: PaneId) {
        self.panes.remove(&pane);
        self.alerts.remove(pane);
        self.refresh_after(REFRESH);
        self.app.wake();
    }

    /// Ends one shell, and closes its tab when it was the last one there.
    pub fn close_pane(&mut self, pane: PaneId, tx: &mut Tx) {
        let window = self.window_of_pane(pane).unwrap();
        let tab = window.tabs.iter().find(|tab| tab.contains(pane)).unwrap().id;
        let tab = self.tab_mut(tab).unwrap();
        if tab.panes().len() == 1 {
            let id = tab.id;
            self.close_tab(id, tx);
            return;
        }
        tab.remove(pane);
        self.end_pane(pane);
        self.settle();
    }

    /// Asks before ending programs that are still running.
    fn may_close(&self, panes: &[PaneId]) -> bool {
        match self.running(panes) {
            Some((names, is)) => {
                let question = format!("Close while {names} {is} running?");
                system::confirm(&question, &format!("Closing ends {names}."), "Close")
            }
            None => true,
        }
    }

    /// The names of running programs, and the verb that fits them.
    fn running(&self, panes: &[PaneId]) -> Option<(String, &'static str)> {
        let shells = panes.iter().filter_map(|pane| self.panes[pane].shell.as_ref());
        let names: BTreeSet<String> = shells.filter_map(|shell| shell.running_program()).collect();
        let is = if names.len() == 1 { "is" } else { "are" };
        let names: Vec<String> = names.into_iter().collect();
        let (last, others) = names.split_last()?;
        Some((if others.is_empty() { last.clone() } else { format!("{} and {last}", others.join(", ")) }, is))
    }

    pub fn confirm_closing_tab(&mut self, id: TabId, tx: &mut Tx) {
        let panes = self.tab_mut(id).unwrap().panes();
        if self.may_close(&panes) {
            self.close_tab(id, tx);
        }
    }

    pub fn confirm_closing_pane(&mut self, pane: PaneId, tx: &mut Tx) {
        if self.may_close(&[pane]) {
            self.close_pane(pane, tx);
        }
    }

    // Changing what shows

    /// Brings one terminal to the front and gives it the keyboard.
    pub fn show_pane(&mut self, pane: PaneId, tx: &mut Tx) {
        let Some(key) = self.window_of_pane(pane).map(|window| window.key.clone()) else { return };
        self.focus_pane(pane);
        if key == OVERLAY {
            self.show_overlay(tx);
            return;
        }
        if !self.window(&key).unwrap().is_focused {
            tx.focus_window(key);
        }
        // It stays on top, so it could cover the terminal.
        self.close_overlay();
    }

    /// Goes to the session that most needs the user, or to the next one when already there.
    pub fn show_waiting(&mut self, tx: &mut Tx) {
        match self.waiting().first() {
            Some(pane) if !self.panes[pane].is_focused => self.show_pane(*pane, tx),
            _ => system::beep(),
        }
    }

    /// The terminals that the user is looking at.
    fn seen_panes(&self) -> Vec<PaneId> {
        let window = self.focused_window().filter(|window| self.is_shown(window));
        window.and_then(Window::selected_tab).map_or(Vec::new(), Tab::panes)
    }

    /// Takes back what is no longer news for the terminals in front of the user.
    fn see_panes(&mut self) {
        let mut changed = false;
        for id in self.seen_panes() {
            changed |= self.panes.get_mut(&id).unwrap().see();
            self.alerts.remove(id);
        }
        if changed {
            self.refresh_sessions();
        }
    }

    /// Tells the user about new statuses in terminals that they are not looking at.
    fn alert(&mut self, panes: Vec<PaneId>) {
        let seen = self.seen_panes();
        for id in panes {
            self.alerts.remove(id);
            let session = &self.panes[&id].session;
            if session.status.is_none() {
                continue;
            }
            self.alerts.ask_for_permission(&self.preferences);
            if !seen.contains(&id) && let Some(alert) = Alert::new(session, &self.preferences) {
                self.alerts.show(id, alert);
            }
        }
    }

    /// The terminals with something for the user, in the order to visit them: the most urgent first, then the one
    /// that has waited longest. Starts after the one the user is in, so that going to the first one again and again
    /// visits them all.
    pub fn waiting(&self) -> Vec<PaneId> {
        let state = |id: &PaneId| self.panes[id].session.status.as_ref().filter(|status| status.is_news());
        let mut waiting: Vec<PaneId> = self.panes.keys().copied().filter(|id| state(id).is_some()).collect();
        waiting.sort_by_key(|id| (Reverse(state(id).unwrap().state), self.panes[id].status_since));
        if let Some(current) = waiting.iter().position(|id| self.panes[id].is_focused) {
            waiting.rotate_left(current + 1);
        }
        waiting
    }

    pub fn select(&mut self, id: TabId) {
        if let Some(key) = self.window_of_tab(id).map(|window| window.key.clone()) {
            self.window_mut(&key).unwrap().selected = id;
            self.settle();
        }
    }

    pub fn focus_pane(&mut self, pane: PaneId) {
        let Some(window) = self.window_of_pane(pane) else { return };
        let tab = window.tabs.iter().find(|tab| tab.contains(pane)).unwrap().id;
        self.tab_mut(tab).unwrap().focused = pane;
        self.select(tab);
    }

    /// Moves a divider to a point in the window, or back to the middle.
    pub fn move_divider(&mut self, tab: TabId, path: &[bool], to: Option<(f32, f32)>) {
        let Some(area) = self.window_of_tab(tab).map(|window| window.area) else { return };
        self.tab_mut(tab).unwrap().move_divider(path, to, area);
        self.settle();
    }

    /// Fits every shell to its place, starts new ones, and tells them which one has the keyboard. Called after
    /// every change of tabs, splits, sizes and focus.
    pub fn settle(&mut self) {
        let editing = self.editor.as_ref().map(|editor| editor.window.clone());
        for window in std::iter::once(&mut self.overlay).chain(&mut self.windows) {
            let has_keyboard = window.is_focused && !window.has_field() && editing.as_ref() != Some(&window.key);
            let query = window.find.as_ref().map_or("", |find| &find.query.text);
            for tab in &window.tabs {
                let is_selected = tab.id == window.selected;
                for (id, rect) in tab.layout(window.area).0 {
                    let pane = self.panes.get_mut(&id).unwrap();
                    let is_focused = is_selected && tab.focused == id;
                    pane.set_focus(has_keyboard && is_focused);
                    pane.resize((rect.width, rect.height));
                    pane.start();
                    pane.find(if is_focused { query } else { "" });
                }
            }
        }
        self.update_shown();
        self.see_panes();
        if self.windows.iter().any(|window| window.new_title(&self.panes).is_some()) {
            self.app.wake();
        }
    }

    fn update_titles(&mut self, tx: &mut Tx) {
        for window in &mut self.windows {
            if let Some(title) = window.new_title(&self.panes) {
                window.title.clone_from(&title);
                tx.in_window(&window.key, move |tx| tx.set_title(title));
            }
        }
    }

    /// Draws what the terminals in view wrote. Returns whether anything changed.
    fn update_shown(&mut self) -> bool {
        let mut changed = false;
        for id in self.shown_panes() {
            changed |= self.panes.get_mut(&id).unwrap().update();
        }
        changed
    }

    fn shown_panes(&self) -> Vec<PaneId> {
        let windows = self.all_windows().filter(|window| self.is_shown(window));
        windows.filter_map(Window::selected_tab).flat_map(Tab::panes).collect()
    }

    // Events

    fn poll(&mut self, seconds: f64, tx: &mut Tx) -> bool {
        let mut changed = false;
        let ended: Vec<PaneId> = self.panes.iter().filter(|(_, pane)| pane.has_ended()).map(|(id, _)| *id).collect();
        for pane in ended {
            self.close_pane(pane, tx);
            changed = true;
        }
        let mut has_news = false;
        let mut statuses = Vec::new();
        let hears_commands = self.preferences.alerts_for_commands;
        for (id, pane) in &mut self.panes {
            let news = pane.take_news(hears_commands, tx);
            has_news |= news.session;
            if news.status {
                statuses.push(*id);
            }
        }
        if has_news {
            self.refresh_sessions();
            self.alert(statuses);
            self.see_panes();
            changed = true;
        }
        changed |= self.move_overlay(seconds, tx);
        if self.update_shown() {
            changed = true;
            self.refresh_after(REFRESH);
        } else if has_news {
            self.refresh_after(REFRESH);
        }
        if self.shown_panes().iter().any(|id| self.panes[id].is_searching()) {
            tx.wake_after(FRAME);
        }
        if self.panes.values().any(|pane| pane.finished.is_some()) {
            tx.wake_after(FRAME);
        }
        if self.panes.values().any(Pane::has_changed) {
            self.refresh_after(HIDDEN_REFRESH);
        }
        if self.panes.values().any(|pane| pane.programs.as_ref().is_some_and(Programs::is_ending)) {
            self.refresh_after(resume::ENDING);
        }
        if self.windows.iter().any(|window| window.has_sidebar && window.is_visible) {
            self.refresh_after(SIDEBAR_REFRESH);
        }
        self.update_titles(tx);
        self.update_tray();
        if let Some(at) = self.refresh_at {
            let left = at.saturating_duration_since(Instant::now());
            if left.is_zero() {
                self.refresh_at = None;
                for pane in self.panes.values_mut() {
                    pane.skip_changes();
                }
                changed |= self.refresh_sessions();
                // While quitting, the windows close one by one.
                if !rune::quitting() {
                    self.remember_windows();
                }
            } else {
                tx.wake_after(left);
            }
        }
        changed
    }

    fn refresh_after(&mut self, wait: Duration) {
        let at = Instant::now() + wait;
        self.refresh_at = Some(self.refresh_at.map_or(at, |old| old.min(at)));
    }

    /// Looks up what every shell is doing. Returns whether that changed.
    pub fn refresh_sessions(&mut self) -> bool {
        let mut changed = false;
        for pane in self.panes.values_mut() {
            changed |= pane.refresh_session(&self.machines);
        }
        let quiet = self.panes.iter().filter(|(_, pane)| pane.session.status.is_none()).map(|(id, _)| *id);
        for id in quiet {
            self.alerts.remove(id);
        }
        if changed {
            self.settle();
        }
        changed
    }

    fn key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        let key = tx.window_key().unwrap().to_string();
        let has_field = self.has_field(&key);
        if let Some(command) = commands::find(event, tx.key_base()) {
            let is_for_field = matches!(command, Command::Copy | Command::Paste | Command::SelectAll);
            if has_field && is_for_field {
                return false;
            }
            self.run(command, &key, tx);
            return true;
        }
        let is_plain_tab = event.key == Key::Tab && event.mods == Mods::default();
        if is_plain_tab && !has_field && self.expand(&key, tx) {
            return true;
        }
        !has_field && self.focused_pane(&key).is_some_and(|pane| pane.key(event, tx))
    }

    /// Whether a text field has taken the keyboard from the terminals.
    fn has_field(&self, key: &str) -> bool {
        self.is_editing(key) || self.window(key).is_some_and(Window::has_field)
    }

    fn key_up(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        let key = tx.window_key().unwrap().to_string();
        if !self.has_field(&key) && let Some(pane) = self.focused_pane(&key) {
            pane.key_up(event, tx);
        }
        false
    }

    fn ime(&mut self, event: &Ime, tx: &mut Tx) -> bool {
        let key = tx.window_key().unwrap().to_string();
        !self.has_field(&key) && self.focused_pane(&key).is_some_and(|pane| pane.ime(event))
    }

    fn focus(&mut self, is_focused: bool, tx: &mut Tx) {
        let key = tx.window_key().unwrap().to_string();
        // A window that just closed still loses its focus.
        let Some(window) = self.window_mut(&key) else { return };
        window.is_focused = is_focused;
        if is_focused {
            self.machines.read_config();
            self.set_up_native_windows();
        }
        self.settle();
    }

    fn visibility(&mut self, is_visible: bool, tx: &mut Tx) {
        let key = tx.window_key().unwrap().to_string();
        if let Some(window) = self.window_mut(&key) {
            window.is_visible = is_visible;
            self.app.wake();
        }
    }

    pub fn set_up_native_windows(&self) {
        let overlay = self.overlay_handle.lock().unwrap();
        for window in &self.windows {
            let (width, height) = window::SMALLEST;
            let smallest = (if window.has_sidebar { width + sidebar::WIDTH } else { width }, height);
            let grid = Some(system::Grid { step: self.style.cell, smallest });
            system::set_up_window(window.handle.as_ref().unwrap(), grid, self.option_is_alt);
        }
        if let Some(handle) = &*overlay {
            system::set_up_window(handle, None, self.option_is_alt);
            system::set_up_overlay(handle);
        }
    }

    pub fn run_from_menu(&mut self, command: Command, tx: &mut Tx) {
        match command {
            Command::Settings => return self.show_settings(tx),
            Command::Waiting => return self.show_waiting(tx),
            Command::Quit => return tx.request_quit(),
            _ => {}
        }
        match self.focused_window().map(|window| window.key.clone()) {
            Some(key) => self.run(command, &key, tx),
            None if command == Command::NewWindow || command == Command::NewTab => self.new_window(),
            None => system::beep(),
        }
    }

    pub fn run(&mut self, command: Command, key: &str, tx: &mut Tx) {
        let is_overlay = key == OVERLAY;
        let Some(window) = self.window(key) else { return };
        let Some(tab) = window.selected_tab() else { return };
        let (pane, area, index, count) = (tab.focused, window.area, window.selected_index(), window.tabs.len());
        match command {
            Command::NewWindow => self.new_window(),
            Command::NewTab => {
                let start = Start { folder: self.panes[&pane].folder(), ..Start::default() };
                self.new_tab(key, start);
            }
            Command::Split(_) | Command::Focus(_) | Command::Jump | Command::Sidebar | Command::SaveLayout
            | Command::SendToOverlay
                if is_overlay => {}
            Command::SaveLayout => self.name_layout(key, tx),
            Command::Layout(index) => self.open_layout(key, index),
            Command::Split(side) => {
                let pane = &self.panes[&pane];
                let connection = pane.session.target.as_ref().and_then(|target| self.machines.connection(target));
                let connects = connection.is_some();
                self.split(key, side, Start { folder: pane.folder(), connection, resumes: None });
                if connects {
                    self.follow_connection();
                }
            }
            Command::Jump => self.toggle_jump(key, tx),
            Command::Recall => self.toggle_recall(key, tx),
            Command::Sidebar => self.toggle_sidebar(key),
            Command::Focus(direction) => match tab.neighbor(direction, area) {
                Some(pane) => self.focus_pane(pane),
                None => system::beep(),
            },
            Command::Close if is_overlay && count > 1 => self.confirm_closing_tab(tab.id, tx),
            // Its last shell keeps running, for the next time.
            Command::Close if is_overlay => self.close_overlay(),
            Command::Close => self.confirm_closing_pane(pane, tx),
            Command::Copy => self.panes[&pane].copy(tx),
            Command::Paste => tx.read_clipboard(move |term: &mut Term, content, _| {
                if let Some(pane) = term.panes.get_mut(&pane) {
                    pane.paste(content.text());
                }
            }),
            Command::SelectAll => self.panes.get_mut(&pane).unwrap().select_all(),
            Command::Clear => self.panes.get_mut(&pane).unwrap().clear(),
            Command::SendToOverlay => self.send_to_overlay(tab.id, tx),
            Command::Reconnect => self.reconnect(pane),
            Command::Find => self.open_find(key, tx),
            Command::FindNext(is_older) => self.find_next(key, is_older, tx),
            Command::LargerText => self.resize_font(1.0),
            Command::SmallerText => self.resize_font(-1.0),
            Command::NormalText => self.reset_font_size(),
            Command::Minimize if is_overlay => {}
            Command::Minimize => tx.in_window(key, |tx| tx.minimize()),
            Command::PreviousTab => self.select(window.tabs[(index + count - 1) % count].id),
            Command::NextTab => self.select(window.tabs[(index + 1) % count].id),
            Command::Tab(number) => {
                if let Some(tab) = window.tabs.get(number) {
                    self.select(tab.id);
                }
            }
            Command::Waiting => self.show_waiting(tx),
            Command::Settings => self.show_settings(tx),
            Command::Quit => tx.request_quit(),
        }
    }

    fn close_request(&mut self, tx: &mut Tx) -> CloseResponse {
        let key = tx.window_key().unwrap().to_string();
        let Some(window) = self.window(&key) else { return CloseResponse::Close };
        let panes: Vec<PaneId> = window.tabs.iter().flat_map(Tab::panes).collect();
        if self.may_close(&panes) { CloseResponse::Close } else { CloseResponse::Defer }
    }

    fn window_closed(&mut self, tx: &mut Tx) {
        let key = tx.window_key().unwrap().to_string();
        if let Some(index) = self.windows.iter().position(|window| window.key == key) {
            self.remember_place(&key);
            for tab in self.windows.remove(index).tabs {
                self.end(&tab);
            }
        }
    }

    fn quit_request(&mut self, _: &mut Tx) -> QuitResponse {
        let panes: Vec<PaneId> = self.panes.keys().copied().collect();
        if let Some((names, is)) = self.running(&panes) {
            let question = format!("Quit Term while {names} {is} running?");
            if !system::confirm(&question, &format!("Quitting ends {names} and closes every shell."), "Quit") {
                self.postpone_update();
                return QuitResponse::Defer;
            }
        }
        if self.finish_update() { QuitResponse::Quit } else { QuitResponse::Defer }
    }

    // Drops

    /// Takes what is dragged out of its window, as a tab.
    fn take(&mut self, dragged: Dragged, tx: &mut Tx) -> Option<Tab> {
        let tab = self.tab_mut(dragged.tab)?;
        match dragged.pane {
            Some(pane) if tab.contains(pane) && tab.panes().len() > 1 => {
                tab.remove(pane);
                Some(Tab::new(self.id(), pane))
            }
            _ => self.take_tab(dragged.tab, tx),
        }
    }

    /// Whether the drag takes everything in its tab.
    fn moves_whole_tab(&mut self, dragged: Dragged) -> bool {
        dragged.pane.is_none() || self.tab_mut(dragged.tab).is_some_and(|tab| tab.panes().len() == 1)
    }

    pub fn can_drop_on_pane(&mut self, dragged: Dragged, pane: PaneId, side: Direction) -> bool {
        let moves_whole_tab = self.moves_whole_tab(dragged);
        let Some(window) = self.window_of_pane(pane) else { return false };
        let tab = window.tabs.iter().find(|tab| tab.contains(pane)).unwrap();
        let is_onto_itself = dragged.pane == Some(pane) || (moves_whole_tab && tab.id == dragged.tab);
        !is_onto_itself && tab.can_split(pane, side, window.area)
    }

    /// A whole tab of the same window has nowhere to go there.
    pub fn can_drop_on_sidebar(&mut self, dragged: Dragged, key: &str) -> bool {
        !self.moves_whole_tab(dragged) || self.window_of_tab(dragged.tab).is_some_and(|window| window.key != key)
    }

    /// Moves what is dragged. Returns false when it stays where it was.
    pub fn drop_on(&mut self, dragged: Dragged, spot: Spot, key: &str, tx: &mut Tx) -> bool {
        match spot {
            Spot::Pane(pane, side) => {
                if !self.can_drop_on_pane(dragged, pane, side) {
                    return false;
                }
                let Some(tab) = self.take(dragged, tx) else { return false };
                let target = self.window_of_pane(pane).unwrap();
                let target = target.tabs.iter().find(|tab| tab.contains(pane)).unwrap().id;
                self.tab_mut(target).unwrap().insert(tab, pane, side);
                self.window_mut(key).unwrap().selected = target;
            }
            Spot::Sidebar => {
                if !self.can_drop_on_sidebar(dragged, key) {
                    return false;
                }
                let Some(tab) = self.take(dragged, tx) else { return false };
                self.window_mut(key).unwrap().insert(tab, usize::MAX);
            }
            Spot::Bar(index) => {
                let old = self.window(key).unwrap().tabs.iter().position(|tab| tab.id == dragged.tab);
                if self.moves_whole_tab(dragged) && let Some(old) = old {
                    self.window_mut(key).unwrap().move_tab(old, index);
                } else {
                    let Some(tab) = self.take(dragged, tx) else { return false };
                    self.window_mut(key).unwrap().insert(tab, index);
                }
            }
        }
        self.stepped_aside = None;
        tx.focus_window(key);
        self.settle();
        true
    }

    /// Opens a new window under the pointer, or moves the old one when the drag took everything in it. The point is
    /// in pixels of the whole desktop.
    pub fn drop_outside(&mut self, dragged: Dragged, (x, y): (i32, i32), tx: &mut Tx) {
        let moves_whole_tab = self.moves_whole_tab(dragged);
        let Some(source) = self.window_of_tab(dragged.tab) else { return };
        let handle = source.handle.clone().unwrap();
        let place = handle.placement();
        let scale = place.map_or(1.0, |place| place.scale);
        let position = (f64::from(x) - 100.0 * scale, f64::from(y) - 14.0 * scale);
        if moves_whole_tab && source.tabs.len() == 1 {
            handle.set_position((position.0 as i32, position.1 as i32));
            return;
        }
        let size = source.size;
        self.stepped_aside = None;
        if let Some(tab) = self.take(dragged, tx) {
            self.open_window(tab, Some((position.0 / scale, position.1 / scale)), Some(size));
        }
    }

    /// While the selected tab is dragged over its own window, the tab before it shows, so there is a place to drop it.
    pub fn step_aside(&mut self, dragged: Dragged, key: &str) {
        if self.stepped_aside.is_some() || !self.moves_whole_tab(dragged) {
            return;
        }
        let window = self.window_mut(key).unwrap();
        if window.selected != dragged.tab || window.tabs.len() < 2 {
            return;
        }
        let index = window.selected_index();
        window.selected = window.tabs[if index == 0 { 1 } else { index - 1 }].id;
        self.stepped_aside = Some(dragged.tab);
        self.settle();
    }

    /// Ends a drag. A tab that stepped aside and did not move shows again.
    pub fn end_drag(&mut self) {
        for window in &mut self.windows {
            window.drop = None;
        }
        if let Some(tab) = self.stepped_aside.take() {
            self.select(tab);
        }
    }
}

fn window_spec(key: &str, size: (f32, f32)) -> SharedWindowSpec<Term> {
    SharedWindowSpec::new(key, system::APP_NAME, size, window::view)
        .min_size(window::SMALLEST)
        // Where macOS puts them back whenever the title changes, so that they stay still.
        .titlebar(Titlebar::new(window::TITLE_BAR).traffic_lights(9.0, 9.0))
        .keep_app_alive()
        .on_key(Term::key)
        .on_key_up_capture(Term::key_up)
        .on_ime(Term::ime)
        .on_focus(Term::focus)
        .on_visibility(Term::visibility)
        .on_mods(|term, held, _| {
            for pane in term.panes.values_mut() {
                pane.find_link(held);
            }
        })
        .on_close_request(Term::close_request)
        .on_close(Term::window_closed)
}

/// A bare, clear panel above other windows. On macOS it takes the keyboard without bringing Term to the front, and
/// it shows on every space and over full-screen apps.
fn overlay_options() -> WindowOptions {
    const ALL_SPACES: usize = 1;
    const TRANSIENT: usize = 1 << 3;
    const IGNORES_CYCLE: usize = 1 << 6;
    const OVER_FULL_SCREEN: usize = 1 << 8;
    const FLOATING: isize = 3;
    let options = WindowOptions::default().visible(false).borderless(true).transparent(true).resizable(false);
    if cfg!(target_os = "macos") {
        let spaces = ALL_SPACES | TRANSIENT | IGNORES_CYCLE | OVER_FULL_SCREEN;
        // Not Rune's launcher panel: that one does not notice when macOS has put it on the screen, and then it can stay
        // empty for a quarter of a second.
        options.macos(|mac| mac.nonactivating_panel(true).level(FLOATING).collection_behavior(spaces).shadow(false))
    } else {
        options.always_on_top(true).windows(|windows| windows.tool_window(true))
    }
}

pub fn app() -> App<Term> {
    let app = App::new(AppSpec::<Term> {
        poll: Some(Term::poll),
        on_key: Some(Term::key),
        min_size: Some((0.0, 0.0)),
        #[cfg(debug_assertions)]
        scenes: &[
            ("sample", crate::sample),
            ("readme", crate::readme),
            ("overlay-settings", |term| {
                crate::sample(term);
                term.preferences.makes_room = true;
                term.page.show_tab(1);
            }),
            ("layout-name", |term| {
                crate::sample(term);
                term.windows[0].find = None;
                term.windows[0].layout_name = Some(rune::TextEdit::new("server"));
            }),
            ("recall", crate::sample::recall),
            ("template", crate::sample::template),
            ("template-settings", |term| {
                crate::sample::recall(term);
                term.open_settings();
                term.page.show_tab(3);
            }),
            ("general-settings", |term| {
                crate::sample(term);
                term.page.alerts_blocked = true;
                term.page.show_tab(4);
            }),
            ("own-theme", |term| {
                crate::sample(term);
                term.preferences.look.theme = "tokyo-night".to_string();
                term.preferences.look.background = Some(0x1b2a24);
                term.look_changed();
                term.save_theme(&mut rune::Tx::default());
                term.preferences.look.text = Some(0xffd9a0);
                term.look_changed();
                term.page.theme_error = Some("notes.txt is not a theme from Ghostty or iTerm2.".to_string());
            }),
            ("zsh-question", |term| {
                crate::sample(term);
                term.page.show_tab(4);
                term.page.reports_question = Some(crate::reports::Question::sample(false));
            }),
            ("zsh-lines", |term| {
                crate::sample(term);
                term.page.show_tab(4);
                term.page.reports_question = Some(crate::reports::Question::sample(true));
            }),
        ],
        ..AppSpec::new(system::APP_NAME, overlay::SIZE, || unreachable!(), overlay::view)
    })
    // Unlike `windowless`, this waits until the system has told how the app was started.
    .windowless_if(|_| true);
    let handle = app.handle();
    let screens_handle = app.handle();
    let overlay_handle = Arc::new(Mutex::new(None));
    let slot = overlay_handle.clone();
    let app = app
        .init(move || Term::new(handle, overlay_handle))
        .window_options(overlay_options())
        .on_displays(move |_, _| screens_handle.update(|term, _| term.screens_changed()))
        .on_window(move |handle| *slot.lock().unwrap() = Some(handle.clone()))
        .global_shortcut(overlay::SHORTCUT, Term::toggle_overlay)
        .global_shortcut(overlay::WAITING_SHORTCUT, Term::show_waiting)
        .on_focus(Term::focus)
        .on_key_up_capture(Term::key_up)
        .on_ime(Term::ime)
        .on_modifiers(|term, held, _| {
            for pane in term.panes.values_mut() {
                pane.find_link(held);
            }
        })
        .on_input_source_change(|term, source, _| {
            term.option_is_alt = pane::option_is_alt(&source);
            for pane in term.panes.values_mut() {
                pane.option_is_alt = term.option_is_alt;
            }
            term.set_up_native_windows();
        })
        .on_reopen(|term, _, _| {
            if term.windows.is_empty() {
                term.restore_windows();
            }
            // With a window open, Rune brings back one that is hidden or minimized.
            term.windows.is_empty()
        })
        .on_quit_request(Term::quit_request)
        .on_quit(|term, _| {
            term.remember_windows();
            term.alerts.remove_all();
            term.make_room.close();
            term.after_making_room();
        });
    if cfg!(target_os = "macos") { commands::menu_items().into_iter().fold(app, App::menu_item) } else { app }
}
