import AppKit
import SwiftUI
import TerminalInterface

/// A normal window with one or more tabs.
@MainActor
final class TerminalWindow: NSObject, NSWindowDelegate, TabHost {
    private static let savedFrame = "Terminal"

    unowned let owner: TerminalWindows
    let window: NSWindow
    private(set) var tabs: [Tab]
    private(set) var selected: Tab
    private let content = WindowContentView()
    private var focusObservation: NSKeyValueObservation?
    let list: SessionList
    private var listTimer: Timer?

    var panes: [PaneView] { tabs.flatMap(\.panes) }

    /// Without a frame, the window opens at the last saved size and position.
    init(_ tab: Tab, frame: NSRect?, owner: TerminalWindows) {
        self.owner = owner
        tabs = [tab]
        selected = tab
        list = SessionList(machineName: owner.sshProfiles.machineName)
        window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 800, height: 500),
            styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
            backing: .buffered,
            defer: false)
        super.init()
        window.isReleasedWhenClosed = false
        window.tabbingMode = .disallowed
        window.titlebarAppearsTransparent = true
        window.titleVisibility = .hidden
        window.titlebarSeparatorStyle = .none
        content.topHeight = window.frame.height - window.contentLayoutRect.height
        window.contentView = content
        window.delegate = self

        if let frame {
            window.setFrame(frame, display: false)
        } else if !window.setFrameUsingName(Self.savedFrame) {
            window.center()
        }

        tab.host = self
        content.terminalWindow = self
        content.tabBar.terminalWindow = self
        addSidebar()
        content.add(tab.root)
        content.show(tab.root)
        lookChanged()
        tabChanged(tab)
        focusObservation = window.observe(\.firstResponder) { [weak self] _, _ in
            MainActor.assumeIsolated { self?.focusChanged() }
        }
    }

    func open() {
        NSApp.activate(ignoringOtherApps: true)
        window.makeKeyAndOrderFront(nil)
        focusTerminal()
    }

    func lookChanged() {
        window.appearance = Theme.appearance
        window.backgroundColor = Theme.chrome
        content.lookChanged()
        updateList()
    }

    // MARK: Sidebar

    private func addSidebar() {
        content.sidebar = SidebarHostingView(rootView: SidebarView(
            profiles: owner.sshProfiles, sessions: list,
            show: { [weak self] in self?.show($0) },
            close: { [weak self] in self?.confirmClosing($0) },
            newTab: { [weak self] in
                if let self { self.owner.newTab(in: self) }
            },
            connect: { [weak self] in self?.connect(to: $0, in: $1) }))
        showSidebar(false)
        content.sidebarButton.target = self
        content.sidebarButton.action = #selector(toggleSidebar)
        content.jumpButton.target = self
        content.jumpButton.action = #selector(toggleJumpBox)
    }

    private func connect(to connection: SSHConnection, in placement: SidebarView.Placement) {
        switch placement {
        case .tab: owner.newTab(in: self, connectingTo: connection)
        case .split: owner.split(self, sideBySide: true, connectingTo: connection)
        }
    }

    @objc func toggleSidebar() {
        showSidebar(!content.showsSidebar)
    }

    private func showSidebar(_ isShown: Bool) {
        content.showsSidebar = isShown
        window.minSize = NSSize(width: 320 + (isShown ? SidebarView.width : 0), height: 160)
        updateListTimer()
    }

    /// Nothing announces that a program started or ended, so this looks once a second while the sidebar can be seen.
    /// Without the sidebar, only title changes update the tabs, so that an idle window does no work.
    private func updateListTimer() {
        listTimer?.invalidate()
        listTimer = nil
        guard content.showsSidebar, window.occlusionState.contains(.visible) else { return }
        updateList()
        let timer = Timer(timeInterval: 1, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.updateList() }
        }
        timer.tolerance = 0.3
        RunLoop.main.add(timer, forMode: .common)
        listTimer = timer
    }

    func updateList() {
        list.update(panes, focused: selected.focused)
        content.tabBar.update(tabs, selected: selected, list: list)
    }

    func windowDidChangeOcclusionState(_ notification: Notification) {
        updateListTimer()
    }

    // MARK: Jump box

    @objc func toggleJumpBox() {
        if content.jumpBox != nil {
            focusTerminal()
            return
        }
        let box = JumpBoxHostingView(rootView: JumpBoxView(
            entries: owner.jumpEntries(from: self),
            cancel: { [weak self] in self?.focusTerminal() }))
        content.jumpBox = box
        box.takeKeyboard()
    }

    // MARK: Tabs

    func insert(_ tab: Tab, at index: Int) {
        tabs.insert(tab, at: index)
        tab.host = self
        content.add(tab.root)
        select(tab)
    }

    func select(_ tab: Tab) {
        if tab !== selected {
            releaseKeyboard()
            selected = tab
            content.show(tab.root)
        }
        tabChanged(tab)
        focusTerminal()
    }

    /// `offset` is 1 for the next tab and -1 for the previous one.
    func selectTab(offset: Int) {
        let index = selectedIndex + offset
        select(tabs[(index + tabs.count) % tabs.count])
    }

    var selectedIndex: Int { tabs.firstIndex { $0 === selected }! }

    func move(_ tab: Tab, to index: Int) {
        let from = tabs.firstIndex { $0 === tab }!
        tabs.remove(at: from)
        tabs.insert(tab, at: index > from ? index - 1 : index)
        select(tab)
    }

    /// Takes the tab out. Its shells end unless something else keeps the tab. Closes the window if it was the last one.
    func detach(_ tab: Tab) {
        let index = tabs.firstIndex { $0 === tab }!
        tabs.remove(at: index)
        tab.host = nil
        if tabs.isEmpty {
            releaseKeyboard()
            tab.root.removeFromSuperview()
            window.close()
        } else if tab === selected {
            select(tabs[min(index, tabs.count - 1)])
            tab.root.removeFromSuperview()
        } else {
            tab.root.removeFromSuperview()
            updateList()
        }
    }

    /// Lets a tab being dragged be dropped onto the terminals behind it.
    func stepAside(_ tab: Tab) {
        let index = selectedIndex
        select(tabs[index > 0 ? index - 1 : 1])
    }

    /// Shows one terminal and gives it the keyboard.
    func show(_ pane: PaneView) {
        guard let tab = pane.tab, tab.window === self else { return }
        select(tab)
        window.makeFirstResponder(pane.session.view)
    }

    func tabChanged(_ tab: Tab) {
        if tab === selected {
            window.title = tab.title
            tab.showFocus()
        }
        updateList()
        // The shell sets its title just before it starts a program, so look again soon.
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) { [weak self] in
            if let self, !self.tabs.isEmpty { self.updateList() }
        }
    }

    // MARK: Focus

    func focusTerminal() {
        window.makeFirstResponder(selected.focused.session.view)
    }

    /// Call before moving the focused terminal, or it can go on acting as if it had the keyboard.
    func releaseKeyboard() {
        window.makeFirstResponder(nil)
    }

    private func focusChanged() {
        selected.focusChanged(to: window.firstResponder)
        // The jump box closes as soon as a terminal has the keyboard again.
        if window.firstResponder === selected.focused.session.view { content.jumpBox = nil }
        tabChanged(selected)
    }

    func moveFocus(_ direction: Direction) {
        if let pane = selected.neighbor(direction) { window.makeFirstResponder(pane.session.view) }
    }

    // MARK: Closing

    func closeFocusedPane() {
        confirmClosing(selected.focused)
    }

    private func confirmClosing(_ pane: PaneView) {
        Term.confirmClosing([pane], in: window) { pane.tab?.close(pane) }
    }

    func confirmClosing(_ tab: Tab) {
        Term.confirmClosing(tab.panes, in: window) { tab.window?.detach(tab) }
    }

    func windowDidExitFullScreen(_ notification: Notification) { content.layoutTopRow() }
    func windowDidEnterFullScreen(_ notification: Notification) { content.layoutTopRow() }

    func windowDidBecomeKey(_ notification: Notification) {
        owner.sshProfiles.reloadConfig()
        // Looking at a terminal can change its status.
        updateList()
    }

    func windowShouldClose(_ sender: NSWindow) -> Bool {
        if panes.allSatisfy({ $0.session.runningProgram == nil }) { return true }
        Term.confirmClosing(panes, in: window) { [weak self] in self?.window.close() }
        return false
    }

    func windowWillClose(_ notification: Notification) {
        window.saveFrame(usingName: Self.savedFrame)
        listTimer?.invalidate()
        // AppKit is still using the window until this returns.
        DispatchQueue.main.async { [self] in
            // A shell ends when its view is released, and AppKit can hold on to a closed window.
            window.contentView = nil
            owner.remove(self)
        }
    }

    /// Resizes one column or row at a time while an edge is dragged.
    func windowWillResize(_ sender: NSWindow, to frameSize: NSSize) -> NSSize {
        guard window.inLiveResize else { return frameSize }
        // The top row, plus the sidebar and margins when they are showing.
        let extraWidth = window.frame.width - selected.root.frame.width
        let extraHeight = window.frame.height - selected.root.frame.height
        let fitted = selected.focused.session.sizeFittingCells(
            NSSize(width: frameSize.width - extraWidth, height: frameSize.height - extraHeight))
        return NSSize(width: fitted.width + extraWidth, height: fitted.height + extraHeight)
    }
}

/// Runs `close` right away unless a program is running.
@MainActor
func confirmClosing(_ panes: [PaneView], in window: NSWindow, close: @escaping () -> Void) {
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

/// The top row, the sidebar and the selected tab. Also where a dragged tab is dropped to make a split.
private final class WindowContentView: NSView {
    private static let margin: CGFloat = 8
    private static let cornerRadius: CGFloat = 9

    let tabBar = TabBarView()
    let sidebarButton = NSButton()
    let jumpButton = NSButton()
    weak var terminalWindow: TerminalWindow?
    /// The height of the title bar, which the top row shares with the window's buttons.
    var topHeight: CGFloat = 32
    var sidebar: NSView? {
        didSet {
            oldValue?.removeFromSuperview()
            if let sidebar { addSubview(sidebar, positioned: .below, relativeTo: dropHighlight) }
        }
    }
    /// The sidebar lists the same sessions as the tab bar, so only one of them shows.
    var showsSidebar = false {
        didSet {
            sidebar?.isHidden = !showsSidebar
            tabBar.isHidden = showsSidebar
            layoutContent()
        }
    }
    var jumpBox: NSView? {
        didSet {
            oldValue?.removeFromSuperview()
            if let jumpBox { addSubview(jumpBox) }
            layoutContent()
        }
    }
    private var root: PaneRootView?
    private let dropHighlight = NSBox()

    init() {
        super.init(frame: .zero)
        dropHighlight.boxType = .custom
        dropHighlight.borderWidth = 0
        dropHighlight.cornerRadius = Self.cornerRadius
        dropHighlight.fillColor = NSColor.controlAccentColor.withAlphaComponent(0.3)
        dropHighlight.isHidden = true
        addSubview(dropHighlight)
        addSubview(tabBar)
        style(sidebarButton, symbol: "sidebar.left", label: "Show or Hide Sidebar")
        style(jumpButton, symbol: "magnifyingglass", label: "Jump to a Session or Machine")
        jumpButton.imagePosition = .imageLeading
        registerForDraggedTypes([TabDrag.type])
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    private func style(_ button: NSButton, symbol: String, label: String) {
        button.image = NSImage(systemSymbolName: symbol, accessibilityDescription: label)
        button.isBordered = false
        button.toolTip = label
        button.setAccessibilityLabel(label)
        button.refusesFirstResponder = true
        addSubview(button)
    }

    func lookChanged() {
        sidebarButton.contentTintColor = Theme.secondaryText
        jumpButton.contentTintColor = Theme.secondaryText
        jumpButton.attributedTitle = NSAttributedString(string: " \u{2318}K", attributes: [
            .font: NSFont.systemFont(ofSize: 11), .foregroundColor: Theme.secondaryText,
        ])
        tabBar.lookChanged()
        layoutTopRow()
    }

    /// Adds a tab's terminals without showing them.
    func add(_ newRoot: PaneRootView) {
        newRoot.isHidden = true
        newRoot.wantsLayer = true
        layout(newRoot)
        addSubview(newRoot, positioned: .below, relativeTo: dropHighlight)
    }

    func show(_ newRoot: PaneRootView) {
        layout(newRoot)
        newRoot.isHidden = false
        if root !== newRoot, root?.superview === self { root!.isHidden = true }
        root = newRoot
    }

    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        layoutContent()
    }

    override func viewDidEndLiveResize() {
        super.viewDidEndLiveResize()
        layoutHiddenTabs()
    }

    /// Beside the sidebar, the terminal is a rounded card. Without it, the terminal reaches the window's edges.
    private var terminalFrame: NSRect {
        let left = showsSidebar ? SidebarView.width : 0
        let margin = showsSidebar ? Self.margin : 0
        return NSRect(
            x: left, y: margin, width: max(1, bounds.width - left - margin),
            height: max(1, bounds.height - topHeight - margin))
    }

    private func layout(_ root: PaneRootView) {
        root.frame = terminalFrame
        root.layer?.cornerRadius = showsSidebar ? Self.cornerRadius : 0
        root.layer?.masksToBounds = showsSidebar
    }

    /// Hidden tabs keep up with size changes, so their text does not rewrap when they are shown.
    /// They wait for the end of a window drag, because every step would redraw every shell.
    private func layoutContent() {
        let below = NSRect(x: 0, y: 0, width: bounds.width, height: max(0, bounds.height - topHeight))
        sidebar?.frame = NSRect(x: 0, y: 0, width: SidebarView.width, height: below.height)
        jumpBox?.frame = below
        layoutTopRow()
        if let root { layout(root) }
        if !inLiveResize { layoutHiddenTabs() }
    }

    /// The window's buttons are not there in full screen.
    func layoutTopRow() {
        let isFullScreen = window?.styleMask.contains(.fullScreen) == true
        let buttons = isFullScreen ? nil : window?.standardWindowButton(.zoomButton)
        let left = (buttons?.frame.maxX ?? 0) + 8
        let y = bounds.height - topHeight
        sidebarButton.frame = NSRect(x: left, y: y, width: 32, height: topHeight)
        let jumpWidth = jumpButton.intrinsicContentSize.width + 12
        jumpButton.frame = NSRect(x: bounds.width - jumpWidth - 6, y: y, width: jumpWidth, height: topHeight)
        let start = sidebarButton.frame.maxX + 4
        tabBar.frame = NSRect(x: start, y: y, width: max(0, jumpButton.frame.minX - start - 8), height: topHeight)
    }

    private func layoutHiddenTabs() {
        for case let hidden as PaneRootView in subviews where hidden !== root { layout(hidden) }
    }

    // MARK: Drops

    /// Dropping a split terminal, or a tab from another window, on the sidebar gives it a tab of its own here.
    private func acceptsOnSidebar(_ info: any NSDraggingInfo) -> Bool {
        guard isOverSidebar(info), let drag = info.draggingSource as? TabDrag, drag.isValid else { return false }
        return !(drag.movesWholeTab && drag.tab.window === terminalWindow)
    }

    private func isOverSidebar(_ info: any NSDraggingInfo) -> Bool {
        showsSidebar && sidebar!.frame.contains(convert(info.draggingLocation, from: nil))
    }

    /// The terminal under the pointer and the side of it that is closest.
    private func target(_ info: any NSDraggingInfo) -> (pane: PaneView, edge: Direction)? {
        guard !isOverSidebar(info), let drag = info.draggingSource as? TabDrag, drag.isValid, let terminalWindow
        else { return nil }
        if drag.movesWholeTab, drag.tab === terminalWindow.selected, terminalWindow.tabs.count > 1 {
            drag.steppedAside = true
            terminalWindow.stepAside(drag.tab)
        }

        let point = convert(info.draggingLocation, from: nil)
        let pane = terminalWindow.selected.panes.first { $0.convert($0.bounds, to: self).contains(point) }
        guard let pane, !drag.contains(pane) else { return nil }
        let frame = pane.convert(pane.bounds, to: self)
        let x = (point.x - frame.minX) / frame.width
        let y = (point.y - frame.minY) / frame.height
        let distances: [(edge: Direction, distance: CGFloat)] = [
            (.left, x), (.right, 1 - x), (.down, y), (.up, 1 - y),
        ]
        let edge = distances.min { $0.distance < $1.distance }!.edge
        guard Tab.canSplit(pane, sideBySide: edge == .left || edge == .right) else { return nil }
        return (pane, edge)
    }

    override func draggingEntered(_ sender: any NSDraggingInfo) -> NSDragOperation {
        draggingUpdated(sender)
    }

    override func draggingUpdated(_ sender: any NSDraggingInfo) -> NSDragOperation {
        if acceptsOnSidebar(sender) {
            dropHighlight.frame = sidebar!.frame.insetBy(dx: 4, dy: 4)
            dropHighlight.isHidden = false
            return .move
        }
        guard let (pane, edge) = target(sender) else {
            dropHighlight.isHidden = true
            return []
        }
        let frame = pane.convert(pane.bounds, to: self)
        let halves = switch edge {
        case .left: frame.divided(atDistance: frame.width / 2, from: .minXEdge)
        case .right: frame.divided(atDistance: frame.width / 2, from: .maxXEdge)
        case .down: frame.divided(atDistance: frame.height / 2, from: .minYEdge)
        case .up: frame.divided(atDistance: frame.height / 2, from: .maxYEdge)
        }
        dropHighlight.frame = halves.slice
        dropHighlight.isHidden = false
        return .move
    }

    override func draggingExited(_ sender: (any NSDraggingInfo)?) {
        dropHighlight.isHidden = true
    }

    override func draggingEnded(_ sender: any NSDraggingInfo) {
        dropHighlight.isHidden = true
    }

    override func performDragOperation(_ sender: any NSDraggingInfo) -> Bool {
        guard let drag = sender.draggingSource as? TabDrag else { return false }
        if acceptsOnSidebar(sender) {
            terminalWindow!.owner.drop(drag, onBarOf: terminalWindow!, at: terminalWindow!.tabs.count)
            return true
        }
        guard let (pane, edge) = target(sender) else { return false }
        terminalWindow!.owner.drop(drag, beside: pane, on: edge)
        return true
    }
}
