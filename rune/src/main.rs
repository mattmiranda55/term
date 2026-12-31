mod app;
mod commands;
mod drag;
mod icons;
mod jump;
mod keys;
mod link;
mod machines;
mod overlay;
mod pane;
mod preferences;
mod process;
mod session;
mod settings;
mod shell;
mod sidebar;
mod ssh;
mod system;
mod tabbar;
mod tabs;
mod theme;
mod url;
mod window;

fn main() {
    let app = app::app();
    // Runs once the system has told how the app was started.
    app.handle().update(|term, _| {
        if !rune::login_item::launched_at_login() {
            term.new_window();
        }
    });
    app.run();
}

#[cfg(debug_assertions)]
mod sample;
#[cfg(debug_assertions)]
use sample::sample;

#[cfg(test)]
mod tests;
