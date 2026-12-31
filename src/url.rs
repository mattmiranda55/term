//! Finds web links, mail links and file names in terminal text.

use libghostty_vt::Terminal;
use libghostty_vt::point::{Coordinate, Point, Space};

use crate::files::{self, Folders, Place};

/// The rows to look through above and below the pointer, for a link that wraps.
const MOST_ROWS: u32 = 32;

/// A link, and the cells it covers as (row, first column, last column) on the visible screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Url {
    pub address: String,
    /// The file on this machine that it names.
    pub file: Option<Place>,
    pub cells: Vec<(u16, u16, u16)>,
}

/// Terminal output controls these links, so only web and mail links open.
pub fn is_safe(address: &str) -> bool {
    let scheme = address.split(':').next().unwrap().to_ascii_lowercase();
    ["http", "https", "mailto"].contains(&scheme.as_str())
}

struct Cell {
    x: u16,
    y: u32,
    text: char,
    /// The address that the program gave this cell.
    target: String,
}

/// The link at a cell of the visible screen. File names count when there are folders to look in.
pub fn at(terminal: &Terminal<'_>, x: u16, y: u16, folders: Option<&Folders>) -> Option<Url> {
    let pointer = terminal.grid_ref(Point::Viewport(Coordinate { x, y: y.into() })).ok()?;
    let pointer = terminal.point_from_grid_ref(pointer, Space::Screen).ok()??;
    let row = |y| terminal.grid_ref(Point::Screen(Coordinate { x: 0, y })).ok()?.row().ok();

    let mut first = pointer.y;
    while first > 0 && pointer.y - first < MOST_ROWS && row(first)?.is_wrap_continuation().ok()? {
        first -= 1;
    }
    let mut last = pointer.y;
    while last - pointer.y < MOST_ROWS && row(last)?.is_wrapped().ok()? {
        last += 1;
    }

    let columns = terminal.cols().ok()?;
    let mut cells = Vec::new();
    for y in first..=last {
        for x in 0..columns {
            cells.push(read(terminal, x, y)?);
        }
    }
    let index = cells.iter().position(|cell| (cell.x, cell.y) == (pointer.x, pointer.y))?;
    let (start, end, address, file) = if cells[index].target.is_empty() {
        let text: Vec<char> = cells.iter().map(|cell| cell.text).collect();
        let (start, end, file) = match find(&text, index) {
            Some((start, end)) => (start, end, None),
            None => folders?.at(&text, index).map(|(start, end, file)| (start, end, Some(file)))?,
        };
        (start, end, text[start..end].iter().collect(), file)
    } else {
        let is_same = |cell: &&Cell| cell.target == cells[index].target;
        let start = index - cells[..index].iter().rev().take_while(is_same).count();
        let end = index + cells[index..].iter().take_while(is_same).count();
        let address = cells[index].target.clone();
        let file = folders.and_then(|_| files::from_address(&address));
        (start, end, address, file)
    };

    let top = terminal.grid_ref(Point::Viewport(Coordinate { x: 0, y: 0 })).ok()?;
    let top = terminal.point_from_grid_ref(top, Space::Screen).ok()??.y;
    let mut covered: Vec<(u16, u16, u16)> = Vec::new();
    for cell in cells[start..end].iter().filter(|cell| cell.y >= top) {
        let y = (cell.y - top) as u16;
        match covered.last_mut() {
            Some(last) if last.0 == y => last.2 = cell.x,
            _ => covered.push((y, cell.x, cell.x)),
        }
    }
    Some(Url { address, file, cells: covered })
}

fn read(terminal: &Terminal<'_>, x: u16, y: u32) -> Option<Cell> {
    let at = terminal.grid_ref(Point::Screen(Coordinate { x, y })).ok()?;
    let cell = at.cell().ok()?;
    let text = cell.codepoint().ok()?;
    let mut target = String::new();
    if cell.has_hyperlink().ok()? {
        let mut bytes = vec![0; 4096];
        let length = at.hyperlink_uri(&mut bytes).ok()?;
        target = String::from_utf8_lossy(&bytes[..length]).into_owned();
    }
    Some(Cell { x, y, text: if text == '\0' { ' ' } else { text }, target })
}

/// The start and end of the address around `index`.
fn find(text: &[char], index: usize) -> Option<(usize, usize)> {
    let is_part = |letter: &char| !letter.is_whitespace() && !letter.is_control() && !"<>\"`{}|\\^".contains(*letter);
    let word_start = index - text[..index].iter().rev().take_while(|letter| is_part(letter)).count();
    let word_end = index + text[index..].iter().take_while(|letter| is_part(letter)).count();
    let starts = |at: usize, scheme: &str| {
        let letters = text[at..word_end].iter().map(char::to_ascii_lowercase);
        letters.take(scheme.len()).eq(scheme.chars())
    };
    let start = (word_start..word_end.min(index + 1))
        .rev()
        .find(|at| ["http://", "https://", "mailto:"].iter().any(|scheme| starts(*at, scheme)))?;

    let mut end = word_end;
    while end > start {
        let count = |letter: char| text[start..end].iter().filter(|other| **other == letter).count();
        let is_extra = match text[end - 1] {
            '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '*' => true,
            ')' => count(')') > count('('),
            ']' => count(']') > count('['),
            _ => false,
        };
        if !is_extra {
            break;
        }
        end -= 1;
    }
    (index < end).then_some((start, end))
}
