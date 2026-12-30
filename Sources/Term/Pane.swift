import AppKit
import TerminalInterface

/// One terminal inside a tab.
final class PaneView: NSView {
    let session: any TerminalSession
    private(set) var title = "Term"
    /// The SSH profile this terminal was opened with.
    private let connectionName: String?
    /// Nil while the pane is being moved, and after its shell ends.
    weak var tab: Tab?
    private let handle = PaneHandleView()

    init(_ session: any TerminalSession, connectionName: String?) {
        self.session = session
        self.connectionName = connectionName
        super.init(frame: session.view.frame)
        addSubview(session.view)
        addSubview(handle)
        layoutTerminal()

        session.onTitleChange = { [weak self] title in
            guard let self else { return }
            self.title = titleWithConnection(title)
            if let tab { tab.window?.tabChanged(tab) }
        }
        session.onExit = { [weak self] in
            if let self { tab?.close(self) }
        }
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    /// Names the profile only while ssh is running, because the local shell comes back when it ends.
    private func titleWithConnection(_ title: String) -> String {
        guard let connectionName, session.runningProgram == "ssh", !title.contains(connectionName) else { return title }
        return "\(connectionName): \(title)"
    }

    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        layoutTerminal()
    }

    private func layoutTerminal() {
        session.view.frame = bounds
        let size = PaneHandleView.size
        handle.frame = NSRect(
            x: ((bounds.width - size.width) / 2).rounded(), y: bounds.height - size.height,
            width: size.width, height: size.height)
    }
}

/// A grip at the top of a terminal that appears under the pointer. Dragging it moves the terminal.
private final class PaneHandleView: NSView {
    static let size = NSSize(width: 64, height: 12)

    init() {
        super.init(frame: NSRect(origin: .zero, size: Self.size))
        alphaValue = 0
        addTrackingArea(NSTrackingArea(
            rect: .zero, options: [.mouseEnteredAndExited, .inVisibleRect, .activeInActiveApp], owner: self))
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    private var pane: PaneView { superview as! PaneView }

    override func draw(_ dirtyRect: NSRect) {
        NSColor.white.withAlphaComponent(0.5).setFill()
        let grip = bounds.insetBy(dx: 12, dy: 4)
        NSBezierPath(roundedRect: grip, xRadius: 2, yRadius: 2).fill()
    }

    override func resetCursorRects() {
        addCursorRect(bounds, cursor: .openHand)
    }

    override func mouseEntered(with event: NSEvent) { alphaValue = 1 }
    override func mouseExited(with event: NSEvent) { alphaValue = 0 }

    override func mouseDown(with event: NSEvent) {
        window!.makeFirstResponder(pane.session.view)
    }

    override func mouseDragged(with event: NSEvent) {
        alphaValue = 0
        TabDrag.begin(pane.tab!, pane: pane, from: self, event: event)
    }
}
