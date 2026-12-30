import AppKit

enum WindowReading: Equatable {
    case frame(NSRect)
    /// Full screen, minimized or not responding, so it cannot be put back yet.
    case away
    case gone
}

@MainActor
protocol AdjustableWindow {
    var processID: pid_t { get }
    func read() -> WindowReading
    func move(to frame: NSRect)
    func isSame(as other: any AdjustableWindow) -> Bool
}

/// Enough to find a window again if Term stops before putting it back.
struct SavedRoomChange: Codable {
    let processID: pid_t
    let original: NSRect
    let applied: NSRect
}

/// Moves other apps' windows out of the overlay's way, and puts them back.
@MainActor
final class MakeRoom {
    private struct Change {
        let window: any AdjustableWindow
        let original: NSRect
        var applied: NSRect
        /// False until the app has had time to finish resizing. Until then a difference is not the user's doing.
        var isSettled = false
        var attemptsLeft = 5
    }

    private static let findDelays = [0.15, 0.3, 0.6, 1.0]
    private static let settleDelay = 0.5
    private static let retryInterval = 2.0

    /// The focused window of an app, or nil if it has none that can be moved.
    private let findWindow: (pid_t) -> (any AdjustableWindow)?
    private let save: ([SavedRoomChange]) -> Void
    private var changes: [Change] = [] {
        didSet {
            save(changes.map {
                SavedRoomChange(processID: $0.window.processID, original: $0.original, applied: $0.applied)
            })
        }
    }
    /// Windows placed since the overlay opened, first one first.
    private var members: [any AdjustableWindow] = []
    private var firstFrame: NSRect?
    private var slot: NSRect?
    private var layout: RoomLayout?
    private var terminal = NSRect.zero
    private var activation: (any NSObjectProtocol)?
    private var retryTimer: Timer?

    init(
        findWindow: @escaping (pid_t) -> (any AdjustableWindow)?,
        save: @escaping ([SavedRoomChange]) -> Void
    ) {
        self.findWindow = findWindow
        self.save = save
    }

    /// The window in use and its normal frame. Nil for Term's own windows.
    func frontWindow() -> (window: any AdjustableWindow, frame: NSRect)? {
        guard let app = NSWorkspace.shared.frontmostApplication else { return nil }
        return window(of: app.processIdentifier)
    }

    private func window(of processID: pid_t) -> (window: any AdjustableWindow, frame: NSRect)? {
        guard processID != getpid(), let window = findWindow(processID), case .frame(let frame) = window.read() else {
            return nil
        }
        return (window, changes.first { $0.window.isSame(as: window) }?.original ?? frame)
    }

    // MARK: While the overlay is open

    func open(_ layout: RoomLayout, terminal: NSRect, first: (window: any AdjustableWindow, frame: NSRect)?) {
        self.layout = layout
        self.terminal = terminal
        retryTimer?.invalidate()
        retryTimer = nil
        if let first { place(first.window, frame: first.frame) }
        activation = NSWorkspace.shared.notificationCenter.addObserver(
            forName: NSWorkspace.didActivateApplicationNotification, object: nil, queue: .main
        ) { [weak self] notification in
            let app = notification.userInfo![NSWorkspace.applicationUserInfoKey] as! NSRunningApplication
            MainActor.assumeIsolated { self?.follow(app.processIdentifier, delays: Self.findDelays[...]) }
        }
    }

    /// An app that is still starting has no window yet, so this looks a few more times.
    func follow(_ processID: pid_t, delays: ArraySlice<Double>) {
        guard layout != nil, processID != getpid() else { return }
        if let found = window(of: processID) {
            place(found.window, frame: found.frame)
        } else if let delay = delays.first {
            DispatchQueue.main.asyncAfter(deadline: .now() + delay) { [weak self] in
                guard NSWorkspace.shared.frontmostApplication?.processIdentifier == processID else { return }
                self?.follow(processID, delays: delays.dropFirst())
            }
        }
    }

    /// The first window shrinks. Later ones take its exact place, and it stays behind them.
    private func place(_ window: any AdjustableWindow, frame: NSRect) {
        guard let layout, layout.contains(frame), !members.contains(where: { $0.isSame(as: window) }) else { return }
        members.append(window)
        if slot == nil {
            firstFrame = frame
            slot = layout.windowFrame(for: frame, terminal: terminal)
        }
        apply(slot!, to: window)
    }

    /// Fits the windows again after the overlay or the gap was resized. Leaves alone any that the user has moved.
    func refit(_ newLayout: RoomLayout, terminal frame: NSRect) {
        guard layout != nil else { return }
        layout = newLayout
        terminal = frame
        guard let firstFrame else { return }
        slot = newLayout.windowFrame(for: firstFrame, terminal: frame)
        for window in members {
            guard case .frame(let current) = window.read() else { continue }
            let change = changes.first { $0.window.isSame(as: window) }
            if let change, change.isSettled, !current.isClose(to: change.applied) { continue }
            apply(slot!, to: window)
        }
    }

    private func apply(_ target: NSRect, to window: any AdjustableWindow) {
        guard let layout, case .frame(let current) = window.read(), !current.isClose(to: target, within: 0.5) else { return }
        let index = changes.firstIndex { $0.window.isSame(as: window) }
        let original = index.map { changes[$0].original } ?? current
        // Recorded before moving, so that a crash in between can still be undone.
        let change = Change(window: window, original: original, applied: target)
        if let index { changes[index] = change } else { changes.append(change) }

        window.move(to: target)
        // An unchanged size can mean that the app has not responded yet, so that case waits for the check below.
        if case .frame(let actual) = window.read(), !actual.isClose(to: current.size), !actual.isClose(to: target.size) {
            window.move(to: layout.frame(for: actual.size, in: target))
        }
        settle(window)
        settleLater(window, target: target)
    }

    private func settleLater(_ window: any AdjustableWindow, target: NSRect) {
        DispatchQueue.main.asyncAfter(deadline: .now() + Self.settleDelay) { [weak self] in
            guard let self, let layout, slot == target, case .frame(let actual) = window.read() else { return }
            let fitted = layout.frame(for: actual.size, in: target)
            if !actual.isClose(to: target.size), !actual.isClose(to: fitted) {
                window.move(to: fitted)
                DispatchQueue.main.asyncAfter(deadline: .now() + Self.settleDelay) { [weak self] in
                    if self?.slot == target { self?.settle(window, isFinal: true) }
                }
            } else {
                settle(window, isFinal: true)
            }
        }
    }

    private func settle(_ window: any AdjustableWindow, isFinal: Bool = false) {
        guard layout != nil, let index = changes.firstIndex(where: { $0.window.isSame(as: window) }),
              case .frame(let actual) = window.read()
        else { return }
        changes[index].applied = actual
        changes[index].isSettled = isFinal
    }

    // MARK: Putting windows back

    func close() {
        layout = nil
        slot = nil
        firstFrame = nil
        members = []
        if let activation { NSWorkspace.shared.notificationCenter.removeObserver(activation) }
        activation = nil
        restore()
    }

    /// Finds windows that an earlier run of Term left out of place.
    func recover(_ saved: [SavedRoomChange], windows: (pid_t) -> [any AdjustableWindow]) {
        for change in saved {
            let match = windows(change.processID).first {
                if case .frame(let frame) = $0.read() { frame.isClose(to: change.applied) } else { false }
            }
            if let match { changes.append(Change(window: match, original: change.original, applied: change.applied)) }
        }
        restore()
    }

    func restore() {
        guard layout == nil else { return }
        changes = changes.compactMap(restored)
        retryTimer?.invalidate()
        retryTimer = nil
        guard !changes.isEmpty else { return }
        retryTimer = Timer.scheduledTimer(withTimeInterval: Self.retryInterval, repeats: false) { [weak self] _ in
            MainActor.assumeIsolated { self?.restore() }
        }
    }

    /// Returns the change if it has to be tried again.
    private func restored(_ change: Change) -> Change? {
        var target = change.original
        switch change.window.read() {
        case .gone:
            return nil
        case .away:
            return change
        case .frame(let current):
            if change.isSettled {
                // A window the user resized keeps that size. One they only moved gets its size back where it is.
                guard current.isClose(to: change.applied.size) else { return nil }
                if !current.isClose(to: change.applied) {
                    target.origin = NSPoint(x: current.minX, y: current.maxY - target.height)
                }
            }
        }
        target = target.reachable(on: NSScreen.screens.map(\.visibleFrame))
        change.window.move(to: target)
        switch change.window.read() {
        case .gone:
            return nil
        case .frame(let result) where result.isClose(to: target):
            return nil
        default:
            var retry = Change(window: change.window, original: target, applied: change.applied)
            retry.attemptsLeft = change.attemptsLeft - 1
            return retry.attemptsLeft > 0 ? retry : nil
        }
    }
}
