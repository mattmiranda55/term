import AppKit

enum Direction: Int {
    case left, right, up, down
}

/// One or more terminals that show together. A tab can move between windows with its shells running.
@MainActor
final class Tab {
    let root: PaneRootView
    private(set) var panes: [PaneView]
    private(set) var focused: PaneView
    /// Nil while the tab is being moved, and after it closes.
    weak var window: TerminalWindow?

    var title: String { focused.title }

    init(_ pane: PaneView) {
        root = PaneRootView(pane)
        panes = [pane]
        focused = pane
        pane.tab = self
    }

    // MARK: Splits

    static func canSplit(_ pane: PaneView, sideBySide: Bool) -> Bool {
        let size = pane.frame.size
        let minimum = SplitView.minimumPane
        return sideBySide ? size.width > 2 * minimum.width : size.height > 2 * minimum.height
    }

    /// Moves every terminal in `other` next to `pane`, keeping its splits. `other` must not be used afterwards.
    func insert(_ other: Tab, beside pane: PaneView, on edge: Direction) {
        let container = pane.superview as! PaneContainer
        let new = other.root.removeChild()
        let newIsFirst = edge == .left || edge == .up
        let split = SplitView(
            frame: pane.frame,
            first: newIsFirst ? new : pane,
            second: newIsFirst ? pane : new,
            isSideBySide: edge == .left || edge == .right)
        container.replace(pane, with: split)

        for moved in other.panes { moved.tab = self }
        panes += other.panes
        focused = other.focused
    }

    /// Takes `pane` out and gives its space to the pane or split next to it. The tab must have another pane.
    func detach(_ pane: PaneView) {
        let split = pane.superview as! SplitView
        let sibling = split.sibling(of: pane)
        (split.superview as! PaneContainer).replace(split, with: sibling)
        pane.removeFromSuperview()
        panes.removeAll { $0 === pane }
        pane.tab = nil
        if pane === focused {
            focused = panes.first { $0.isDescendant(of: sibling) }!
        }
    }

    /// Ends the shell in `pane`, and closes the tab when it was the last one.
    func close(_ pane: PaneView) {
        guard panes.count > 1 else {
            window?.detach(self)
            return
        }
        window?.releaseKeyboard()
        detach(pane)
        window?.tabChanged(self)
        window?.focusTerminal()
    }

    // MARK: Focus

    func focusChanged(to responder: NSResponder?) {
        guard let pane = panes.first(where: { $0.session.view === responder }) else { return }
        focused = pane
        showFocus()
    }

    func showFocus() {
        for pane in panes { pane.session.view.alphaValue = pane === focused ? 1 : 0.7 }
    }

    func neighbor(_ direction: Direction) -> PaneView? {
        let from = focused.convert(focused.bounds, to: root)
        let neighbors = panes.compactMap { pane -> (pane: PaneView, gap: CGFloat, overlap: CGFloat)? in
            let to = pane.convert(pane.bounds, to: root)
            let gap = switch direction {
            case .left: from.minX - to.maxX
            case .right: to.minX - from.maxX
            case .up: to.minY - from.maxY
            case .down: from.minY - to.maxY
            }
            let overlap = switch direction {
            case .left, .right: min(from.maxY, to.maxY) - max(from.minY, to.minY)
            case .up, .down: min(from.maxX, to.maxX) - max(from.minX, to.minX)
            }
            return gap >= 0 && overlap > 0 ? (pane, gap, overlap) : nil
        }
        return neighbors.min { ($0.gap, -$0.overlap) < ($1.gap, -$1.overlap) }?.pane
    }
}
