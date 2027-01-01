//! System notifications for terminals that need the user. Clicking one goes to its terminal.

use std::collections::BTreeSet;

use rune::AppHandle;
use rune_notify::{Permission, PermissionOptions};

use crate::app::Term;
use crate::preferences::Preferences;
use crate::session::{Session, capitalized};
use crate::shell::State;
use crate::system;
use crate::tabs::PaneId;

#[derive(Default)]
pub struct Alerts {
    /// The terminals with an alert, so that nothing is sent to the system for the others.
    pub shown: BTreeSet<PaneId>,
    has_asked: bool,
    #[cfg(test)]
    pub posted: Vec<Alert>,
}

#[derive(Debug, PartialEq)]
pub struct Alert {
    title: String,
    body: String,
}

impl Alert {
    /// None for a status that the user did not ask to hear about.
    pub fn new(session: &Session, preferences: &Preferences) -> Option<Alert> {
        let status = session.status.as_ref()?;
        let name = status.app_name();
        let place = match &session.target {
            Some(target) => format!("{} on {}", session.name, target.host),
            None => session.name.clone(),
        };
        if status.state == State::Notice {
            let body = status.message.clone().filter(|_| preferences.alerts_for_messages)?;
            return Some(Alert { title: place, body });
        }
        if matches!(status.state, State::Finished | State::Failed) {
            let what = status.message.as_deref().unwrap_or_default();
            let title = format!("Command {}", status.label());
            return preferences.alerts_for_commands.then(|| Alert { title, body: format!("{place}\n{what}") });
        }
        let title = match status.state {
            State::Blocked if preferences.alerts_when_needed => format!("{name} needs you"),
            State::Error if preferences.alerts_when_needed => format!("{name} stopped with an error"),
            State::Done if preferences.alerts_when_done => format!("{name} is done"),
            _ => return None,
        };
        let body = match &status.message {
            Some(message) => format!("{place}\n{}", capitalized(message)),
            None => place,
        };
        Some(Alert { title, body })
    }

    #[cfg(test)]
    pub fn text(&self) -> String {
        format!("{} | {}", self.title, self.body)
    }
}

/// Every launch counts its terminals from the start, so the name also tells which launch it was.
fn id(pane: PaneId) -> String {
    format!("term-{}-{pane}", std::process::id())
}

impl Alerts {
    /// The system asks the user once, and remembers the answer. Call it while the user is starting a program, not
    /// when they are away.
    pub fn ask_for_permission(&mut self, preferences: &Preferences) {
        if self.has_asked || !preferences.has_alerts() {
            return;
        }
        self.has_asked = true;
        if !system::is_offscreen() {
            // When the user says no, the settings tell them how to change it.
            rune_notify::request_permission_with_options(PermissionOptions::new().sound(true), |_| {});
        }
    }

    pub fn show(&mut self, pane: PaneId, alert: Alert) {
        self.shown.insert(pane);
        #[cfg(test)]
        self.posted.push(alert);
        #[cfg(not(test))]
        if !system::is_offscreen() {
            rune_notify::post(&rune_notify::Notification::new(id(pane), alert.title).body(alert.body).sound(true));
        }
    }

    pub fn remove(&mut self, pane: PaneId) {
        if self.shown.remove(&pane) && !system::is_offscreen() {
            rune_notify::remove(&[&id(pane)]);
        }
    }

    pub fn remove_all(&mut self) {
        for pane in std::mem::take(&mut self.shown) {
            if !system::is_offscreen() {
                rune_notify::remove(&[&id(pane)]);
            }
        }
    }
}

/// Call before the app runs, so that no click is missed.
pub fn listen(app: AppHandle<Term>) {
    #[cfg(windows)]
    rune_notify::register(&rune_notify::Identity::new(crate::system::APP_ID, crate::system::APP_NAME)).unwrap();
    rune_notify::on_click(move |click| {
        app.update(move |term, tx| {
            let pane = term.alerts.shown.iter().copied().find(|pane| id(*pane) == click.id);
            if let Some(pane) = pane {
                term.show_pane(pane, tx);
            }
        });
    });
}

/// Looks up whether the system blocks alerts, for the settings window.
pub fn check_permission(app: AppHandle<Term>) {
    if system::is_offscreen() {
        return;
    }
    rune_notify::permission(move |permission| {
        app.update(move |term, _| term.page.alerts_blocked = permission == Permission::Denied);
    });
}
