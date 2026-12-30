import AppKit
import TerminalInterface

/// Every open terminal window, and moving tabs between them.
@MainActor
final class TerminalWindows {
    private(set) var all: [TerminalWindow] = []
    let sshProfiles = SSHProfiles()
    private let makeSession: (String?) -> (any TerminalSession)?

    /// Every window shows a tab bar during a drag, so that a tab can be dropped on it.
    var isDragging = false {
        didSet { for window in all { window.updateTabBar() } }
    }

    var front: TerminalWindow? { all.first { $0.window.isMainWindow } }
    var key: TerminalWindow? { all.first { $0.window.isKeyWindow } }
    var sessions: [any TerminalSession] { all.flatMap(\.panes).map(\.session) }

    /// `makeSession` tells the user about a failure itself and returns nil.
    init(makeSession: @escaping (_ input: String?) -> (any TerminalSession)?) {
        self.makeSession = makeSession
    }

    func newWindow() {
        guard let tab = makeTab() else { return }
        open(tab, frame: all.last?.window.frame.offsetBy(dx: 24, dy: -24))
    }

    func newTab(in window: TerminalWindow, connectingTo connection: SSHConnection? = nil) {
        guard let tab = makeTab(connection) else { return }
        window.insert(tab, at: window.selectedIndex + 1)
    }

    func split(_ window: TerminalWindow, sideBySide: Bool, connectingTo connection: SSHConnection? = nil) {
        let pane = window.selected.focused
        guard Tab.canSplit(pane, sideBySide: sideBySide) else {
            NSSound.beep()
            return
        }
        guard let tab = makeTab(connection) else { return }
        place(tab, beside: pane, on: sideBySide ? .right : .down)
    }

    func remove(_ window: TerminalWindow) {
        all.removeAll { $0 === window }
    }

    private func makeTab(_ connection: SSHConnection? = nil) -> Tab? {
        let input = connection.map { $0.command + "\n" }
        return makeSession(input).map { Tab(PaneView($0, connectionName: connection?.name)) }
    }

    private func open(_ tab: Tab, frame: NSRect?) {
        let window = TerminalWindow(tab, frame: frame, owner: self)
        all.append(window)
        window.open()
    }

    private func place(_ tab: Tab, beside pane: PaneView, on edge: Direction) {
        let target = pane.tab!
        let window = target.window!
        window.releaseKeyboard()
        target.insert(tab, beside: pane, on: edge)
        window.select(target)
    }

    // MARK: Drops

    func drop(_ drag: TabDrag, beside pane: PaneView, on edge: Direction) {
        let window = pane.tab!.window!
        place(drag.detach(), beside: pane, on: edge)
        window.open()
    }

    func drop(_ drag: TabDrag, onBarOf window: TerminalWindow, at index: Int) {
        if drag.movesWholeTab, drag.tab.window === window {
            window.move(drag.tab, to: index)
        } else {
            window.insert(drag.detach(), at: index)
        }
        window.open()
    }

    /// Opens a new window under the pointer, or moves the old one when the drag took everything in it.
    func dropOutside(_ drag: TabDrag, at point: NSPoint) {
        let source = drag.tab.window!
        let topLeft = NSPoint(x: point.x - 100, y: point.y + 14)
        if drag.movesWholeTab, source.tabs.count == 1 {
            source.window.setFrameTopLeftPoint(topLeft)
            return
        }
        let size = source.window.frame.size
        open(drag.detach(), frame: NSRect(
            x: topLeft.x, y: topLeft.y - size.height, width: size.width, height: size.height))
    }

    func contains(_ point: NSPoint) -> Bool {
        let number = NSWindow.windowNumber(at: point, belowWindowWithWindowNumber: 0)
        return all.contains { $0.window.windowNumber == number }
    }
}
