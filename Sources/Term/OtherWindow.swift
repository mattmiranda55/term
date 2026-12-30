import AppKit

/// Another app's window, moved through macOS's Accessibility API.
@MainActor
final class OtherWindow: AdjustableWindow {
    private static let fullScreen = "AXFullScreen"

    let processID: pid_t
    private let element: AXUIElement

    private init(_ element: AXUIElement, processID: pid_t) {
        self.element = element
        self.processID = processID
    }

    static var isAllowed: Bool { AXIsProcessTrusted() }

    /// Shows macOS's own prompt, which leads to System Settings.
    static func askForPermission() {
        let prompt = kAXTrustedCheckOptionPrompt.takeUnretainedValue()
        _ = AXIsProcessTrustedWithOptions([prompt: true] as CFDictionary)
    }

    /// Calls wait for the other app, and the default limit of several seconds would freeze Term with it.
    static func limitWaiting() {
        AXUIElementSetMessagingTimeout(AXUIElementCreateSystemWide(), 0.3)
    }

    /// Nil for full-screen windows, dialogs, and apps without a window.
    static func focused(in processID: pid_t) -> OtherWindow? {
        let app = AXUIElementCreateApplication(processID)
        guard let value = copy(kAXFocusedWindowAttribute, of: app).value ?? copy(kAXMainWindowAttribute, of: app).value
        else { return nil }
        let window = OtherWindow(value as! AXUIElement, processID: processID)
        guard copy(kAXSubroleAttribute, of: window.element).value as? String == kAXStandardWindowSubrole else { return nil }
        var canMove = DarwinBoolean(false)
        AXUIElementIsAttributeSettable(window.element, kAXPositionAttribute as CFString, &canMove)
        return canMove.boolValue ? window : nil
    }

    static func all(in processID: pid_t) -> [OtherWindow] {
        let elements = copy(kAXWindowsAttribute, of: AXUIElementCreateApplication(processID)).value as? [AXUIElement]
        return (elements ?? []).map { OtherWindow($0, processID: processID) }
    }

    func isSame(as other: any AdjustableWindow) -> Bool {
        guard let other = other as? OtherWindow else { return false }
        return CFEqual(element, other.element)
    }

    func read() -> WindowReading {
        let position = Self.copy(kAXPositionAttribute, of: element)
        let size = Self.copy(kAXSizeAttribute, of: element)
        if position.error == .cannotComplete || size.error == .cannotComplete {
            // Also what a quit app returns.
            let isRunning = NSRunningApplication(processIdentifier: processID)?.isTerminated == false
            return isRunning ? .away : .gone
        }
        guard let position = position.value, let size = size.value else { return .gone }
        if isTrue(Self.fullScreen) || isTrue(kAXMinimizedAttribute) { return .away }

        var frame = CGRect.zero
        AXValueGetValue(position as! AXValue, .cgPoint, &frame.origin)
        AXValueGetValue(size as! AXValue, .cgSize, &frame.size)
        return .frame(Self.flipped(frame))
    }

    /// Sets the size twice, because an app can limit it to what fits at the old position.
    func move(to frame: NSRect) {
        var target = Self.flipped(frame)
        let position = AXValueCreate(.cgPoint, &target.origin)!
        let size = AXValueCreate(.cgSize, &target.size)!
        AXUIElementSetAttributeValue(element, kAXSizeAttribute as CFString, size)
        AXUIElementSetAttributeValue(element, kAXPositionAttribute as CFString, position)
        AXUIElementSetAttributeValue(element, kAXSizeAttribute as CFString, size)
    }

    private func isTrue(_ attribute: String) -> Bool {
        Self.copy(attribute, of: element).value as? Bool == true
    }

    private static func copy(_ attribute: String, of element: AXUIElement) -> (value: CFTypeRef?, error: AXError) {
        var value: CFTypeRef?
        let error = AXUIElementCopyAttributeValue(element, attribute as CFString, &value)
        return (value, error)
    }

    /// Accessibility measures down from the top of the first screen, and AppKit measures up from its bottom.
    private static func flipped(_ frame: NSRect) -> NSRect {
        NSRect(x: frame.minX, y: NSScreen.screens[0].frame.maxY - frame.maxY, width: frame.width, height: frame.height)
    }
}
