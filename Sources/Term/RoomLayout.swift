import Foundation

enum MakeRoomStyle: String, CaseIterable {
    case off, below, side
}

/// Where the overlay and the other app's window go. All frames use AppKit's screen coordinates.
struct RoomLayout {
    static let gap: CGFloat = 8
    static let minimumTerminal = NSSize(width: 320, height: 120)
    private static let minimumWindow = NSSize(width: 400, height: 240)

    let style: MakeRoomStyle
    let screen: NSRect
    /// The part of the screen under the menu bar and clear of the Dock.
    let usable: NSRect
    /// The window that was in front when the overlay opened, at its normal size.
    let anchor: NSRect?

    var matchesWindowWidth: Bool { style == .below && anchor != nil }

    func terminalFrame(for size: NSSize) -> NSRect {
        if style == .side {
            let width = min(size.width, usable.width * 0.6).rounded()
            return NSRect(x: usable.maxX - width, y: usable.minY, width: width, height: usable.height)
        }
        guard style == .below, let anchor else {
            let width = min(size.width, screen.width)
            let height = min(size.height, usable.height)
            return NSRect(
                x: (screen.midX - width / 2).rounded(), y: usable.maxY - height, width: width, height: height)
        }
        let width = min(max(anchor.width, Self.minimumTerminal.width), usable.width)
        let tallest = usable.height - Self.gap - Self.minimumWindow.height
        let height = min(size.height, max(tallest, Self.minimumTerminal.height))
        let x = min(max(anchor.midX - width / 2, usable.minX), usable.maxX - width)
        return NSRect(x: x.rounded(), y: usable.maxY - height, width: width, height: height)
    }

    /// Shrinks `window` until it is clear of the terminal. Slides it over when that would leave too little of it.
    func windowFrame(for window: NSRect, terminal: NSRect) -> NSRect {
        var frame = window
        if style == .side {
            let right = terminal.minX - Self.gap
            guard window.maxX > right else { return window }
            frame.size.width = right - window.minX
            // `frame.width` would hide a negative size.
            if frame.size.width < Self.minimumWindow.width {
                frame.size.width = min(window.width, right - usable.minX)
                frame.origin.x = right - frame.width
            }
        } else {
            let top = terminal.minY - Self.gap
            guard window.maxY > top else { return window }
            frame.size.height = top - window.minY
            if frame.size.height < Self.minimumWindow.height {
                frame.size.height = min(window.height, top - usable.minY)
                frame.origin.y = top - frame.height
            }
        }
        return frame
    }

    /// Where to put a window that would not take the size of `target`. It may end up partly behind the terminal.
    func frame(for size: NSSize, in target: NSRect) -> NSRect {
        let x = max(usable.minX, min(target.minX, target.maxX - size.width))
        let y = max(usable.minY, target.maxY - size.height)
        return NSRect(origin: NSPoint(x: x, y: y), size: size)
    }

    func contains(_ window: NSRect) -> Bool {
        screen.contains(NSPoint(x: window.midX, y: window.midY))
    }
}

extension NSRect {
    func isClose(to other: NSRect) -> Bool { isClose(to: other.size) && abs(minX - other.minX) <= 2 && abs(maxY - other.maxY) <= 2 }

    func isClose(to other: NSSize) -> Bool { abs(width - other.width) <= 2 && abs(height - other.height) <= 2 }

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
