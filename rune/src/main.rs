mod keys;
mod shell;
mod theme;

use std::sync::Arc;

use portable_pty::CommandBuilder;
use rune::{
    Align, AnyWindowSpec, App, AppHandle, AppSpec, Cx, DisplayTarget, El, Family, KeyEvent, OverlayPlacement,
    ScreenEdge, SystemMaterial, TextStyle, Tx, Waker, WheelEvent, WindowOptions, WindowSpec, el, grid,
};

use shell::{Progress, Shell};

const SIZE: (f32, f32) = (650.0, 240.0);
const PADDING: (f32, f32) = (12.0, 8.0);
const CORNER: f32 = 14.0;
const SHORTCUT: &str = "ctrl+`";

struct Overlay {
    window: AppHandle<Overlay>,
    wake: Waker,
    shell: Option<Shell>,
    text: TextStyle,
    cell: (f32, f32),
    is_open: bool,
    is_focused: bool,
    /// Part of a line left over from the last scroll.
    scrolled: f32,
}

impl Overlay {
    fn new(window: AppHandle<Overlay>) -> Overlay {
        let text = TextStyle::new(13.0, 400.0).family(Family::Named("Paper Mono"));
        let advance = rune::text::advance("0", text);
        let width = advance.round();
        let waker = window.clone();
        Overlay {
            window,
            wake: Arc::new(move || waker.wake()),
            shell: None,
            text: TextStyle { tracking: width - advance, ..text },
            cell: (width, 17.0),
            is_open: false,
            is_focused: false,
            scrolled: 0.0,
        }
    }

    fn columns_and_rows(&self) -> (u16, u16) {
        let columns = (SIZE.0 - PADDING.0 * 2.0) / self.cell.0;
        let rows = (SIZE.1 - PADDING.1 * 2.0) / self.cell.1;
        (columns as u16, rows as u16)
    }

    fn start_shell(&mut self) {
        let (columns, rows) = self.columns_and_rows();
        let mut command = CommandBuilder::new_default_prog();
        command.cwd(std::env::home_dir().unwrap());
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        command.env("TERM_PROGRAM", "term-rune");
        self.shell = Some(Shell::start(columns, rows, self.text, command, self.wake.clone()));
    }

    /// Opens the overlay, focuses it when another app has the keyboard, or hides it.
    fn toggle(&mut self, tx: &mut Tx) {
        if self.is_open && self.is_focused {
            self.hide(tx);
            return;
        }
        if self.shell.is_none() {
            self.start_shell();
        }
        self.is_open = true;
        self.shell.as_mut().unwrap().update_rows();
        self.window.place(
            DisplayTarget::UnderPointer,
            OverlayPlacement::Edge { edge: ScreenEdge::Top, margin: 0.0, align: Align::Center, inset: 0.0 },
        );
        match tx.activation_token() {
            Some(token) => self.window.activate(token),
            None => self.window.open(),
        }
    }

    fn hide(&mut self, tx: &mut Tx) {
        self.is_open = false;
        tx.close_window();
    }

    fn poll(&mut self, _seconds: f64, tx: &mut Tx) -> bool {
        let Some(shell) = &mut self.shell else { return false };
        match shell.read_output(&self.wake) {
            Progress::Nothing => false,
            Progress::Changed => {
                if self.is_open {
                    shell.update_rows();
                }
                self.is_open
            }
            Progress::Ended => {
                self.shell = None;
                self.hide(tx);
                true
            }
        }
    }

    fn key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if event.is_command('q') {
            tx.quit();
            return true;
        }
        if event.is_command('v') && cfg!(target_os = "macos") {
            tx.read_clipboard(|overlay: &mut Overlay, content, _| {
                if let Some(shell) = &mut overlay.shell {
                    shell.paste(content.text());
                }
            });
            return true;
        }
        let base = tx.key_base();
        self.shell.as_mut().is_some_and(|shell| keys::send(shell, event, base))
    }

    fn wheel(&mut self, event: WheelEvent, _tx: &mut Tx) -> bool {
        let Some(shell) = &mut self.shell else { return false };
        self.scrolled += event.dy / self.cell.1;
        let lines = self.scrolled.trunc();
        self.scrolled -= lines;
        if lines != 0.0 {
            shell.scroll(-lines as isize);
            shell.update_rows();
        }
        true
    }

    fn view(&self, _cx: &mut Cx<Overlay>) -> El {
        // Taller than the window, so its rounded top corners are cut off at the edge of the screen.
        let panel = el()
            .absolute(0.0, -CORNER)
            .size(SIZE.0, SIZE.1 + CORNER)
            .px(PADDING.0)
            .pt(PADDING.1 + CORNER)
            .radius(CORNER)
            .fill(theme::background().alpha(theme::OPACITY))
            .system_material(SystemMaterial::Popover)
            .on_wheel(Overlay::wheel);
        let Some(shell) = &self.shell else { return el().w_full().h_full().child(panel) };
        let (columns, _) = self.columns_and_rows();
        let mut screen = grid(columns, self.cell.0, self.cell.1, shell.rows.clone()).key("screen").ime_cursor();
        if let Some((column, row)) = shell.cursor {
            screen = screen.grid_caret(column, row).grid_caret_color(theme::cursor().alpha(0.6));
        }
        el().w_full().h_full().child(panel.child(screen))
    }
}

fn overlay() -> App<Overlay> {
    let app = App::new(AppSpec::<Overlay> {
        poll: Some(Overlay::poll),
        on_key: Some(Overlay::key),
        #[cfg(debug_assertions)]
        scenes: &[("sample", sample)],
        ..AppSpec::new("Term Rune", SIZE, || unreachable!(), Overlay::view)
    })
    .windowless();
    let window = app.handle();
    app.init(move || Overlay::new(window))
        .global_shortcut(SHORTCUT, Overlay::toggle)
        .on_focus(|overlay, is_focused, _| overlay.is_focused = is_focused)
}

/// A screen for `--snap`, which draws to a file without opening a window.
#[cfg(debug_assertions)]
fn sample(overlay: &mut Overlay) {
    let (columns, rows) = overlay.columns_and_rows();
    let (input, _) = std::sync::mpsc::channel();
    let mut shell = Shell::screen(columns, rows, overlay.text, input);
    shell.write_to_screen(
        "\x1b[1;32mmatt@mac\x1b[0m \x1b[34m~/dev/term\x1b[0m $ ls\r\n\
         \x1b[1;34mSources\x1b[0m  Package.swift  \x1b[3mREADME.md\x1b[0m  \x1b[4mlink\x1b[0m\r\n\
         \x1b[41m red \x1b[42m green \x1b[44m blue \x1b[0m \x1b[7m inverse \x1b[0m \x1b[2mfaint\x1b[0m\r\n\
         \x1b[38;2;255;136;0mtrue color\x1b[0m  \x1b[38;5;201m256 color\x1b[0m\r\n\
         ┌──────┬──────┐\r\n│ 日本 │ café │\r\n└──────┴──────┘\r\n\
         0123456789012345678901234567890123456789\r\n$ "
            .as_bytes(),
    );
    shell.update_rows();
    overlay.shell = Some(shell);
}

fn main() {
    rune::run_windows(|_| {
        let options = if cfg!(target_os = "macos") {
            WindowOptions::launcher_panel()
        } else {
            WindowOptions::default().visible(false).borderless(true).transparent(true).always_on_top(true)
        };
        vec![AnyWindowSpec::from(WindowSpec::from_app("overlay", overlay()).options(options))]
    });
}

#[cfg(test)]
mod tests;
