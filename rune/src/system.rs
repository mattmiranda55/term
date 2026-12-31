//! Small things that only the operating system can do.

use rune::{LoginItemStatus, Tx};
use rune_window::dpi::LogicalSize;

/// Tests and pictures must not touch the user's settings, sounds or system. Rune alone does not count a test as
/// headless until its first window is made.
pub fn is_offscreen() -> bool {
    cfg!(test) || rune::is_headless()
}

/// Asks before doing something that cannot be undone. Returns whether the user picked `action`.
pub fn confirm(question: &str, detail: &str, action: &str) -> bool {
    #[cfg(test)]
    return tests::answer(question, detail, action);
    #[cfg(not(test))]
    {
        use rune::{MessageButton, MessageDialog};
        let dialog = MessageDialog::warning(question).detail(detail);
        let buttons = [MessageButton::default_action(action), MessageButton::cancel("Cancel")];
        dialog.buttons(buttons).show() == Some(0)
    }
}

/// How a window with terminals resizes.
pub struct Grid {
    /// How much a dragged edge moves at once.
    pub step: (f32, f32),
    pub smallest: (f32, f32),
}

/// Settings of a native window that Rune does not offer.
pub fn set_up_window(handle: &rune::WindowHandle, grid: Option<Grid>, option_is_alt: bool) {
    // A window that is not open yet is set up when it gets the keyboard.
    let Ok(window) = handle.window() else { return };
    if let Some(Grid { step, smallest }) = grid {
        window.set_resize_increments(Some(LogicalSize::new(step.0, step.1)));
        window.set_min_inner_size(Some(LogicalSize::new(smallest.0, smallest.1)));
    }
    #[cfg(target_os = "macos")]
    {
        use rune_window::platform::macos::{OptionAsAlt, WindowExtMacOS};
        window.set_option_as_alt(if option_is_alt { OptionAsAlt::Both } else { OptionAsAlt::None });
    }
    #[cfg(not(target_os = "macos"))]
    let _ = option_is_alt;
}

/// The names of the installed fonts whose characters all have one width.
pub fn fixed_width_fonts() -> Vec<String> {
    let fonts = rune::text::installed_families();
    fonts.iter().filter(|font| font.monospace()).map(|font| font.name().to_string()).collect()
}

pub fn login_status() -> LoginItemStatus {
    if is_offscreen() { LoginItemStatus::Disabled } else { rune::login_item_status() }
}

pub fn set_starts_at_login(starts: bool) -> Result<(), String> {
    if is_offscreen() {
        return Err("this is a test".to_string());
    }
    rune::set_login_item(starts).map(|_| ()).map_err(|error| error.to_string())
}

pub fn open_login_items(tx: &mut Tx) {
    if tx.open_url("x-apple.systempreferences:com.apple.LoginItems-Settings.extension").is_err() {
        beep();
    }
}

pub fn open_alert_settings() {
    if rune_notify::open_settings().is_err() {
        beep();
    }
}

pub fn beep() {
    if is_offscreen() {
        return;
    }
    #[cfg(target_os = "macos")]
    {
        #[link(name = "AppKit", kind = "framework")]
        unsafe extern "C" {
            fn NSBeep();
        }
        unsafe { NSBeep() };
    }
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn MessageBeep(kind: u32) -> i32;
        }
        unsafe { MessageBeep(0) };
    }
}

/// Answers questions during tests, where no dialog can open.
#[cfg(test)]
pub mod tests {
    use std::cell::RefCell;

    thread_local! {
        static ANSWER: RefCell<bool> = const { RefCell::new(false) };
        static ASKED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    pub fn answer_with(answer: bool) {
        ANSWER.set(answer);
    }

    /// Every question since the last call, as "question | detail | action".
    pub fn asked() -> Vec<String> {
        ASKED.take()
    }

    pub fn answer(question: &str, detail: &str, action: &str) -> bool {
        ASKED.with_borrow_mut(|asked| asked.push(format!("{question} | {detail} | {action}")));
        ANSWER.with_borrow(|answer| *answer)
    }
}
