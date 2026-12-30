import Foundation
import GhosttyKit
import TerminalInterface

let terminalPadding = NSSize(width: 10, height: 6)

/// The caller frees the returned config.
func makeGhosttyConfig(_ settings: TerminalSettings) throws -> ghostty_config_t {
    let palette = settings.palette.enumerated().map { "palette = \($0.offset)=\($0.element)" }
    let lines = [
        "font-family = \(settings.fontFamily)",
        "font-size = \(settings.fontSize)",
        "background = \(settings.background)",
        "background-opacity = \(settings.backgroundOpacity)",
        "window-padding-x = \(Int(terminalPadding.width))",
        "window-padding-y = \(Int(terminalPadding.height))",
        "foreground = \(settings.foreground)",
        "cursor-color = \(settings.cursor)",
        "cursor-text = \(settings.cursorText)",
        "cursor-style = \(settings.cursorShape.rawValue)",
        "selection-background = \(settings.selectionBackground)",
        "selection-foreground = \(settings.selectionForeground)",
        // A blinking cursor redraws forever, even when nothing changes.
        "cursor-style-blink = false",
        "shell-integration = none",
        // Servers without Ghostty's terminfo break on its default, xterm-ghostty.
        "term = xterm-256color",
        "working-directory = home",
        "copy-on-select = clipboard",
        "clipboard-read = deny",
    ] + palette

    // libghostty only reads config from files.
    let file = FileManager.default.temporaryDirectory
        .appendingPathComponent("term-\(UUID().uuidString).conf")
    try lines.joined(separator: "\n").write(to: file, atomically: true, encoding: .utf8)
    defer { try? FileManager.default.removeItem(at: file) }

    let config = ghostty_config_new()!
    ghostty_config_load_file(config, file.path)
    ghostty_config_finalize(config)

    let problems = (0..<ghostty_config_diagnostics_count(config)).map {
        String(cString: ghostty_config_get_diagnostic(config, $0).message)
    }
    guard problems.isEmpty else {
        ghostty_config_free(config)
        throw GhosttyError.configInvalid(problems)
    }
    return config
}
