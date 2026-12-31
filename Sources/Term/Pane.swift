import AppKit
import TerminalInterface

/// One terminal inside a tab.
final class PaneView: NSView {
    let id = UUID()
    let session: any TerminalSession
    /// What the running program says it is doing. Nil when it does not say.
    private(set) var status: ProgramStatus?
    private(set) var statusSince = Date.now
    private(set) var title: String
    private let connectionName: String?
    /// The host picked in the sidebar, until ssh starts or has had long enough to.
    private var pendingTarget: SSHTarget?
    private let pendingUntil = Date.now.addingTimeInterval(3)
    /// Nil while the pane is being moved, and after its shell ends.
    weak var tab: Tab?
    private let handle = PaneHandleView()

    init(_ session: any TerminalSession, connection: SSHConnection?) {
        self.session = session
        connectionName = connection?.name
        pendingTarget = connection?.target
        title = connection?.name ?? "Term"
        super.init(frame: session.view.frame)
        addSubview(session.view)
        addSubview(handle)
        layoutTerminal()

        session.onTitleChange = { [weak self] title in
            guard let self else { return }
            self.title = titleWithConnection(title)
            if let tab { tab.host?.tabChanged(tab) }
        }
        session.onStatusChange = { [weak self] in self?.statusChanged(to: $0) }
        session.onExit = { [weak self] in
            if let self { tab?.close(self) }
        }
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    /// Ends the shell. Call after taking the pane out of its window.
    func close() {
        session.close()
        status = nil
        Alerts.shared.remove(id)
    }

    // MARK: Status

    /// Whether the user is looking at this terminal.
    private var isInView: Bool { window?.isKeyWindow == true && !isHiddenOrHasHiddenAncestor }

    var hasKeyboard: Bool { window?.isKeyWindow == true && window?.firstResponder === session.view }

    private func statusChanged(to new: ProgramStatus?) {
        guard new != status else { return }
        if new?.state != status?.state { statusSince = .now }
        status = new
        Alerts.shared.remove(id)
        guard let tab, let host = tab.host else { return }
        host.tabChanged(tab)
        if new != nil { Alerts.shared.askForPermission() }
        if let status, !isInView, let item = host.list.item(for: self) { Alerts.shared.show(status, for: item) }
    }

    /// Call before showing the status. Finished work is only news until the user has seen it.
    func refreshStatus(runningProgram: String?) {
        // A program that was killed never took its status back.
        if runningProgram == nil { status = nil }
        if isInView, status?.state == .done { status!.state = .idle }
        if isInView || status == nil { Alerts.shared.remove(id) }
    }

    /// The host this terminal is on. A host that was just picked counts, so the sidebar does not change twice.
    func sshTarget() -> SSHTarget? {
        let running = session.runningCommand.flatMap(SSHTarget.init)
        if running != nil || Date.now > pendingUntil { pendingTarget = nil }
        return running ?? pendingTarget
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
        Theme.text.withAlphaComponent(0.5).setFill()
        let grip = bounds.insetBy(dx: 12, dy: 4)
        NSBezierPath(roundedRect: grip, xRadius: 2, yRadius: 2).fill()
    }

    override func resetCursorRects() {
        if canDrag { addCursorRect(bounds, cursor: .openHand) }
    }

    /// The overlay has no splits, so there is nowhere to drag a terminal to.
    private var canDrag: Bool { pane.tab?.window != nil }

    override func mouseEntered(with event: NSEvent) {
        if canDrag { alphaValue = 1 }
    }

    override func mouseExited(with event: NSEvent) { alphaValue = 0 }

    override func mouseDown(with event: NSEvent) {
        window!.makeFirstResponder(pane.session.view)
    }

    override func mouseDragged(with event: NSEvent) {
        guard canDrag else { return }
        alphaValue = 0
        TabDrag.begin(pane.tab!, pane: pane, from: self, event: event)
    }
}
