//! Connects a terminal to its machine again after the connection was lost.

use rune::{Color, El, TextStyle, Tx, el, icon, row, text};

use crate::app::Term;
use crate::icons;
use crate::system;
use crate::tabs::{PaneId, Rect};

const MARGIN: f32 = 8.0;
const HEIGHT: f32 = 34.0;

impl Term {
    /// Connects again, and asks first when the connection is still open.
    pub fn reconnect(&mut self, id: PaneId) {
        let pane = self.panes.get_mut(&id).unwrap();
        if !pane.can_reconnect() {
            system::beep();
            return;
        }
        if pane.is_connected() {
            let question = format!("Reconnect to {}?", pane.last_connection.as_ref().unwrap().name);
            if !system::confirm(&question, "This closes the open connection and ends what runs in it.", "Reconnect") {
                return;
            }
        }
        pane.reconnect();
        self.follow_connection();
    }
}

/// The bar at the bottom of a terminal that lost its connection.
pub fn bar(term: &Term, id: PaneId, rect: Rect) -> Option<El> {
    let machine = term.panes[&id].lost.as_ref()?;
    let colors = &term.colors;
    let font = TextStyle::new(12.0, 400.0);
    let keys = if cfg!(target_os = "macos") { "\u{2318}R" } else { "Ctrl+Shift+R" };
    let words = text(format!("Lost the connection to {machine}")).font(font).color(colors.text).truncate();
    let reconnect = row()
        .key("reconnect")
        .h(22.0)
        .px(8.0)
        .gap(6.0)
        .items_center()
        .shrink_by(0.0)
        .radius(6.0)
        .fill(colors.button)
        .hover(colors.button_hover)
        .label("Reconnect")
        .on_press(move |term: &mut Term, _: &mut Tx| term.reconnect(id))
        .child(text("Reconnect").font(font).color(colors.text))
        .child(text(keys).font(TextStyle::new(11.0, 400.0)).color(colors.secondary_text));
    let close = el()
        .key("dismiss")
        .size(22.0, 22.0)
        .center()
        .shrink_by(0.0)
        .radius(5.0)
        .hover_fill(colors.row_hover)
        .label("Close")
        .help("Close")
        .on_press(move |term: &mut Term, _: &mut Tx| term.panes.get_mut(&id).unwrap().lost = None)
        .child(icon(&icons::CLOSE, 11.0).color(colors.secondary_text));
    let bar = row()
        .key(format!("lost-{id}"))
        .max_w(rect.width - 2.0 * MARGIN)
        .h(HEIGHT)
        .pl(12.0)
        .pr(6.0)
        .gap(8.0)
        .items_center()
        .radius(9.0)
        .fill(colors.panel)
        .border(0.5, colors.button_hover)
        .shadow(4.0, 12.0, Color::srgb(0).alpha(0.3))
        // A press here must not reach the terminal below.
        .on_press(|_: &mut Term, _: &mut Tx| {})
        .child(words.min_w(0.0).shrink())
        .child(reconnect)
        .child(close);
    let place = row().absolute(rect.x, rect.bottom() - HEIGHT - MARGIN).w(rect.width).justify_center();
    Some(place.child(bar))
}
