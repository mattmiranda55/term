import AppKit

/// Somewhere the terminal can be shown. Only one place holds it at a time.
@MainActor
protocol TerminalPlace: AnyObject {
    /// Setting this to nil also hides the place.
    var terminal: NSView? { get set }
    func open()
    func close()
    /// Opens the terminal, focuses it if something else has the keyboard, or hides it.
    func toggle()
}

/// The terminal in a normal window, with a Dock icon and a menu bar.
@MainActor
final class TerminalWindow: NSObject, TerminalPlace, NSWindowDelegate {
    private let window: NSWindow
    private let content = WindowContentView()

    var terminal: NSView? {
        get { content.terminal }
        set {
            content.terminal = newValue
            if newValue == nil { window.orderOut(nil) }
        }
    }

    var title: String {
        get { window.title }
        set { window.title = newValue }
    }

    override init() {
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
        window.contentView = content
        window.delegate = self
        window.center()
        window.setFrameAutosaveName("Terminal")
    }

    func open() {
        NSApp.setActivationPolicy(.regular)
        NSApp.unhide(nil)
        NSApp.activate(ignoringOtherApps: true)
        if window.isMiniaturized { window.deminiaturize(nil) }
        window.makeKeyAndOrderFront(nil)
        window.makeFirstResponder(terminal)
    }

    /// Hiding the app hands the keyboard back to the previous one.
    func close() {
        NSApp.hide(nil)
    }

    func toggle() {
        if NSApp.isActive && window.isKeyWindow {
            close()
        } else {
            open()
        }
    }

    /// The close button hides the window so that it cannot end the shell by accident.
    func windowShouldClose(_ sender: NSWindow) -> Bool {
        close()
        return false
    }
}

private final class WindowContentView: NSView {
    private let titleBar = NSBox()

    var terminal: NSView? {
        didSet {
            oldValue?.removeFromSuperview()
            if let terminal { addSubview(terminal) }
            needsLayout = true
        }
    }

    init() {
        super.init(frame: .zero)
        titleBar.boxType = .custom
        titleBar.borderWidth = 0
        titleBar.fillColor = .windowBackgroundColor
        addSubview(titleBar)
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    override func layout() {
        super.layout()
        let below = window!.contentLayoutRect
        terminal?.frame = below
        titleBar.frame = NSRect(x: 0, y: below.maxY, width: bounds.width, height: bounds.maxY - below.maxY)
    }
}

extension NSColor {
    /// Clicks fall through a fully clear window.
    static let clickableClear = NSColor.white.withAlphaComponent(0.001)
}
