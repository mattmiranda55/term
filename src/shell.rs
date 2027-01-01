use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use libghostty_vt::color::Rgb;
use libghostty_vt::effect::{
    ClipboardWrite, DesktopNotification, OnBell, OnClipboardWrite, OnDesktopNotification, OnProgramStatus, OnPtyWrite,
    OnReset, OnSemanticPrompt, OnTitleChanged, ProgramStatus as Report, ProgramStatusKind, ProgramStatusState,
    SemanticPrompt, SemanticPromptKind,
};
use libghostty_vt::fmt::{Format, Formatter};
use libghostty_vt::key::{Action, Encoder, Event, Key, Mods, OptionAsAlt};
use libghostty_vt::mode::Mode;
use libghostty_vt::point::{Coordinate, Point};
use libghostty_vt::render::{CellIterator, Dirty, RowIteration, RowIterator};
use libghostty_vt::screen::{CellWide, Screen as ScreenKind};
use libghostty_vt::selection::gesture::{DragEvent, Geometry, Gesture, PressEvent, ReleaseEvent};
use libghostty_vt::style::Underline;
use libghostty_vt::terminal::{CursorStyle, ScrollViewport};
use libghostty_vt::{RenderState, Terminal, focus, mouse, paste};
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use rune::{Color, GridRow, Span, TextStyle, Waker};

use crate::search::Finder;
use crate::theme::{CursorShape, ScreenColors};
use crate::files::Folders;
use crate::process::{self, Owner};
use crate::resume::Scanner;
use crate::{link, theme, url};

/// The reader stops here until the parser catches up, so fast output cannot fill memory.
pub const MOST_WAITING: usize = 1 << 20;
/// More reports than this between two looks can only be a program that misbehaves.
const MOST_REPORTS: usize = 100;

/// Bytes of old output that each terminal keeps, about 10,000 lines. Memory is used only as it fills up.
const HISTORY: usize = 10_000_000;

struct Screen(Terminal<'static>);

// SAFETY: libghostty-vt allows a terminal to move between threads when a lock guards every use.
unsafe impl Send for Screen {}

#[derive(Default)]
struct Waiting {
    bytes: Vec<u8>,
    ended: bool,
    closed: bool,
}

/// What a program, such as an AI tool, says it is doing.
#[derive(Clone, Debug, PartialEq)]
pub struct ProgramStatus {
    pub state: State,
    /// A fixed name for the program, such as claude-code.
    pub app: Option<String>,
    /// One line about what it is doing or waiting for.
    pub message: Option<String>,
}

/// In order of how much each one needs the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    Idle,
    Working,
    Done,
    /// Sent a message or rang the bell, without saying what it is doing.
    Notice,
    /// A long command ended.
    Finished,
    /// A long command ended with an error.
    Failed,
    Error,
    /// Cannot go on until the user does something.
    Blocked,
}

impl State {
    /// Nothing is running that could take it back, so it stays until the user has seen it.
    pub fn is_passing(self) -> bool {
        matches!(self, State::Notice | State::Finished | State::Failed)
    }
}

/// A command counts as long after this.
pub const LONG_COMMAND: Duration = if cfg!(test) { Duration::from_millis(20) } else { Duration::from_secs(30) };

/// A long command that ended.
#[derive(Clone, Debug, PartialEq)]
pub struct Finished {
    /// Empty when the shell did not tell.
    pub command: String,
    pub has_failed: bool,
    pub took: Duration,
}

/// What happened since the window last looked, besides text. Only the latest of each is kept.
#[derive(Default, Debug, PartialEq)]
pub struct News {
    pub title: Option<String>,
    pub bell: bool,
    /// `Some(None)` when the program takes its status back.
    pub status: Option<Option<ProgramStatus>>,
    /// A notification that a program asked the terminal to show.
    pub message: Option<String>,
    pub finished: Option<Finished>,
    /// Every report about how to continue a program, not checked yet.
    pub resume: Vec<String>,
    pub copied: Option<String>,
}

/// The most things one program can report on. The one that changed longest ago makes room for a new one.
const MOST_RECORDS: usize = 256;

/// A program can report on itself, with an empty id, and on several things it is doing, such as `build/test`.
#[derive(Default)]
struct Records(Vec<(String, ProgramStatus)>);

impl Records {
    fn set(&mut self, id: String, status: ProgramStatus) {
        self.0.retain(|(old, _)| *old != id);
        if self.0.len() == MOST_RECORDS {
            self.0.remove(0);
        }
        self.0.push((id, status));
    }

    /// Also removes everything beneath it.
    fn clear(&mut self, id: &str) {
        let is_beneath = |old: &str| old.strip_prefix(id).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
        self.0.retain(|(old, _)| !(id.is_empty() || is_beneath(old)));
    }

    /// What the program says about itself, unless something else it reports on needs the user.
    fn summary(&self) -> Option<ProgramStatus> {
        let urgency = |id: &str, state: State| (state == State::Blocked, id.is_empty(), state);
        let (id, status) = self.0.iter().max_by_key(|(id, status)| urgency(id, status.state))?;
        Some(ProgramStatus { app: self.app(id), ..status.clone() })
    }

    /// A record without a name has the name of the one above it.
    fn app(&self, id: &str) -> Option<String> {
        let own = self.0.iter().find(|(old, _)| old == id).and_then(|(_, status)| status.app.clone());
        if own.is_some() || id.is_empty() {
            return own;
        }
        self.app(id.rsplit_once('/').map_or("", |(above, _)| above))
    }
}

/// What the reader, the parser and the window share.
struct Shared {
    waiting: Mutex<Waiting>,
    ready: Condvar,
    taken: Condvar,
    screen: Mutex<Screen>,
    news: Arc<Mutex<News>>,
    records: Arc<Mutex<Records>>,
    tells_commands: Arc<AtomicBool>,
    changed: AtomicBool,
    ended: AtomicBool,
}

impl Shared {
    fn read(&self, mut reader: link::Reader) {
        let mut chunk = vec![0; 64 << 10];
        loop {
            let count = reader.read(&mut chunk);
            let mut waiting = self.waiting.lock().unwrap();
            while waiting.bytes.len() >= MOST_WAITING && !waiting.closed {
                waiting = self.taken.wait(waiting).unwrap();
            }
            waiting.bytes.extend_from_slice(&chunk[..count]);
            waiting.ended = count == 0;
            self.ready.notify_one();
            if count == 0 || waiting.closed {
                return;
            }
        }
    }

    fn parse(&self, wake: Waker) {
        let mut bytes = Vec::new();
        let mut scanner = Scanner::default();
        loop {
            let mut waiting = self.waiting.lock().unwrap();
            while waiting.bytes.is_empty() && !waiting.ended && !waiting.closed {
                waiting = self.ready.wait(waiting).unwrap();
            }
            if waiting.closed {
                return;
            }
            if waiting.bytes.is_empty() {
                self.ended.store(true, Ordering::Release);
                wake();
                return;
            }
            std::mem::swap(&mut waiting.bytes, &mut bytes);
            drop(waiting);
            self.taken.notify_one();
            let had_news = *self.news.lock().unwrap() != News::default();
            scanner.read(&bytes, |report| {
                let resume = &mut self.news.lock().unwrap().resume;
                if resume.len() < MOST_REPORTS {
                    resume.push(report);
                }
            });
            self.screen.lock().unwrap().0.vt_write(&bytes);
            bytes.clear();
            let has_news = *self.news.lock().unwrap() != News::default();
            if has_news && !had_news {
                self.changed.store(true, Ordering::Release);
                wake();
            } else if !self.changed.swap(true, Ordering::AcqRel) {
                wake();
            }
        }
    }
}

/// Hears what programs ask of the terminal, on the thread that parses their output.
struct Listener {
    input: Sender<Vec<u8>>,
    news: Arc<Mutex<News>>,
    records: Arc<Mutex<Records>>,
    /// The command that is running, and since when.
    command: Option<(String, Instant)>,
    tells_commands: Arc<AtomicBool>,
}

impl OnPtyWrite for Listener {
    fn on_pty_write<'t>(&mut self, _: &'t Terminal<'_>, data: &'t [u8]) {
        // Fails only after the shell has ended.
        let _ = self.input.send(data.to_vec());
    }
}

impl OnTitleChanged for Listener {
    fn on_title_changed(&mut self, terminal: &Terminal<'_>) {
        let title = String::from_utf8_lossy(terminal.title().unwrap()).into_owned();
        self.news.lock().unwrap().title = Some(title);
    }
}

impl OnBell for Listener {
    fn on_bell(&mut self, _: &Terminal<'_>) {
        self.news.lock().unwrap().bell = true;
    }
}

impl OnDesktopNotification for Listener {
    fn on_desktop_notification<'t>(&mut self, _: &'t Terminal<'_>, notification: DesktopNotification<'t>) {
        let parts = [notification.title(), notification.body()].map(String::from_utf8_lossy);
        let parts: Vec<&str> = parts.iter().map(|part| part.trim()).filter(|part| !part.is_empty()).collect();
        if !parts.is_empty() {
            self.news.lock().unwrap().message = Some(parts.join(": "));
        }
    }
}

impl OnReset for Listener {
    fn on_reset(&mut self, _: &Terminal<'_>) {
        self.news.lock().unwrap().status = Some(None);
    }
}

impl OnProgramStatus for Listener {
    fn on_program_status<'t>(&mut self, _: &'t Terminal<'_>, report: Report<'t>) {
        let id = String::from_utf8_lossy(report.id()).into_owned();
        let mut records = self.records.lock().unwrap();
        let state = match report.state() {
            Ok(ProgramStatusState::Idle) => State::Idle,
            Ok(ProgramStatusState::Working) => State::Working,
            Ok(ProgramStatusState::Done) => State::Done,
            Ok(ProgramStatusState::Blocked) => State::Blocked,
            Ok(ProgramStatusState::Error) => State::Error,
            Ok(ProgramStatusState::Clear) => {
                records.clear(&id);
                self.news.lock().unwrap().status = Some(records.summary());
                return;
            }
            _ => return,
        };
        let text = |bytes: &[u8]| (!bytes.is_empty()).then(|| String::from_utf8_lossy(bytes).into_owned());
        // Codex only sends the kind.
        let reason = match report.kind() {
            Ok(ProgramStatusKind::Permission) => Some("Wants your approval"),
            Ok(ProgramStatusKind::Question) => Some("Has a question for you"),
            Ok(ProgramStatusKind::Auth) => Some("Needs you to sign in"),
            _ => None,
        };
        let message = text(report.message()).or(reason.map(str::to_string));
        records.set(id, ProgramStatus { state, app: text(report.app()), message });
        self.news.lock().unwrap().status = Some(records.summary());
    }
}

impl OnSemanticPrompt for Listener {
    fn on_semantic_prompt<'t>(&mut self, _: &'t Terminal<'_>, step: SemanticPrompt<'t>) {
        self.tells_commands.store(true, Ordering::Release);
        match step.kind() {
            Ok(SemanticPromptKind::OutputStart) => {
                let command = String::from_utf8_lossy(step.command());
                let command = command.split_whitespace().collect::<Vec<_>>().join(" ");
                self.command = Some((command, Instant::now()));
            }
            Ok(SemanticPromptKind::CommandEnd) => {
                // Shells also send this before the first command, and after an empty line.
                let Some((command, started)) = self.command.take() else { return };
                let took = started.elapsed();
                if took >= LONG_COMMAND {
                    let has_failed = step.exit_code().is_some_and(|code| code != 0);
                    self.news.lock().unwrap().finished = Some(Finished { command, has_failed, took });
                }
            }
            _ => {}
        }
    }
}

impl OnClipboardWrite for Listener {
    fn on_clipboard_write<'t>(
        &mut self,
        _: &'t Terminal<'_>,
        write: ClipboardWrite<'t>,
    ) -> libghostty_vt::effect::Replied {
        let text = write.contents().find(|content| content.mime == b"text/plain");
        if let Some(text) = text {
            self.news.lock().unwrap().copied = Some(String::from_utf8_lossy(text.data).into_owned());
        }
        write.reply(Ok(())).finish()
    }
}

/// How the terminal is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub text: TextStyle,
    /// The width and height of one character, in points.
    pub cell: (f32, f32),
    pub colors: ScreenColors,
    pub cursor_shape: CursorShape,
}

/// The cursor, and the character under it.
pub struct Cursor {
    pub column: u16,
    pub row: u16,
    pub columns: u16,
    pub style: CursorStyle,
    pub color: Color,
    pub letter: Rc<GridRow>,
}

struct Process {
    child: Box<dyn Child + Send + Sync>,
    master: Box<dyn MasterPty + Send>,
    terminal: Option<process::Terminal>,
}

#[cfg(unix)]
fn terminal(master: &dyn MasterPty, _: &dyn Child) -> Option<process::Terminal> {
    // The name of this end of the terminal, not the shell's end, is the one that ptsname answers with.
    let fd = master.as_raw_fd()?;
    let mut name = [0u8; 128];
    // Missing from the libc crate on macOS.
    unsafe extern "C" {
        fn ptsname_r(fd: libc::c_int, name: *mut libc::c_char, size: libc::size_t) -> libc::c_int;
    }
    let failed = unsafe { ptsname_r(fd, name.as_mut_ptr().cast(), name.len()) } != 0;
    let name = std::ffi::CStr::from_bytes_until_nul(&name).ok()?;
    (!failed).then(|| name.to_str().unwrap().into())
}

#[cfg(windows)]
fn terminal(_: &dyn MasterPty, shell: &dyn Child) -> Option<process::Terminal> {
    process::Terminal::new(shell.as_raw_handle()?)
}

/// A terminal screen, and the shell writing to it when there is one.
pub struct Shell {
    shared: Arc<Shared>,
    render: RenderState<'static>,
    row_iterator: RowIterator<'static>,
    cell_iterator: CellIterator<'static>,
    encoder: Encoder<'static>,
    mouse: mouse::Encoder<'static>,
    gesture: Gesture<'static>,
    started: Instant,
    input: Sender<Vec<u8>>,
    process: Option<Process>,
    style: Style,
    /// Set when every row has to be drawn again.
    is_stale: bool,
    pub columns: u16,
    pub rows: Vec<Rc<GridRow>>,
    pub cursor: Option<Cursor>,
    /// Programs can change it, so it is not always the theme's.
    pub background: Color,
    pub finder: Option<Finder>,
}

impl Drop for Shell {
    fn drop(&mut self) {
        self.find("");
        self.shared.waiting.lock().unwrap().closed = true;
        self.shared.ready.notify_one();
        self.shared.taken.notify_one();
        let Some(Process { mut child, master, terminal }) = self.process.take() else { return };
        #[cfg(unix)]
        if let Some(terminal) = terminal {
            process::end_all(&terminal);
        }
        // Windows ends the programs itself when the terminal closes.
        #[cfg(windows)]
        drop(terminal);
        // On its own thread, because a shell with unread output cannot exit until the pty closes.
        std::thread::spawn(move || {
            drop(master);
            // Fails only when the shell has already ended.
            let _ = child.kill();
            let _ = child.wait();
        });
    }
}

impl Shell {
    /// A screen without a shell. `input` receives what a shell would.
    pub fn screen(columns: u16, rows: u16, style: Style, input: Sender<Vec<u8>>) -> Shell {
        let mut terminal = Terminal::new(columns, rows).unwrap();
        let news = Arc::<Mutex<News>>::default();
        let records = Arc::<Mutex<Records>>::default();
        let tells_commands = Arc::<AtomicBool>::default();
        let listener = Listener {
            input: input.clone(),
            news: news.clone(),
            records: records.clone(),
            command: None,
            tells_commands: tells_commands.clone(),
        };
        terminal
            .register_effects(listener)
            .and_then(|effects| effects.with_on_pty_write())
            .and_then(|effects| effects.with_on_title_changed())
            .and_then(|effects| effects.with_on_bell())
            .and_then(|effects| effects.with_on_desktop_notification())
            .and_then(|effects| effects.with_on_reset())
            .and_then(|effects| effects.with_on_program_status())
            .and_then(|effects| effects.with_on_semantic_prompt())
            .and_then(|effects| effects.with_on_clipboard_write())
            .unwrap();
        terminal.set_scrollback_max_bytes(Some(HISTORY)).unwrap();
        // A blinking cursor redraws forever, even when nothing changes.
        terminal.enable_default_cursor_blink(false).unwrap();
        set_colors(&mut terminal, &style);
        let mut mouse = mouse::Encoder::new().unwrap();
        mouse.set_track_last_cell(true);
        Shell {
            shared: Arc::new(Shared {
                waiting: Mutex::default(),
                ready: Condvar::new(),
                taken: Condvar::new(),
                screen: Mutex::new(Screen(terminal)),
                news,
                records,
                tells_commands,
                changed: AtomicBool::new(false),
                ended: AtomicBool::new(false),
            }),
            render: RenderState::new().unwrap(),
            row_iterator: RowIterator::new().unwrap(),
            cell_iterator: CellIterator::new().unwrap(),
            encoder: Encoder::new().unwrap(),
            mouse,
            gesture: Gesture::new().unwrap(),
            started: Instant::now(),
            input,
            process: None,
            style,
            is_stale: false,
            columns,
            rows: empty_rows(rows, style.text),
            cursor: None,
            background: Color::srgb(style.colors.background),
            finder: None,
        }
    }

    pub fn start(columns: u16, rows: u16, style: Style, command: CommandBuilder, wake: Waker) -> Shell {
        let pair = native_pty_system().openpty(pty_size(columns, rows)).unwrap();
        let child = pair.slave.spawn_command(command).unwrap();
        // First, so that it knows everything that the shell starts.
        let terminal = terminal(&*pair.master, &*child);
        drop(pair.slave);

        let (reader, mut writer) = link::open(&*pair.master);
        let (input, typed) = channel::<Vec<u8>>();
        // On its own thread, because writing blocks when a program is not reading.
        std::thread::spawn(move || {
            for bytes in typed {
                if writer.write(&bytes).is_err() {
                    break;
                }
            }
        });

        let mut shell = Shell::screen(columns, rows, style, input);
        let shared = shell.shared.clone();
        std::thread::spawn(move || shared.read(reader));
        let shared = shell.shared.clone();
        std::thread::spawn(move || shared.parse(wake));
        shell.process = Some(Process { child, master: pair.master, terminal });
        shell
    }

    fn terminal(&self) -> MutexGuard<'_, Screen> {
        self.shared.screen.lock().unwrap()
    }

    pub fn has_ended(&self) -> bool {
        self.shared.ended.load(Ordering::Acquire)
    }

    /// Whether the shell wrote anything since the last call. It wakes the window only once until then.
    pub fn take_changed(&self) -> bool {
        self.shared.changed.swap(false, Ordering::AcqRel)
    }

    pub fn has_changed(&self) -> bool {
        self.shared.changed.load(Ordering::Acquire)
    }

    pub fn resize(&mut self, columns: u16, rows: u16) {
        if (columns, usize::from(rows)) == (self.columns, self.rows.len()) {
            return;
        }
        self.terminal().0.resize(columns, rows, 0, 0).unwrap();
        self.columns = columns;
        self.rows = empty_rows(rows, self.style.text);
        if let Some(process) = &self.process {
            process.master.resize(pty_size(columns, rows)).unwrap();
        }
    }

    #[cfg(any(test, debug_assertions))]
    pub fn write_to_screen(&mut self, bytes: &[u8]) {
        self.terminal().0.vt_write(bytes);
    }

    #[cfg(test)]
    pub fn waiting(&self) -> usize {
        self.shared.waiting.lock().unwrap().bytes.len()
    }

    /// Call when no program is running. One that was killed never took its status back.
    pub fn forget_status(&self) {
        self.shared.records.lock().unwrap().clear("");
    }

    pub fn take_news(&self) -> News {
        std::mem::take(&mut self.shared.news.lock().unwrap())
    }

    /// Changes the font and colors of what is on the screen too.
    pub fn restyle(&mut self, style: Style) {
        if style == self.style {
            return;
        }
        let shape_changed = style.cursor_shape != self.style.cursor_shape;
        self.style = style;
        self.is_stale = true;
        let mut screen = self.shared.screen.lock().unwrap();
        set_colors(&mut screen.0, &style);
        if shape_changed && screen.0.is_vt_ground().unwrap() {
            screen.0.vt_write(b"\x1b[0 q");
        }
    }

    /// Rebuilds the rows that changed. The others keep their finished layout.
    pub fn update_rows(&mut self) {
        let screen = self.shared.screen.lock().unwrap();
        if let Some(finder) = &mut self.finder {
            finder.step(&screen.0, self.columns, self.rows.len());
        }
        let snapshot = self.render.update(&screen.0).unwrap();
        let everything = matches!(snapshot.dirty().unwrap(), Dirty::Full) || std::mem::take(&mut self.is_stale);
        let colors = snapshot.colors().unwrap();
        self.background = color(colors.background);
        let cursor = snapshot.cursor().unwrap();
        self.cursor = cursor.viewport.filter(|_| cursor.visible).map(|at| {
            let column = if at.at_wide_tail { at.x - 1 } else { at.x };
            let (columns, letter) = letter(&screen.0, column, at.y, self.style, color(colors.background));
            Cursor {
                column,
                row: at.y,
                columns,
                style: cursor.visual_style,
                color: colors.cursor.map_or(Color::srgb(self.style.colors.cursor), color),
                letter: Rc::new(letter),
            }
        });
        // The parser can go on while the rows are drawn.
        drop(screen);

        let ink = Ink {
            text: color(colors.foreground),
            background: color(colors.background),
            selection: Color::srgb(self.style.colors.selection),
            selected_text: Color::srgb(self.style.colors.selected_text),
        };
        let mut rows = self.row_iterator.update(&snapshot).unwrap();
        let mut y = 0;
        while let Some(row) = rows.next() {
            if everything || row.dirty().unwrap() {
                self.rows[y] = Rc::new(draw_row(row, &mut self.cell_iterator, self.style.text, &ink));
                row.set_dirty(false).unwrap();
            }
            y += 1;
        }
        snapshot.set_dirty(Dirty::Clean).unwrap();
    }

    // Keyboard

    pub fn key(&mut self, press: Press) {
        let mut event = Event::new().unwrap();
        event.set_action(press.action).set_key(press.key).set_mods(press.mods);
        if let Some(text) = press.text {
            let used = if press.option_is_alt { Mods::SHIFT } else { Mods::SHIFT | Mods::ALT };
            event.set_utf8(Some(text)).set_consumed_mods(press.mods & used);
        }
        if let Some(unshifted) = press.unshifted {
            event.set_unshifted_codepoint(unshifted);
        }
        let mut bytes = Vec::new();
        self.encoder
            .set_options_from_terminal(&self.shared.screen.lock().unwrap().0)
            .set_macos_option_as_alt(if press.option_is_alt { OptionAsAlt::True } else { OptionAsAlt::False })
            .encode_to_vec(&event, &mut bytes)
            .unwrap();
        if press.action != Action::Release && !bytes.is_empty() {
            self.deselect();
        }
        self.send(bytes);
    }

    /// Text from an input method.
    pub fn text(&mut self, text: &str) {
        self.deselect();
        self.send(text.as_bytes().to_vec());
    }

    /// Whether pasting can run a command before the user has seen it.
    pub fn is_unsafe_to_paste(&self, text: &str) -> bool {
        if self.terminal().0.mode(Mode::BRACKETED_PASTE).unwrap() {
            return text.contains("\x1b[201~");
        }
        !paste::is_safe(text)
    }

    pub fn paste(&mut self, text: &str) {
        let bracketed = self.terminal().0.mode(Mode::BRACKETED_PASTE).unwrap();
        let mut text = text.as_bytes().to_vec();
        // Room for the markers around the text.
        let mut encoded = vec![0; text.len() + 16];
        let length = paste::encode(&mut text, bracketed, &mut encoded).unwrap();
        encoded.truncate(length);
        self.send(encoded);
    }

    /// Tells programs that ask for it whether their terminal has the keyboard.
    pub fn focus(&mut self, is_focused: bool) {
        if !self.terminal().0.mode(Mode::FOCUS_EVENT).unwrap() {
            return;
        }
        let mut bytes = vec![0; 8];
        let event = if is_focused { focus::Event::Gained } else { focus::Event::Lost };
        let length = event.encode(&mut bytes).unwrap();
        bytes.truncate(length);
        self.send_unseen(bytes);
    }

    // Mouse

    pub fn takes_mouse(&self) -> bool {
        self.terminal().0.is_mouse_tracking().unwrap()
    }

    pub fn pointer_shape(&self) -> mouse::Shape {
        self.terminal().0.mouse_shape().unwrap_or(mouse::Shape::Text)
    }

    /// Reports the mouse to a program. `at` is in points from the first character.
    pub fn mouse(&mut self, action: mouse::Action, button: Option<mouse::Button>, mods: Mods, at: (f32, f32)) {
        let (width, height) = self.style.cell;
        let mut event = mouse::Event::new().unwrap();
        event.set_action(action).set_button(button).set_mods(mods);
        event.set_position(mouse::Position { x: at.0, y: at.1 });
        let size = mouse::EncoderSize {
            screen_width: u32::from(self.columns) * width as u32,
            screen_height: self.rows.len() as u32 * height as u32,
            cell_width: width as u32,
            cell_height: height as u32,
            padding_top: 0,
            padding_bottom: 0,
            padding_right: 0,
            padding_left: 0,
        };
        let mut bytes = Vec::new();
        self.mouse
            .set_options_from_terminal(&self.shared.screen.lock().unwrap().0)
            .set_any_button_pressed(button.is_some() && action != mouse::Action::Release)
            .set_size(size)
            .unwrap()
            .encode_to_vec(&event, &mut bytes)
            .unwrap();
        self.send_unseen(bytes);
    }

    /// Scrolls by lines, where up is negative. Programs that fill the screen get it as mouse or arrow keys.
    pub fn wheel(&mut self, lines: isize, mods: Mods, at: (f32, f32)) {
        let screen = self.terminal();
        let takes_mouse = screen.0.is_mouse_tracking().unwrap();
        let takes_arrows = screen.0.active_screen().unwrap() == ScreenKind::Alternate
            && screen.0.mode(Mode::ALT_SCROLL).unwrap();
        drop(screen);
        if takes_mouse {
            let button = if lines < 0 { mouse::Button::Four } else { mouse::Button::Five };
            for _ in 0..lines.unsigned_abs() {
                self.mouse(mouse::Action::Press, Some(button), mods, at);
            }
        } else if takes_arrows {
            let key = if lines < 0 { Key::ArrowUp } else { Key::ArrowDown };
            for _ in 0..lines.unsigned_abs() {
                self.key(Press::new(key, Mods::empty()));
            }
        } else {
            self.scroll(lines);
        }
    }

    /// Up is negative.
    pub fn scroll(&mut self, lines: isize) {
        self.terminal().0.scroll_viewport(ScrollViewport::Delta(lines)).unwrap();
    }

    pub fn url_at(&self, at: (f32, f32), folders: Option<&Folders>) -> Option<url::Url> {
        let (column, row) = self.cell_at(at);
        url::at(&self.terminal().0, column, row, folders)
    }

    fn cell_at(&self, (x, y): (f32, f32)) -> (u16, u16) {
        let column = (x / self.style.cell.0).clamp(0.0, f32::from(self.columns - 1));
        let row = (y / self.style.cell.1).clamp(0.0, self.rows.len() as f32 - 1.0);
        (column as u16, row as u16)
    }

    // Finding

    /// Looks for a text, or stops when it is empty. Returns whether that is new.
    pub fn find(&mut self, text: &str) -> bool {
        if self.finder.as_ref().map_or("", |finder| &finder.text) == text {
            return false;
        }
        let mut screen = self.shared.screen.lock().unwrap();
        if text.is_empty() {
            self.finder = None;
        } else {
            self.finder.get_or_insert_with(|| Finder::new(&screen.0)).look_for(text, &mut screen.0);
        }
        true
    }

    /// Goes to the next older or newer match. Returns false when there is none.
    pub fn find_next(&mut self, is_older: bool) -> bool {
        let screen = self.shared.screen.lock().unwrap();
        self.finder.as_mut().is_some_and(|finder| finder.select(is_older, &screen.0))
    }

    // Selection

    /// Starts a selection, or picks a word or line on a second or third press.
    pub fn press(&mut self, at: (f32, f32), repeat_interval: Duration) {
        let (x, y) = self.cell_at(at);
        let screen = self.shared.screen.lock().unwrap();
        let cell = screen.0.grid_ref(Point::Viewport(Coordinate { x, y: y.into() })).unwrap();
        let mut event = PressEvent::new().unwrap();
        event.set_repeat_interval(Some(repeat_interval)).unwrap();
        event.set_repeat_distance(f64::from(self.style.cell.0)).unwrap();
        event.set_time(self.started.elapsed()).unwrap();
        event.set_position(at.0.into(), at.1.into()).unwrap();
        let selection = event.apply(&mut self.gesture, &screen.0, cell).unwrap();
        screen.0.set_selection(selection).unwrap();
    }

    /// Extends the selection to a point, scrolling when it is above or below the screen.
    pub fn drag(&mut self, at: (f32, f32), is_rectangle: bool) {
        let height = self.rows.len() as f32 * self.style.cell.1;
        if at.1 < 0.0 {
            self.scroll(-1);
        } else if at.1 > height {
            self.scroll(1);
        }
        let (x, y) = self.cell_at(at);
        let screen = self.shared.screen.lock().unwrap();
        let cell = screen.0.grid_ref(Point::Viewport(Coordinate { x, y: y.into() })).unwrap();
        let geometry = Geometry {
            columns: self.columns.into(),
            cell_width: self.style.cell.0 as u32,
            padding_left: 0,
            screen_height: height as u32,
        };
        let mut event = DragEvent::new().unwrap();
        event.set_rectangle(is_rectangle).unwrap();
        event.set_position(at.0.max(0.0).into(), at.1.clamp(0.0, height).into()).unwrap();
        let selection = event.apply(&mut self.gesture, &screen.0, cell, geometry).unwrap();
        screen.0.set_selection(selection).unwrap();
    }

    pub fn release(&mut self) {
        let screen = self.shared.screen.lock().unwrap();
        ReleaseEvent::new().unwrap().apply(&mut self.gesture, &screen.0, None).unwrap();
    }

    pub fn select_all(&mut self) {
        let screen = self.terminal();
        let everything = screen.0.select_all().unwrap();
        screen.0.set_selection(everything).unwrap();
    }

    fn deselect(&mut self) {
        self.terminal().0.set_selection(None).unwrap();
    }

    pub fn selected_text(&self) -> Option<String> {
        let screen = self.terminal();
        let selection = screen.0.selection().unwrap()?;
        let mut formatter = Formatter::new(&screen.0).unwrap();
        formatter.set_format(Format::Plain).unwrap().set_trim(true).unwrap().set_unwrap(true).unwrap();
        formatter.set_selection(Some(selection)).unwrap();
        let text = String::from_utf8_lossy(&formatter.format_alloc(None).unwrap()).into_owned();
        (!text.is_empty()).then_some(text)
    }

    /// Removes everything above the cursor's line.
    pub fn clear(&mut self) {
        let mut screen = self.terminal();
        if screen.0.active_screen().unwrap() == ScreenKind::Alternate || !screen.0.is_vt_ground().unwrap() {
            return;
        }
        let above = screen.0.cursor_y().unwrap();
        if above > 0 {
            screen.0.vt_write(format!("\x1b[{above}S\x1b[{above}A").as_bytes());
        }
        screen.0.vt_write(b"\x1b[3J");
    }

    // What is running

    /// The program running in the shell, or nothing when the shell is waiting at its prompt.
    pub fn running_program(&self) -> Option<String> {
        process::name(self.program()?)
    }

    /// Whether the shell has said when a command starts or ends.
    pub fn tells_commands(&self) -> bool {
        self.shared.tells_commands.load(Ordering::Acquire)
    }

    /// The full command line of that program.
    pub fn running_command(&self) -> Option<Vec<String>> {
        process::arguments(self.program()?)
    }

    /// The command line of the shell itself.
    pub fn command(&self) -> Option<Vec<String>> {
        process::arguments(self.process.as_ref()?.child.process_id()? as i32)
    }

    /// A process of the user's in this terminal.
    #[cfg(unix)]
    pub fn owner(&self, process: i32) -> Option<Owner> {
        process::owner(process, self.process.as_ref()?.terminal.as_ref()?)
    }

    /// Programs are not continued on Windows yet.
    #[cfg(windows)]
    pub fn owner(&self, _: i32) -> Option<Owner> {
        None
    }

    /// Asks the running program to end.
    pub fn end_program(&self) {
        if let Some(program) = self.program() {
            process::end(program);
        }
    }

    /// Whether a program such as an editor has taken the whole screen.
    pub fn is_full_screen(&self) -> bool {
        self.terminal().0.active_screen().unwrap() == ScreenKind::Alternate
    }

    /// The text to the left of the cursor, in its row.
    pub fn text_before_cursor(&self) -> String {
        let screen = self.terminal();
        row_text(&screen, screen.0.cursor_y().unwrap(), screen.0.cursor_x().unwrap())
    }

    /// The last lines with text, up to the cursor.
    pub fn last_lines(&self, count: usize) -> String {
        let screen = self.terminal();
        let mut lines: Vec<String> = Vec::new();
        for y in (0..=screen.0.cursor_y().unwrap()).rev() {
            let line = row_text(&screen, y, self.columns);
            if !line.trim_matches([' ', '\0']).is_empty() {
                lines.insert(0, line);
            }
            if lines.len() == count {
                break;
            }
        }
        // A message that wraps goes on in the next row.
        lines.concat()
    }

    /// Turns off what a program on a lost machine can no longer turn off itself, so that typing and clicking work.
    pub fn end_modes(&mut self, leaves_full_screen: bool) {
        let mut screen = self.terminal();
        // The first letter ends a sequence that arrived only in part.
        screen.0.vt_write(b"\x18\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1004l\x1b[?1006l\x1b[?25h\x1b[=0u\x1b[m");
        if leaves_full_screen && screen.0.active_screen().unwrap() == ScreenKind::Alternate {
            screen.0.vt_write(b"\x1b[r\x1b[?1049l");
        }
    }

    /// The folder that the shell or its running program is in.
    pub fn folder(&self) -> Option<String> {
        process::folder(self.foreground()?)
    }

    /// The process that gets what the user types.
    #[cfg(unix)]
    pub fn foreground(&self) -> Option<i32> {
        self.process.as_ref()?.master.process_group_leader()
    }

    #[cfg(windows)]
    pub fn foreground(&self) -> Option<i32> {
        let (shell, program) = self.running()?;
        program.or(Some(shell))
    }

    #[cfg(unix)]
    pub fn program(&self) -> Option<i32> {
        let shell = self.process.as_ref()?.child.process_id()? as i32;
        self.foreground().filter(|pid| *pid != shell)
    }

    #[cfg(windows)]
    pub fn program(&self) -> Option<i32> {
        self.running()?.1
    }

    /// The shell, and the program that runs in it.
    #[cfg(windows)]
    fn running(&self) -> Option<(i32, Option<i32>)> {
        let Process { child, terminal, .. } = self.process.as_ref()?;
        Some(terminal.as_ref()?.running(child.process_id()? as i32))
    }

    fn send(&mut self, bytes: Vec<u8>) {
        if bytes.is_empty() {
            return;
        }
        self.terminal().0.scroll_viewport(ScrollViewport::Bottom).unwrap();
        self.send_unseen(bytes);
    }

    /// Sends without scrolling to the newest line.
    fn send_unseen(&mut self, bytes: Vec<u8>) {
        if !bytes.is_empty() {
            // Fails only after the shell has ended.
            let _ = self.input.send(bytes);
        }
    }
}

/// The first columns of a row. Cells without text are NUL.
fn row_text(screen: &Screen, y: u16, columns: u16) -> String {
    let cells = (0..columns).map(|x| {
        let cell = screen.0.grid_ref(Point::Active(Coordinate { x, y: y.into() })).unwrap();
        char::from_u32(cell.cell().unwrap().codepoint().unwrap().into()).unwrap()
    });
    cells.collect()
}

/// One key going down or up.
pub struct Press<'a> {
    pub action: Action,
    pub key: Key,
    pub mods: Mods,
    pub text: Option<&'a str>,
    pub unshifted: Option<char>,
    /// Whether Option works as Alt, not as a way to type other letters.
    pub option_is_alt: bool,
}

impl Press<'_> {
    pub fn new(key: Key, mods: Mods) -> Press<'static> {
        Press { action: Action::Press, key, mods, text: None, unshifted: None, option_is_alt: false }
    }
}

fn set_colors(terminal: &mut Terminal<'static>, style: &Style) {
    terminal.set_default_color_palette(Some(style.colors.palette())).unwrap();
    terminal.set_default_fg_color(Some(theme::rgb(style.colors.text))).unwrap();
    terminal.set_default_bg_color(Some(theme::rgb(style.colors.background))).unwrap();
    terminal.set_default_cursor_color(Some(theme::rgb(style.colors.cursor))).unwrap();
    terminal.set_default_cursor_style(Some(style.cursor_shape.style())).unwrap();
}

fn color(rgb: Rgb) -> Color {
    Color::srgb_u8(rgb.r, rgb.g, rgb.b)
}

/// The character under a block cursor, drawn in the background's color, and how many columns it takes.
fn letter(terminal: &Terminal<'_>, x: u16, y: u16, style: Style, ink: Color) -> (u16, GridRow) {
    let cell = terminal.grid_ref(Point::Viewport(Coordinate { x, y: y.into() })).unwrap();
    let columns = if cell.cell().unwrap().wide().unwrap() == CellWide::Wide { 2 } else { 1 };
    let mut letters = ['\0'; 16];
    let length = cell.graphemes(&mut letters).unwrap();
    let look = cell.style().unwrap();
    let text: String = if look.invisible { String::new() } else { letters[..length].iter().collect() };
    let weight = if look.bold { theme::BOLD } else { style.text.weight };
    let style = TextStyle { weight, italic: look.italic, ..style.text };
    (columns, GridRow::new(" ".repeat(columns.into()), Vec::new(), style).cell(0, columns, text, style, ink))
}

fn empty_rows(rows: u16, style: TextStyle) -> Vec<Rc<GridRow>> {
    vec![Rc::new(GridRow::new("", Vec::new(), style)); rows.into()]
}

fn pty_size(columns: u16, rows: u16) -> PtySize {
    PtySize { rows, cols: columns, pixel_width: 0, pixel_height: 0 }
}

struct Ink {
    text: Color,
    background: Color,
    selection: Color,
    selected_text: Color,
}

fn draw_row(
    row: &RowIteration<'static, '_>,
    cell_iterator: &mut CellIterator<'static>,
    style: TextStyle,
    colors: &Ink,
) -> GridRow {
    let selection = row.selection().unwrap();
    let mut line = String::new();
    let mut spans: Vec<(Look, Span)> = Vec::new();
    let mut fills: Vec<(u16, u16, Color)> = Vec::new();
    let mut pinned = Vec::new();
    let mut cells = cell_iterator.update(row).unwrap();
    let mut text = String::new();
    let mut x = 0;
    while let Some(cell) = cells.next() {
        let mut look = if cell.has_styling().unwrap() {
            let style = cell.style().unwrap();
            let mut ink = cell.fg_color().unwrap().map_or(colors.text, color);
            let mut fill = cell.bg_color().unwrap().map(color);
            if style.inverse {
                (ink, fill) = (fill.unwrap_or(colors.background), Some(ink));
            }
            if style.faint {
                ink = ink.alpha(0.5);
            }
            Look {
                ink,
                fill,
                bold: style.bold,
                italic: style.italic,
                underline: style.underline != Underline::None,
                invisible: style.invisible,
            }
        } else {
            Look::plain(colors.text, cell.bg_color().unwrap().map(color))
        };
        if selection.is_some_and(|range| (range.start_x..=range.end_x).contains(&x)) {
            look.ink = colors.selected_text;
            look.fill = Some(colors.selection);
        }

        if let Some(fill) = look.fill {
            match fills.last_mut() {
                Some(last) if last.1 == x && last.2 == fill => last.1 = x + 1,
                _ => fills.push((x, x + 1, fill)),
            }
        }

        text.clear();
        cell.graphemes_utf8(&mut text).unwrap();
        let start = line.len();
        let wide = cell.raw_cell().unwrap().wide().unwrap();
        if text.is_empty() || look.invisible || matches!(wide, CellWide::SpacerTail | CellWide::SpacerHead) {
            line.push(' ');
        } else if text.is_ascii() {
            line.push_str(&text);
        } else {
            // In its own cell, because a glyph from another font can have a different width.
            let columns = if wide == CellWide::Wide { 2 } else { 1 };
            let weight = if look.bold { theme::BOLD } else { style.weight };
            pinned.push((x, columns, text.clone(), TextStyle { weight, italic: look.italic, ..style }, look.ink));
            line.push(' ');
        }
        match spans.last_mut() {
            Some((last, span)) if *last == look => span.end = line.len() as u32,
            _ => spans.push((look, look.span(start, line.len()))),
        }
        x += 1;
    }

    let mut drawn = GridRow::new(line, spans.into_iter().map(|(_, span)| span).collect(), style).byte_order(true);
    for (start, end, color) in fills {
        drawn = drawn.fill(start, end, color);
    }
    for (x, columns, text, style, color) in pinned {
        drawn = drawn.cell(x, columns, text, style, color);
    }
    drawn
}

#[derive(Clone, Copy, PartialEq)]
struct Look {
    ink: Color,
    fill: Option<Color>,
    bold: bool,
    italic: bool,
    underline: bool,
    invisible: bool,
}

impl Look {
    fn plain(ink: Color, fill: Option<Color>) -> Look {
        Look { ink, fill, bold: false, italic: false, underline: false, invisible: false }
    }

    fn span(&self, start: usize, end: usize) -> Span {
        let mut span = Span::new(start, end).color(self.ink);
        if self.bold {
            span = span.weight(theme::BOLD);
        }
        if self.italic {
            span = span.italic();
        }
        if self.underline {
            span = span.underline(self.ink);
        }
        span
    }
}
