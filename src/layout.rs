//! Where the overlay goes on the screen, and where that leaves the window beside it. All frames are in points from
//! the top left corner of the main screen.

use crate::tabs::Rect;

pub const SMALLEST_OVERLAY: (f32, f32) = (320.0, 120.0);
const SMALLEST_WINDOW: (f32, f32) = (400.0, 240.0);

/// The edge of the screen that the overlay opens from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Top,
    Bottom,
    Left,
    Right,
}

impl Edge {
    pub const ALL: [Edge; 4] = [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right];

    pub fn name(self) -> &'static str {
        match self {
            Edge::Top => "Top",
            Edge::Bottom => "Bottom",
            Edge::Left => "Left",
            Edge::Right => "Right",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Edge::Top => "top",
            Edge::Bottom => "bottom",
            Edge::Left => "left",
            Edge::Right => "right",
        }
    }

    pub fn is_side(self) -> bool {
        matches!(self, Edge::Left | Edge::Right)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub frame: Rect,
    /// The part under the menu bar and clear of the Dock or taskbar.
    pub usable: Rect,
    /// The width of the notch, or 0.
    pub notch: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub edge: Edge,
    pub gap: f32,
    pub screen: Screen,
    /// The window that make room will move, at its normal size. None when it is off or there is no such window.
    pub anchor: Option<Rect>,
}

impl Layout {
    /// Whether the overlay is as wide as the window beside it.
    pub fn matches_window(&self) -> bool {
        !self.edge.is_side() && self.anchor.is_some()
    }

    pub fn overlay(&self, size: (f32, f32)) -> Rect {
        let usable = self.screen.usable;
        if self.edge.is_side() {
            let width = size.0.min(usable.width * 0.6).round();
            let x = if self.edge == Edge::Left { usable.x } else { usable.right() - width };
            return Rect::new(x, usable.y, width, usable.height);
        }
        let mut width = size.0.min(usable.width);
        let mut height = size.1.min(usable.height);
        if let Some(anchor) = self.anchor {
            width = anchor.width.max(SMALLEST_OVERLAY.0).min(usable.width);
            let tallest = usable.height - self.gap - SMALLEST_WINDOW.1;
            height = size.1.min(tallest.max(SMALLEST_OVERLAY.1));
        }
        let beside = self.anchor.unwrap_or(self.screen.frame);
        let x = (beside.x + beside.width / 2.0 - width / 2.0).max(usable.x).min(usable.right() - width);
        let y = if self.edge == Edge::Bottom { usable.bottom() - height } else { usable.y };
        Rect::new(x.round(), y, width, height)
    }

    /// Shrinks a window until it is clear of the overlay. Slides it over when that would leave too little of it.
    pub fn window(&self, window: Rect, overlay: Rect) -> Rect {
        let usable = self.screen.usable;
        let mut frame = window;
        match self.edge {
            Edge::Top => {
                let limit = overlay.bottom() + self.gap;
                if window.y < limit {
                    frame.y = limit;
                    frame.height = window.bottom() - limit;
                    if frame.height < SMALLEST_WINDOW.1 {
                        frame.height = window.height.min(usable.bottom() - limit);
                    }
                }
            }
            Edge::Bottom => {
                let limit = overlay.y - self.gap;
                if window.bottom() > limit {
                    frame.height = limit - window.y;
                    if frame.height < SMALLEST_WINDOW.1 {
                        frame.height = window.height.min(limit - usable.y);
                        frame.y = limit - frame.height;
                    }
                }
            }
            Edge::Left => {
                let limit = overlay.right() + self.gap;
                if window.x < limit {
                    frame.x = limit;
                    frame.width = window.right() - limit;
                    if frame.width < SMALLEST_WINDOW.0 {
                        frame.width = window.width.min(usable.right() - limit);
                    }
                }
            }
            Edge::Right => {
                let limit = overlay.x - self.gap;
                if window.right() > limit {
                    frame.width = limit - window.x;
                    if frame.width < SMALLEST_WINDOW.0 {
                        frame.width = window.width.min(limit - usable.x);
                        frame.x = limit - frame.width;
                    }
                }
            }
        }
        frame
    }

    /// Where to put a window that would not take the size of `target`. It may end up partly behind the overlay.
    pub fn fit(&self, (width, height): (f32, f32), target: Rect) -> Rect {
        let usable = self.screen.usable;
        let x = if self.edge == Edge::Left { usable.right() - width } else { target.right() - width };
        let x = x.min(target.x).max(usable.x);
        let y = if self.edge == Edge::Bottom { (target.bottom() - height).max(usable.y) } else { target.y };
        Rect::new(x, y.min(usable.bottom() - height), width, height)
    }

    /// The strip that the overlay grows out of, in the overlay: the notch, or another edge of the screen.
    pub fn hidden_part(&self, overlay: Rect) -> Rect {
        let (width, height) = (overlay.width, overlay.height);
        match self.edge {
            Edge::Left => Rect::new(0.0, 0.0, 0.0, height),
            Edge::Right => Rect::new(width, 0.0, 0.0, height),
            Edge::Bottom => Rect::new(0.0, height, width, 0.0),
            Edge::Top => {
                let notch = self.screen.notch.min(width);
                let middle = self.screen.frame.x + self.screen.frame.width / 2.0 - overlay.x;
                Rect::new((middle - notch / 2.0).max(0.0).min(width - notch), 0.0, notch, 0.0)
            }
        }
    }
}

impl Rect {
    pub fn contains_middle(&self, other: Rect) -> bool {
        let (x, y) = (other.x + other.width / 2.0, other.y + other.height / 2.0);
        (self.x..self.right()).contains(&x) && (self.y..self.bottom()).contains(&y)
    }

    pub fn is_close(&self, other: Rect, limit: f32) -> bool {
        self.has_size(other, limit) && (self.x - other.x).abs() <= limit && (self.y - other.y).abs() <= limit
    }

    pub fn has_size(&self, other: Rect, limit: f32) -> bool {
        (self.width - other.width).abs() <= limit && (self.height - other.height).abs() <= limit
    }

    /// Moves a frame that is on none of the screens, for example after a display was unplugged.
    pub fn reachable(self, screens: &[Rect]) -> Rect {
        let is_reachable = screens.iter().any(|screen| {
            let width = self.right().min(screen.right()) - self.x.max(screen.x);
            let height = self.bottom().min(screen.bottom()) - self.y.max(screen.y);
            width >= 100.0 && height >= 50.0
        });
        let Some(screen) = screens.first().filter(|_| !is_reachable) else { return self };
        let (width, height) = (self.width.min(screen.width), self.height.min(screen.height));
        let x = screen.x + (screen.width - width) / 2.0;
        Rect::new(x, screen.y + (screen.height - height) / 2.0, width, height)
    }
}
