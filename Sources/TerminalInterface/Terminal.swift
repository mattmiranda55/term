import AppKit

@MainActor
public protocol TerminalEngine: AnyObject {
    func makeSession() throws -> any TerminalSession
}

/// `view` must take keyboard focus and respond to `copy:`, `paste:` and `selectAll:`.
@MainActor
public protocol TerminalSession: AnyObject {
    var view: NSView { get }
    var onTitleChange: ((String) -> Void)? { get set }
    var onExit: (() -> Void)? { get set }
}

public struct TerminalSettings {
    public var fontFamily: String
    public var fontSize: Int
    public var background: String
    public var foreground: String
    public var cursor: String
    public var cursorText: String
    public var selectionBackground: String
    public var selectionForeground: String
    public var palette: [String]

    public static let tokyoNight = TerminalSettings(
        fontFamily: "Paper Mono",
        fontSize: 13,
        background: "#24283b",
        foreground: "#bb9af7",
        cursor: "#ff4785",
        cursorText: "#24283b",
        selectionBackground: "#7aa2f7",
        selectionForeground: "#24283b",
        palette: [
            "#414868", "#f7768e", "#73daca", "#e0af68", "#7aa2f7", "#bb9af7", "#7dcfff", "#c0caf5",
            "#6a7799", "#ff99a8", "#b8e986", "#f4cc70", "#9cc1ff", "#d6b3ff", "#a3e6ff", "#e0e6ff",
        ]
    )
}
