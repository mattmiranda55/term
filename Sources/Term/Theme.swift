import AppKit
import TerminalInterface

/// Colors for the parts of the window around the terminal.
enum Theme {
    static let background = color(UInt32(TerminalSettings.tokyoNight.background.dropFirst(), radix: 16)!)
    static let panel = color(0x2E334D)
    static let rowHover = color(0x383E5C)
    static let raised = color(0x3A4061)
    static let button = color(0x414868)
    static let buttonHover = color(0x535C85)
    static let text = color(0xC0CAF5)
    static let secondaryText = color(0x9AA3C7)
    static let connected = color(0x4A2F4B)
    static let connectedText = color(0xFFB3CB)
    static let open = color(0x73DACA)

    private static func color(_ hex: UInt32) -> NSColor {
        func part(_ shift: UInt32) -> CGFloat { CGFloat((hex >> shift) & 0xFF) / 255 }
        return NSColor(srgbRed: part(16), green: part(8), blue: part(0), alpha: 1)
    }
}
