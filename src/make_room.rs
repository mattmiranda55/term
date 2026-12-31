//! Moves other apps' windows out of the overlay's way, and puts them back.

use std::time::Duration;

use crate::layout::Layout;
use crate::tabs::Rect;

#[cfg_attr(windows, allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reading {
    Frame(Rect),
    /// Full screen, minimized or not responding, so it cannot be put back yet.
    Away,
    Gone,
}

/// Another app's window.
pub trait OtherWindow: Clone + PartialEq {
    fn process(&self) -> i32;
    fn read(&self) -> Reading;
    fn move_to(&self, frame: Rect);
}

pub trait Desktop {
    type Window: OtherWindow;
    fn front_app(&self) -> Option<i32>;
    /// The focused window of an app, or None if it has none that can be moved.
    fn focused_window(&self, process: i32) -> Option<Self::Window>;
    fn windows(&self, process: i32) -> Vec<Self::Window>;
    /// The parts of the screens clear of menus and docks.
    fn usable_areas(&self) -> Vec<Rect>;
}

/// Enough to find a window again if Term stops before putting it back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SavedChange {
    pub process: i32,
    pub original: Rect,
    pub applied: Rect,
}

/// Something to do after a while, with `MakeRoom::step`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// Look for the window of an app that was still starting. Counts the earlier looks.
    Follow(i32, usize),
    /// See whether a window took its new frame.
    Check(usize, Rect),
    Settle(usize, Rect),
    Restore(usize),
}

struct Change<W> {
    window: W,
    original: Rect,
    applied: Rect,
    /// False until the app has had time to finish resizing. Until then a difference is not the user's doing.
    is_settled: bool,
    attempts_left: u32,
}

const FIND_DELAYS: [f32; 4] = [0.15, 0.3, 0.6, 1.0];
const SETTLE_DELAY: Duration = Duration::from_millis(500);
const RETRY: Duration = Duration::from_secs(2);
const CLOSE: f32 = 2.0;

pub struct MakeRoom<D: Desktop> {
    pub desktop: D,
    changes: Vec<Change<D::Window>>,
    /// Windows placed since the overlay opened, first one first, each with a number that is never used again.
    members: Vec<(usize, D::Window)>,
    next_number: usize,
    first_frame: Option<Rect>,
    /// Where the windows go.
    slot: Option<Rect>,
    /// None while the overlay is closed.
    layout: Option<Layout>,
    overlay: Rect,
    /// The latest retry. Older ones do nothing.
    retry: usize,
    later: Vec<(Duration, Step)>,
}

impl<D: Desktop> MakeRoom<D> {
    pub fn new(desktop: D) -> MakeRoom<D> {
        MakeRoom {
            desktop,
            changes: Vec::new(),
            members: Vec::new(),
            next_number: 0,
            first_frame: None,
            slot: None,
            layout: None,
            overlay: Rect::new(0.0, 0.0, 0.0, 0.0),
            retry: 0,
            later: Vec::new(),
        }
    }

    /// What to do later. Ask after every other call.
    pub fn take_later(&mut self) -> Vec<(Duration, Step)> {
        std::mem::take(&mut self.later)
    }

    pub fn saved(&self) -> Vec<SavedChange> {
        let save = |change: &Change<D::Window>| SavedChange {
            process: change.window.process(),
            original: change.original,
            applied: change.applied,
        };
        self.changes.iter().map(save).collect()
    }

    /// The window in use and its normal frame. None for Term's own windows.
    pub fn front_window(&self) -> Option<(D::Window, Rect)> {
        self.window_of(self.desktop.front_app()?)
    }

    fn window_of(&self, process: i32) -> Option<(D::Window, Rect)> {
        if process == std::process::id() as i32 {
            return None;
        }
        let window = self.desktop.focused_window(process)?;
        let Reading::Frame(frame) = window.read() else { return None };
        let change = self.changes.iter().find(|change| change.window == window);
        Some((window, change.map_or(frame, |change| change.original)))
    }

    // While the overlay is open

    pub fn open(&mut self, layout: Layout, overlay: Rect, first: Option<(D::Window, Rect)>) {
        self.layout = Some(layout);
        self.overlay = overlay;
        if let Some((window, frame)) = first {
            self.place(window, frame);
        }
    }

    /// Makes room beside the window of an app that the user went to.
    #[cfg_attr(windows, allow(dead_code))]
    pub fn follow(&mut self, process: i32) {
        self.look_for(process, 0);
    }

    fn look_for(&mut self, process: i32, looks: usize) {
        if self.layout.is_none() || process == std::process::id() as i32 {
            return;
        }
        if let Some((window, frame)) = self.window_of(process) {
            self.place(window, frame);
        } else if let Some(delay) = FIND_DELAYS.get(looks) {
            self.later.push((Duration::from_secs_f32(*delay), Step::Follow(process, looks + 1)));
        }
    }

    pub fn step(&mut self, step: Step) {
        match step {
            Step::Follow(process, looks) => {
                if self.desktop.front_app() == Some(process) {
                    self.look_for(process, looks);
                }
            }
            Step::Check(number, target) => self.check(number, target),
            Step::Settle(number, target) => {
                if self.slot == Some(target) {
                    self.settle(number, true);
                }
            }
            Step::Restore(retry) => {
                if retry == self.retry {
                    self.restore();
                }
            }
        }
    }

    /// The first window shrinks. Later ones take its exact place, and it stays behind them.
    fn place(&mut self, window: D::Window, frame: Rect) {
        let Some(layout) = self.layout else { return };
        if !layout.screen.frame.contains_middle(frame) || self.members.iter().any(|(_, member)| *member == window) {
            return;
        }
        self.next_number += 1;
        self.members.push((self.next_number, window));
        let slot = *self.slot.get_or_insert_with(|| {
            self.first_frame = Some(frame);
            layout.window(frame, self.overlay)
        });
        self.apply(self.next_number, slot);
    }

    /// Fits the windows again after the overlay or the gap was resized. Leaves alone any that the user has moved.
    pub fn refit(&mut self, layout: Layout, overlay: Rect) {
        if self.layout.is_none() {
            return;
        }
        self.layout = Some(layout);
        self.overlay = overlay;
        let Some(first_frame) = self.first_frame else { return };
        let slot = layout.window(first_frame, overlay);
        self.slot = Some(slot);
        for (number, window) in self.members.clone() {
            let Reading::Frame(current) = window.read() else { continue };
            let change = self.changes.iter().find(|change| change.window == window);
            if change.is_some_and(|change| change.is_settled && !current.is_close(change.applied, CLOSE)) {
                continue;
            }
            self.apply(number, slot);
        }
    }

    fn member(&self, number: usize) -> Option<D::Window> {
        self.members.iter().find(|(known, _)| *known == number).map(|(_, window)| window.clone())
    }

    fn apply(&mut self, number: usize, target: Rect) {
        let (Some(layout), Some(window)) = (self.layout, self.member(number)) else { return };
        let Reading::Frame(current) = window.read() else { return };
        if current.is_close(target, 0.5) {
            return;
        }
        let old = self.changes.iter().position(|change| change.window == window);
        let original = old.map_or(current, |index| self.changes[index].original);
        let change =
            Change { window: window.clone(), original, applied: target, is_settled: false, attempts_left: 5 };
        match old {
            Some(index) => self.changes[index] = change,
            None => self.changes.push(change),
        }
        window.move_to(target);
        // An unchanged size can mean that the app has not responded yet, so that case waits for the check.
        if let Reading::Frame(actual) = window.read()
            && !actual.has_size(current, CLOSE)
            && !actual.has_size(target, CLOSE)
        {
            window.move_to(layout.fit((actual.width, actual.height), target));
        }
        self.settle(number, false);
        self.later.push((SETTLE_DELAY, Step::Check(number, target)));
    }

    fn check(&mut self, number: usize, target: Rect) {
        let (Some(layout), Some(window)) = (self.layout, self.member(number)) else { return };
        let Reading::Frame(actual) = window.read() else { return };
        if self.slot != Some(target) {
            return;
        }
        let fitted = layout.fit((actual.width, actual.height), target);
        if !actual.has_size(target, CLOSE) && !actual.is_close(fitted, CLOSE) {
            window.move_to(fitted);
            self.later.push((SETTLE_DELAY, Step::Settle(number, target)));
        } else {
            self.settle(number, true);
        }
    }

    fn settle(&mut self, number: usize, is_final: bool) {
        let Some(window) = self.member(number) else { return };
        let Reading::Frame(actual) = window.read() else { return };
        if let Some(change) = self.changes.iter_mut().find(|change| change.window == window) {
            change.applied = actual;
            change.is_settled = is_final;
        }
    }

    // Putting windows back

    pub fn close(&mut self) {
        self.layout = None;
        self.slot = None;
        self.first_frame = None;
        self.members.clear();
        self.restore();
    }

    /// Finds windows that an earlier run of Term left out of place.
    pub fn recover(&mut self, saved: &[SavedChange]) {
        for change in saved {
            let is_there =
                |window: &D::Window| matches!(window.read(), Reading::Frame(frame) if frame.is_close(change.applied, CLOSE));
            if let Some(window) = self.desktop.windows(change.process).into_iter().find(is_there) {
                let SavedChange { original, applied, .. } = *change;
                self.changes.push(Change { window, original, applied, is_settled: false, attempts_left: 5 });
            }
        }
        self.restore();
    }

    fn restore(&mut self) {
        if self.layout.is_some() {
            return;
        }
        let areas = self.desktop.usable_areas();
        self.changes = std::mem::take(&mut self.changes).into_iter().filter_map(|change| restored(change, &areas)).collect();
        self.retry += 1;
        if !self.changes.is_empty() {
            self.later.push((RETRY, Step::Restore(self.retry)));
        }
    }
}

/// Puts one window back. Returns the change if it has to be tried again.
fn restored<W: OtherWindow>(mut change: Change<W>, areas: &[Rect]) -> Option<Change<W>> {
    let mut target = change.original;
    match change.window.read() {
        Reading::Gone => return None,
        Reading::Away => return Some(change),
        Reading::Frame(current) if change.is_settled => {
            // A window the user resized keeps that size. One they only moved gets its size back where it is.
            if !current.has_size(change.applied, CLOSE) {
                return None;
            }
            if !current.is_close(change.applied, CLOSE) {
                (target.x, target.y) = (current.x, current.y);
            }
        }
        Reading::Frame(_) => {}
    }
    target = target.reachable(areas);
    change.window.move_to(target);
    match change.window.read() {
        Reading::Gone => None,
        Reading::Frame(result) if result.is_close(target, CLOSE) => None,
        _ => {
            change.original = target;
            change.is_settled = false;
            change.attempts_left -= 1;
            (change.attempts_left > 0).then_some(change)
        }
    }
}
