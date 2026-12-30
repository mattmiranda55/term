import AppKit

/// The row of tabs at the top of a window, beside the window's buttons. Shown while the sidebar is not.
final class TabBarView: NSView {
    private static let addButtonWidth: CGFloat = 28
    private static let gap: CGFloat = 2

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

    /// Call before `update`, which colors the tabs.
    func lookChanged() {
        selection.fillColor = Theme.raised
        addButton.contentTintColor = Theme.secondaryText
    }

    /// Reuses the views of tabs that are still here, so a title change cannot interrupt a click.
    func update(_ tabs: [Tab], selected: Tab, list: SessionList) {
        let old = items
        let oldWidths = old.map(\.naturalWidth)
        let isMoved = old.map { ObjectIdentifier($0.tab) } != tabs.map { ObjectIdentifier($0) }
            || selectedTab !== selected
        selectedTab = selected
        items = tabs.map { tab in old.first { $0.tab === tab } ?? TabItemView(tab) }
        for item in old where !items.contains(item) { item.removeFromSuperview() }
        let sessions = tabs.compactMap { list.item(for: $0.focused) }
        for (item, session) in zip(items, sessions) {
            if item.superview == nil { addSubview(item, positioned: .below, relativeTo: insertionLine) }
            // Two tabs in one folder are told apart by what they run.
            let isRepeated = sessions.filter { $0.name == session.name }.count > 1
            item.update(session, showsDetail: isRepeated, isSelected: item.tab === selected)
        }
        // A title change must not cut off a move that is still running.
        if isMoved || oldWidths != items.map(\.naturalWidth) { layoutItems(animated: !isHidden) }
    }

    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        layoutItems(animated: false)
    }

    private func layoutItems(animated: Bool) {
        let isAnimated = animated && !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
        NSAnimationContext.runAnimationGroup { context in
            // Going through the animator with no duration also stops a move that is still running.
            context.duration = isAnimated ? Self.animationDuration : 0
            context.timingFunction = CAMediaTimingFunction(name: .easeOut)
            var x: CGFloat = 0
            for (item, width) in zip(items, widths()) {
                let frame = NSRect(x: x, y: 0, width: width, height: bounds.height)
                if item.frame.isEmpty { item.frame = frame } else { item.animator().frame = frame }
                if item.tab === selectedTab { selection.animator().frame = frame.insetBy(dx: 0, dy: 4) }
                x += width + Self.gap
            }
            let button = NSRect(x: x, y: 0, width: Self.addButtonWidth, height: bounds.height)
            if addButton.frame.isEmpty { addButton.frame = button } else { addButton.animator().frame = button }
        }
    }

    /// Each tab fits its name. When they do not all fit, only the longest ones shrink.
    private func widths() -> [CGFloat] {
        let natural = items.map(\.naturalWidth)
        var space = bounds.width - Self.addButtonWidth - Self.gap * CGFloat(items.count)
        var limit = CGFloat.infinity
        for (index, width) in natural.sorted().enumerated() {
            let share = space / CGFloat(natural.count - index)
            if width > share {
                limit = max(0, share)
                break
            }
            space -= width
        }
        return natural.map { min($0, limit).rounded(.down) }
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
        let index = insertionIndex(sender)
        let x = index < items.count ? items[index].frame.minX : items.last?.frame.maxX ?? 0
        insertionLine.frame = NSRect(x: max(0, x - 2), y: 4, width: 2, height: bounds.height - 8)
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
    private static let leading: CGFloat = 22
    private static let trailing: CGFloat = 10

    let tab: Tab
    private let label = NSTextField(labelWithString: "")
    private let closeButton = NSButton()
    private var dotColor = NSColor.clear
    private var isSelected = false
    /// The width that shows the whole name, within reason.
    private(set) var naturalWidth: CGFloat = 0
    private var isHovered = false {
        didSet {
            closeButton.isHidden = !isHovered
            needsDisplay = true
            // The tab is in the title bar, where a drag would move the window. macOS decides that before
            // mouseDown, and ignores mouseDownCanMoveWindow here.
            window?.isMovable = !isHovered
        }
    }
    private var mouseDownPoint = NSPoint.zero

    init(_ tab: Tab) {
        self.tab = tab
        super.init(frame: .zero)
        setAccessibilityElement(true)
        setAccessibilityRole(.radioButton)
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

    func update(_ session: SessionItem, showsDetail: Bool, isSelected: Bool) {
        self.isSelected = isSelected
        // A split that is not focused can be the one that needs the user.
        let status = tab.urgentStatus
        let news = status?.isNews == true ? status : nil
        dotColor = news?.color ?? session.color
        let nameColor = session.state == .remote ? Theme.connectedText : isSelected ? Theme.text : Theme.secondaryText
        let font = NSFont.systemFont(ofSize: 12)
        let text = NSMutableAttributedString(string: session.name, attributes: [.font: font, .foregroundColor: nameColor])
        if let news {
            text.append(NSAttributedString(string: "  \(news.label)", attributes: [
                .font: NSFont.systemFont(ofSize: 11, weight: .medium), .foregroundColor: news.color,
            ]))
        } else if showsDetail, !session.detail.isEmpty {
            text.append(NSAttributedString(string: "  \(session.detail)", attributes: [
                .font: NSFont.systemFont(ofSize: 11), .foregroundColor: Theme.secondaryText,
            ]))
        }
        // An attributed string ignores the label's own way of shortening text.
        let style = NSMutableParagraphStyle()
        style.lineBreakMode = .byTruncatingMiddle
        text.addAttribute(.paragraphStyle, value: style, range: NSRange(location: 0, length: text.length))
        if label.attributedStringValue != text { label.attributedStringValue = text }
        // The label reports too little for text that may be shortened. It also keeps 2 points free on each side.
        naturalWidth = min(220, text.size().width.rounded(.up) + 4 + Self.leading + Self.trailing)
        toolTip = news?.message ?? session.location
        setAccessibilityLabel(session.accessibilityName)
        setAccessibilitySelected(isSelected)
        needsDisplay = true
    }

    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        closeButton.frame = NSRect(x: 5, y: (newSize.height - 16) / 2, width: 16, height: 16)
        let height = label.intrinsicContentSize.height
        label.frame = NSRect(
            x: Self.leading, y: ((newSize.height - height) / 2).rounded(),
            width: max(0, newSize.width - Self.leading - Self.trailing), height: height)
    }

    override func draw(_ dirtyRect: NSRect) {
        // The close button takes the dot's place under the pointer, so the tab keeps its width.
        if !isHovered {
            dotColor.setFill()
            NSBezierPath(ovalIn: NSRect(x: 10, y: (bounds.height - 6) / 2, width: 6, height: 6)).fill()
        } else if !isSelected {
            Theme.panel.setFill()
            NSBezierPath(roundedRect: bounds.insetBy(dx: 0, dy: 4), xRadius: 6, yRadius: 6).fill()
        }
    }

    /// The label would otherwise take clicks meant for the tab.
    override func hitTest(_ point: NSPoint) -> NSView? {
        let hit = super.hitTest(point)
        return hit == nil || hit === closeButton ? hit : self
    }

    override func mouseEntered(with event: NSEvent) { isHovered = true }
    override func mouseExited(with event: NSEvent) { isHovered = false }

    /// The pointer never leaves a tab that closes or is hidden under it.
    override func viewWillMove(toWindow newWindow: NSWindow?) {
        if isHovered { isHovered = false }
        super.viewWillMove(toWindow: newWindow)
    }

    override func viewDidHide() {
        super.viewDidHide()
        if isHovered { isHovered = false }
    }

    override func mouseDown(with event: NSEvent) {
        mouseDownPoint = event.locationInWindow
    }

    override func mouseDragged(with event: NSEvent) {
        guard TabDrag.isFar(event, from: mouseDownPoint) else { return }
        isHovered = false
        TabDrag.begin(tab, pane: nil, from: self, event: event)
    }

    /// Selecting here, not on mouse down, keeps the current terminals in view as drop targets.
    override func mouseUp(with event: NSEvent) {
        tab.window?.select(tab)
    }

    override func accessibilityPerformPress() -> Bool {
        tab.window?.select(tab)
        return true
    }

    @objc private func closeTab() {
        tab.window?.confirmClosing(tab)
    }
}
