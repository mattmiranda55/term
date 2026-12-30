import AppKit
import SwiftUI
import TerminalInterface

/// A normal window with one or more tabs.
@MainActor
final class TerminalWindow: NSObject, NSWindowDelegate {
    private static let savedFrame = "Terminal"

    unowned let owner: TerminalWindows
    let window: NSWindow
    private(set) var tabs: [Tab]
    private(set) var selected: Tab
    private let content = WindowContentView()
    private var focusObservation: NSKeyValueObservation?
    private let sshActivity = SSHActivity()
    private var targetTimer: Timer?

    var panes: [PaneView] { tabs.flatMap(\.panes) }

    /// Without a frame, the window opens at the last saved size and position.
    init(_ tab: Tab, frame: NSRect?, owner: TerminalWindows) {
        self.owner = owner
        tabs = [tab]
        selected = tab
        window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 800, height: 500),
            styleMask: [.titled, .closable, .miniaturizable, .resizable],
            backing: .buffered,
            defer: false)
        super.init()
        window.isReleasedWhenClosed = false
        window.appearance = NSAppearance(named: .darkAqua)
        window.tabbingMode = .disallowed
        window.backgroundColor = Theme.background
        window.titlebarAppearsTransparent = true
        window.titlebarSeparatorStyle = .none
        window.contentView = content
        window.delegate = self

        if let frame {
            window.setFrame(frame, display: false)
        } else if !window.setFrameUsingName(Self.savedFrame) {
            window.center()
        }

        tab.window = self
        content.terminalWindow = self
        content.tabBar.terminalWindow = self
        addSidebar()
        content.add(tab.root)
        content.show(tab.root)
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

    // MARK: Sidebar

    private func addSidebar() {
        content.sidebar = SidebarHostingView(rootView: SidebarView(profiles: owner.sshProfiles, activity: sshActivity) { [weak self] in
            self?.connect(to: $0, in: $1)
        })
        showSidebar(false)

        let button = NSButton(
            image: NSImage(systemSymbolName: "sidebar.left", accessibilityDescription: "Show or Hide Sidebar")!,
            target: self, action: #selector(toggleSidebar))
        button.isBordered = false
        button.toolTip = "Show or Hide Sidebar"
        button.frame = NSRect(x: 0, y: 0, width: 32, height: 28)
        let accessory = NSTitlebarAccessoryViewController()
        accessory.view = button
        accessory.layoutAttribute = .leading
        window.addTitlebarAccessoryViewController(accessory)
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
        updateTargetTimer()
    }

    /// Nothing announces that ssh started or ended, so this looks once a second, only while the sidebar can be seen.
    private func updateTargetTimer() {
        targetTimer?.invalidate()
        targetTimer = nil
        guard content.showsSidebar, window.occlusionState.contains(.visible) else { return }
        updateTarget()
        let timer = Timer(timeInterval: 1, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.updateTarget() }
        }
        timer.tolerance = 0.3
        RunLoop.main.add(timer, forMode: .common)
        targetTimer = timer
    }

    private func updateTarget() {
        sshActivity.update(focused: selected.focused.sshTarget(), open: Set(panes.compactMap { $0.sshTarget() }))
    }

    func windowDidChangeOcclusionState(_ notification: Notification) {
        updateTargetTimer()
    }

    // MARK: Tabs

    func insert(_ tab: Tab, at index: Int) {
        tabs.insert(tab, at: index)
        tab.window = self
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
        tab.window = nil
        if tabs.isEmpty {
            releaseKeyboard()
            tab.root.removeFromSuperview()
            window.close()
        } else if tab === selected {
            select(tabs[min(index, tabs.count - 1)])
            tab.root.removeFromSuperview()
        } else {
            tab.root.removeFromSuperview()
            updateTabBar()
        }
    }

    /// Lets a tab being dragged be dropped onto the terminals behind it.
    func stepAside(_ tab: Tab) {
        let index = selectedIndex
        select(tabs[index > 0 ? index - 1 : 1])
    }

    func tabChanged(_ tab: Tab) {
        if tab === selected {
            window.title = tab.title
            tab.showFocus()
            if content.showsSidebar {
                updateTarget()
                // The shell sets its title just before it starts ssh, so look again soon.
                targetTimer?.fireDate = .now.addingTimeInterval(0.15)
            }
        }
        updateTabBar()
    }

    func updateTabBar() {
        content.update(tabs, selected: selected, isDragging: owner.isDragging)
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
        tabChanged(selected)
    }

    func moveFocus(_ direction: Direction) {
        if let pane = selected.neighbor(direction) { window.makeFirstResponder(pane.session.view) }
    }

    // MARK: Closing

    func closeFocusedPane() {
        let pane = selected.focused
        confirm(closing: [pane]) { pane.tab?.close(pane) }
    }

    func confirmClosing(_ tab: Tab) {
        confirm(closing: tab.panes) { tab.window?.detach(tab) }
    }

    func windowDidBecomeKey(_ notification: Notification) {
        owner.sshProfiles.reloadConfig()
    }

    func windowShouldClose(_ sender: NSWindow) -> Bool {
        if panes.allSatisfy({ $0.session.runningProgram == nil }) { return true }
        confirm(closing: panes) { [weak self] in self?.window.close() }
        return false
    }

    /// Runs `close` right away unless a program is running.
    private func confirm(closing panes: [PaneView], close: @escaping () -> Void) {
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
        targetTimer?.invalidate()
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
        // The title bar, plus the sidebar and tab bar when they are showing.
        let extraWidth = window.frame.width - selected.root.frame.width
        let extraHeight = window.frame.height - selected.root.frame.height
        let fitted = selected.focused.session.sizeFittingCells(
            NSSize(width: frameSize.width - extraWidth, height: frameSize.height - extraHeight))
        return NSSize(width: fitted.width + extraWidth, height: fitted.height + extraHeight)
    }
}

/// The sidebar, the tab bar and the selected tab. Also where a dragged tab is dropped to make a split.
private final class WindowContentView: NSView {
    let tabBar = TabBarView()
    weak var terminalWindow: TerminalWindow?
    var sidebar: NSView? {
        didSet {
            oldValue?.removeFromSuperview()
            if let sidebar { addSubview(sidebar) }
        }
    }
    var showsSidebar = false {
        didSet {
            sidebar?.isHidden = !showsSidebar
            layoutContent()
        }
    }
    private var root: PaneRootView?
    private var reservesTabBar = false
    private let dropHighlight = NSBox()

    init() {
        super.init(frame: .zero)
        dropHighlight.boxType = .custom
        dropHighlight.borderWidth = 0
        dropHighlight.fillColor = NSColor.controlAccentColor.withAlphaComponent(0.3)
        dropHighlight.isHidden = true
        tabBar.isHidden = true
        addSubview(dropHighlight)
        addSubview(tabBar)
        registerForDraggedTypes([TabDrag.type])
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    /// Adds a tab's terminals without showing them.
    func add(_ newRoot: PaneRootView) {
        newRoot.isHidden = true
        newRoot.frame = terminalFrame
        addSubview(newRoot, positioned: .below, relativeTo: dropHighlight)
    }

    func show(_ newRoot: PaneRootView) {
        newRoot.frame = terminalFrame
        newRoot.isHidden = false
        if root !== newRoot, root?.superview === self { root!.isHidden = true }
        root = newRoot
    }

    /// A single tab needs no bar. One still appears during a drag, over the terminal, so a tab can be dropped on it.
    func update(_ tabs: [Tab], selected: Tab, isDragging: Bool) {
        tabBar.update(tabs, selected: selected)
        tabBar.isHidden = tabs.count < 2 && !isDragging
        if reservesTabBar != (tabs.count > 1) {
            reservesTabBar.toggle()
            layoutContent()
        }
    }

    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        layoutContent()
    }

    override func viewDidEndLiveResize() {
        super.viewDidEndLiveResize()
        layoutHiddenTabs()
    }

    private var left: CGFloat { showsSidebar ? SidebarView.width : 0 }
    private var width: CGFloat { max(1, bounds.width - left) }

    private var terminalFrame: NSRect {
        NSRect(x: left, y: 0, width: width, height: bounds.height - (reservesTabBar ? TabBarView.height : 0))
    }

    /// Hidden tabs keep up with size changes, so their text does not rewrap when they are shown.
    /// They wait for the end of a window drag, because every step would redraw every shell.
    private func layoutContent() {
        let barHeight = TabBarView.height
        sidebar?.frame = NSRect(x: 0, y: 0, width: SidebarView.width, height: bounds.height)
        tabBar.frame = NSRect(x: left, y: bounds.height - barHeight, width: width, height: barHeight)
        root?.frame = terminalFrame
        if !inLiveResize { layoutHiddenTabs() }
    }

    private func layoutHiddenTabs() {
        for case let hidden as PaneRootView in subviews where hidden !== root { hidden.frame = terminalFrame }
    }

    // MARK: Drops

    /// The terminal under the pointer and the side of it that is closest.
    private func target(_ info: any NSDraggingInfo) -> (pane: PaneView, edge: Direction)? {
        guard let drag = info.draggingSource as? TabDrag, drag.isValid, let terminalWindow else { return nil }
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
        guard let drag = sender.draggingSource as? TabDrag, let (pane, edge) = target(sender) else { return false }
        terminalWindow!.owner.drop(drag, beside: pane, on: edge)
        return true
    }
}
