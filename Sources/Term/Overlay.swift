import AppKit

/// The terminal panel that opens out of the notch.
@MainActor
final class Overlay: NSObject, TerminalPlace, NSWindowDelegate {
    private let panel = OverlayPanel()
    private let content = OverlayContentView()
    private var isOpen = false

    var terminal: NSView? {
        get { content.terminal }
        set {
            content.terminal = newValue
            if newValue == nil {
                isOpen = false
                panel.orderOut(nil)
            } else if isOpen {
                panel.makeFirstResponder(newValue)
            }
        }
    }

    override init() {
        super.init()
        panel.contentView = content
        panel.delegate = self
    }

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
        // For a background app, `main` is the screen with the active window.
        let screen = NSScreen.main!
        isOpen = true
        NSApp.setActivationPolicy(.accessory)
        if NSApp.isHidden { NSApp.unhideWithoutActivation() }
        panel.ignoresMouseEvents = false
        panel.setFrame(frame(for: Preferences.overlaySize, on: screen), display: true)
        content.notchWidth = screen.notchWidth
        panel.orderFrontRegardless()
        panel.makeKey()
        panel.makeFirstResponder(terminal)
        content.reveal(true)
    }

    func close() {
        isOpen = false
        panel.ignoresMouseEvents = true
        content.reveal(false)
        // A timer, because a delayed animation would leave an invisible panel holding the keyboard.
        DispatchQueue.main.asyncAfter(deadline: .now() + OverlayContentView.hideDuration) { [self] in
            guard !isOpen, panel.isVisible else { return }
            panel.orderOut(nil)
            // Term is still the active app right after the terminal moves here from a window.
            if NSApp.isActive { NSApp.hide(nil) }
        }
    }

    private func frame(for size: NSSize, on screen: NSScreen) -> NSRect {
        let width = min(size.width, screen.frame.width)
        let height = min(size.height, screen.frame.height - screen.topInset)
        return NSRect(
            x: (screen.frame.midX - width / 2).rounded(),
            y: screen.frame.maxY - screen.topInset - height,
            width: width, height: height)
    }

    // MARK: Resizing

    /// Keeps the panel centered under the notch while an edge is dragged.
    func windowDidResize(_ notification: Notification) {
        guard panel.inLiveResize else { return }
        let centered = frame(for: panel.frame.size, on: panel.screen!)
        if panel.frame != centered { panel.setFrame(centered, display: true) }
    }

    func windowDidEndLiveResize(_ notification: Notification) {
        Preferences.overlaySize = panel.frame.size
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
        isReleasedWhenClosed = false
        animationBehavior = .none
        minSize = NSSize(width: 320, height: 120)
        isOpaque = false
        backgroundColor = .clickableClear
        hasShadow = false
    }

    override var canBecomeKey: Bool { true }
}

private final class OverlayContentView: NSView {
    static let hideDuration = 0.14
    private static let cornerRadius: CGFloat = 14
    private let revealMask = CALayer()
    private var isRevealed = false
    var notchWidth: CGFloat = 0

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
        let bottomCorners: CACornerMask = [.layerMinXMinYCorner, .layerMaxXMinYCorner]
        layer!.cornerRadius = Self.cornerRadius
        layer!.maskedCorners = bottomCorners
        layer!.borderWidth = 1
        layer!.borderColor = NSColor.white.withAlphaComponent(0.15).cgColor
        revealMask.backgroundColor = NSColor.black.cgColor
        revealMask.cornerRadius = Self.cornerRadius
        revealMask.maskedCorners = bottomCorners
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
    func reveal(_ shown: Bool) {
        layoutSubtreeIfNeeded()
        isRevealed = shown
        let hidden = NSRect(x: bounds.midX - notchWidth / 2, y: bounds.maxY, width: notchWidth, height: 0)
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

    /// The menu bar height, or the notch height when a full-screen app hides the menu bar.
    fileprivate var topInset: CGFloat {
        max(safeAreaInsets.top, frame.maxY - visibleFrame.maxY)
    }
}
