import AppKit
import Observation
import TerminalInterface

/// What the user picked under Appearance in the settings.
struct LookOptions: Equatable {
    var theme = ColorTheme.plain.id
    /// Colors that replace the theme's own.
    var background: String?
    var text: String?
    var cursor: String?
    var fontFamily = "Paper Mono"
    var fontSize = 13
    var cursorShape = TerminalSettings.CursorShape.block

    // The colors in use. A custom background can make the theme's text or cursor unreadable, so those give way.

    var backgroundInUse: String { background ?? ColorTheme.named(theme).background }
    var textInUse: String { text ?? readable(ColorTheme.named(theme).text) }
    var cursorInUse: String { cursor ?? readable(ColorTheme.named(theme).cursor) }
    /// Always readable, even when the custom text color is not, so that the settings can be found again.
    var labelsInUse: String { readable(text ?? ColorTheme.named(theme).labels ?? textInUse) }

    private func readable(_ hex: String) -> String {
        let behind = NSColor(hex: backgroundInUse).brightness
        if abs(NSColor(hex: hex).brightness - behind) > 0.35 { return hex }
        return behind < 0.5 ? "#ffffff" : "#1f2328"
    }

    var hasCustomColors: Bool { background != nil || text != nil || cursor != nil }
}

/// The current theme, font and cursor. Views that read a color from `Theme` redraw when this changes.
@MainActor
@Observable
final class Look {
    static let fontSizes = 9...28
    static let shared = Look()

    var options: LookOptions {
        didSet {
            guard options != oldValue else { return }
            Preferences.look = options
            colors = Colors(options)
            onChange?()
        }
    }
    fileprivate private(set) var colors: Colors
    @ObservationIgnored var onChange: (() -> Void)?

    private init() {
        let options = Preferences.look
        self.options = options
        colors = Colors(options)
    }

    /// For a solid background. The overlay lowers the opacity itself.
    var terminalSettings: TerminalSettings {
        let theme = ColorTheme.named(options.theme)
        return TerminalSettings(
            fontFamily: options.fontFamily, fontSize: options.fontSize,
            background: options.backgroundInUse, backgroundOpacity: 1,
            foreground: options.textInUse,
            cursor: options.cursorInUse, cursorText: options.backgroundInUse, cursorShape: options.cursorShape,
            selectionBackground: theme.selection, selectionForeground: theme.selectedText,
            palette: theme.palette)
    }

    fileprivate struct Colors {
        let isDark: Bool
        let background, chrome, panel, rowHover, raised, button, buttonHover: NSColor
        let text, secondaryText, connectedText, open, running, attention, failed: NSColor

        init(_ options: LookOptions) {
            let background = NSColor(hex: options.backgroundInUse)
            let text = NSColor(hex: options.labelsInUse)
            let isDark = background.brightness < 0.5
            func raised(by amount: CGFloat) -> NSColor { background.mixed(with: text, amount) }
            self.background = background
            self.text = text
            self.isDark = isDark
            chrome = background.mixed(with: .black, isDark ? 0.25 : 0.06)
            panel = raised(by: 0.07)
            rowHover = raised(by: 0.11)
            self.raised = raised(by: 0.15)
            button = raised(by: 0.19)
            buttonHover = raised(by: 0.29)
            secondaryText = text.mixed(with: background, 0.35)
            // These mean the same thing in every theme, and some themes' greens and yellows look alike.
            connectedText = NSColor(hex: isDark ? "#ffb3cb" : "#b4235f")
            open = NSColor(hex: isDark ? "#5fd38a" : "#1a7f37")
            running = NSColor(hex: isDark ? "#f0b25a" : "#c27c00")
            attention = NSColor(hex: isDark ? "#74b3ff" : "#0969da")
            failed = NSColor(hex: isDark ? "#ff7b72" : "#cf222e")
        }
    }
}

/// Colors for the parts of the app around the terminal.
@MainActor
enum Theme {
    private static var colors: Look.Colors { Look.shared.colors }

    static var background: NSColor { colors.background }
    /// Around the terminal, and darker than it.
    static var chrome: NSColor { colors.chrome }
    static var panel: NSColor { colors.panel }
    static var rowHover: NSColor { colors.rowHover }
    static var raised: NSColor { colors.raised }
    static var button: NSColor { colors.button }
    static var buttonHover: NSColor { colors.buttonHover }
    static var text: NSColor { colors.text }
    static var secondaryText: NSColor { colors.secondaryText }
    static var connectedText: NSColor { colors.connectedText }
    static var open: NSColor { colors.open }
    static var running: NSColor { colors.running }
    /// A program is waiting for the user.
    static var attention: NSColor { colors.attention }
    static var failed: NSColor { colors.failed }

    /// For the parts that macOS draws, such as menus and alerts.
    static var appearance: NSAppearance { NSAppearance(named: colors.isDark ? .darkAqua : .aqua)! }
}

extension NSColor {
    /// `hex` looks like #24283b.
    convenience init(hex: String) {
        let value = UInt32(hex.dropFirst(), radix: 16)!
        func part(_ shift: UInt32) -> CGFloat { CGFloat((value >> shift) & 0xFF) / 255 }
        self.init(srgbRed: part(16), green: part(8), blue: part(0), alpha: 1)
    }

    var hex: String {
        let color = usingColorSpace(.sRGB)!
        // A color picked outside sRGB would otherwise not fit in two digits.
        func part(_ value: CGFloat) -> Int { Int((min(max(value, 0), 1) * 255).rounded()) }
        return String(format: "#%02x%02x%02x", part(color.redComponent), part(color.greenComponent), part(color.blueComponent))
    }

    fileprivate func mixed(with other: NSColor, _ amount: CGFloat) -> NSColor {
        blended(withFraction: amount, of: other.usingColorSpace(.sRGB)!)!
    }

    /// From 0 to 1, as the eye sees it.
    fileprivate var brightness: CGFloat {
        0.299 * redComponent + 0.587 * greenComponent + 0.114 * blueComponent
    }
}
