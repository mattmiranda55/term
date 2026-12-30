import AppKit
import TerminalInterface

/// The terminal panel that opens out of the notch.
@MainActor
final class Overlay: NSObject, NSWindowDelegate {
    private let panel = OverlayPanel()
    private let content = OverlayContentView()
    private let makeRoom = MakeRoom(findWindow: OtherWindow.focused) { Preferences.roomChanges = $0 }
    private var layout: RoomLayout!
    private var isOpen = false

    /// Nil until the overlay is first opened, and again after its shell exits.
    var session: (any TerminalSession)? {
        didSet {
            content.terminal = session?.view
            session?.onExit = { [weak self] in
                self?.close()
                self?.session = nil
            }
        }
    }

    var isFocused: Bool { panel.isKeyWindow }

    override init() {
        super.init()
        panel.contentView = content
        panel.delegate = self
        OtherWindow.limitWaiting()
        if OtherWindow.isAllowed { makeRoom.recover(Preferences.roomChanges, windows: OtherWindow.all) }
        NotificationCenter.default.addObserver(
            self, selector: #selector(screensChanged),
            name: NSApplication.didChangeScreenParametersNotification, object: nil)
    }

    /// Opens the overlay, focuses it if another window has the keyboard, or hides it.
    func toggle() {
        if !isOpen {
            open()
        } else if panel.isKeyWindow {
            close()
        } else {
            panel.makeKey()
        }
    }

    func open() {
        let style = Preferences.makeRoom
        let movesWindows = style != .off && OtherWindow.isAllowed
        let front = movesWindows ? makeRoom.frontWindow() : nil
        // For a background app, `main` is the screen with the active window.
        let screen = front.flatMap { NSScreen.showing($0.frame) } ?? NSScreen.main!
        layout = RoomLayout(style: style, screen: screen.frame, usable: screen.usableFrame, anchor: front?.frame)
        let size = style == .side ? NSSize(width: Preferences.sideWidth, height: 0) : Preferences.overlaySize
        isOpen = true
        panel.ignoresMouseEvents = false
        panel.setFrame(layout.terminalFrame(for: size), display: true)
        content.roundedCorners = style == .side
            ? [.layerMinXMinYCorner, .layerMinXMaxYCorner] : [.layerMinXMinYCorner, .layerMaxXMinYCorner]
        panel.orderFrontRegardless()
        panel.makeKey()
        panel.makeFirstResponder(session!.view)
        content.reveal(true, from: hiddenPart(on: screen))
        guard movesWindows else { return }
        // After the overlay is on its way, because a slow app would hold it up.
        DispatchQueue.main.async { [self] in
            if isOpen { makeRoom.open(layout, terminal: panel.frame, first: front) }
        }
    }

    func close() {
        isOpen = false
        panel.ignoresMouseEvents = true
        content.reveal(false, from: hiddenPart(on: panel.screen ?? NSScreen.main!))
        DispatchQueue.main.async { [self] in
            if !isOpen { makeRoom.close() }
        }
        // A timer, because a delayed animation would leave an invisible panel holding the keyboard.
        DispatchQueue.main.asyncAfter(deadline: .now() + OverlayContentView.hideDuration) { [self] in
            if !isOpen { panel.orderOut(nil) }
        }
    }

    /// Puts other apps' windows back right away. Call before Term quits.
    func putWindowsBack() {
        makeRoom.close()
    }

    /// The strip that the overlay grows out of: the notch, or the screen's right edge.
    private func hiddenPart(on screen: NSScreen) -> NSRect {
        let size = panel.frame.size
        if layout.style == .side { return NSRect(x: size.width, y: 0, width: 0, height: size.height) }
        let width = min(screen.notchWidth, size.width)
        let x = screen.frame.midX - panel.frame.minX - width / 2
        return NSRect(x: min(max(x, 0), size.width - width), y: size.height, width: width, height: 0)
    }

    @objc private func screensChanged() {
        if isOpen, !NSScreen.screens.contains(where: { $0.frame == layout.screen }) { close() }
    }

    // MARK: Resizing

    /// Keeps the panel attached to its edge of the screen while another edge is dragged.
    func windowDidResize(_ notification: Notification) {
        guard panel.inLiveResize else { return }
        let attached = layout.terminalFrame(for: panel.frame.size)
        if panel.frame != attached { panel.setFrame(attached, display: true) }
    }

    func windowDidEndLiveResize(_ notification: Notification) {
        let size = panel.frame.size
        if layout.style == .side {
            Preferences.sideWidth = size.width
        } else if layout.matchesWindowWidth {
            Preferences.overlaySize.height = size.height
        } else {
            Preferences.overlaySize = size
        }
        makeRoom.terminalResized(to: panel.frame)
    }
}

private final class OverlayPanel: NSPanel {
    init() {
        super.init(
            contentRect: NSRect(origin: .zero, size: Preferences.overlaySize),
            styleMask: [.borderless, .nonactivatingPanel, .resizable],
            backing: .buffered,
            defer: false)
        level = .floating
        collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .transient, .ignoresCycle]
        hidesOnDeactivate = false
        // Opening the overlay while Term is hidden must not bring back its windows.
        canHide = false
        isReleasedWhenClosed = false
        animationBehavior = .none
        minSize = RoomLayout.minimumTerminal
        isOpaque = false
        // Clicks fall through a fully clear window.
        backgroundColor = NSColor.white.withAlphaComponent(0.001)
        hasShadow = false
    }

    override var canBecomeKey: Bool { true }
}

private final class OverlayContentView: NSView {
    static let hideDuration = 0.14
    private static let cornerRadius: CGFloat = 14
    private let revealMask = CALayer()
    private var isRevealed = false
    var roundedCorners: CACornerMask = [] {
        didSet {
            layer!.maskedCorners = roundedCorners
            revealMask.maskedCorners = roundedCorners
        }
    }

    var terminal: NSView? {
        didSet {
            oldValue?.removeFromSuperview()
            if let terminal { addSubview(terminal) }
            needsLayout = true
        }
    }

    init() {
        super.init(frame: .zero)
        wantsLayer = true
        layer!.cornerRadius = Self.cornerRadius
        layer!.borderWidth = 1
        layer!.borderColor = NSColor.white.withAlphaComponent(0.15).cgColor
        revealMask.backgroundColor = NSColor.black.cgColor
        revealMask.cornerRadius = Self.cornerRadius
        layer!.mask = revealMask
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    override func layout() {
        super.layout()
        terminal?.frame = bounds
        guard isRevealed, revealMask.animationKeys() == nil else { return }
        setMask(bounds)
    }

    /// Animates a mask instead of the window size, so the shell is not resized on every frame.
    func reveal(_ shown: Bool, from hidden: NSRect) {
        layoutSubtreeIfNeeded()
        isRevealed = shown
        if shown, revealMask.animationKeys() == nil { setMask(hidden) }

        let reduceMotion = NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
        CATransaction.begin()
        CATransaction.setDisableActions(reduceMotion)
        CATransaction.setAnimationDuration(shown ? 0.22 : Self.hideDuration)
        CATransaction.setAnimationTimingFunction(CAMediaTimingFunction(name: shown ? .easeOut : .easeIn))
        revealMask.frame = shown ? bounds : hidden
        CATransaction.commit()
    }

    private func setMask(_ frame: NSRect) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        revealMask.frame = frame
        CATransaction.commit()
        CATransaction.flush()
    }
}

extension NSScreen {
    /// Zero on screens without a notch.
    fileprivate var notchWidth: CGFloat {
        guard let left = auxiliaryTopLeftArea, let right = auxiliaryTopRightArea else { return 0 }
        return right.minX - left.maxX
    }

    /// The screen that shows the middle of a window.
    fileprivate static func showing(_ frame: NSRect) -> NSScreen? {
        screens.first { $0.frame.contains(NSPoint(x: frame.midX, y: frame.midY)) }
    }

    /// The space clear of the menu bar, notch and Dock.
    fileprivate var usableFrame: NSRect {
        var usable = visibleFrame
        usable.size.height = frame.maxY - topInset - usable.minY
        return usable
    }

    /// The menu bar height, or the notch height when a full-screen app hides the menu bar.
    fileprivate var topInset: CGFloat {
        max(safeAreaInsets.top, frame.maxY - visibleFrame.maxY)
    }
}
