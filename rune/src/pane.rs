use std::sync::Arc;

use portable_pty::CommandBuilder;
use rune::{AppHandle, El, Family, KeyEvent, TextStyle, Tx, Waker, WheelEvent, grid};

use crate::shell::Shell;
use crate::{keys, theme};

/// The space around the text.
pub const PADDING: (f32, f32) = (12.0, 8.0);

/// One shell and how it is drawn. The overlay and the window each have one.
pub struct Pane {
    wake: Waker,
    pub shell: Option<Shell>,
    pub text: TextStyle,
    cell: (f32, f32),
    size: (u16, u16),
    /// Part of a line left over from the last scroll.
    scrolled: f32,
}

pub trait HasPane: 'static {
    fn pane(&mut self) -> &mut Pane;
}

impl Pane {
    pub fn new<S: 'static>(window: AppHandle<S>, size: (f32, f32)) -> Pane {
        let text = TextStyle::new(13.0, 400.0).family(Family::Named("Paper Mono"));
        let advance = rune::text::advance("0", text);
        let width = advance.round();
        let mut pane = Pane {
            wake: Arc::new(move || window.wake()),
            shell: None,
            text: TextStyle { tracking: width - advance, ..text },
            cell: (width, 17.0),
            size: (0, 0),
            scrolled: 0.0,
        };
        pane.resize(size);
        pane
    }

    /// Columns and rows.
    #[cfg(any(test, debug_assertions))]
    pub fn size(&self) -> (u16, u16) {
        self.size
    }

    /// Fits the shell to a view of this many points.
    pub fn resize(&mut self, (width, height): (f32, f32)) {
        let columns = (width - PADDING.0 * 2.0) / self.cell.0;
        let rows = (height - PADDING.1 * 2.0) / self.cell.1;
        self.size = (columns.max(2.0) as u16, rows.max(1.0) as u16);
        if let Some(shell) = &mut self.shell {
            shell.resize(self.size.0, self.size.1);
            shell.update_rows();
        }
    }

    pub fn start(&mut self) {
        if self.shell.is_some() {
            return;
        }
        let mut command = CommandBuilder::new_default_prog();
        command.cwd(std::env::home_dir().unwrap());
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        command.env("TERM_PROGRAM", "term-rune");
        self.shell = Some(Shell::start(self.size.0, self.size.1, self.text, command, self.wake.clone()));
    }

    /// Draws what the shell wrote. Returns whether anything changed.
    pub fn update(&mut self) -> bool {
        let Some(shell) = &mut self.shell else { return false };
        let changed = shell.take_changed();
        if changed {
            shell.update_rows();
        }
        changed
    }

    pub fn has_ended(&self) -> bool {
        self.shell.as_ref().is_some_and(Shell::has_ended)
    }

    pub fn view(&self) -> Option<El> {
        let shell = self.shell.as_ref()?;
        let screen = grid(shell.columns, self.cell.0, self.cell.1, shell.rows.clone()).key("screen").ime_cursor();
        Some(match shell.cursor {
            Some((column, row)) => screen.grid_caret(column, row).grid_caret_color(theme::cursor().alpha(0.6)),
            None => screen,
        })
    }
}

pub fn key<S: HasPane>(state: &mut S, event: &KeyEvent, tx: &mut Tx) -> bool {
    if event.is_command('v') && cfg!(target_os = "macos") {
        tx.read_clipboard(|state: &mut S, content, _| {
            if let Some(shell) = &mut state.pane().shell {
                shell.paste(content.text());
            }
        });
        return true;
    }
    let base = tx.key_base();
    state.pane().shell.as_mut().is_some_and(|shell| keys::send(shell, event, base))
}

pub fn wheel<S: HasPane>(state: &mut S, event: WheelEvent, _: &mut Tx) -> bool {
    let pane = state.pane();
    let Some(shell) = &mut pane.shell else { return false };
    pane.scrolled += event.dy / pane.cell.1;
    let lines = pane.scrolled.trunc();
    pane.scrolled -= lines;
    if lines != 0.0 {
        shell.scroll(-lines as isize);
        shell.update_rows();
    }
    true
}
