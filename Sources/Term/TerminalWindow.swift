import AppKit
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
        window.minSize = NSSize(width: 320, height: 160)
        window.appearance = NSAppearance(named: .darkAqua)
        window.tabbingMode = .disallowed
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

    // MARK: Tabs

    func insert(_ tab: Tab, at index: Int) {
        tabs.insert(tab, at: index)
        tab.window = self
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
        } else {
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
        // The title bar, plus the tab bar when it is showing.
        let bars = window.frame.height - selected.root.frame.height
        let fitted = selected.focused.session.sizeFittingCells(
            NSSize(width: frameSize.width, height: frameSize.height - bars))
        return NSSize(width: fitted.width, height: fitted.height + bars)
    }
}

/// The tab bar and the selected tab. Also where a dragged tab is dropped to make a split.
private final class WindowContentView: NSView {
    let tabBar = TabBarView()
    weak var terminalWindow: TerminalWindow?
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

    func show(_ newRoot: PaneRootView) {
        if root?.superview === self { root!.removeFromSuperview() }
        root = newRoot
        layoutContent()
        addSubview(newRoot, positioned: .below, relativeTo: dropHighlight)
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

    private func layoutContent() {
        let barHeight = TabBarView.height
        tabBar.frame = NSRect(x: 0, y: bounds.height - barHeight, width: bounds.width, height: barHeight)
        root?.frame = NSRect(
            x: 0, y: 0, width: bounds.width, height: bounds.height - (reservesTabBar ? barHeight : 0))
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
