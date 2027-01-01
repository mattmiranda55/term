//! Small things that only the operating system can do.

use rune::{AppHandle, LoginItemStatus, Tx};
use rune_window::dpi::LogicalSize;

use crate::app::Term;
use crate::layout::Screen;
#[cfg(target_os = "macos")]
use crate::mac as native;
#[cfg(target_os = "macos")]
pub use crate::mac::OtherApps;
#[cfg(not(target_os = "macos"))]
use crate::make_room::{Desktop, OtherWindow, Reading};
use crate::tabs::Rect;
#[cfg(windows)]
use crate::windows as native;

/// Whether this is Term Dev, for trying changes. It is an app of its own, so that it can run next to Term and never
/// touches Term's settings. scripts/build-app.sh turns the feature on.
pub const IS_DEV: bool = cfg!(any(debug_assertions, feature = "dev"));
/// The same as in the app's Info.plist.
pub const APP_ID: &str = if IS_DEV { "com.mattmiranda55.term-dev" } else { "com.mattmiranda55.term" };
pub const APP_NAME: &str = if IS_DEV { "Term Dev" } else { "Term" };

/// Tests and pictures must not touch the user's settings, sounds or system. Rune alone does not count a test as
/// headless until its first window is made.
pub fn is_offscreen() -> bool {
    cfg!(test) || rune::is_headless()
}

/// Asks before doing something that cannot be undone. Returns whether the user picked `action`.
pub fn confirm(question: &str, detail: &str, action: &str) -> bool {
    ask(question, detail, action, "Cancel")
}

/// Returns whether the user picked `action` and not `other`.
pub fn ask(question: &str, detail: &str, action: &str, other: &str) -> bool {
    #[cfg(test)]
    {
        let _ = other;
        tests::answer(question, detail, action)
    }
    #[cfg(not(test))]
    {
        use rune::{MessageButton, MessageDialog};
        // Without a title, Windows writes "Error" there.
        let dialog = MessageDialog::warning(question).title(APP_NAME).detail(detail);
        let buttons = [MessageButton::default_action(action), MessageButton::cancel(other)];
        dialog.buttons(buttons).show() == Some(0)
    }
}

/// Shows a message with only an OK button.
pub fn tell(what: &str, why: &str) {
    if !is_offscreen() {
        rune::MessageDialog::info(what).title(APP_NAME).detail(why).show();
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

/// The screen with the window that has the keyboard.
pub fn active_screen() -> Screen {
    if is_offscreen() { PRETEND_SCREEN } else { native::active_screen() }
}

pub fn screens() -> Vec<Screen> {
    if is_offscreen() { vec![PRETEND_SCREEN] } else { native::screens() }
}

/// A laptop with a notch, for tests and pictures.
const PRETEND_SCREEN: Screen = Screen {
    frame: Rect { x: 0.0, y: 0.0, width: 1440.0, height: 900.0 },
    usable: Rect { x: 0.0, y: 32.0, width: 1440.0, height: 800.0 },
    notch: 180.0,
};

/// Whether the system lets Term move the windows of other apps.
pub fn can_move_windows() -> bool {
    #[cfg(target_os = "macos")]
    return !is_offscreen() && native::can_move_windows();
    #[cfg(not(target_os = "macos"))]
    false
}

pub fn ask_to_move_windows() {
    #[cfg(target_os = "macos")]
    if !is_offscreen() {
        native::ask_to_move_windows();
    }
}

pub fn open_window_permission(tx: &mut Tx) {
    if tx.open_url("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility").is_err() {
        beep();
    }
}

pub fn watch_apps(app: AppHandle<Term>) {
    #[cfg(target_os = "macos")]
    native::watch_apps(app);
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

/// Settings of the overlay's panel that Rune does not offer.
pub fn set_up_overlay(handle: &rune::WindowHandle) {
    #[cfg(target_os = "macos")]
    if !is_offscreen() {
        native::keep_shown(handle);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = handle;
}

/// Term does not move the windows of other apps on this system.
#[cfg(not(target_os = "macos"))]
pub struct OtherApps;

#[cfg(not(target_os = "macos"))]
#[derive(Clone, PartialEq)]
pub enum NoWindow {}

#[cfg(not(target_os = "macos"))]
impl OtherWindow for NoWindow {
    fn process(&self) -> i32 {
        match *self {}
    }

    fn read(&self) -> Reading {
        match *self {}
    }

    fn move_to(&self, _: Rect) {
        match *self {}
    }
}

#[cfg(not(target_os = "macos"))]
impl Desktop for OtherApps {
    type Window = NoWindow;

    fn front_app(&self) -> Option<i32> {
        None
    }

    fn focused_window(&self, _: i32) -> Option<NoWindow> {
        None
    }

    fn windows(&self, _: i32) -> Vec<NoWindow> {
        Vec::new()
    }

    fn usable_areas(&self) -> Vec<Rect> {
        Vec::new()
    }
}

pub fn host_name() -> String {
    #[cfg(unix)]
    {
        let mut bytes = vec![0u8; 256];
        assert_eq!(unsafe { libc::gethostname(bytes.as_mut_ptr().cast(), bytes.len()) }, 0);
        let length = bytes.iter().position(|byte| *byte == 0).unwrap();
        String::from_utf8_lossy(&bytes[..length]).into_owned()
    }
    #[cfg(windows)]
    std::env::var("COMPUTERNAME").unwrap()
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
