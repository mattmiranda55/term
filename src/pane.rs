use std::collections::BTreeSet;
use std::sync::{Mutex, Once};
use std::time::{Duration, Instant};

use libghostty_vt::key::Action;
use libghostty_vt::mouse;
use libghostty_vt::terminal::CursorStyle;
use rune::{
    Color, Cursor, Drag, El, Family, Ime, InputSource, Key, KeyEvent, Mods, Phase, PointerButton, PointerEvent, TextStyle,
    Tx, Waker, WheelEvent, el, grid, text,
};

use crate::files::{self, Editor, Folders};
use crate::keys::{self, Stroke};
use crate::app::Term;
use crate::machines::{Connection, Machines};
use crate::reports::Watch;
use crate::resume::{self, Program, Programs};
use crate::search::Finder;
use crate::session::{Facts, Kind, Session};
use crate::shell::{self, Finished, Press, ProgramStatus, Shell, State, Style};
use crate::shells;
use crate::ssh::{self, Target};
use crate::system;
use crate::tabs::PaneId;
use crate::theme::{Colors, Look};
use crate::url::{self, Url};

/// The space around the text.
pub const PADDING: (f32, f32) = (10.0, 6.0);
/// A wheel notch scrolls this many lines.
const NOTCH_LINES: f32 = 3.0;
/// How often a selection held above or below the screen scrolls it.
const SCROLL_REPEAT: Duration = Duration::from_millis(15);
/// Paste questions show this much of the text.
const SHOWN_PASTE: usize = 500;
/// How long a host that was picked in the sidebar counts before its ssh runs.
pub const CONNECTING: Duration = Duration::from_secs(3);
/// How long ssh gets to end before a new connection.
const ENDING: Duration = Duration::from_secs(5);
/// Where ssh's last message can be, above a prompt of two lines.
const LAST_LINES: usize = 5;

/// One shell and how it is drawn.
pub struct Pane {
    wake: Waker,
    /// The program that the user picked as the shell.
    program: Option<String>,
    pub shell: Option<Shell>,
    pub style: Style,
    size: (u16, u16),
    /// Part of a line left over from the last scroll.
    scrolled: f32,
    pub is_focused: bool,
    pub option_is_alt: bool,
    /// The last place of the pointer, while it is over the pane.
    pointer: Option<(f32, f32)>,
    /// The link under the pointer while Cmd is held.
    link: Option<Url>,
    is_selecting: bool,
    /// The button that a program in the shell was told about.
    reported: Option<mouse::Button>,
    /// What an input method is composing.
    composing: String,
    /// What was typed since the line was empty. None after a key that changed the line in a way only the shell knows.
    typed: Option<String>,
    /// The process that it was typed into.
    typed_into: Option<i32>,
    title: Option<String>,
    watch: Option<Watch>,
    /// A long command that `watch` saw ending, until the next look at the news.
    pub finished: Option<Finished>,
    status: Option<ProgramStatus>,
    pub status_since: Instant,
    connection: Option<Connection>,
    connecting_until: Option<Instant>,
    /// The last ssh that ran here, as it was typed.
    pub last_connection: Option<Connection>,
    /// The machine that it lost the connection to, until the user goes on.
    pub lost: Option<String>,
    /// Set while the old ssh ends.
    reconnecting_until: Option<Instant>,
    pub session: Session,
    /// What to continue once the shell starts.
    pub resumes: Option<Program>,
    /// None when programs are not continued after a restart.
    pub programs: Option<Programs>,
    /// Keeps its made up session, for a picture.
    pub is_posed: bool,
    #[cfg(test)]
    pub fake_program: Option<String>,
    /// The rows are older than the screen, because the pane was hidden.
    is_stale: bool,
}

/// How a new terminal starts.
#[derive(Default)]
pub struct Start {
    /// The start folder from the settings when there is none.
    pub folder: Option<String>,
    pub connection: Option<Connection>,
    pub resumes: Option<Program>,
}

/// What a program asked for since the last look.
#[derive(Default)]
pub struct News {
    /// The session may have changed.
    pub session: bool,
    pub status: bool,
}

/// The font, its size and the colors as a terminal draws them.
pub fn style(look: &Look, colors: &Colors) -> Style {
    static ADDED: Once = Once::new();
    ADDED.call_once(|| {
        for file in [include_bytes!("../fonts/PaperMono-Regular.ttf").as_slice(), include_bytes!("../fonts/PaperMono-Bold.ttf")] {
            rune::text::add_static_font(file);
        }
    });
    let text = fixed_font(look, look.font_size);
    let advance = rune::text::advance("0", text);
    let width = advance.round().max(1.0);
    Style {
        text: TextStyle { tracking: width - advance, ..text },
        cell: (width, (look.font_size * 1.3).round()),
        colors: colors.screen,
        cursor_shape: look.cursor_shape,
    }
}

/// The terminal's font. The system's own fixed-width font steps in when it is not installed, because any other would
/// break the columns.
pub fn fixed_font(look: &Look, size: f32) -> TextStyle {
    TextStyle::new(size, 400.0).family(Family::Named(font_name(&format!("\"{}\", ui-monospace", look.font))))
}

/// Rune keeps font names forever, so each one is made only once.
fn font_name(name: &str) -> &'static str {
    static NAMES: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
    let mut names = NAMES.lock().unwrap();
    if let Some(known) = names.get(name) {
        return known;
    }
    let name: &'static str = name.to_string().leak();
    names.insert(name);
    name
}

impl Pane {
    pub fn new(
        wake: Waker,
        style: Style,
        option_is_alt: bool,
        program: Option<String>,
        folder: &str,
        connection: Option<Connection>,
    ) -> Pane {
        Pane {
            wake,
            program,
            shell: None,
            style,
            size: (0, 0),
            scrolled: 0.0,
            is_focused: false,
            option_is_alt,
            pointer: None,
            link: None,
            is_selecting: false,
            reported: None,
            composing: String::new(),
            typed: Some(String::new()),
            typed_into: None,
            title: None,
            watch: None,
            finished: None,
            status: None,
            status_since: Instant::now(),
            connecting_until: connection.as_ref().map(|_| Instant::now() + CONNECTING),
            last_connection: connection.clone(),
            lost: None,
            reconnecting_until: None,
            connection,
            session: Session::starting_in(folder),
            resumes: None,
            programs: None,
            is_posed: false,
            #[cfg(test)]
            fake_program: None,
            is_stale: false,
        }
    }

    /// Changes the font and colors. The caller fits the shell to its place again.
    pub fn restyle(&mut self, style: Style) {
        self.style = style;
        self.size = (0, 0);
        self.tint();
    }

    /// Gives the terminal its own colors, with some of its machine's color in the background.
    pub fn tint(&mut self) {
        let mut style = self.style;
        if let Some(color) = self.session.machine_color {
            style.colors = style.colors.tinted(color);
        }
        if let Some(shell) = &mut self.shell {
            shell.restyle(style);
            self.is_stale = true;
        }
    }

    /// Columns and rows.
    #[cfg(any(test, debug_assertions))]
    pub fn size(&self) -> (u16, u16) {
        self.size
    }

    /// Fits the shell to a view of this many points.
    pub fn resize(&mut self, (width, height): (f32, f32)) {
        let columns = (width - PADDING.0 * 2.0) / self.style.cell.0;
        let rows = (height - PADDING.1 * 2.0) / self.style.cell.1;
        let size = (columns.max(2.0) as u16, rows.max(1.0) as u16);
        if size == self.size {
            return;
        }
        self.size = size;
        if let Some(shell) = &mut self.shell {
            shell.resize(self.size.0, self.size.1);
            shell.update_rows();
        }
    }

    pub fn start(&mut self) {
        if self.shell.is_some() {
            return;
        }
        #[cfg(test)]
        if let Some(shell) = crate::tests::fake_shell(self.size, self.style) {
            self.shell = Some(shell);
            self.type_connection();
            return;
        }
        let mut command = shells::command(self.program.as_deref());
        command.cwd(&self.session.location);
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        command.env("TERM_PROGRAM", "term");
        // Term can run in another terminal, whose token is not for the programs in this one.
        command.env_remove(resume::TOKEN);
        if let Some(programs) = &self.programs {
            command.env(resume::TOKEN, &programs.token);
        }
        self.shell = Some(Shell::start(self.size.0, self.size.1, self.style, command, self.wake.clone()));
        self.type_connection();
    }

    fn type_connection(&mut self) {
        if let (Some(shell), Some(connection)) = (&mut self.shell, &self.connection) {
            shell.text(&format!("{}\r", connection.command));
        } else if let (Some(shell), Some(program)) = (&mut self.shell, self.resumes.take()) {
            // Without the file for it, the terminal is only a shell in the right folder.
            if let Ok(line) = program.command_line() {
                shell.text(&format!("{line}\r"));
            }
        }
    }

    pub fn is_connected(&self) -> bool {
        self.session.target.is_some() && self.running_program().is_some()
    }

    /// Whether it was connected before, and nothing else runs in it now.
    pub fn can_reconnect(&self) -> bool {
        self.last_connection.is_some() && (self.session.target.is_some() || self.running_program().is_none())
    }

    pub fn reconnect(&mut self) {
        if self.is_connected() {
            self.reconnecting_until = Some(Instant::now() + ENDING);
            self.shell.as_ref().unwrap().end_program();
        } else {
            self.type_again();
        }
    }

    fn type_again(&mut self) {
        let Some(shell) = &mut self.shell else { return };
        shell.end_modes(true);
        let connection = self.last_connection.clone().unwrap();
        shell.text(&format!("{}{}\r", shells::clear_prompt(self.program.as_deref()), connection.command));
        self.connection = Some(connection);
        self.connecting_until = Some(Instant::now() + CONNECTING);
        (self.reconnecting_until, self.lost) = (None, None);
    }

    fn running_program(&self) -> Option<String> {
        let program = self.shell.as_ref()?.running_program();
        #[cfg(test)]
        let program = program.or(self.fake_program.clone());
        program
    }

    pub fn has_changed(&self) -> bool {
        self.shell.as_ref().is_some_and(Shell::has_changed)
    }

    /// Draws what the shell wrote. Returns whether anything changed.
    pub fn update(&mut self) -> bool {
        let Some(shell) = &mut self.shell else { return false };
        let is_searching = shell.finder.as_ref().is_some_and(|finder| !finder.is_done);
        let changed = shell.take_changed() | std::mem::take(&mut self.is_stale) | is_searching;
        if changed {
            shell.update_rows();
            self.link = None;
        }
        changed
    }

    /// Lets a hidden shell wake the app again, without drawing what it wrote.
    pub fn skip_changes(&mut self) {
        if let Some(shell) = &self.shell {
            self.is_stale |= shell.take_changed();
        }
    }

    /// Does what programs asked for since the last call.
    pub fn take_news(&mut self, hears_commands: bool, tx: &mut Tx) -> News {
        let Some(shell) = &self.shell else { return News::default() };
        let news = shell.take_news();
        if news.bell {
            system::beep();
        }
        if let Some(text) = news.copied {
            tx.copy(text);
        }
        if let Some(programs) = &mut self.programs {
            for report in &news.resume {
                programs.hear(report, |process| shell.owner(process));
            }
        }
        let mut found = News { session: news.title.is_some() || news.status.is_some(), status: false };
        // So that it is saved soon.
        found.session |= !news.resume.is_empty();
        if let Some(title) = news.title {
            self.title = Some(title);
        }
        if let Some(mut status) = news.status {
            // Some programs, such as OpenCode, go back to idle without saying that they are done.
            let was_working = self.status.as_ref().is_some_and(|status| status.state == State::Working);
            if let Some(status) = &mut status && was_working && status.state == State::Idle {
                status.state = State::Done;
            }
            if status.as_ref().map(|status| status.state) != self.status.as_ref().map(|status| status.state) {
                self.status_since = Instant::now();
            }
            found.status = status != self.status;
            self.status = status;
        }
        if news.message.is_some() {
            found.status |= self.notice(news.message);
            found.session |= found.status;
        } else if news.bell {
            found.session |= self.notice(None);
        }
        if let Some(finished) = news.finished.or(self.finished.take()).filter(|_| hears_commands) {
            let is_new = self.finish(finished);
            (found.status, found.session) = (found.status || is_new, found.session || is_new);
        }
        found
    }

    /// Marks the terminal until the user has seen it. Returns whether it did.
    fn notice(&mut self, message: Option<String>) -> bool {
        match &self.status {
            // Tools that report a status often send these too, and the status says more.
            Some(status) if !status.state.is_passing() => return false,
            Some(_) if message.is_none() => return false,
            _ => {}
        }
        self.status = Some(ProgramStatus { state: State::Notice, app: None, message });
        self.status_since = Instant::now();
        true
    }

    /// Marks the terminal until the user has seen that a long command ended. Returns whether it did.
    fn finish(&mut self, Finished { command, has_failed, took }: Finished) -> bool {
        // What the program said itself tells more.
        if self.status.as_ref().is_some_and(|status| status.state == State::Notice && status.message.is_some()) {
            return false;
        }
        let command = if command.is_empty() || resume::is_own_line(&command) { "A command".to_string() } else { command };
        let state = if has_failed { State::Failed } else { State::Finished };
        self.status = Some(ProgramStatus { state, app: None, message: Some(format!("{command}, {}", length(took))) });
        self.status_since = Instant::now();
        true
    }

    /// Finished work and messages are only news until the user has seen them. Returns whether there were any.
    pub fn see(&mut self) -> bool {
        match &mut self.status {
            Some(status) if status.state == State::Done => {
                status.state = State::Idle;
                true
            }
            Some(status) if status.state.is_passing() => {
                self.status = None;
                true
            }
            _ => false,
        }
    }

    /// Looks up what the shell is doing. Returns whether that changed.
    pub fn refresh_session(&mut self, machines: &Machines) -> bool {
        if self.is_posed {
            return false;
        }
        if let (Some(programs), Some(shell)) = (&mut self.programs, &self.shell) {
            programs.check(|process| shell.owner(process));
        }
        if let Some(shell) = &self.shell {
            self.finished = Watch::look(&mut self.watch, shell).or(self.finished.take());
        }
        let program = self.running_program();
        if program.is_none() && self.reconnecting_until.take().is_some_and(|until| Instant::now() < until) {
            self.type_again();
        }
        let Some(shell) = &mut self.shell else { return false };
        if program.is_none() {
            shell.forget_status();
            // A message can be the last thing a program does.
            self.status.take_if(|status| !status.state.is_passing());
        }
        // A host that was just picked counts, so the sidebar does not change twice.
        let command = shell.running_command();
        #[cfg(test)]
        let command = command.or(self.fake_program.as_ref().map(|line| line.split(' ').map(str::to_string).collect()));
        let running = command.as_deref().and_then(Target::from_command);
        if let (Some(command), Some(target)) = (&command, &running) {
            let (name, command) = (machines.name(target), ssh::command_line(command));
            self.last_connection = Some(Connection { name, command, target: target.clone() });
            self.lost = None;
        }
        if running.is_some() || self.connecting_until.is_some_and(|until| Instant::now() >= until) {
            self.connecting_until = None;
        }
        let picked = self.connecting_until.and(self.connection.as_ref()).map(|connection| connection.target.clone());
        let facts = Facts {
            title: self.title.as_deref().unwrap_or_default(),
            program: program.clone(),
            folder: shell.folder(),
            status: self.status.clone(),
            target: running.or(picked),
        };
        let mut session = Session::new(facts, &self.session, |target| machines.name(target));
        session.machine_color = session.target.as_ref().and_then(|target| machines.color(target));
        if let (Some(target), None, None) = (&self.session.target, &session.target, &program)
            && ssh::was_lost(&shell.last_lines(LAST_LINES))
        {
            shell.end_modes(false);
            self.lost = Some(machines.name(target));
        }
        let changed = session != self.session;
        let is_tinted = session.machine_color != self.session.machine_color;
        self.session = session;
        if is_tinted {
            self.tint();
        }
        changed
    }

    /// The folder on this machine, even while the terminal is connected to another one.
    pub fn folder(&self) -> Option<String> {
        // PowerShell does not tell where it is, and the user has most likely left the last folder that is known.
        let is_known = !cfg!(windows) && self.session.kind != Kind::Remote;
        let known = || is_known.then(|| self.session.location.clone());
        self.shell.as_ref().and_then(Shell::folder).or_else(known)
    }

    /// The program to continue after a restart.
    pub fn program_to_continue(&self) -> Option<Program> {
        let program = self.programs.as_ref()?.program();
        program.or(self.resumes.as_ref()).cloned()
    }

    pub fn title(&self) -> String {
        let title = match &self.title {
            Some(title) if !title.is_empty() => title,
            _ if self.session.name.is_empty() => "Term",
            _ => &self.session.name,
        };
        // The local shell comes back when ssh ends.
        match &self.connection {
            Some(connection) if self.session.kind == Kind::Remote && !title.contains(&connection.name) => {
                format!("{}: {title}", connection.name)
            }
            _ => title.to_string(),
        }
    }

    pub fn has_ended(&self) -> bool {
        self.shell.as_ref().is_some_and(Shell::has_ended)
    }

    pub fn set_focus(&mut self, is_focused: bool) {
        if is_focused == self.is_focused {
            return;
        }
        self.is_focused = is_focused;
        if !is_focused {
            self.composing.clear();
        }
        if let Some(shell) = &mut self.shell {
            shell.focus(is_focused);
        }
    }

    // Keyboard

    pub fn key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(shell) = &mut self.shell else { return false };
        let action = if tx.key_repeat() { Action::Repeat } else { Action::Press };
        let stroke = Stroke { action, base: tx.key_base(), option_is_alt: self.option_is_alt };
        if event.key == Key::Enter {
            self.lost = None;
        }
        self.typed = typed_after(self.typed.take(), event, shell, &mut self.typed_into);
        let handled = keys::send(shell, event, stroke);
        shell.update_rows();
        handled
    }

    pub fn copy(&self, tx: &mut Tx) {
        match self.shell.as_ref().and_then(Shell::selected_text) {
            Some(text) => tx.copy(text),
            None => system::beep(),
        }
    }

    pub fn select_all(&mut self) {
        if let Some(shell) = &mut self.shell {
            shell.select_all();
            shell.update_rows();
        }
    }

    pub fn clear(&mut self) {
        if let Some(shell) = &mut self.shell {
            shell.clear();
            shell.update_rows();
        }
    }

    pub fn finder(&self) -> Option<&Finder> {
        self.shell.as_ref()?.finder.as_ref()
    }

    /// Whether a search has more of the terminal to look through.
    pub fn is_searching(&self) -> bool {
        self.finder().is_some_and(|finder| !finder.is_done)
    }

    /// Marks a text in the terminal, or nothing when it is empty.
    pub fn find(&mut self, text: &str) {
        if let Some(shell) = &mut self.shell
            && shell.find(text)
        {
            shell.update_rows();
            (self.wake)();
        }
    }

    pub fn find_next(&mut self, is_older: bool) {
        let Some(shell) = &mut self.shell else { return };
        if !shell.find_next(is_older) {
            system::beep();
        }
        shell.update_rows();
    }

    pub fn key_up(&mut self, event: &KeyEvent, tx: &mut Tx) {
        if let Some(shell) = &mut self.shell {
            let stroke = Stroke { action: Action::Release, base: tx.key_base(), option_is_alt: self.option_is_alt };
            keys::send(shell, event, stroke);
        }
    }

    /// Text that an input method is composing or has finished.
    pub fn ime(&mut self, event: &Ime) -> bool {
        let Some(shell) = &mut self.shell else { return false };
        match event {
            Ime::Preedit(text, ..) => self.composing.clone_from(text),
            Ime::Commit(text) => {
                self.composing.clear();
                self.typed.iter_mut().for_each(|typed| typed.push_str(text));
                shell.text(text);
                shell.update_rows();
            }
            Ime::Disabled => self.composing.clear(),
            _ => return false,
        }
        true
    }

    pub fn paste(&mut self, text: &str) {
        self.type_command(0, text);
    }

    fn may_paste(&self, text: &str) -> bool {
        let Some(shell) = &self.shell else { return false };
        if text.is_empty() {
            return false;
        }
        if shell.is_unsafe_to_paste(text) {
            let shown: String = text.chars().take(SHOWN_PASTE).collect();
            if !system::confirm("Paste text that may run commands?", &shown, "Paste") {
                return false;
            }
        }
        true
    }

    /// A command that was just typed, as far as the cursor, when the screen shows it too.
    pub fn typed(&self) -> Option<&str> {
        let typed = self.typed.as_deref().filter(|typed| !typed.trim().is_empty())?;
        let shown = self.shell.as_ref()?.text_before_cursor().replace('\0', " ");
        shown.ends_with(typed).then_some(typed)
    }

    /// Types a command without running it, in place of the letters before the cursor.
    pub fn type_command(&mut self, replaces: usize, command: &str) {
        if !self.may_paste(command) {
            return;
        }
        let shell = self.shell.as_mut().unwrap();
        for _ in 0..replaces {
            shell.key(Press::new(libghostty_vt::key::Key::Backspace, libghostty_vt::key::Mods::empty()));
        }
        self.typed = None;
        shell.paste(command);
        shell.update_rows();
    }

    // Mouse

    /// Selects text, opens links, or tells a program about the button.
    pub fn drag(&mut self, drag: &mut Drag, editor: Editor, tx: &mut Tx) {
        let at = (drag.x - PADDING.0, drag.y - PADDING.1);
        let held = tx.mods();
        if matches!(drag.phase, Phase::Down)
            && tx.button() == PointerButton::Primary
            && is_link_key(held)
            && let Some(link) = self.link_at(at)
        {
            self.is_selecting = false;
            open(&link, editor, tx);
            return;
        }
        let Some(shell) = &mut self.shell else { return };
        match drag.phase {
            Phase::Down => {
                self.is_selecting = false;
                if shell.takes_mouse() && !held.shift {
                    self.reported = button(tx.button());
                    shell.mouse(mouse::Action::Press, self.reported, keys::mods(held), at);
                } else if tx.button() == PointerButton::Primary {
                    self.is_selecting = true;
                    shell.press(at, Duration::from_secs_f64(tx.double_click_interval()));
                    shell.update_rows();
                }
            }
            Phase::Move => {
                if self.reported.is_some() {
                    shell.mouse(mouse::Action::Motion, self.reported, keys::mods(held), at);
                } else if self.is_selecting {
                    shell.drag(at, held.alt);
                    shell.update_rows();
                    if at.1 < 0.0 || at.1 > f32::from(self.size.1) * self.style.cell.1 {
                        tx.drag_repeat_after(SCROLL_REPEAT);
                    }
                }
            }
            Phase::Up => {
                if let Some(button) = self.reported.take() {
                    shell.mouse(mouse::Action::Release, Some(button), keys::mods(held), at);
                } else if std::mem::take(&mut self.is_selecting) {
                    shell.release();
                    if let Some(text) = shell.selected_text() {
                        tx.copy(text);
                    }
                }
            }
        }
    }

    pub fn pointer_moved(&mut self, event: PointerEvent, tx: &mut Tx) {
        let at = (event.x - PADDING.0, event.y - PADDING.1);
        self.pointer = Some(at);
        self.find_link(tx.mods());
        if let Some(shell) = &mut self.shell
            && !event.pressing
            && shell.takes_mouse()
        {
            shell.mouse(mouse::Action::Motion, None, keys::mods(tx.mods()), at);
        }
    }

    pub fn pointer_left(&mut self) {
        self.pointer = None;
        self.link = None;
    }

    /// Looks for a link under the pointer. Called too when a modifier key goes down or up.
    pub fn find_link(&mut self, held: Mods) {
        self.link = self.pointer.filter(|_| is_link_key(held)).and_then(|at| self.link_at(at));
    }

    fn link_at(&self, at: (f32, f32)) -> Option<Url> {
        // The names on another machine say nothing about the files here.
        let is_here = self.session.target.is_none();
        let folders = self.folder().filter(|_| is_here).map(|folder| Folders::new(&folder));
        self.shell.as_ref()?.url_at(at, folders.as_ref())
    }

    pub fn wheel(&mut self, event: WheelEvent) -> bool {
        let Some(shell) = &mut self.shell else { return false };
        self.scrolled += match event.ticks {
            Some(ticks) if !event.precise => ticks * NOTCH_LINES,
            // The same speed as Ghostty's own apps.
            _ => event.dy * 2.0 / self.style.cell.1,
        };
        let lines = self.scrolled.trunc();
        self.scrolled -= lines;
        if lines != 0.0 {
            let at = (event.x - PADDING.0, event.y - PADDING.1);
            shell.wheel(-lines as isize, keys::mods(event.mods), at);
            shell.update_rows();
            self.link = None;
        }
        true
    }

    // Drawing

    /// The terminal's own background, which a program can change.
    pub fn background(&self) -> Color {
        self.shell.as_ref().map_or(Color::srgb(self.style.colors.background), |shell| shell.background)
    }

    pub fn view(&self) -> El {
        let Some(shell) = &self.shell else { return el() };
        let (width, height) = self.style.cell;
        let mut screen = grid(shell.columns, width, height, shell.rows.clone()).key("screen");
        if self.is_focused {
            screen = screen.ime_cursor();
        }
        if let Some(cursor) = &shell.cursor {
            screen = screen.grid_caret(cursor.column, cursor.row);
        }
        let mut view = el().size(f32::from(shell.columns) * width, shell.rows.len() as f32 * height).child(screen);
        for (index, mark) in shell.finder.iter().flat_map(|finder| &finder.marks).enumerate() {
            let (x, y) = (f32::from(mark.first) * width, f32::from(mark.row) * height);
            let place = el().key(format!("mark-{index}")).absolute(x, y);
            let place = place.size(f32::from(mark.last - mark.first + 1) * width, height);
            view = view.child(place.fill(Color::srgb(self.style.colors.mark()).alpha(0.4)).a11y_hidden());
        }
        if let Some(link) = &self.link {
            for (row, first, last) in &link.cells {
                let (x, y) = (f32::from(*first) * width, f32::from(*row + 1) * height - 2.0);
                let line = el().absolute(x, y).size(f32::from(last - first + 1) * width, 1.0);
                view = view.child(line.fill(Color::srgb(self.style.colors.text)));
            }
        }
        if let Some(cursor) = &shell.cursor {
            view = view.child(self.cursor(cursor));
            if !self.composing.is_empty() {
                let (x, y) = (f32::from(cursor.column) * width, f32::from(cursor.row) * height);
                let letters = text(self.composing.clone()).font(self.style.text).color(shell.background);
                view = view.child(el().key("composing").absolute(x, y).h(height).fill(cursor.color).child(letters));
            }
        }
        view.cursor(self.pointer_shape(shell))
    }

    fn cursor(&self, cursor: &shell::Cursor) -> El {
        let (cell, height) = self.style.cell;
        let width = f32::from(cursor.columns) * cell;
        let at = el().key("cursor").absolute(f32::from(cursor.column) * cell, f32::from(cursor.row) * height);
        let shape = if self.is_focused { cursor.style } else { CursorStyle::BlockHollow };
        match shape {
            CursorStyle::Bar => at.size(2.0, height).fill(cursor.color),
            CursorStyle::Underline => {
                at.size(width, height).child(el().absolute(0.0, height - 2.0).size(width, 2.0).fill(cursor.color))
            }
            CursorStyle::BlockHollow => at.size(width, height).border(1.0, cursor.color),
            _ => {
                let letter = grid(cursor.columns, cell, height, vec![cursor.letter.clone()]).a11y_hidden();
                at.size(width, height).fill(cursor.color).child(letter)
            }
        }
    }

    fn pointer_shape(&self, shell: &Shell) -> Cursor {
        if self.link.is_some() {
            return Cursor::Pointer;
        }
        match shell.pointer_shape() {
            mouse::Shape::Text | mouse::Shape::VerticalText => Cursor::Text,
            mouse::Shape::Pointer => Cursor::Pointer,
            _ => Cursor::Default,
        }
    }
}

/// What is typed on the line once a key has been pressed.
fn typed_after(typed: Option<String>, event: &KeyEvent, shell: &Shell, into: &mut Option<i32>) -> Option<String> {
    let now = shell.foreground();
    if shell.is_full_screen() {
        return Some(String::new());
    }
    let mut typed = if std::mem::replace(into, now) == now { typed } else { Some(String::new()) };
    let Mods { ctrl, alt, logo, .. } = event.mods;
    match &event.key {
        Key::Enter => Some(String::new()),
        // These empty the line.
        Key::Command('c' | 'u') if ctrl => Some(String::new()),
        Key::Text(text) if ctrl && (text == "c" || text == "u") => Some(String::new()),
        Key::Text(text) if !ctrl && !alt && !logo => {
            typed.iter_mut().for_each(|typed| typed.push_str(text));
            typed
        }
        Key::Backspace if !ctrl && !alt && !logo => {
            typed.iter_mut().for_each(|typed| _ = typed.pop());
            typed
        }
        _ => None,
    }
}

/// A time in words, with at most two units.
fn length(time: Duration) -> String {
    let seconds = time.as_secs();
    match (seconds / 3600, seconds / 60 % 60, seconds % 60) {
        (0, 0, seconds) => format!("{seconds} s"),
        (0, minutes, seconds) => format!("{minutes} min {seconds} s"),
        (hours, minutes, _) => format!("{hours} h {minutes} min"),
    }
}

fn is_link_key(held: Mods) -> bool {
    if cfg!(target_os = "macos") { held.logo } else { held.ctrl }
}

fn button(button: PointerButton) -> Option<mouse::Button> {
    match button {
        PointerButton::Primary => Some(mouse::Button::Left),
        PointerButton::Secondary => Some(mouse::Button::Right),
        PointerButton::Middle => Some(mouse::Button::Middle),
        _ => None,
    }
}

fn open(link: &Url, editor: Editor, tx: &mut Tx) {
    let is_open = match &link.file {
        Some(file) => files::open(file, editor),
        None => url::is_safe(&link.address) && tx.open_url(&link.address).is_ok(),
    };
    if !is_open {
        system::beep();
    }
}

/// Whether Option works as Alt with this keyboard. Other layouts need Option to type some letters.
pub fn option_is_alt(source: &InputSource) -> bool {
    let id = source.source_id.as_deref();
    ["com.apple.keylayout.US", "com.apple.keylayout.USInternational-PC"].map(Some).contains(&id)
}

/// Makes a view send its mouse input to a pane.
pub fn mouse_input(view: El, id: PaneId) -> El {
    view.pointer_buttons([PointerButton::Secondary, PointerButton::Middle])
        .on_drag(move |term: &mut Term, drag: &mut Drag, tx| {
            if drag.phase == Phase::Down {
                term.leave_find(id, tx);
                term.focus_pane(id);
            }
            let editor = term.preferences.editor;
            if let Some(pane) = term.panes.get_mut(&id) {
                pane.drag(drag, editor, tx);
            }
        })
        .on_pointer_move_local(move |term: &mut Term, event, tx| {
            if let Some(pane) = term.panes.get_mut(&id) {
                pane.pointer_moved(event, tx);
            }
        })
        .on_hover_change(move |term: &mut Term, is_over, _| {
            if let Some(pane) = term.panes.get_mut(&id)
                && !is_over
            {
                pane.pointer_left();
            }
        })
        .on_wheel(move |term: &mut Term, event, _| term.panes.get_mut(&id).is_some_and(|pane| pane.wheel(event)))
}
