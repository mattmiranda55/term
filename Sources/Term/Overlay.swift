import AppKit
import TerminalInterface

/// The terminal panel that opens out of the notch. It has its own tabs.
@MainActor
final class Overlay: NSObject, NSWindowDelegate, TabHost {
    private let panel = OverlayPanel()
    private let content = OverlayContentView()
    private let makeRoom = MakeRoom(findWindow: OtherWindow.focused) { Preferences.roomChanges = $0 }
    private var layout: RoomLayout!
    private var isOpen = false
    let list: SessionList
    /// Tells the user about a failure itself and returns nil.
    private let makeSession: () -> (any TerminalSession)?
    private let popOut: (Tab) -> Void

    /// Empty until the overlay is first opened, and again after its last shell exits.
    private var tabs: [Tab] = []
    /// Nil only when there are no tabs.
    private var selected: Tab?

    private var panes: [PaneView] { tabs.flatMap(\.panes) }
    var sessions: [any TerminalSession] { panes.map(\.session) }
    var isFocused: Bool { panel.isKeyWindow }
    /// Every session, up to date.
    var items: [SessionItem] {
        updateStrip()
        return list.items
    }

    init(
        machineName: @escaping (SSHTarget) -> String,
        makeSession: @escaping () -> (any TerminalSession)?, popOut: @escaping (Tab) -> Void
    ) {
        list = SessionList(machineName: machineName)
        self.makeSession = makeSession
        self.popOut = popOut
        super.init()
        content.strip = OverlayStripHostingView(rootView: OverlayStripView(
            sessions: list,
            select: { [weak self] in self?.select($0) },
            close: { [weak self] in self?.confirmClosing($0) },
            add: { [weak self] in self?.newTab() },
            popOut: { [weak self] in self?.popOutSelectedTab() }))
        lookChanged()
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
            if tabs.isEmpty { newTab() }
            if !tabs.isEmpty { open() }
        } else if panel.isKeyWindow {
            close()
        } else {
            panel.makeKey()
        }
    }

    func open(takingKeyboard: Bool = true) {
        let edge = Preferences.overlayEdge
        let movesWindows = Preferences.makesRoom && OtherWindow.isAllowed
        let front = movesWindows ? makeRoom.frontWindow() : nil
        // For a background app, `main` is the screen with the active window.
        let screen = front.flatMap { NSScreen.showing($0.frame) } ?? NSScreen.main!
        layout = RoomLayout(
            edge: edge, gap: Preferences.roomGap, screen: screen.frame, usable: screen.usableFrame,
            anchor: front?.frame)
        isOpen = true
        panel.ignoresMouseEvents = false
        panel.setFrame(layout.terminalFrame(for: savedSize), display: true)
        content.roundedCorners = edge.innerCorners
        panel.orderFrontRegardless()
        if takingKeyboard { panel.makeKey() }
        focusTerminal()
        updateStrip()
        content.reveal(true, from: hiddenPart(on: screen))
        guard movesWindows else { return }
        // After the overlay is on its way, because a slow app would hold it up.
        DispatchQueue.main.async { [self] in
            if isOpen { makeRoom.open(layout, terminal: panel.frame, first: front) }
        }
    }

    func close() {
        guard isOpen else { return }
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

    /// Applies a new edge, or make room being turned on or off, to an overlay that is already open.
    func reopen() {
        guard isOpen else { return }
        makeRoom.close()
        open(takingKeyboard: false)
    }

    func gapChanged() {
        guard isOpen else { return }
        layout.gap = Preferences.roomGap
        panel.setFrame(layout.terminalFrame(for: savedSize), display: true)
        makeRoom.refit(layout, terminal: panel.frame)
    }

    /// The height is not used on the sides, where the overlay is as tall as the screen allows.
    private var savedSize: NSSize {
        var size = Preferences.overlaySize
        if layout.edge.isSide { size.width = Preferences.sideWidth }
        return size
    }

    /// Puts other apps' windows back right away. Call before Term quits.
    func putWindowsBack() {
        makeRoom.close()
    }

    /// The strip that the overlay grows out of: the notch, or another edge of the screen.
    private func hiddenPart(on screen: NSScreen) -> NSRect {
        let size = panel.frame.size
        switch layout.edge {
        case .left: return NSRect(x: 0, y: 0, width: 0, height: size.height)
        case .right: return NSRect(x: size.width, y: 0, width: 0, height: size.height)
        case .bottom: return NSRect(x: 0, y: 0, width: size.width, height: 0)
        case .top: break
        }
        let width = min(screen.notchWidth, size.width)
        let x = screen.frame.midX - panel.frame.minX - width / 2
        return NSRect(x: min(max(x, 0), size.width - width), y: size.height, width: width, height: 0)
    }

    @objc private func screensChanged() {
        if isOpen, !NSScreen.screens.contains(where: { $0.frame == layout.screen }) { close() }
    }

    // MARK: Tabs

    func newTab() {
        guard let session = makeSession() else { return }
        applyLook(to: session)
        let tab = Tab(PaneView(session, connection: nil))
        tab.host = self
        tabs.insert(tab, at: selected.map { index(of: $0) + 1 } ?? 0)
        content.add(tab.root)
        select(tab)
    }

    private func index(of tab: Tab) -> Int { tabs.firstIndex { $0 === tab }! }

    private func select(_ tab: Tab) {
        releaseKeyboard()
        selected = tab
        content.show(tab.root)
        updateStrip()
        focusTerminal()
    }

    func selectTab(at index: Int) {
        if tabs.indices.contains(index) { select(tabs[index]) }
    }

    /// `offset` is 1 for the next tab and -1 for the previous one.
    func selectTab(offset: Int) {
        guard let selected else { return }
        select(tabs[(index(of: selected) + offset + tabs.count) % tabs.count])
    }

    func pane(_ id: UUID) -> PaneView? { panes.first { $0.id == id } }

    /// Opens the overlay on one terminal.
    func show(_ pane: PaneView) {
        select(pane.tab!)
        if isOpen { panel.makeKey() } else { open() }
    }

    func closeSelectedTab() {
        if tabs.count > 1, let selected { confirmClosing(selected) } else { close() }
    }

    private func confirmClosing(_ tab: Tab) {
        Term.confirmClosing(tab.panes, in: panel) { [weak self] in
            if tab.host === self { self?.detach(tab) }
        }
    }

    /// Hides the overlay when it was the last tab.
    func detach(_ tab: Tab) {
        let index = index(of: tab)
        if tab === selected { releaseKeyboard() }
        tabs.remove(at: index)
        tab.host = nil
        if tabs.isEmpty {
            selected = nil
            if isOpen { close() }
        } else if tab === selected {
            select(tabs[min(index, tabs.count - 1)])
        }
        tab.root.removeFromSuperview()
        updateStrip()
    }

    /// Turns the selected tab into a window. Its shell keeps running.
    private func popOutSelectedTab() {
        guard let tab = selected else { return }
        detach(tab)
        if isOpen { close() }
        for pane in tab.panes { apply(Look.shared.terminalSettings, to: pane.session) }
        popOut(tab)
    }

    func tabChanged(_ tab: Tab) {
        updateStrip()
        // The shell sets its title just before it starts a program, so look again soon.
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) { [weak self] in self?.updateStrip() }
    }

    private func updateStrip() {
        list.update(panes, focused: selected?.focused)
    }

    func focusTerminal() {
        if let selected { panel.makeFirstResponder(selected.focused.session.view) }
    }

    func releaseKeyboard() {
        panel.makeFirstResponder(nil)
    }

    // MARK: Look

    /// Applies the theme, font, opacity and blur settings.
    func lookChanged() {
        panel.appearance = Theme.appearance
        content.borderColor = Theme.text.withAlphaComponent(0.15)
        content.stripColor = Theme.background.withAlphaComponent(Preferences.opacity)
        sessions.forEach(applyLook)
        panel.setBlur(Preferences.overlayBlur && Preferences.opacity < 1)
    }

    private func applyLook(to session: any TerminalSession) {
        var settings = Look.shared.terminalSettings
        settings.backgroundOpacity = Preferences.opacity
        apply(settings, to: session)
    }

    private func apply(_ settings: TerminalSettings, to session: any TerminalSession) {
        do {
            try session.apply(settings)
        } catch {
            fatalError("Term could not apply the terminal settings: \(error)")
        }
    }

    /// Looking at a terminal can change its status.
    func windowDidBecomeKey(_ notification: Notification) { updateStrip() }

    // MARK: Resizing

    /// Keeps the panel attached to its edge of the screen while another edge is dragged.
    func windowDidResize(_ notification: Notification) {
        guard panel.inLiveResize else { return }
        let attached = layout.terminalFrame(for: panel.frame.size)
        if panel.frame != attached { panel.setFrame(attached, display: true) }
    }

    func windowDidEndLiveResize(_ notification: Notification) {
        let size = panel.frame.size
        if layout.edge.isSide {
            Preferences.sideWidth = size.width
        } else if layout.matchesWindowWidth {
            Preferences.overlaySize.height = size.height
        } else {
            Preferences.overlaySize = size
        }
        makeRoom.refit(layout, terminal: panel.frame)
    }
}

extension OverlayEdge {
    /// The corners away from the edge.
    fileprivate var innerCorners: CACornerMask {
        switch self {
        case .top: [.layerMinXMinYCorner, .layerMaxXMinYCorner]
        case .bottom: [.layerMinXMaxYCorner, .layerMaxXMaxYCorner]
        case .left: [.layerMaxXMinYCorner, .layerMaxXMaxYCorner]
        case .right: [.layerMinXMinYCorner, .layerMinXMaxYCorner]
        }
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

    /// macOS has no public way to blur behind a window whose contents are drawn elsewhere. Ghostty and iTerm2 use this too.
    func setBlur(_ isOn: Bool) {
        _ = CGSSetWindowBackgroundBlurRadius(CGSMainConnectionID(), windowNumber, isOn ? 24 : 0)
    }
}

@_silgen_name("CGSMainConnectionID")
private func CGSMainConnectionID() -> UInt32
@_silgen_name("CGSSetWindowBackgroundBlurRadius")
private func CGSSetWindowBackgroundBlurRadius(_ connection: UInt32, _ window: Int, _ radius: Int32) -> Int32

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

    private let stripBackground = CALayer()
    var stripColor = NSColor.clear {
        didSet {
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            stripBackground.backgroundColor = stripColor.cgColor
            CATransaction.commit()
        }
    }
    var borderColor = NSColor.clear {
        didSet { layer!.borderColor = borderColor.cgColor }
    }
    var strip: NSView? {
        didSet {
            oldValue?.removeFromSuperview()
            if let strip { addSubview(strip) }
            needsLayout = true
        }
    }

    /// Adds a tab's terminal without showing it.
    func add(_ root: PaneRootView) {
        root.isHidden = true
        root.frame = terminalFrame
        addSubview(root)
    }

    func show(_ root: PaneRootView) {
        for case let other as PaneRootView in subviews { other.isHidden = other !== root }
    }

    private var terminalFrame: NSRect {
        NSRect(x: 0, y: 0, width: bounds.width, height: max(1, bounds.height - OverlayStripView.height))
    }

    init() {
        super.init(frame: .zero)
        wantsLayer = true
        layer!.cornerRadius = Self.cornerRadius
        layer!.borderWidth = 1
        revealMask.backgroundColor = NSColor.black.cgColor
        revealMask.cornerRadius = Self.cornerRadius
        layer!.mask = revealMask
        layer!.addSublayer(stripBackground)
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    override func layout() {
        super.layout()
        let height = OverlayStripView.height
        let stripFrame = NSRect(x: 0, y: bounds.height - height, width: bounds.width, height: height)
        strip?.frame = stripFrame
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        stripBackground.frame = stripFrame
        CATransaction.commit()
        // Hidden tabs keep up, so their text does not rewrap when they are shown.
        for case let root as PaneRootView in subviews { root.frame = terminalFrame }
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
