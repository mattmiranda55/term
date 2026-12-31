import AppKit

/// Menu commands that go to the focused terminal and that AppKit has no selector for.
@MainActor
@objc public protocol TerminalCommands {
    func clearScreen(_ sender: Any?)
}

@MainActor
public protocol TerminalEngine: AnyObject {
    /// `input` is typed into the shell once it starts.
    func makeSession(input: String?) throws -> any TerminalSession
    /// Changes every open session, and the ones made later.
    func apply(_ settings: TerminalSettings) throws
}

/// `view` must take keyboard focus and respond to `copy:`, `paste:` and `selectAll:`.
@MainActor
public protocol TerminalSession: AnyObject {
    var view: NSView { get }
    var onTitleChange: ((String) -> Void)? { get set }
    var onExit: (() -> Void)? { get set }
    /// Called with what the running program says it is doing, or nil when it takes that back.
    var onStatusChange: ((ProgramStatus?) -> Void)? { get set }
    /// The program running in the shell, or nil when the shell is waiting at its prompt.
    var runningProgram: String? { get }
    /// The full command line of that program.
    var runningCommand: [String]? { get }
    /// The folder that the shell or its running program is in, or nil if that cannot be read.
    var workingDirectory: String? { get }
    func apply(_ settings: TerminalSettings) throws
    /// The view size closest to `size` that fits whole columns and rows.
    func sizeFittingCells(_ size: NSSize) -> NSSize
    /// Ends the shell and what runs in it. Take the view out of its window first. The session does nothing afterwards.
    func close()
}

/// What a program, such as Claude Code, says it is doing.
public struct ProgramStatus: Equatable, Sendable {
    public enum State: String, Sendable {
        case idle, working, done, error
        /// Cannot go on until the user does something.
        case blocked
    }

    public var state: State
    /// A fixed name for the program, such as claude-code.
    public let app: String?
    /// One line about what it is doing or waiting for.
    public let message: String?

    public init(state: State, app: String?, message: String?) {
        self.state = state
        self.app = app
        self.message = message
    }
}

public struct TerminalSettings {
    public var fontFamily: String
    public var fontSize: Int
    public var background: String
    /// 0 is fully see-through and 1 is solid. Text is always solid.
    public var backgroundOpacity: Double
    public var foreground: String
    public var cursor: String
    public var cursorText: String
    public var cursorShape: CursorShape
    public var selectionBackground: String
    public var selectionForeground: String
    public var palette: [String]

    public enum CursorShape: String {
        case block, bar, underline
    }

    public init(
        fontFamily: String, fontSize: Int, background: String, backgroundOpacity: Double, foreground: String,
        cursor: String, cursorText: String, cursorShape: CursorShape,
        selectionBackground: String, selectionForeground: String, palette: [String]
    ) {
        self.fontFamily = fontFamily
        self.fontSize = fontSize
        self.background = background
        self.backgroundOpacity = backgroundOpacity
        self.foreground = foreground
        self.cursor = cursor
        self.cursorText = cursorText
        self.cursorShape = cursorShape
        self.selectionBackground = selectionBackground
        self.selectionForeground = selectionForeground
        self.palette = palette
    }
}
