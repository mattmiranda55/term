import AppKit
import TerminalInterface

/// A normal terminal window with its own shell. Closing it ends the shell.
@MainActor
final class TerminalWindow: NSObject, NSWindowDelegate {
    private static let savedFrame = "Terminal"

    let session: any TerminalSession
    private let window: NSWindow
    private let onClose: (TerminalWindow) -> Void

    /// Opens at the last saved size and position, or offset from `previous`.
    init(session: any TerminalSession, previous: TerminalWindow?, onClose: @escaping (TerminalWindow) -> Void) {
        self.session = session
        self.onClose = onClose
        window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 800, height: 500),
            styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
            backing: .buffered,
            defer: false)
        super.init()
        window.title = "Term"
        window.isReleasedWhenClosed = false
        window.minSize = NSSize(width: 320, height: 160)
        window.titlebarAppearsTransparent = true
        window.appearance = NSAppearance(named: .darkAqua)
        window.isOpaque = false
        window.backgroundColor = .clickableClear
        window.contentView = WindowContentView(terminal: session.view)
        window.delegate = self

        if let previous {
            let frame = previous.window.frame
            window.setFrame(frame.offsetBy(dx: 24, dy: -24), display: false)
        } else if !window.setFrameUsingName(Self.savedFrame) {
            window.center()
        }

        session.onTitleChange = { [weak self] in self?.window.title = $0 }
        session.onExit = { [weak self] in self?.window.close() }
    }

    func open() {
        NSApp.activate(ignoringOtherApps: true)
        window.makeKeyAndOrderFront(nil)
        window.makeFirstResponder(session.view)
    }

    func windowShouldClose(_ sender: NSWindow) -> Bool {
        guard let program = session.runningProgram else { return true }
        let alert = NSAlert()
        alert.messageText = "Close this window while \(program) is running?"
        alert.informativeText = "Closing ends \(program) and the shell."
        alert.addButton(withTitle: "Close")
        alert.addButton(withTitle: "Cancel")
        alert.beginSheetModal(for: window) { [weak self] response in
            if response == .alertFirstButtonReturn { self?.window.close() }
        }
        return false
    }

    func windowWillClose(_ notification: Notification) {
        window.saveFrame(usingName: Self.savedFrame)
        // AppKit is still using the window until this returns.
        DispatchQueue.main.async { [self] in
            // The shell ends when its view is released, and AppKit can hold on to a closed window.
            window.contentView = nil
            onClose(self)
        }
    }
}

private final class WindowContentView: NSView {
    private let terminal: NSView
    private let titleBar = NSBox()

    init(terminal: NSView) {
        self.terminal = terminal
        super.init(frame: .zero)
        titleBar.boxType = .custom
        titleBar.borderWidth = 0
        titleBar.fillColor = .windowBackgroundColor
        addSubview(terminal)
        addSubview(titleBar)
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    override func layout() {
        super.layout()
        let below = window!.contentLayoutRect
        terminal.frame = below
        titleBar.frame = NSRect(x: 0, y: below.maxY, width: bounds.width, height: bounds.maxY - below.maxY)
    }
}

extension NSColor {
    /// Clicks fall through a fully clear window.
    static let clickableClear = NSColor.white.withAlphaComponent(0.001)
}
