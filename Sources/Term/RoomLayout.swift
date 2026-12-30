import Foundation

/// The screen edge that the overlay opens from.
enum OverlayEdge: String, CaseIterable {
    case top, bottom, left, right

    var isSide: Bool { self == .left || self == .right }
}

/// Where the overlay and the other app's window go. All frames use AppKit's screen coordinates.
struct RoomLayout {
    static let minimumTerminal = NSSize(width: 320, height: 120)
    private static let minimumWindow = NSSize(width: 400, height: 240)

    let edge: OverlayEdge
    var gap: CGFloat
    let screen: NSRect
    /// The part of the screen under the menu bar and clear of the Dock.
    let usable: NSRect
    /// The window that make room will move, at its normal size. Nil when it is off or there is no such window.
    let anchor: NSRect?

    var matchesWindowWidth: Bool { !edge.isSide && anchor != nil }

    func terminalFrame(for size: NSSize) -> NSRect {
        if edge.isSide {
            let width = min(size.width, usable.width * 0.6).rounded()
            let x = edge == .left ? usable.minX : usable.maxX - width
            return NSRect(x: x, y: usable.minY, width: width, height: usable.height)
        }
        var width = min(size.width, usable.width)
        var height = min(size.height, usable.height)
        if let anchor {
            width = min(max(anchor.width, Self.minimumTerminal.width), usable.width)
            let tallest = usable.height - gap - Self.minimumWindow.height
            height = min(size.height, max(tallest, Self.minimumTerminal.height))
        }
        let center = anchor?.midX ?? screen.midX
        let x = min(max(center - width / 2, usable.minX), usable.maxX - width)
        let y = edge == .bottom ? usable.minY : usable.maxY - height
        return NSRect(x: x.rounded(), y: y, width: width, height: height)
    }

    /// Shrinks `window` until it is clear of the terminal. Slides it over when that would leave too little of it.
    /// Uses `frame.size`, because `frame.width` hides a negative size.
    func windowFrame(for window: NSRect, terminal: NSRect) -> NSRect {
        var frame = window
        switch edge {
        case .top:
            let limit = terminal.minY - gap
            guard window.maxY > limit else { return window }
            frame.size.height = limit - window.minY
            if frame.size.height < Self.minimumWindow.height {
                frame.size.height = min(window.height, limit - usable.minY)
                frame.origin.y = limit - frame.size.height
            }
        case .bottom:
            let limit = terminal.maxY + gap
            guard window.minY < limit else { return window }
            frame.origin.y = limit
            frame.size.height = window.maxY - limit
            if frame.size.height < Self.minimumWindow.height {
                frame.size.height = min(window.height, usable.maxY - limit)
            }
        case .left:
            let limit = terminal.maxX + gap
            guard window.minX < limit else { return window }
            frame.origin.x = limit
            frame.size.width = window.maxX - limit
            if frame.size.width < Self.minimumWindow.width {
                frame.size.width = min(window.width, usable.maxX - limit)
            }
        case .right:
            let limit = terminal.minX - gap
            guard window.maxX > limit else { return window }
            frame.size.width = limit - window.minX
            if frame.size.width < Self.minimumWindow.width {
                frame.size.width = min(window.width, limit - usable.minX)
                frame.origin.x = limit - frame.size.width
            }
        }
        return frame
    }

    /// Where to put a window that would not take the size of `target`. It may end up partly behind the terminal.
    func frame(for size: NSSize, in target: NSRect) -> NSRect {
        let x = edge == .left
            ? min(target.minX, usable.maxX - size.width) : min(target.minX, target.maxX - size.width)
        let y = edge == .bottom
            ? min(target.minY, usable.maxY - size.height) : target.maxY - size.height
        return NSRect(origin: NSPoint(x: max(usable.minX, x), y: max(usable.minY, y)), size: size)
    }

    func contains(_ window: NSRect) -> Bool {
        screen.contains(NSPoint(x: window.midX, y: window.midY))
    }
}

extension NSRect {
    func isClose(to other: NSRect, within limit: CGFloat = 2) -> Bool {
        isClose(to: other.size, within: limit) && abs(minX - other.minX) <= limit && abs(maxY - other.maxY) <= limit
    }

    func isClose(to other: NSSize, within limit: CGFloat = 2) -> Bool {
        abs(width - other.width) <= limit && abs(height - other.height) <= limit
    }

    /// Moves a frame that is on none of the screens, for example after a display was unplugged.
    func reachable(on screens: [NSRect]) -> NSRect {
        let isReachable = screens.contains { screen in
            let shown = intersection(screen)
            return shown.width >= 100 && shown.height >= 50
        }
        guard !isReachable, let screen = screens.first else { return self }
        let size = NSSize(width: min(width, screen.width), height: min(height, screen.height))
        return NSRect(x: screen.midX - size.width / 2, y: screen.midY - size.height / 2, width: size.width, height: size.height)
    }
}
