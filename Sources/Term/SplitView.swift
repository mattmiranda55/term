import AppKit

/// Holds terminals or further splits.
@MainActor
protocol PaneContainer: NSView {
    /// `old` may already have been moved into `new`.
    func replace(_ old: NSView, with new: NSView)
}

/// Fills a tab with one terminal or one split.
final class PaneRootView: NSView, PaneContainer {
    private var child: NSView?

    init(_ child: NSView) {
        self.child = child
        super.init(frame: child.frame)
        addSubview(child)
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    func replace(_ old: NSView, with new: NSView) {
        if old.superview === self { old.removeFromSuperview() }
        child = new
        new.frame = bounds
        addSubview(new)
    }

    /// Leaves this view empty.
    func removeChild() -> NSView {
        let removed = child!
        child = nil
        removed.removeFromSuperview()
        return removed
    }

    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        child?.frame = bounds
    }
}

/// Two panes with a divider between them. `first` is on the left or on top.
final class SplitView: NSView, PaneContainer {
    static let minimumPane = NSSize(width: 100, height: 60)
    private static let dividerThickness: CGFloat = 1

    let isSideBySide: Bool
    private(set) var first: NSView
    private(set) var second: NSView
    private var fraction: CGFloat = 0.5
    private let divider: DividerView

    init(frame: NSRect, first: NSView, second: NSView, isSideBySide: Bool) {
        self.first = first
        self.second = second
        self.isSideBySide = isSideBySide
        divider = DividerView(isSideBySide: isSideBySide)
        super.init(frame: frame)
        addSubview(first)
        addSubview(second)
        addSubview(divider)
        divider.onDrag = { [weak self] in self?.moveDivider(to: $0) }
        divider.onDoubleClick = { [weak self] in self?.setFraction(0.5) }
        layoutPanes()
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    func sibling(of pane: NSView) -> NSView {
        pane === first ? second : first
    }

    func replace(_ old: NSView, with new: NSView) {
        if old === first { first = new } else { second = new }
        if old.superview === self { old.removeFromSuperview() }
        addSubview(new, positioned: .below, relativeTo: divider)
        layoutPanes()
    }

    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        layoutPanes()
    }

    private func moveDivider(to windowPoint: NSPoint) {
        let point = convert(windowPoint, from: nil)
        let length = isSideBySide ? bounds.width : bounds.height
        let position = isSideBySide ? point.x : bounds.height - point.y
        let minimum = isSideBySide ? Self.minimumPane.width : Self.minimumPane.height
        guard length > 2 * minimum else { return }
        setFraction(min(max(position, minimum), length - minimum) / length)
    }

    private func setFraction(_ fraction: CGFloat) {
        self.fraction = fraction
        layoutPanes()
    }

    private func layoutPanes() {
        let size = bounds.size
        let available = (isSideBySide ? size.width : size.height) - Self.dividerThickness
        // A window can shrink below what its panes need, and a negative size would crash.
        let firstLength = max(1, (available * fraction).rounded())
        let secondLength = max(1, available - firstLength)
        let grab = DividerView.grabThickness
        let dividerCenter = Self.dividerThickness / 2

        if isSideBySide {
            first.frame = NSRect(x: 0, y: 0, width: firstLength, height: size.height)
            second.frame = NSRect(
                x: firstLength + Self.dividerThickness, y: 0, width: secondLength, height: size.height)
            divider.frame = NSRect(
                x: firstLength + dividerCenter - grab / 2, y: 0, width: grab, height: size.height)
        } else {
            first.frame = NSRect(x: 0, y: size.height - firstLength, width: size.width, height: firstLength)
            second.frame = NSRect(x: 0, y: 0, width: size.width, height: secondLength)
            divider.frame = NSRect(
                x: 0, y: secondLength + dividerCenter - grab / 2, width: size.width, height: grab)
        }
    }
}

/// Draws a thin line but can be grabbed a few points to either side of it.
private final class DividerView: NSView {
    static let grabThickness: CGFloat = 7

    private let isSideBySide: Bool
    var onDrag: ((NSPoint) -> Void)?
    var onDoubleClick: (() -> Void)?

    init(isSideBySide: Bool) {
        self.isSideBySide = isSideBySide
        super.init(frame: .zero)
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    override func draw(_ dirtyRect: NSRect) {
        NSColor.separatorColor.setFill()
        let inset = (Self.grabThickness - 1) / 2
        bounds.insetBy(dx: isSideBySide ? inset : 0, dy: isSideBySide ? 0 : inset).fill()
    }

    override func resetCursorRects() {
        addCursorRect(bounds, cursor: isSideBySide ? .resizeLeftRight : .resizeUpDown)
    }

    override func mouseDown(with event: NSEvent) {
        if event.clickCount == 2 { onDoubleClick?() }
    }

    override func mouseDragged(with event: NSEvent) {
        onDrag?(event.locationInWindow)
    }
}
