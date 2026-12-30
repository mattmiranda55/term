import AppKit

/// A drag of a whole tab, or of one terminal out of a split tab.
@MainActor
final class TabDrag: NSObject, NSDraggingSource {
    static let type = NSPasteboard.PasteboardType("com.mattmiranda55.term.tab")
    private static let escapeKey: UInt16 = 53
    /// AppKit does not keep the source alive during a drag.
    private static var active: TabDrag?

    let tab: Tab
    private let pane: PaneView?
    private let windows: TerminalWindows
    private var escapeMonitor: Any?
    private var wasCancelled = false
    /// Set when the dragged tab was hidden to show the terminals behind it.
    var steppedAside = false

    /// Whether the pointer has moved enough since it was pressed to mean a drag.
    static func isFar(_ event: NSEvent, from start: NSPoint) -> Bool {
        hypot(event.locationInWindow.x - start.x, event.locationInWindow.y - start.y) > 4
    }

    static func begin(_ tab: Tab, pane: PaneView?, from view: NSView, event: NSEvent) {
        guard active == nil else { return }
        let drag = TabDrag(tab, pane: pane)
        active = drag

        let pasteboardItem = NSPasteboardItem()
        pasteboardItem.setString("", forType: type)
        let item = NSDraggingItem(pasteboardWriter: pasteboardItem)
        let image = label(pane?.title ?? tab.title)
        let point = view.convert(event.locationInWindow, from: nil)
        item.setDraggingFrame(
            NSRect(x: point.x - image.size.width / 2, y: point.y - image.size.height / 2,
                   width: image.size.width, height: image.size.height),
            contents: image)
        let session = view.beginDraggingSession(with: [item], event: event, source: drag)
        session.animatesToStartingPositionsOnCancelOrFail = false
    }

    private init(_ tab: Tab, pane: PaneView?) {
        self.tab = tab
        self.pane = pane
        windows = tab.window!.owner
        super.init()
    }

    private static func label(_ title: String) -> NSImage {
        let text = NSAttributedString(string: String(title.prefix(40)), attributes: [
            .font: NSFont.systemFont(ofSize: 12), .foregroundColor: NSColor.white,
        ])
        let size = NSSize(width: ceil(text.size().width) + 24, height: 26)
        return NSImage(size: size, flipped: false) { rect in
            NSColor(white: 0.2, alpha: 0.95).setFill()
            NSBezierPath(roundedRect: rect, xRadius: 7, yRadius: 7).fill()
            text.draw(at: NSPoint(x: 12, y: (size.height - text.size().height) / 2))
            return true
        }
    }

    // MARK: What is moving

    var movesWholeTab: Bool { pane == nil || tab.panes.count == 1 }

    /// False once a dragged shell has exited.
    var isValid: Bool { tab.window != nil && (pane == nil || pane!.tab === tab) }

    func contains(_ other: PaneView) -> Bool {
        movesWholeTab ? other.tab === tab : other === pane
    }

    /// Takes the dragged terminals out of their window. Closes the window if it has nothing left.
    func detach() -> Tab {
        let source = tab.window!
        source.releaseKeyboard()
        if movesWholeTab {
            source.detach(tab)
            return tab
        }
        tab.detach(pane!)
        source.tabChanged(tab)
        source.focusTerminal()
        return Tab(pane!)
    }

    // MARK: NSDraggingSource

    func draggingSession(
        _ session: NSDraggingSession, sourceOperationMaskFor context: NSDraggingContext
    ) -> NSDragOperation {
        context == .withinApplication ? .move : []
    }

    func ignoreModifierKeys(for session: NSDraggingSession) -> Bool { true }

    func draggingSession(_ session: NSDraggingSession, willBeginAt screenPoint: NSPoint) {
        // A drag cancelled with Escape otherwise looks the same as one dropped outside every window.
        escapeMonitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in
            if event.keyCode == Self.escapeKey { self?.wasCancelled = true }
            return event
        }
    }

    func draggingSession(
        _ session: NSDraggingSession, endedAt screenPoint: NSPoint, operation: NSDragOperation
    ) {
        NSEvent.removeMonitor(escapeMonitor!)
        Self.active = nil
        guard operation == [], isValid else { return }

        if wasCancelled || windows.contains(screenPoint) {
            if steppedAside { tab.window!.select(tab) }
        } else {
            windows.dropOutside(self, at: screenPoint)
        }
    }
}
