import AppKit
import TerminalInterface

enum Direction: Int {
    case left, right, up, down
}

/// A normal window with one or more terminals side by side. macOS shows each tab as one of these.
@MainActor
final class TerminalWindow: NSObject, NSWindowDelegate {
    @MainActor
    private final class Pane {
        let session: any TerminalSession
        var title = "Term"
        var view: NSView { session.view }

        init(_ session: any TerminalSession) {
            self.session = session
        }
    }

    private static let savedFrame = "Terminal"

    let window: NSWindow
    private var panes: [Pane] = []
    private var focused: Pane
    private var focusObservation: NSKeyValueObservation?
    private let onClose: (TerminalWindow) -> Void

    var sessions: [any TerminalSession] { panes.map(\.session) }

    /// Opens at the last saved size and position, or offset from `previous`.
    init(session: any TerminalSession, previous: TerminalWindow?, onClose: @escaping (TerminalWindow) -> Void) {
        focused = Pane(session)
        self.onClose = onClose
        window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 800, height: 500),
            styleMask: [.titled, .closable, .miniaturizable, .resizable],
            backing: .buffered,
            defer: false)
        super.init()
        window.title = focused.title
        window.isReleasedWhenClosed = false
        window.minSize = NSSize(width: 320, height: 160)
        window.appearance = NSAppearance(named: .darkAqua)
        window.contentView = PaneRootView(session.view)
        window.delegate = self
        window.tabbingIdentifier = "Terminal"

        if let previous {
            let frame = previous.window.frame
            window.setFrame(frame.offsetBy(dx: 24, dy: -24), display: false)
        } else if !window.setFrameUsingName(Self.savedFrame) {
            window.center()
        }

        add(focused)
        focusObservation = window.observe(\.firstResponder) { [weak self] _, _ in
            MainActor.assumeIsolated { self?.updateFocusedPane() }
        }
    }

    /// Opens as a tab to the right of the tab showing in `other`.
    func openAsTab(in other: NSWindow) {
        other.addTabbedWindow(window, ordered: .above)
        open()
    }

    func open() {
        NSApp.activate(ignoringOtherApps: true)
        window.makeKeyAndOrderFront(nil)
        window.makeFirstResponder(focused.view)
    }

    // MARK: Splits

    func canSplit(sideBySide: Bool) -> Bool {
        let size = focused.view.frame.size
        let minimum = SplitView.minimumPane
        return sideBySide ? size.width > 2 * minimum.width : size.height > 2 * minimum.height
    }

    /// Puts `session` to the right of the focused terminal, or below it.
    func split(sideBySide: Bool, with session: any TerminalSession) {
        let pane = Pane(session)
        let current = focused.view
        let container = current.superview as! PaneContainer
        window.makeFirstResponder(nil)
        let split = SplitView(
            frame: current.frame, first: current, second: pane.view, isSideBySide: sideBySide)
        container.replace(current, with: split)
        add(pane)
        window.makeFirstResponder(pane.view)
    }

    func moveFocus(_ direction: Direction) {
        let from = frameInWindow(focused)
        let neighbors = panes.compactMap { pane -> (pane: Pane, gap: CGFloat, overlap: CGFloat)? in
            let to = frameInWindow(pane)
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
        let nearest = neighbors.min { ($0.gap, -$0.overlap) < ($1.gap, -$1.overlap) }
        if let nearest { window.makeFirstResponder(nearest.pane.view) }
    }

    /// Closes the focused terminal, and the window with it when it is the last one.
    func closeFocusedPane() {
        guard panes.count > 1 else {
            window.performClose(nil)
            return
        }
        let pane = focused
        confirmClosing([pane]) { [weak self] in self?.remove(pane) }
    }

    private func add(_ pane: Pane) {
        panes.append(pane)
        pane.session.onTitleChange = { [weak self, weak pane] title in
            guard let self, let pane else { return }
            pane.title = title
            if pane === focused { window.title = title }
        }
        pane.session.onExit = { [weak self, weak pane] in
            if let pane { self?.remove(pane) }
        }
    }

    private func remove(_ pane: Pane) {
        // The shell can also exit while the close confirmation is showing.
        guard let index = panes.firstIndex(where: { $0 === pane }) else { return }
        guard panes.count > 1 else {
            window.close()
            return
        }
        panes.remove(at: index)
        window.makeFirstResponder(nil)

        let split = pane.view.superview as! SplitView
        let sibling = split.sibling(of: pane.view)
        (split.superview as! PaneContainer).replace(split, with: sibling)
        if pane === focused {
            focused = panes.first { $0.view.isDescendant(of: sibling) }!
        }
        window.makeFirstResponder(focused.view)
        showFocus()
    }

    private func updateFocusedPane() {
        guard let pane = panes.first(where: { $0.view === window.firstResponder }) else { return }
        focused = pane
        showFocus()
    }

    private func showFocus() {
        window.title = focused.title
        for pane in panes { pane.view.alphaValue = pane === focused ? 1 : 0.7 }
    }

    private func frameInWindow(_ pane: Pane) -> NSRect {
        pane.view.convert(pane.view.bounds, to: nil)
    }

    // MARK: Window

    /// Resizes one column or row at a time while an edge is dragged.
    func windowWillResize(_ sender: NSWindow, to frameSize: NSSize) -> NSSize {
        guard window.inLiveResize else { return frameSize }
        // The title bar, plus the tab bar when it is showing.
        let bars = window.frame.height - window.contentView!.frame.height
        let fitted = focused.session.sizeFittingCells(
            NSSize(width: frameSize.width, height: frameSize.height - bars))
        return NSSize(width: fitted.width, height: fitted.height + bars)
    }

    func windowShouldClose(_ sender: NSWindow) -> Bool {
        if sessions.allSatisfy({ $0.runningProgram == nil }) { return true }
        confirmClosing(panes) { [weak self] in self?.window.close() }
        return false
    }

    /// Runs `close` right away unless a program is running.
    private func confirmClosing(_ panes: [Pane], close: @escaping () -> Void) {
        let programs = panes.compactMap(\.session.runningProgram)
        if programs.isEmpty {
            close()
            return
        }
        let names = programs.formatted()
        let alert = NSAlert()
        alert.messageText = "Close while \(names) \(programs.count == 1 ? "is" : "are") running?"
        alert.informativeText = "Closing ends \(names)."
        alert.addButton(withTitle: "Close")
        alert.addButton(withTitle: "Cancel")
        alert.beginSheetModal(for: window) { response in
            if response == .alertFirstButtonReturn { close() }
        }
    }

    func windowWillClose(_ notification: Notification) {
        window.saveFrame(usingName: Self.savedFrame)
        // AppKit is still using the window until this returns.
        DispatchQueue.main.async { [self] in
            // A shell ends when its view is released, and AppKit can hold on to a closed window.
            window.contentView = nil
            onClose(self)
        }
    }
}
