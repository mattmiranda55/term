//! Tabs and the terminals split inside them.

pub type PaneId = u64;
pub type TabId = u64;

/// Left, top, width and height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Rect {
        Rect { x, y, width, height }
    }

    pub fn right(&self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }

    /// The half on one side.
    pub fn half(&self, side: Direction) -> Rect {
        let (width, height) = (self.width / 2.0, self.height / 2.0);
        match side {
            Direction::Left => Rect { width, ..*self },
            Direction::Right => Rect { x: self.x + width, width, ..*self },
            Direction::Up => Rect { height, ..*self },
            Direction::Down => Rect { y: self.y + height, height, ..*self },
        }
    }

    /// The side closest to a point inside.
    pub fn nearest_side(&self, x: f32, y: f32) -> Direction {
        let (x, y) = ((x - self.x) / self.width, (y - self.y) / self.height);
        let sides =
            [(Direction::Left, x), (Direction::Right, 1.0 - x), (Direction::Up, y), (Direction::Down, 1.0 - y)];
        sides.into_iter().min_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

impl Direction {
    pub fn is_sideways(self) -> bool {
        matches!(self, Direction::Left | Direction::Right)
    }
}

const DIVIDER: f32 = 1.0;
const SMALLEST_PANE: (f32, f32) = (100.0, 60.0);

/// `T` is a running terminal, or what to start in its place.
#[derive(Clone, Debug, PartialEq)]
pub enum Node<T> {
    Pane(T),
    Split(Box<Split<T>>),
}

/// Two parts with a divider between them. `first` is on the left or on top.
#[derive(Clone, Debug, PartialEq)]
pub struct Split<T> {
    pub is_side_by_side: bool,
    pub fraction: f32,
    pub first: Node<T>,
    pub second: Node<T>,
}

/// A line between two parts. `path` tells which split it belongs to.
#[derive(Clone, Debug, PartialEq)]
pub struct Divider {
    pub path: Vec<bool>,
    pub rect: Rect,
    pub is_side_by_side: bool,
}

impl<T> Split<T> {
    fn parts(&self, area: Rect) -> (Rect, Rect, Rect) {
        let length = if self.is_side_by_side { area.width } else { area.height } - DIVIDER;
        // A window can shrink below what its panes need.
        let first = (length * self.fraction).round().max(1.0);
        let second = (length - first).max(1.0);
        if self.is_side_by_side {
            (
                Rect { width: first, ..area },
                Rect { x: area.x + first, width: DIVIDER, ..area },
                Rect { x: area.x + first + DIVIDER, width: second, ..area },
            )
        } else {
            (
                Rect { height: first, ..area },
                Rect { y: area.y + first, height: DIVIDER, ..area },
                Rect { y: area.y + first + DIVIDER, height: second, ..area },
            )
        }
    }
}

impl<T> Node<T> {
    /// The same splits with something else in them, from the left and the top.
    pub fn map<U>(&self, change: &mut impl FnMut(&T) -> U) -> Node<U> {
        match self {
            Node::Pane(pane) => Node::Pane(change(pane)),
            Node::Split(split) => Node::Split(Box::new(Split {
                is_side_by_side: split.is_side_by_side,
                fraction: split.fraction,
                first: split.first.map(change),
                second: split.second.map(change),
            })),
        }
    }
}

impl Node<PaneId> {
    fn panes(&self, found: &mut Vec<PaneId>) {
        match self {
            Node::Pane(id) => found.push(*id),
            Node::Split(split) => {
                split.first.panes(found);
                split.second.panes(found);
            }
        }
    }

    fn layout(&self, area: Rect, panes: &mut Vec<(PaneId, Rect)>, dividers: &mut Vec<Divider>, path: &mut Vec<bool>) {
        match self {
            Node::Pane(id) => panes.push((*id, area)),
            Node::Split(split) => {
                let (first, divider, second) = split.parts(area);
                dividers.push(Divider { path: path.clone(), rect: divider, is_side_by_side: split.is_side_by_side });
                for (part, area, is_second) in [(&split.first, first, false), (&split.second, second, true)] {
                    path.push(is_second);
                    part.layout(area, panes, dividers, path);
                    path.pop();
                }
            }
        }
    }

    fn find(&mut self, pane: PaneId) -> Option<&mut Node<PaneId>> {
        match self {
            Node::Pane(id) if *id == pane => Some(self),
            Node::Pane(_) => None,
            Node::Split(split) => split.first.find(pane).or_else(|| split.second.find(pane)),
        }
    }

    /// Gives the space of `pane` to the part next to it, and returns the first pane in that part.
    fn remove(&mut self, pane: PaneId) -> Option<PaneId> {
        let Node::Split(split) = self else { return None };
        let is = |node: &Node<PaneId>| matches!(node, Node::Pane(id) if *id == pane);
        let kept = if is(&split.first) {
            &mut split.second
        } else if is(&split.second) {
            &mut split.first
        } else {
            return split.first.remove(pane).or_else(|| split.second.remove(pane));
        };
        *self = std::mem::replace(kept, Node::Pane(pane));
        let mut panes = Vec::new();
        self.panes(&mut panes);
        Some(panes[0])
    }
}

/// One or more terminals that show together. A tab can move between windows with its shells running.
#[derive(Debug)]
pub struct Tab {
    pub id: TabId,
    pub root: Node<PaneId>,
    pub focused: PaneId,
}

impl Tab {
    pub fn new(id: TabId, pane: PaneId) -> Tab {
        Tab { id, root: Node::Pane(pane), focused: pane }
    }

    pub fn panes(&self) -> Vec<PaneId> {
        let mut panes = Vec::new();
        self.root.panes(&mut panes);
        panes
    }

    pub fn contains(&self, pane: PaneId) -> bool {
        self.panes().contains(&pane)
    }

    pub fn layout(&self, area: Rect) -> (Vec<(PaneId, Rect)>, Vec<Divider>) {
        let (mut panes, mut dividers) = (Vec::new(), Vec::new());
        self.root.layout(area, &mut panes, &mut dividers, &mut Vec::new());
        (panes, dividers)
    }

    pub fn rect(&self, pane: PaneId, area: Rect) -> Rect {
        self.layout(area).0.into_iter().find(|(id, _)| *id == pane).unwrap().1
    }

    pub fn can_split(&self, pane: PaneId, side: Direction, area: Rect) -> bool {
        let rect = self.rect(pane, area);
        if side.is_sideways() { rect.width > 2.0 * SMALLEST_PANE.0 } else { rect.height > 2.0 * SMALLEST_PANE.1 }
    }

    /// Moves every terminal in `other` next to `pane`, keeping its splits.
    pub fn insert(&mut self, other: Tab, pane: PaneId, side: Direction) {
        let place = self.root.find(pane).unwrap();
        let (mut first, mut second) = (Node::Pane(pane), other.root);
        if matches!(side, Direction::Left | Direction::Up) {
            std::mem::swap(&mut first, &mut second);
        }
        *place = Node::Split(Box::new(Split { is_side_by_side: side.is_sideways(), fraction: 0.5, first, second }));
        self.focused = other.focused;
    }

    /// Takes `pane` out and gives its space to the part next to it. The tab must have another pane.
    pub fn remove(&mut self, pane: PaneId) {
        let neighbor = self.root.remove(pane).unwrap();
        if self.focused == pane {
            self.focused = neighbor;
        }
    }

    /// Moves a divider to a point, or back to the middle.
    pub fn move_divider(&mut self, path: &[bool], to: Option<(f32, f32)>, area: Rect) {
        let (mut node, mut area) = (&mut self.root, area);
        for is_second in path {
            // The split can close while its divider is being dragged.
            let Node::Split(split) = node else { return };
            let (first, _, second) = split.parts(area);
            (node, area) = if *is_second { (&mut split.second, second) } else { (&mut split.first, first) };
        }
        let Node::Split(split) = node else { return };
        let Some((x, y)) = to else {
            split.fraction = 0.5;
            return;
        };
        let (position, length, smallest) = if split.is_side_by_side {
            (x - area.x, area.width, SMALLEST_PANE.0)
        } else {
            (y - area.y, area.height, SMALLEST_PANE.1)
        };
        if length > 2.0 * smallest {
            split.fraction = position.clamp(smallest, length - smallest) / length;
        }
    }

    /// The closest pane on one side of the focused one. Of several, the one that shares the most of the edge.
    pub fn neighbor(&self, direction: Direction, area: Rect) -> Option<PaneId> {
        let (panes, _) = self.layout(area);
        let from = panes.iter().find(|(id, _)| *id == self.focused).unwrap().1;
        let neighbors = panes.iter().filter_map(|(id, to)| {
            let gap = match direction {
                Direction::Left => from.x - to.right(),
                Direction::Right => to.x - from.right(),
                Direction::Up => from.y - to.bottom(),
                Direction::Down => to.y - from.bottom(),
            };
            let overlap = if direction.is_sideways() {
                from.bottom().min(to.bottom()) - from.y.max(to.y)
            } else {
                from.right().min(to.right()) - from.x.max(to.x)
            };
            (gap >= 0.0 && overlap > 0.0).then_some((*id, gap, overlap))
        });
        neighbors.min_by(|a, b| a.1.total_cmp(&b.1).then(b.2.total_cmp(&a.2))).map(|(id, ..)| id)
    }
}

/// The width of each tab. When they do not all fit, only the longest ones shrink.
pub fn tab_widths(natural: &[f32], mut space: f32) -> Vec<f32> {
    let mut sorted = natural.to_vec();
    sorted.sort_by(f32::total_cmp);
    let mut limit = f32::INFINITY;
    for (index, width) in sorted.iter().enumerate() {
        let share = space / (sorted.len() - index) as f32;
        if *width > share {
            limit = share.max(0.0);
            break;
        }
        space -= width;
    }
    natural.iter().map(|width| width.min(limit).floor()).collect()
}
