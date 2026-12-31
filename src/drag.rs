//! Moving tabs and split terminals with the mouse.

use rune::{DragPayload, El, PayloadDragOutcome, Tx};

use crate::app::Term;
use crate::tabs::{Direction, PaneId, TabId};

/// A whole tab, or one terminal in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dragged {
    pub tab: TabId,
    pub pane: Option<PaneId>,
}

/// Where a drag would land in a window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spot {
    /// Beside a terminal.
    Pane(PaneId, Direction),
    /// In the row of tabs, before the tab with this index.
    Bar(usize),
    /// On the sidebar, for a tab of its own in that window.
    Sidebar,
}

/// Makes a view something to drag.
pub fn source(view: El, dragged: Dragged) -> El {
    view.on_drag_payload(move |_: &Term| Some(DragPayload::new(dragged))).on_payload_drag_end(
        move |term: &mut Term, outcome, tx: &mut Tx| {
            if let PayloadDragOutcome::ReleasedOutside { screen: Some(point) } = outcome {
                term.drop_outside(dragged, point, tx);
            }
            term.end_drag();
        },
    )
}

/// Makes a view a place to drop on. `find` tells the spot for a point in the view.
pub fn target(view: El, key: &str, find: impl Fn(&Term, f32, f32) -> Option<Spot> + Clone + 'static) -> El {
    let (hovered, dropped) = (key.to_string(), key.to_string());
    let find_drop = find.clone();
    view.accepts_payload(|_: &Term, payload| payload.is::<Dragged>())
        .on_payload_hover(move |term: &mut Term, hover, _| {
            let dragged = *hover.downcast_ref::<Dragged>().unwrap();
            let point = if hover.left() { None } else { hover.point() };
            let mut spot = point.and_then(|point| find(term, point.x, point.y));
            if let Some(Spot::Pane(pane, side)) = spot {
                term.step_aside(dragged, &hovered);
                if !term.can_drop_on_pane(dragged, pane, side) {
                    spot = None;
                }
            }
            if spot == Some(Spot::Sidebar) && !term.can_drop_on_sidebar(dragged, &hovered) {
                spot = None;
            }
            if let Some(window) = term.window_mut(&hovered) {
                window.drop = spot;
            }
        })
        .on_payload_drop_as(move |term: &mut Term, dragged: &Dragged, point, tx| {
            if let Some(spot) = find_drop(term, point.x, point.y) {
                term.drop_on(*dragged, spot, &dropped, tx);
            }
        })
}
