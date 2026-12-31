import AppKit
import TerminalInterface

/// Every open terminal window, and moving tabs between them.
@MainActor
final class TerminalWindows {
    private(set) var all: [TerminalWindow] = []
    let sshProfiles = SSHProfiles()
    private let makeSession: (String?) -> (any TerminalSession)?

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

    /// Opens a tab that was in the overlay as a window of its own.
    func adopt(_ tab: Tab) {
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

    /// Every session in every window, up to date.
    var items: [SessionItem] {
        for window in all { window.updateList() }
        return all.flatMap(\.list.items)
    }

    /// Every session in every window, then every machine that can be connected to. Sessions that need the user come
    /// first, then this window's.
    func jumpEntries(from window: TerminalWindow) -> [JumpEntry] {
        let items = items
        let waiting = items.waiting
        let others = (window.list.items + items.filter { $0.pane.tab?.window !== window })
            .filter { item in !waiting.contains { $0.pane === item.pane } }
        let sessions = (waiting + others).map { item in
            JumpEntry(
                name: item.name, detail: item.detail,
                place: item.target.map(sshProfiles.machineName) ?? "This Mac", color: item.color
            ) { [weak self] in self?.show(item.pane) }
        }
        let logins = sshProfiles.machines.flatMap { machine in
            machine.logins.filter { !sshProfiles.isHidden($0) }.map { login in
                JumpEntry(name: "Connect to \(machine.name)", detail: "", place: login.label, color: nil) {
                    [weak self, weak window] in
                    if let window { self?.newTab(in: window, connectingTo: login.connection) }
                }
            }
        }
        return sessions + logins
    }

    func pane(_ id: UUID) -> PaneView? { all.lazy.flatMap(\.panes).first { $0.id == id } }

    /// Brings one terminal to the front.
    func show(_ pane: PaneView) {
        guard let window = pane.tab?.window else { return }
        NSApp.activate(ignoringOtherApps: true)
        window.window.makeKeyAndOrderFront(nil)
        window.show(pane)
    }

    func remove(_ window: TerminalWindow) {
        all.removeAll { $0 === window }
    }

    private func makeTab(_ connection: SSHConnection? = nil) -> Tab? {
        let input = connection.map { $0.command + "\n" }
        return makeSession(input).map { Tab(PaneView($0, connection: connection)) }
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
