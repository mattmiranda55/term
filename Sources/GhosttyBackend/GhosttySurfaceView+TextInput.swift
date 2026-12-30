import AppKit

extension GhosttySurfaceView: NSTextInputClient {
    func insertText(_ string: Any, replacementRange: NSRange) {
        let text = plainText(string)
        let isInKeyDown = insertedText != nil
        markedText = ""
        if isInKeyDown {
            insertedText!.append(text)
        } else {
            syncMarkedText()
            sendCommittedText(text)
        }
    }

    func setMarkedText(_ string: Any, selectedRange: NSRange, replacementRange: NSRange) {
        markedText = plainText(string)
        if insertedText == nil { syncMarkedText() }
    }

    func unmarkText() {
        markedText = ""
        if insertedText == nil { syncMarkedText() }
    }

    func hasMarkedText() -> Bool { !markedText.isEmpty }

    func markedRange() -> NSRange {
        hasMarkedText() ? NSRange(location: 0, length: markedText.utf16.count) : NSRange(location: NSNotFound, length: 0)
    }

    func selectedRange() -> NSRange { NSRange(location: 0, length: 0) }
    func validAttributesForMarkedText() -> [NSAttributedString.Key] { [] }
    func attributedSubstring(forProposedRange range: NSRange, actualRange: NSRangePointer?) -> NSAttributedString? { nil }
    func characterIndex(for point: NSPoint) -> Int { 0 }
    func firstRect(forCharacterRange range: NSRange, actualRange: NSRangePointer?) -> NSRect { inputRect() }

    /// AppKit beeps for keys such as arrows unless this is overridden. `keyDown` sends them.
    override func doCommand(by selector: Selector) {}

    private func plainText(_ string: Any) -> String {
        if let attributed = string as? NSAttributedString { return attributed.string }
        return string as! String
    }
}
