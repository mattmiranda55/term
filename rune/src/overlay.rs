//! The panel that drops down over other apps.

use rune::{Align, Cx, DisplayTarget, El, OverlayPlacement, ScreenEdge, SystemMaterial, Tx, el};

use crate::app::Term;
use crate::pane::{self, PADDING};

pub const SIZE: (f32, f32) = (650.0, 240.0);
const CORNER: f32 = 14.0;
pub const SHORTCUT: &str = "ctrl+`";

impl Term {
    /// Opens the overlay, focuses it when another app has the keyboard, or hides it.
    pub fn toggle_overlay(&mut self, tx: &mut Tx) {
        if self.is_overlay_open && self.overlay.is_focused {
            self.is_overlay_open = false;
            self.app.close();
            return;
        }
        self.is_overlay_open = true;
        if self.overlay.tabs.is_empty() {
            let tab = self.make_tab();
            self.overlay.insert(tab, 0);
        }
        self.settle();
        self.app.place(
            DisplayTarget::UnderPointer,
            OverlayPlacement::Edge { edge: ScreenEdge::Top, margin: 0.0, align: Align::Center, inset: 0.0 },
        );
        match tx.activation_token() {
            Some(token) => self.app.activate(token),
            None => self.app.open(),
        }
    }
}

pub fn view(term: &Term, _: &mut Cx<Term>) -> El {
    let Some(tab) = term.overlay.selected_tab() else { return el() };
    let pane = &term.panes[&tab.focused];
    let panel = pane::mouse_input(el().w_full().h_full(), tab.focused).px(PADDING.0).py(PADDING.1);
    // Taller than the window, so its rounded top corners are cut off at the edge of the screen.
    let mut background = el()
        .absolute(0.0, -CORNER)
        .size(SIZE.0, SIZE.1 + CORNER)
        .radius(CORNER)
        .fill(pane.background().alpha(term.preferences.opacity));
    if term.preferences.blurs {
        background = background.system_material(SystemMaterial::Popover);
    }
    el().w_full().h_full().child(background).child(panel.child(pane.view()))
}
