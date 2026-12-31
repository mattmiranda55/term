use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

use libghostty_vt::effect::OnPtyWrite;
use libghostty_vt::key::{Action, Encoder, Event, Key, Mods};
use libghostty_vt::mode::Mode;
use libghostty_vt::render::{CellIterator, Dirty, RowIteration, RowIterator};
use libghostty_vt::screen::CellWide;
use libghostty_vt::style::Underline;
use libghostty_vt::terminal::ScrollViewport;
use libghostty_vt::{RenderState, Terminal, paste};
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use rune::{Color, GridRow, Span, TextStyle, Waker};

use crate::{link, theme};

/// The reader stops here until the parser catches up, so fast output cannot fill memory.
pub const MOST_WAITING: usize = 1 << 20;

struct Screen(Terminal<'static>);

// SAFETY: libghostty-vt allows a terminal to move between threads when a lock guards every use.
unsafe impl Send for Screen {}

#[derive(Default)]
struct Waiting {
    bytes: Vec<u8>,
    ended: bool,
    closed: bool,
}

/// What the reader, the parser and the window share.
struct Shared {
    waiting: Mutex<Waiting>,
    ready: Condvar,
    taken: Condvar,
    screen: Mutex<Screen>,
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
            self.screen.lock().unwrap().0.vt_write(&bytes);
            bytes.clear();
            if !self.changed.swap(true, Ordering::AcqRel) {
                wake();
            }
        }
    }
}

struct Replies(Sender<Vec<u8>>);

impl OnPtyWrite for Replies {
    fn on_pty_write<'t>(&mut self, _: &'t Terminal<'_>, data: &'t [u8]) {
        // Fails only after the shell has ended.
        let _ = self.0.send(data.to_vec());
    }
}

struct Process {
    child: Box<dyn Child + Send + Sync>,
    master: Box<dyn MasterPty + Send>,
}

/// A terminal screen, and the shell writing to it when there is one.
pub struct Shell {
    shared: Arc<Shared>,
    render: RenderState<'static>,
    row_iterator: RowIterator<'static>,
    cell_iterator: CellIterator<'static>,
    encoder: Encoder<'static>,
    input: Sender<Vec<u8>>,
    process: Option<Process>,
    style: TextStyle,
    pub columns: u16,
    pub rows: Vec<Rc<GridRow>>,
    pub cursor: Option<(u16, u16)>,
}

impl Drop for Shell {
    fn drop(&mut self) {
        self.shared.waiting.lock().unwrap().closed = true;
        self.shared.ready.notify_one();
        self.shared.taken.notify_one();
        let Some(Process { mut child, master }) = self.process.take() else { return };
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
    pub fn screen(columns: u16, rows: u16, style: TextStyle, input: Sender<Vec<u8>>) -> Shell {
        let mut terminal = Terminal::new(columns, rows).unwrap();
        terminal.register_effects(Replies(input.clone())).unwrap().with_on_pty_write().unwrap();
        terminal.set_default_color_palette(Some(theme::palette())).unwrap();
        Shell {
            shared: Arc::new(Shared {
                waiting: Mutex::default(),
                ready: Condvar::new(),
                taken: Condvar::new(),
                screen: Mutex::new(Screen(terminal)),
                changed: AtomicBool::new(false),
                ended: AtomicBool::new(false),
            }),
            render: RenderState::new().unwrap(),
            row_iterator: RowIterator::new().unwrap(),
            cell_iterator: CellIterator::new().unwrap(),
            encoder: Encoder::new().unwrap(),
            input,
            process: None,
            style,
            columns,
            rows: empty_rows(rows, style),
            cursor: None,
        }
    }

    pub fn start(columns: u16, rows: u16, style: TextStyle, command: CommandBuilder, wake: Waker) -> Shell {
        let pair = native_pty_system().openpty(pty_size(columns, rows)).unwrap();
        let child = pair.slave.spawn_command(command).unwrap();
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
        shell.process = Some(Process { child, master: pair.master });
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

    pub fn resize(&mut self, columns: u16, rows: u16) {
        if (columns, usize::from(rows)) == (self.columns, self.rows.len()) {
            return;
        }
        self.terminal().0.resize(columns, rows, 0, 0).unwrap();
        self.columns = columns;
        self.rows = empty_rows(rows, self.style);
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

    /// Rebuilds the rows that changed. The others keep their finished layout.
    pub fn update_rows(&mut self) {
        let snapshot = self.render.update(&self.shared.screen.lock().unwrap().0).unwrap();
        let everything = matches!(snapshot.dirty().unwrap(), Dirty::Full);
        let cursor = snapshot.cursor().unwrap();
        self.cursor = cursor.viewport.filter(|_| cursor.visible).map(|at| (at.x, at.y));

        let mut rows = self.row_iterator.update(&snapshot).unwrap();
        let mut y = 0;
        while let Some(row) = rows.next() {
            if everything || row.dirty().unwrap() {
                self.rows[y] = Rc::new(draw_row(row, &mut self.cell_iterator, self.style));
                row.set_dirty(false).unwrap();
            }
            y += 1;
        }
        snapshot.set_dirty(Dirty::Clean).unwrap();
    }

    pub fn key(&mut self, key: Key, mods: Mods, text: Option<&str>, unshifted: Option<char>) {
        let mut event = Event::new().unwrap();
        event.set_action(Action::Press).set_key(key).set_mods(mods);
        if let Some(text) = text {
            event.set_utf8(Some(text)).set_consumed_mods(mods & (Mods::SHIFT | Mods::ALT));
        }
        if let Some(unshifted) = unshifted {
            event.set_unshifted_codepoint(unshifted);
        }
        let mut bytes = Vec::new();
        self.encoder
            .set_options_from_terminal(&self.shared.screen.lock().unwrap().0)
            .encode_to_vec(&event, &mut bytes)
            .unwrap();
        self.send(bytes);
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

    /// Up is negative.
    pub fn scroll(&mut self, lines: isize) {
        self.terminal().0.scroll_viewport(ScrollViewport::Delta(lines)).unwrap();
    }

    fn send(&mut self, bytes: Vec<u8>) {
        if bytes.is_empty() {
            return;
        }
        self.terminal().0.scroll_viewport(ScrollViewport::Bottom).unwrap();
        // Fails only after the shell has ended.
        let _ = self.input.send(bytes);
    }
}

fn empty_rows(rows: u16, style: TextStyle) -> Vec<Rc<GridRow>> {
    vec![Rc::new(GridRow::new("", Vec::new(), style)); rows.into()]
}

fn pty_size(columns: u16, rows: u16) -> PtySize {
    PtySize { rows, cols: columns, pixel_width: 0, pixel_height: 0 }
}

fn draw_row(row: &RowIteration<'static, '_>, cell_iterator: &mut CellIterator<'static>, style: TextStyle) -> GridRow {
    let mut line = String::new();
    let mut spans: Vec<(Look, Span)> = Vec::new();
    let mut fills: Vec<(u16, u16, Color)> = Vec::new();
    let mut pinned = Vec::new();
    let mut cells = cell_iterator.update(row).unwrap();
    let mut text = String::new();
    let mut x = 0;
    while let Some(cell) = cells.next() {
        let look = if cell.has_styling().unwrap() {
            let style = cell.style().unwrap();
            let color = |rgb: libghostty_vt::color::Rgb| Color::srgb_u8(rgb.r, rgb.g, rgb.b);
            let mut ink = cell.fg_color().unwrap().map_or(theme::text(), color);
            let mut fill = cell.bg_color().unwrap().map(color);
            if style.inverse {
                (ink, fill) = (fill.unwrap_or(theme::background()), Some(ink));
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
            let fill = cell.bg_color().unwrap().map(|rgb| Color::srgb_u8(rgb.r, rgb.g, rgb.b));
            Look { fill, ..Look::default() }
        };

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

impl Default for Look {
    fn default() -> Look {
        Look { ink: theme::text(), fill: None, bold: false, italic: false, underline: false, invisible: false }
    }
}

impl Look {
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
