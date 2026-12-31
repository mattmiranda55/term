//! The icon in the menu bar, or beside the clock on Windows.

use rune::{AppHandle, Tray, TrayEvent, TrayIcon, TrayItem, TraySpec};

use crate::app::Term;
use crate::commands::Command;

/// Twice the size of the icon in points.
const SIZE: u32 = 44;

pub fn new(app: AppHandle<Term>) -> Tray {
    let spec = TraySpec::new("com.mattmiranda55.term.rune", "Term", icon())
        .tooltip("Term")
        .menu(menu(false))
        .menu_on_primary_click(true);
    Tray::new(spec, move |event| {
        let TrayEvent::Menu(id) = event else { return };
        app.update(move |term, tx| match id.as_str() {
            "window" => term.new_window(),
            "overlay" => term.toggle_overlay(tx),
            "waiting" => term.show_waiting(tx),
            "settings" => term.show_settings(tx),
            _ => term.run_from_menu(Command::Quit, tx),
        });
    })
    .expect("the system refused the menu bar icon")
}

pub fn menu(has_waiting: bool) -> Vec<TrayItem> {
    vec![
        TrayItem::action("window", "New Window"),
        TrayItem::action("overlay", "Show or Hide Overlay"),
        TrayItem::action("waiting", "Go to Waiting Session").enabled(has_waiting),
        TrayItem::action("settings", "Settings..."),
        TrayItem::Separator,
        TrayItem::action("quit", "Quit Term"),
    ]
}

/// A rounded screen with a prompt in it. macOS picks the color from the alpha.
fn icon() -> TrayIcon {
    let mut pixels = Vec::new();
    for y in 0..SIZE {
        for x in 0..SIZE {
            let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
            let edge = (rounded_box(x - 22.0, y - 22.0, (17.0, 13.5), 5.0) + 1.5).abs() - 1.5;
            let marks = [((12.5, 17.0), (17.5, 21.5)), ((17.5, 21.5), (12.5, 26.0)), ((21.0, 27.0), (28.0, 27.0))];
            let mark = marks.into_iter().map(|(from, to)| line(x, y, from, to) - 1.5).fold(edge, f32::min);
            let alpha = (0.5 - mark).clamp(0.0, 1.0);
            pixels.extend([255, 255, 255, (alpha * 255.0) as u8]);
        }
    }
    TrayIcon::rgba(SIZE, SIZE, pixels)
}

/// The distance to the edge of a box around the origin. Negative inside.
fn rounded_box(x: f32, y: f32, half: (f32, f32), radius: f32) -> f32 {
    let (x, y) = (x.abs() - half.0 + radius, y.abs() - half.1 + radius);
    x.max(0.0).hypot(y.max(0.0)) + x.max(y).min(0.0) - radius
}

/// The distance to a line between two points.
fn line(x: f32, y: f32, from: (f32, f32), to: (f32, f32)) -> f32 {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let along = (((x - from.0) * dx + (y - from.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    (x - from.0 - along * dx).hypot(y - from.1 - along * dy)
}

impl Term {
    /// The menu only offers to go to a waiting session when there is one.
    pub fn update_tray(&mut self) {
        let has_waiting = !self.waiting().is_empty();
        if has_waiting != self.has_waiting {
            self.has_waiting = has_waiting;
            if let Some(tray) = &self.tray {
                tray.set_menu(menu(has_waiting));
            }
        }
    }
}
