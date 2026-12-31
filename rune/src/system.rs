//! Small things that only the operating system can do.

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

pub fn beep() {
    if rune::is_headless() {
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
