//! The icon in the menu bar, or beside the clock on Windows.

use rune::{AppHandle, Tray, TrayEvent, TrayIcon, TrayItem, TraySpec};

use crate::app::Term;
use crate::commands::Command;
use crate::system;

/// Twice the size of the icon in points.
const SIZE: u32 = 44;

pub fn new(app: AppHandle<Term>) -> Tray {
    let spec = TraySpec::new(system::APP_ID, system::APP_NAME, icon())
        .tooltip(system::APP_NAME)
        .menu(menu(&Shown::default()))
        .menu_on_primary_click(true);
    Tray::new(spec, move |event| {
        let TrayEvent::Menu(id) = event else { return };
        app.update(move |term, tx| match id.as_str() {
            "window" => term.new_window(),
            "overlay" => term.toggle_overlay(tx),
            "waiting" => term.show_waiting(tx),
            "settings" => term.show_settings(tx),
            "update" => term.show_update(tx),
            _ => term.run_from_menu(Command::Quit, tx),
        });
    })
    .expect("the system refused the menu bar icon")
}

/// What changes in the menu.
#[derive(Default, PartialEq)]
pub struct Shown {
    pub has_waiting: bool,
    /// The newer version that was found.
    pub update: Option<String>,
    pub is_installing: bool,
}

fn menu(shown: &Shown) -> Vec<TrayItem> {
    let update = match &shown.update {
        Some(version) => format!("Update to Term {version}..."),
        None => "Check for Updates...".to_string(),
    };
    vec![
        TrayItem::action("window", "New Window"),
        TrayItem::action("overlay", "Show or Hide Overlay"),
        TrayItem::action("waiting", "Go to Waiting Session").enabled(shown.has_waiting),
        TrayItem::action("settings", "Settings..."),
        TrayItem::action("update", update).enabled(!shown.is_installing),
        TrayItem::Separator,
        TrayItem::action("quit", "Quit Term"),
    ]
}

/// The app icon in one color: a window with a prompt cut out of it, over a fainter one. The system picks the color.
fn icon() -> TrayIcon {
    let mut pixels = Vec::new();
    for y in 0..SIZE {
        for x in 0..SIZE {
            let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
            let front = rounded_box(x - 26.0, y - 16.5, (15.0, 11.5), 5.0);
            let back = rounded_box(x - 18.0, y - 27.5, (15.0, 11.5), 5.0);
            let marks = [((17.5, 12.0), (22.5, 16.5)), ((22.5, 16.5), (17.5, 21.0)), ((27.5, 21.0), (33.5, 21.0))];
            let mark = marks.into_iter().map(|(from, to)| line(x, y, from, to) - 2.0).fold(f32::MAX, f32::min);
            let alpha = cover(front.max(-mark)) + 0.5 * cover(back.max(3.0 - front));
            pixels.extend([255, 255, 255, (alpha * 255.0) as u8]);
        }
    }
    TrayIcon::rgba(SIZE, SIZE, pixels).template(true)
}

/// How much of a pixel a shape covers, from the distance to its edge.
fn cover(distance: f32) -> f32 {
    (0.5 - distance).clamp(0.0, 1.0)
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
        let shown = Shown {
            has_waiting: !self.waiting().is_empty(),
            update: self.updates.found.as_ref().map(|release| release.version.clone()),
            is_installing: self.updates.is_installing,
        };
        if shown != self.tray_shows {
            if let Some(tray) = &self.tray {
                tray.set_menu(menu(&shown));
            }
            self.tray_shows = shown;
        }
    }
}
