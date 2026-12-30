import AppKit

/// The row of tabs at the top of a window.
final class TabBarView: NSView {
    static let height: CGFloat = 28
    private static let addButtonWidth: CGFloat = 30

    weak var terminalWindow: TerminalWindow?
    private static let animationDuration = 0.18

    private var items: [TabItemView] = []
    private weak var selectedTab: Tab?
    private let selection = NSBox()
    private let addButton = NSButton()
    private let insertionLine = NSBox()

    init() {
        super.init(frame: .zero)
        selection.boxType = .custom
        selection.borderWidth = 0
        selection.cornerRadius = 6
        selection.fillColor = NSColor.white.withAlphaComponent(0.14)
        addSubview(selection)
        addButton.image = NSImage(systemSymbolName: "plus", accessibilityDescription: "New Tab")
        addButton.isBordered = false
        addButton.toolTip = "New Tab"
        addButton.target = self
        addButton.action = #selector(addTab)
        addSubview(addButton)
        insertionLine.boxType = .custom
        insertionLine.borderWidth = 0
        insertionLine.fillColor = .controlAccentColor
        insertionLine.isHidden = true
        addSubview(insertionLine)
        registerForDraggedTypes([TabDrag.type])
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    /// Reuses the views of tabs that are still here, so a title change cannot interrupt a click.
    func update(_ tabs: [Tab], selected: Tab) {
        let old = items
        let isMoved = old.map { ObjectIdentifier($0.tab) } != tabs.map { ObjectIdentifier($0) }
            || selectedTab !== selected
        selectedTab = selected
        items = tabs.map { tab in old.first { $0.tab === tab } ?? TabItemView(tab) }
        for item in old where !items.contains(item) { item.removeFromSuperview() }
        for item in items {
            if item.superview == nil { addSubview(item, positioned: .below, relativeTo: insertionLine) }
            item.update(isSelected: item.tab === selected)
        }
        // A title change must not cut off a move that is still running.
        if isMoved { layoutItems(animated: !isHidden) }
    }

    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        layoutItems(animated: false)
    }

    private func layoutItems(animated: Bool) {
        addButton.frame = NSRect(
            x: bounds.width - Self.addButtonWidth, y: 0, width: Self.addButtonWidth, height: bounds.height)
        let width = itemWidth
        let isAnimated = animated && !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
        NSAnimationContext.runAnimationGroup { context in
            // Going through the animator with no duration also stops a move that is still running.
            context.duration = isAnimated ? Self.animationDuration : 0
            context.timingFunction = CAMediaTimingFunction(name: .easeOut)
            for (index, item) in items.enumerated() {
                let frame = NSRect(x: CGFloat(index) * width, y: 0, width: width, height: bounds.height)
                if item.frame.isEmpty { item.frame = frame } else { item.animator().frame = frame }
                if item.tab === selectedTab { selection.animator().frame = frame.insetBy(dx: 2, dy: 3) }
            }
        }
    }

    private var itemWidth: CGFloat {
        items.isEmpty ? 0 : (bounds.width - Self.addButtonWidth) / CGFloat(items.count)
    }

    override func draw(_ dirtyRect: NSRect) {
        NSColor.windowBackgroundColor.setFill()
        bounds.fill()
        NSColor.separatorColor.setFill()
        NSRect(x: 0, y: 0, width: bounds.width, height: 1).fill()
    }

    @objc private func addTab() {
        terminalWindow!.owner.newTab(in: terminalWindow!)
    }

    // MARK: Drops

    private func insertionIndex(_ info: any NSDraggingInfo) -> Int {
        let x = convert(info.draggingLocation, from: nil).x
        return items.filter { $0.frame.midX < x }.count
    }

    override func draggingEntered(_ sender: any NSDraggingInfo) -> NSDragOperation {
        draggingUpdated(sender)
    }

    override func draggingUpdated(_ sender: any NSDraggingInfo) -> NSDragOperation {
        guard let drag = sender.draggingSource as? TabDrag, drag.isValid else { return [] }
        let x = CGFloat(insertionIndex(sender)) * itemWidth
        insertionLine.frame = NSRect(x: max(0, x - 1), y: 2, width: 2, height: bounds.height - 4)
        insertionLine.isHidden = false
        return .move
    }

    override func draggingExited(_ sender: (any NSDraggingInfo)?) {
        insertionLine.isHidden = true
    }

    override func draggingEnded(_ sender: any NSDraggingInfo) {
        insertionLine.isHidden = true
    }

    override func performDragOperation(_ sender: any NSDraggingInfo) -> Bool {
        guard let drag = sender.draggingSource as? TabDrag, drag.isValid else { return false }
        terminalWindow!.owner.drop(drag, onBarOf: terminalWindow!, at: insertionIndex(sender))
        return true
    }
}

private final class TabItemView: NSView {
    private static let dragDistance: CGFloat = 4

    let tab: Tab
    private let label = NSTextField(labelWithString: "")
    private let closeButton = NSButton()
    private var isSelected = false
    private var isHovered = false {
        didSet {
            closeButton.isHidden = !isHovered
            needsDisplay = true
        }
    }
    private var mouseDownPoint = NSPoint.zero

    init(_ tab: Tab) {
        self.tab = tab
        super.init(frame: .zero)
        label.font = .systemFont(ofSize: 11)
        label.alignment = .center
        label.lineBreakMode = .byTruncatingMiddle
        addSubview(label)
        closeButton.image = NSImage(systemSymbolName: "xmark", accessibilityDescription: "Close Tab")
        closeButton.symbolConfiguration = .init(pointSize: 9, weight: .medium)
        closeButton.isBordered = false
        closeButton.isHidden = true
        closeButton.target = self
        closeButton.action = #selector(closeTab)
        addSubview(closeButton)
        addTrackingArea(NSTrackingArea(
            rect: .zero, options: [.mouseEnteredAndExited, .inVisibleRect, .activeInActiveApp], owner: self))
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    func update(isSelected: Bool) {
        self.isSelected = isSelected
        label.stringValue = tab.title
        label.textColor = isSelected ? .labelColor : .secondaryLabelColor
        toolTip = tab.title
        needsDisplay = true
    }

    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        closeButton.frame = NSRect(x: 6, y: (newSize.height - 16) / 2, width: 16, height: 16)
        let height = label.intrinsicContentSize.height
        label.frame = NSRect(
            x: 26, y: ((newSize.height - height) / 2).rounded(), width: max(0, newSize.width - 52), height: height)
    }

    override func draw(_ dirtyRect: NSRect) {
        guard isHovered, !isSelected else { return }
        NSColor.white.withAlphaComponent(0.06).setFill()
        NSBezierPath(roundedRect: bounds.insetBy(dx: 2, dy: 3), xRadius: 6, yRadius: 6).fill()
    }

    /// The label would otherwise take clicks meant for the tab.
    override func hitTest(_ point: NSPoint) -> NSView? {
        let hit = super.hitTest(point)
        return hit == nil || hit === closeButton ? hit : self
    }

    override func mouseEntered(with event: NSEvent) { isHovered = true }
    override func mouseExited(with event: NSEvent) { isHovered = false }

    override func mouseDown(with event: NSEvent) {
        mouseDownPoint = event.locationInWindow
    }

    override func mouseDragged(with event: NSEvent) {
        let point = event.locationInWindow
        guard hypot(point.x - mouseDownPoint.x, point.y - mouseDownPoint.y) > Self.dragDistance else { return }
        isHovered = false
        TabDrag.begin(tab, pane: nil, from: self, event: event)
    }

    /// Selecting here, not on mouse down, keeps the current terminals in view as drop targets.
    override func mouseUp(with event: NSEvent) {
        tab.window?.select(tab)
    }

    @objc private func closeTab() {
        tab.window?.confirmClosing(tab)
    }
}
