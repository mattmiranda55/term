mod keys;
mod link;
mod overlay;
mod pane;
mod process;
mod shell;
mod system;
mod theme;
mod url;
mod window;

use rune::{AnyWindowSpec, WindowOptions, WindowSpec};

fn main() {
    rune::run_windows(|_| {
        let panel = if cfg!(target_os = "macos") {
            WindowOptions::launcher_panel()
        } else {
            WindowOptions::default().visible(false).borderless(true).transparent(true).always_on_top(true)
        };
        vec![
            AnyWindowSpec::from(WindowSpec::from_app("window", window::app())),
            AnyWindowSpec::from(WindowSpec::from_app("overlay", overlay::app()).options(panel)),
        ]
    });
}

/// A screen for `--snap`, which draws to a file without opening a window.
#[cfg(debug_assertions)]
fn sample(pane: &mut pane::Pane) {
    let (columns, rows) = pane.size();
    let (input, _) = std::sync::mpsc::channel();
    let mut shell = shell::Shell::screen(columns, rows, pane.style, input);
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
    pane.shell = Some(shell);
    pane.is_focused = true;
}

#[cfg(test)]
mod tests;
