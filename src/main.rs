// Without this, Windows opens a console window next to the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod alerts;
mod app;
mod commands;
mod drag;
mod find;
mod files;
mod history;
mod icons;
mod jump;
mod keys;
mod layout;
mod layouts;
mod link;
#[cfg(target_os = "macos")]
mod mac;
mod machines;
mod make_room;
#[cfg(target_os = "macos")]
mod move_app;
mod overlay;
mod pane;
mod preferences;
mod process;
mod recall;
mod reconnect;
mod release;
mod reports;
mod resume;
mod saved;
mod search;
mod session;
mod settings;
mod shell;
mod shells;
mod sidebar;
mod ssh;
mod system;
mod tabbar;
mod tabs;
mod templates;
mod theme;
mod themes;
mod tray;
mod update;
mod url;
mod window;
#[cfg(windows)]
mod windows;

fn main() {
    resume::run_if_asked();
    // The one that build.rs puts into the program.
    #[cfg(windows)]
    rune::set_app_icon_resource(1);
    let app = app::app();
    alerts::listen(app.handle());
    let handle = app.handle();
    // Runs once the system has told how the app was started.
    app.handle().update(move |term, tx| {
        let is_login = rune::login_item::launched_at_login();
        #[cfg(target_os = "macos")]
        if !is_login && move_app::offer(term) {
            return tx.request_quit();
        }
        #[cfg(not(target_os = "macos"))]
        let _ = tx;
        if !system::is_offscreen() {
            system::watch_apps(handle.clone());
            term.tray = Some(tray::new(handle.clone()));
            // An update would put Term in the place of Term Dev.
            if !system::IS_DEV {
                update::watch(handle);
            }
        }
        term.recover_windows();
        if !is_login {
            term.restore_windows();
        }
    });
    app.run();
}

#[cfg(debug_assertions)]
mod sample;
#[cfg(debug_assertions)]
use sample::{readme, sample};

#[cfg(test)]
mod tests;
