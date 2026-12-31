//! Finds text in a terminal, a little at a time, so that a long history does not hold up the app.

use std::time::{Duration, Instant};

use libghostty_vt::Terminal;
use libghostty_vt::point::Space;
use libghostty_vt::search::{MatchBuffer, Search, Status};
use libghostty_vt::selection::Selection;

/// The shell cannot write to the screen during a step, so each one is short.
const STEP: Duration = Duration::from_millis(5);

/// Part of a match, on one row of the view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub row: u16,
    pub first: u16,
    pub last: u16,
}

/// A search in one terminal. Everything here, dropping it too, needs the lock on that terminal.
pub struct Finder {
    search: Search<'static>,
    buffer: MatchBuffer,
    pub text: String,
    /// Set until the newest match of a new text is selected.
    is_new: bool,
    pub is_done: bool,
    pub total: usize,
    /// Counted from the newest match.
    pub selected: Option<usize>,
    /// The matches in view, without the selected one.
    pub marks: Vec<Mark>,
}

impl Finder {
    pub fn new(terminal: &Terminal<'static>) -> Finder {
        Finder {
            search: Search::new(terminal).unwrap(),
            buffer: MatchBuffer::new(),
            text: String::new(),
            is_new: false,
            is_done: true,
            total: 0,
            selected: None,
            marks: Vec::new(),
        }
    }

    /// Upper and lower case count as the same for the letters A to Z only.
    pub fn look_for(&mut self, text: &str, terminal: &mut Terminal<'static>) {
        self.search.set_needle(terminal, text).unwrap();
        self.text = text.to_string();
        (self.is_new, self.is_done) = (true, false);
    }

    /// Selects the next older or newer match and scrolls to it. Returns false when there is none.
    pub fn select(&mut self, is_older: bool, terminal: &Terminal<'static>) -> bool {
        self.is_new = false;
        let found = if is_older { self.search.select_next(terminal) } else { self.search.select_prev(terminal) };
        let Some(found) = found.unwrap() else { return false };
        terminal.set_selection(Some(found.selection().unwrap())).unwrap();
        true
    }

    /// Goes on with the search, and follows what changed on the screen.
    pub fn step(&mut self, terminal: &Terminal<'static>, columns: u16, rows: usize) {
        let until = Instant::now() + STEP;
        loop {
            self.search.feed(terminal).unwrap();
            while self.search.tick().unwrap() == Status::Running && Instant::now() < until {}
            self.is_done = self.search.status().unwrap() == Status::Complete;
            self.total = self.search.total_matches().unwrap();
            // This can scroll, so the matches in view have to be read again.
            if self.is_new && self.total > 0 && self.select(true, terminal) {
                continue;
            }
            if self.is_done || Instant::now() >= until {
                break;
            }
        }
        self.selected = self.search.selected_index().unwrap();
        let place = |found: &Selection| {
            let start = terminal.point_from_grid_ref(found.start(), Space::Viewport).unwrap()?;
            let end = terminal.point_from_grid_ref(found.end(), Space::Viewport).unwrap()?;
            Some((start, end))
        };
        let selected = terminal.selection().unwrap().as_ref().and_then(place);
        self.marks.clear();
        for found in self.search.viewport_matches(terminal, &mut self.buffer).unwrap() {
            let Some((start, end)) = place(&found).filter(|found| selected.as_ref() != Some(found)) else { continue };
            for row in (start.y..=end.y).take_while(|row| (*row as usize) < rows) {
                let first = if row == start.y { start.x } else { 0 };
                let last = if row == end.y { end.x } else { columns - 1 };
                self.marks.push(Mark { row: row as u16, first, last });
            }
        }
    }
}
